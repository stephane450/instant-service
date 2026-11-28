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
//! Evaluation pure des dependances KPI pour chaque point d'une tendance.
//! Les bornes de mesure et leur couverture determinent les valeurs disponibles.

use std::collections::{HashMap, HashSet};

use crate::energy::EnergyMeter;

use super::{
    calc,
    calendar::Window,
    model::{Aggregation, KpiConfig, KpiResult, KpiSource},
};

pub(super) type HistoricalSeries = HashMap<String, Result<Vec<(i64, Option<f64>)>, String>>;

pub(super) fn dependencies(config: &KpiConfig, id: &str) -> Result<KpiConfig, String> {
    let mut selected = HashSet::new();
    let mut pending = vec![id.to_string()];
    while let Some(id) = pending.pop() {
        if !selected.insert(id.clone()) {
            continue;
        }
        let definition = config
            .indicators
            .iter()
            .find(|item| item.id == id)
            .ok_or("KPI inconnu")?;
        for input in &definition.inputs {
            if let KpiSource::Kpi { kpi_id } = &input.source {
                pending.push(kpi_id.clone());
            }
        }
    }
    Ok(KpiConfig {
        categories: config.categories.clone(),
        indicators: config
            .indicators
            .iter()
            .filter(|item| selected.contains(&item.id))
            .cloned()
            .collect(),
    })
}

// Utilise un relevé exact ou interpole entre deux voisins valides, sans extrapoler.
// Pour un index cumulatif, traverser une baisse ne permet pas de reconstruire
// une borne fiable : la fenêtre devient indisponible plutôt que d'inventer un index.
fn boundary(
    samples: &[(i64, Option<f64>)],
    time: i64,
    cumulative: bool,
) -> Result<(i64, f64), String> {
    let index = samples.partition_point(|point| point.0 < time);
    if let Some(&(timestamp, Some(value))) = samples.get(index).filter(|point| point.0 == time) {
        return Ok((timestamp, value));
    }
    let left = index
        .checked_sub(1)
        .and_then(|index| samples.get(index))
        .ok_or("Borne non couverte")?;
    let right = samples.get(index).ok_or("Borne non couverte")?;
    let (Some(left_value), Some(right_value)) = (left.1, right.1) else {
        return Err("Donnees manquantes".into());
    };
    if cumulative && right_value < left_value {
        return Err("Borne traverse une remise a zero".into());
    }
    let ratio = (time - left.0) as f64 / (right.0 - left.0) as f64;
    Ok((time, left_value + (right_value - left_value) * ratio))
}

/// Calcule une source sur une fenêtre en millisecondes, à partir de séries
/// en microsecondes. Les agrégations continues ajoutent les valeurs aux bornes ;
/// les autres utilisent les relevés dans [from, to[. Une mesure absente ou de
/// mauvaise qualité parmi les relevés utilisés produit une erreur, jamais un zéro.
pub(super) fn value(
    source: &KpiSource,
    window: Window,
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
) -> Result<f64, String> {
    value_with_coverage(source, window, series, meters, false)
}

// Les cartes peuvent calculer la partie mesurée d'une sélection encore en cours.
// Les tendances et références restent strictes sur les bornes de leurs fenêtres.
fn value_with_coverage(
    source: &KpiSource,
    window: Window,
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
    allow_partial: bool,
) -> Result<f64, String> {
    if let KpiSource::Meter { meter_id } = source {
        if let Some(EnergyMeter {
            kind:
                crate::energy::MeterKind::PeriodConsumption {
                    context_path,
                    period,
                    timezone,
                },
            ..
        }) = meters.iter().find(|m| &m.id == meter_id && m.enabled)
        {
            let samples = series
                .get(context_path)
                .ok_or("Source absente")?
                .as_ref()
                .map_err(Clone::clone)?;
            return super::period_consumption::consumption(
                samples,
                window.from.checked_mul(1000).ok_or("Date hors plage")?,
                window.to.checked_mul(1000).ok_or("Date hors plage")?,
                *period,
                timezone,
            );
        }
    }
    let (path, continuous, cumulative) = match source {
        KpiSource::Context {
            path, aggregation, ..
        } => (
            path.as_str(),
            matches!(
                aggregation,
                Aggregation::Delta | Aggregation::Mean | Aggregation::IntegralHours
            ),
            false,
        ),
        KpiSource::Meter { meter_id } => {
            let meter = meters
                .iter()
                .find(|meter| &meter.id == meter_id && meter.enabled)
                .ok_or("Compteur absent")?;
            match &meter.kind {
                crate::energy::MeterKind::Cumulative { context_path, .. } => {
                    (context_path.as_str(), true, true)
                }
                crate::energy::MeterKind::Power { context_path, .. } => {
                    (context_path.as_str(), true, false)
                }
                _ => return Err("Compteur estime non pris en charge".into()),
            }
        }
        _ => return Err("Source sans historique".into()),
    };
    let samples = series
        .get(path)
        .ok_or("Source absente")?
        .as_ref()
        .map_err(Clone::clone)?;
    let mut from = window.from.checked_mul(1000).ok_or("Date hors plage")?;
    let mut to = window.to.checked_mul(1000).ok_or("Date hors plage")?;
    if allow_partial && continuous {
        let first = samples.first().ok_or("Aucune donnee sur la periode")?.0;
        let last = samples.last().ok_or("Aucune donnee sur la periode")?.0;
        from = from.max(first);
        to = to.min(last);
        if from >= to {
            return Err("Donnees insuffisantes sur la periode".into());
        }
    }
    let start = samples.partition_point(|point| point.0 < from);
    let end = samples.partition_point(|point| point.0 < to);
    if start == end {
        return Err("Aucune donnee sur la periode".into());
    }
    let mut points = Vec::new();
    if continuous {
        points.push(boundary(samples, from, cumulative)?);
    }
    for &(time, sample) in &samples[start..end] {
        let sample = sample.ok_or("Donnees manquantes ou mauvaise qualite")?;
        if points
            .last()
            .is_none_or(|point: &(i64, f64)| point.0 != time)
        {
            points.push((time, sample));
        }
    }
    if continuous {
        points.push(boundary(samples, to, cumulative)?);
    }
    calc::source_value(source, &points, meters)
}

/// Chemin commun aux cartes et aux tendances : agrège toutes les entrées sur
/// la même fenêtre, puis résout les dépendances une seule fois, objectifs exclus.
pub(super) fn calculate_window(
    config: &KpiConfig,
    window: Window,
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
) -> Vec<KpiResult> {
    let mut results = calculate_with_coverage(config, window, series, meters, false);
    // Une erreur locale laisse un trou dans la courbe sans masquer les autres
    // périodes. La valeur globale conserve ses règles de couverture stricte.
    for result in &mut results {
        if let Some(error) = &result.error {
            result.warnings.push(error.clone());
        }
    }
    results
}

/// Calcule les cartes sur la portion disponible de chaque source, sans extrapoler.
/// Toutes les dépendances utilisent ces mêmes entrées ; les mesures de mauvaise
/// qualité dans la portion utilisée restent des erreurs.
pub(super) fn calculate_available_window(
    config: &KpiConfig,
    window: Window,
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
) -> Vec<KpiResult> {
    calculate_with_coverage(config, window, series, meters, true)
}

fn calculate_with_coverage(
    config: &KpiConfig,
    window: Window,
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
    allow_partial: bool,
) -> Vec<KpiResult> {
    let mut inputs = HashMap::new();
    for definition in &config.indicators {
        for input in &definition.inputs {
            if matches!(
                input.source,
                KpiSource::Constant { .. } | KpiSource::Kpi { .. }
            ) {
                continue;
            }
            inputs.insert(
                (definition.id.clone(), input.name.clone()),
                value_with_coverage(&input.source, window, series, meters, allow_partial),
            );
        }
    }
    calc::calculate(config, &inputs)
}

/// Recalcule les formules par fenêtre, sans moyenner les ratios déjà calculés.
/// Les points sont datés au début de fenêtre en ms ; `None` conserve les trous.
pub(super) fn evaluate(
    config: &KpiConfig,
    id: &str,
    windows: &[Window],
    series: &HistoricalSeries,
    meters: &[EnergyMeter],
) -> Vec<(i64, Option<f64>)> {
    windows
        .iter()
        .map(|&window| {
            let result = calculate_window(config, window, series, meters)
                .into_iter()
                .find(|result| result.id == id)
                .and_then(|result| result.value);
            (window.from, result)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monthly_curve_keeps_complete_periods_between_partial_edges() {
        let ts = |s: &str| chrono::DateTime::parse_from_rfc3339(s).unwrap().timestamp_millis();
        let config: KpiConfig = serde_json::from_value(serde_json::json!({"indicators":[{
            "id":"ratio", "name":"kWh/DJU", "unit":"kWh/DJU", "formula":"energy / dju",
            "inputs":[{"name":"energy", "type":"constant", "value":240.0},
                      {"name":"dju", "type":"meter", "meter_id":"dju"}]
        }]})).unwrap();
        let meter: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id":"dju", "name":"DJU", "unit":"DJU", "enabled":true,
            "kind":{"PeriodConsumption":{"context_path":"dju", "period":"monthly", "timezone":"UTC"}}
        })).unwrap();
        let series = HistoricalSeries::from([("dju".into(), Ok(vec![
            (ts("2026-01-15T00:00:00Z") * 1000, Some(10.0)),
            (ts("2026-02-15T00:00:00Z") * 1000, Some(20.0)),
            (ts("2026-03-15T00:00:00Z") * 1000, Some(30.0)),
        ]))]);
        let from = ts("2026-01-10T00:00:00Z");
        let to = ts("2026-03-20T00:00:00Z");
        let windows = super::super::calendar::windows(from, to,
            super::super::model::CalculationPeriod::Monthly, "UTC").unwrap();
        let meters = [meter];
        assert_eq!(evaluate(&config, "ratio", &windows, &series, &meters), vec![
            (from, None), (ts("2026-02-01T00:00:00Z"), Some(12.0)),
            (ts("2026-03-01T00:00:00Z"), None),
        ]);
        let partial = calculate_window(&config, windows[0], &series, &meters);
        assert!(partial[0].warnings.iter().any(|w| w.contains("complètes")));
        let global = calculate_available_window(&config, Window { from, to, partial: false }, &series, &meters);
        assert!(global[0].value.is_none());
        assert!(global[0].error.as_ref().unwrap().contains("complètes"));
    }

    #[test]
    fn empty_sources_warn_for_every_aggregation_in_cards_and_curves() {
        for aggregation in ["last", "sum", "min", "max", "delta", "mean", "integral_hours"] {
            let config: KpiConfig = serde_json::from_value(serde_json::json!({"indicators":[{
                "id":"total", "name":"Total", "unit":"", "formula":"value+10", "inputs":[{
                    "name":"value", "type":"context", "path":"empty", "aggregation":aggregation
                }]
            }]})).unwrap();
            let series = HistoricalSeries::from([("empty".into(), Ok(vec![]))]);
            let window = Window { from: 0, to: 1000, partial: false };
            for results in [calculate_window(&config, window, &series, &[]), calculate_available_window(&config, window, &series, &[])] {
                assert_eq!(results[0].value, Some(10.0), "{aggregation}");
                assert_eq!(results[0].warnings.len(), 1, "{aggregation}");
            }
        }
    }

    #[test]
    fn integrated_rates_use_the_same_conversion_in_kpis_dashboards_and_alerts() {
        for (input, output, reading, custom, expected) in [
            ("W", "kWh", 2000.0, None, 2.0),
            ("L/min", "m³", 10.0, None, 0.6),
            ("kg/s", "t", 2.0, None, 7.2),
            ("L/min", "m³", 10.0, Some(0.12), 1.2),
            ("kg/h", "m³", 1000.0, Some(0.001), 1.0),
        ] {
            let meter: EnergyMeter = serde_json::from_value(serde_json::json!({
                "id":"flow", "name":"Flow", "unit":output,
                "kind":{"Power":{"context_path":"flow", "input_unit":input, "integration_factor":custom}}
            })).unwrap();
            let samples = vec![(0, reading), (3_600_000_000, reading)];
            let source = KpiSource::Meter {
                meter_id: "flow".into(),
            };
            assert!(
                (calc::source_value(&source, &samples, std::slice::from_ref(&meter)).unwrap()
                    - expected)
                    .abs()
                    < 1e-9
            );
            let series = HistoricalSeries::from([(
                "flow".into(),
                Ok(samples
                    .iter()
                    .map(|&(time, reading)| (time, Some(reading)))
                    .collect()),
            )]);
            let window = Window {
                from: 0,
                to: 3_600_000,
                partial: false,
            };
            assert!(
                (value(&source, window, &series, std::slice::from_ref(&meter)).unwrap() - expected)
                    .abs()
                    < 1e-9
            );
            let alert_series = crate::energy::alerts::windows::MeterSeries {
                meter: &meter,
                samples,
                max_gap_micros: 3_600_000_000,
            };
            assert!(
                (crate::energy::alerts::windows::aligned_consumption(
                    &alert_series,
                    0,
                    3_600_000_000
                )
                .unwrap()
                    - expected)
                    .abs()
                    < 1e-9
            );
            assert_eq!(crate::energy::dashboards::selection::unit(&meter), output);
            assert_eq!(meter.measured_unit(), input);
        }
    }

    #[test]
    fn ratios_are_recalculated_and_bad_data_create_holes() {
        let config: KpiConfig = serde_json::from_str(r#"{"indicators":[{"id":"ratio","name":"Ratio","unit":"kWh/piece","formula":"energy / production","inputs":[{"name":"energy","type":"context","path":"energy","aggregation":"delta"},{"name":"production","type":"context","path":"production","aggregation":"delta"}]}]}"#).unwrap();
        let mut series = HistoricalSeries::from([
            (
                "energy".into(),
                Ok(vec![(0, Some(0.0)), (1000, Some(10.0)), (2000, Some(40.0))]),
            ),
            (
                "production".into(),
                Ok(vec![(0, Some(0.0)), (1000, Some(2.0)), (2000, Some(5.0))]),
            ),
        ]);
        let windows = [
            Window {
                from: 0,
                to: 1,
                partial: false,
            },
            Window {
                from: 1,
                to: 2,
                partial: false,
            },
        ];
        assert_eq!(
            evaluate(&config, "ratio", &windows, &series, &[]),
            vec![(0, Some(5.0)), (1, Some(10.0))]
        );
        series.get_mut("production").unwrap().as_mut().unwrap()[2].1 = Some(2.0);
        assert_eq!(
            evaluate(&config, "ratio", &windows, &series, &[])[1].1,
            None
        );
        series.get_mut("energy").unwrap().as_mut().unwrap()[1].1 = None;
        assert!(evaluate(&config, "ratio", &windows, &series, &[])
            .iter()
            .all(|point| point.1.is_none()));
    }

    #[test]
    fn sums_do_not_double_count_shared_boundaries() {
        let series = HistoricalSeries::from([(
            "items".into(),
            Ok(vec![(0, Some(2.0)), (1000, Some(3.0)), (2000, Some(4.0))]),
        )]);
        let source = KpiSource::Context {
            path: "items".into(),
            aggregation: Aggregation::Sum,
            sample_formula: None,
            factor: 1.0,
        };
        assert_eq!(
            value(
                &source,
                Window {
                    from: 0,
                    to: 1,
                    partial: false
                },
                &series,
                &[]
            )
            .unwrap(),
            2.0
        );
        assert_eq!(
            value(
                &source,
                Window {
                    from: 1,
                    to: 2,
                    partial: false
                },
                &series,
                &[]
            )
            .unwrap(),
            3.0
        );
    }

    #[test]
    fn interpolation_requires_covered_bounds_and_preserves_dependencies() {
        let series = HistoricalSeries::from([(
            "index".into(),
            Ok(vec![
                (0, Some(0.0)),
                (1_000_000, Some(1000.0)),
                (2_000_000, Some(2000.0)),
            ]),
        )]);
        let source = KpiSource::Context {
            path: "index".into(),
            aggregation: Aggregation::Delta,
            sample_formula: None,
            factor: 1.0,
        };
        assert_eq!(
            value(
                &source,
                Window {
                    from: 500,
                    to: 1500,
                    partial: true
                },
                &series,
                &[]
            )
            .unwrap(),
            1000.0
        );
        assert!(value(
            &source,
            Window {
                from: -500,
                to: 500,
                partial: true
            },
            &series,
            &[]
        )
        .is_err());
        let config: KpiConfig = serde_json::from_str(r#"{"indicators":[{"id":"base","name":"Base","unit":"","formula":"2","inputs":[]},{"id":"derived","name":"Derived","unit":"","formula":"base * 3","inputs":[{"name":"base","type":"kpi","kpi_id":"base"}]},{"id":"unrelated","name":"Other","unit":"","formula":"1","inputs":[]}]}"#).unwrap();
        let selected = dependencies(&config, "derived").unwrap();
        assert_eq!(selected.indicators.len(), 2);
        assert_eq!(
            evaluate(
                &selected,
                "derived",
                &[Window {
                    from: 0,
                    to: 1000,
                    partial: false
                }],
                &HistoricalSeries::new(),
                &[]
            ),
            vec![(0, Some(6.0))]
        );
        assert!(dependencies(&config, "missing").is_err());
    }
}
