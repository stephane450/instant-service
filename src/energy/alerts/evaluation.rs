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
//! Lecture Historian et routage des regles vers les calculateurs specialises.
//! Seuls les points de bonne qualite sont utilises ; aucun trou n'est assimile a zero.

use super::periods::{day_bounds, replay_calendar, Observation};
use super::service::EnergyAlertManager;
use super::windows::{replay_windows, MeterSeries};
use crate::energy::model::{
    AlertPeriod, EnergyAlertMetric, EnergyAlertRule, EnergyMeter, MeterKind,
};
use crate::historian::{HistorianClient, Quality};

const MAX_POINTS_PER_METER: i64 = 100_000;

/// Rejoue les observations non traitees dans le service prepare, sans commit implicite.
pub async fn evaluate(
    client: &HistorianClient,
    manager: &EnergyAlertManager,
    meters: &[EnergyMeter],
    now_ms: i64,
) {
    for meter in meters.iter().filter(|meter| meter.enabled) {
        for rule in meter.alert_rules.iter().filter(|rule| rule.enabled) {
            let state = manager
                .snapshot()
                .runtime
                .get(&(meter.id.clone(), rule.id.clone()))
                .cloned();
            let previous = state.and_then(|state| {
                if rule.metric == EnergyAlertMetric::IndexDecrease {
                    state.last_index.map(|(timestamp, _)| timestamp)
                } else {
                    state.last_observed_at_ms
                }
            });
            if super::rules::validate(meter, rule).is_err() {
                manager.apply_observation(meter, rule, Observation::Unavailable);
                continue;
            }
            match historical_observations(client, meter, rule, meters, now_ms, previous).await {
                Some(observations) => {
                    for observation in observations {
                        manager.apply_observation(meter, rule, observation);
                    }
                }
                None => manager.apply_observation(meter, rule, Observation::Unavailable),
            }
        }
    }
    super::periods::advance_calendar_periods(manager, meters, now_ms);
}

/// Interrompt le maintien, tout en permettant les clotures de journee par l'horloge.
pub fn historian_unavailable(manager: &EnergyAlertManager, meters: &[EnergyMeter], now_ms: i64) {
    for meter in meters.iter().filter(|meter| meter.enabled) {
        for rule in meter.alert_rules.iter().filter(|rule| rule.enabled) {
            manager.apply_observation(meter, rule, Observation::Unavailable);
        }
    }
    super::periods::advance_calendar_periods(manager, meters, now_ms);
}

// Le résiduel exige les enfants directs activés, dans la même unité que le parent.
// La marge de lecture dépend de la cadence la plus lente pour préparer des bornes
// communes. `None` signale une lecture ou une couverture inexploitable, pas un zéro.
async fn historical_observations(
    client: &HistorianClient,
    parent: &EnergyMeter,
    rule: &EnergyAlertRule,
    meters: &[EnergyMeter],
    now_ms: i64,
    previous: Option<i64>,
) -> Option<Vec<Observation>> {
    let mut participants = vec![parent];
    if rule.metric == EnergyAlertMetric::UnaccountedRate {
        let children: Vec<_> = meters
            .iter()
            .filter(|meter| {
                meter.enabled && meter.parent_meter_id.as_deref() == Some(parent.id.as_str())
            })
            .collect();
        if children.is_empty() || children.iter().any(|child| child.unit != parent.unit) {
            return None;
        }
        participants.extend(children);
    }
    let max_cadence = participants
        .iter()
        .map(|meter| source_cadence_ms(meter, meters))
        .max()?;
    let reference = previous.map_or(now_ms, |last| last.min(now_ms));
    let padding = i64::try_from(max_cadence.checked_mul(4)?).ok()?;
    let start_ms = match &rule.period {
        AlertPeriod::CalendarDay { timezone, .. } => {
            day_bounds(reference, timezone)?.0.checked_sub(padding)?
        }
        AlertPeriod::Rolling => reference
            .checked_sub(i64::try_from(rule.window_ms.checked_add(rule.for_ms)?).ok()?)?
            .checked_sub(padding)?,
    };
    let start = start_ms.checked_mul(1_000)?;
    let end = now_ms.checked_mul(1_000)?;
    let mut series = Vec::new();
    for meter in participants {
        let path = context_path(meter)?;
        let points = client
            .query_raw(path, start, end, MAX_POINTS_PER_METER)
            .await
            .ok()?;
        if points.len() >= MAX_POINTS_PER_METER as usize {
            return None;
        }
        let mut samples: Vec<_> = points
            .iter()
            .filter_map(|point| {
                if point.quality != Quality::Good {
                    return None;
                }
                point
                    .value
                    .as_f64()
                    .filter(|value| value.is_finite())
                    .map(|value| (point.timestamp, value))
            })
            .collect();
        samples.sort_by_key(|(timestamp, _)| *timestamp);
        if samples.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            return None;
        }
        let max_gap_micros = i64::try_from(source_cadence_ms(meter, meters))
            .ok()?
            .checked_mul(2_000)?;
        if samples.len() < 2 || end.saturating_sub(samples.last()?.0) > max_gap_micros {
            return None;
        }
        series.push(MeterSeries {
            meter,
            samples,
            max_gap_micros,
        });
    }
    if rule.metric == EnergyAlertMetric::IndexDecrease {
        return Some(
            series
                .first()?
                .samples
                .iter()
                .filter(|(timestamp, _)| {
                    previous.is_none_or(|previous| timestamp / 1_000 > previous)
                })
                .map(|(timestamp, index)| Observation::Index {
                    timestamp_ms: timestamp / 1_000,
                    index: *index,
                })
                .collect(),
        );
    }
    if matches!(rule.period, AlertPeriod::CalendarDay { .. }) {
        return replay_calendar(series.first()?, rule, previous);
    }
    Some(
        replay_windows(&series, rule, previous)?
            .into_iter()
            .map(|(timestamp_ms, value)| match value {
                Some(value) => Observation::Value {
                    timestamp_ms,
                    value,
                },
                None => Observation::Unavailable,
            })
            .collect(),
    )
}

fn context_path(meter: &EnergyMeter) -> Option<&str> {
    match &meter.kind {
        MeterKind::Cumulative { context_path, .. }
        | MeterKind::Power { context_path, .. }
        | MeterKind::PeriodConsumption { context_path, .. } => Some(context_path),
        MeterKind::Estimated { .. } => None,
    }
}

fn source_cadence_ms(meter: &EnergyMeter, meters: &[EnergyMeter]) -> u64 {
    meters
        .iter()
        .filter(|other| other.enabled && context_path(other) == context_path(meter))
        .map(|other| other.sampling_interval_ms)
        .max()
        .unwrap_or(meter.sampling_interval_ms)
}
