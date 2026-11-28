/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
//! Calculs purs sur des fenetres alignees de mesures Historian.
//! Echantillons en microsecondes, observations du moteur en millisecondes.

use crate::energy::calc;
use crate::energy::model::{EnergyAlertMetric, EnergyAlertRule, EnergyMeter, MeterKind};

pub const MAX_REPLAY_OBSERVATIONS: usize = 100_000;

/// Serie triee et ecart maximal admissible pour interpoler deux mesures.
pub struct MeterSeries<'a> {
    pub meter: &'a EnergyMeter,
    pub samples: Vec<(i64, f64)>,
    pub max_gap_micros: i64,
}

/// Avance par pas de 30 secondes jusqu'à la derniere mesure commune aux participants.
pub fn replay_windows(
    series: &[MeterSeries<'_>],
    rule: &EnergyAlertRule,
    last_observed_at_ms: Option<i64>,
) -> Option<Vec<(i64, Option<f64>)>> {
    let window = i64::try_from(rule.window_ms).ok()?.checked_mul(1_000)?;
    if window <= 0 {
        return None;
    }
    let latest = series
        .iter()
        .map(|series| series.samples.last().map(|sample| sample.0))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .min()?;
    if last_observed_at_ms.is_some_and(|last| last >= latest / 1_000) {
        return Some(Vec::new());
    }
    let first = series
        .iter()
        .map(|series| series.samples.first().map(|sample| sample.0))
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max()?
        .checked_add(window)?;
    let start = match last_observed_at_ms {
        Some(last) => last
            .checked_mul(1_000)?
            .checked_add(30_000_000)?
            .min(latest),
        None => latest.checked_sub(i64::try_from(rule.for_ms).ok()?.checked_mul(1_000)?)?,
    };
    let mut timestamp = start.max(first);
    if timestamp > latest {
        return None;
    }
    let mut observations = Vec::new();
    if last_observed_at_ms.is_some() && start < first {
        observations.push((start / 1_000, None));
    }
    loop {
        if observations.len() >= MAX_REPLAY_OBSERVATIONS {
            return None;
        }
        let rates: Option<Vec<_>> = series
            .iter()
            .map(|series| {
                if rule.metric == EnergyAlertMetric::Consumption {
                    aligned_consumption(series, timestamp - window, timestamp)
                } else {
                    aligned_rate(series, timestamp - window, timestamp)
                }
            })
            .collect();
        let rate = rates.and_then(|rates| {
            let value = rates.first()? - rates.iter().skip(1).sum::<f64>();
            value.is_finite().then_some(value)
        });
        observations.push((timestamp / 1_000, rate));
        if timestamp == latest {
            break;
        }
        timestamp = timestamp.saturating_add(30_000_000).min(latest);
    }
    Some(observations)
}

/// Débit moyen en unité du compteur par heure sur [start, end], en microsecondes.
/// Propage l'absence de consommation fiable au lieu de la convertir en débit nul.
pub fn aligned_rate(series: &MeterSeries<'_>, start: i64, end: i64) -> Option<f64> {
    let consumption = aligned_consumption(series, start, end)?;
    Some(consumption * 3_600_000_000.0 / (end - start) as f64)
}

/// Calcule sans extrapolation ni interpolation d'une remise a zero d'index.
/// Les bornes sont en microsecondes. Une lacune supérieure à `max_gap_micros`,
/// une baisse d'index dans la fenêtre ou une borne non couverte invalide le calcul.
/// Contrairement au calcul cumulatif générique, une baisse invalide ici la fenêtre
/// pour éviter d'évaluer une alerte sur une consommation partiellement connue.
pub fn aligned_consumption(series: &MeterSeries<'_>, start: i64, end: i64) -> Option<f64> {
    if end <= start {
        return None;
    }
    if let MeterKind::PeriodConsumption {
        period, timezone, ..
    } = &series.meter.kind
    {
        let points: Vec<_> = series.samples.iter().map(|p| (p.0, Some(p.1))).collect();
        return crate::energy::kpi::period_consumption::consumption(
            &points, start, end, *period, timezone,
        )
        .ok();
    }
    let interpolate = |timestamp| {
        if let Some(sample) = series.samples.iter().find(|sample| sample.0 == timestamp) {
            return Some(sample.1);
        }
        let pair = series
            .samples
            .windows(2)
            .find(|pair| pair[0].0 < timestamp && timestamp < pair[1].0)?;
        if pair[1].0 - pair[0].0 > series.max_gap_micros {
            return None;
        }
        if matches!(series.meter.kind, MeterKind::Cumulative { .. }) && pair[1].1 < pair[0].1 {
            return None;
        }
        Some(
            pair[0].1
                + (pair[1].1 - pair[0].1) * (timestamp - pair[0].0) as f64
                    / (pair[1].0 - pair[0].0) as f64,
        )
    };
    let mut samples = vec![(start, interpolate(start)?)];
    samples.extend(
        series
            .samples
            .iter()
            .copied()
            .filter(|sample| start < sample.0 && sample.0 < end),
    );
    samples.push((end, interpolate(end)?));
    if samples.windows(2).any(|pair| {
        pair[1].0 - pair[0].0 > series.max_gap_micros
            || (matches!(series.meter.kind, MeterKind::Cumulative { .. }) && pair[1].1 < pair[0].1)
    }) {
        return None;
    }
    let consumption = match &series.meter.kind {
        MeterKind::Cumulative { unit_per_count, .. } => {
            calc::cumulative_consumption(&samples, *unit_per_count)
        }
        MeterKind::Power { .. } => {
            calc::power_integration(&samples) * series.meter.integration_factor().ok()?
        }
        MeterKind::Estimated { .. } | MeterKind::PeriodConsumption { .. } => return None,
    };
    consumption.is_finite().then_some(consumption)
}
