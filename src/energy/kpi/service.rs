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
//! Orchestration de l'evaluation KPI et mutualisation des lectures de sources.
//! Les formules restent dans le moteur pur et les entrees manquantes restent des erreurs.

use std::collections::HashMap;

use crate::energy::EnergyMeter;
use crate::historian::HistorianConfig;

use super::model::{KpiConfig, KpiEvaluation, KpiObjective, ObjectiveStatus, SourceCoverage};
use super::{calendar, objective, sources, trend_calc};

/// Évalue les cartes avec le même calcul de fenêtre que les tendances.
/// Les lectures courantes sont mutualisées par chemin et leur couverture est
/// retournée en millisecondes UTC. Les objectifs enrichissent les résultats sans
/// modifier les valeurs déjà utilisées par les KPI dépendants.
/// Une référence N-1 indisponible n'invalide pas la mesure courante.
pub async fn evaluate(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    from: i64,
    to: i64,
    meters: &[EnergyMeter],
) -> KpiEvaluation {
    let series = read_sources(config, historian, from, to, meters).await;
    let now = chrono::Utc::now().timestamp_millis();
    let reference_windows: Vec<_> = config
        .indicators
        .iter()
        .filter_map(|definition| {
            if !matches!(
                definition.objective,
                Some(KpiObjective::PreviousYear { .. })
            ) {
                return None;
            }
            let windows = calendar::windows(
                from,
                to,
                definition.calculation_period,
                &definition.timezone,
            )
            .ok()?;
            if windows.len() != 1 || windows[0].partial || windows[0].to > now {
                return None;
            }
            objective::previous_year(
                windows[0],
                definition.calculation_period,
                &definition.timezone,
            )
        })
        .collect();
    // Sépare les lectures de référence pour qu'un historique N-1 trop volumineux
    // ou indisponible ne fasse pas disparaître une mesure courante valide.
    let reference_series = if let (Some(start), Some(end)) = (
        reference_windows.iter().map(|window| window.from).min(),
        reference_windows.iter().map(|window| window.to).max(),
    ) {
        read_sources(config, historian, start, end, meters).await
    } else {
        HashMap::new()
    };
    evaluate_loaded(config, from, to, meters, &series, &reference_series, now)
}

/// Une lecture par chemin, sans interrompre les indicateurs indépendants en cas
/// d'erreur. Les valeurs invalides restent présentes comme trous dans les séries.
async fn read_sources(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    from: i64,
    to: i64,
    meters: &[EnergyMeter],
) -> trend_calc::HistoricalSeries {
    let mut series = HashMap::new();
    for definition in &config.indicators {
        for input in &definition.inputs {
            if let Ok(Some(path)) = sources::path(&input.source, meters) {
                if !series.contains_key(path) {
                    series.insert(
                        path.to_string(),
                        sources::read_trend(historian, path, from, to).await,
                    );
                }
            }
        }
    }
    series
}

// Fonction pure pour vérifier la cohérence des cartes sans serveur Historian.
fn evaluate_loaded(
    config: &KpiConfig,
    from: i64,
    to: i64,
    meters: &[EnergyMeter],
    series: &trend_calc::HistoricalSeries,
    reference_series: &trend_calc::HistoricalSeries,
    now: i64,
) -> KpiEvaluation {
    let window = calendar::Window {
        from,
        to,
        partial: false,
    };
    let mut results = trend_calc::calculate_available_window(config, window, series, meters);
    let mut coverage: Vec<_> = series
        .iter()
        .map(|(path, result)| match result {
            Ok(samples) => SourceCoverage {
                path: path.clone(),
                samples: samples.len(),
                from: samples.first().map(|point| point.0 / 1000),
                to: samples.last().map(|point| point.0 / 1000),
                error: None,
            },
            Err(error) => SourceCoverage {
                path: path.clone(),
                samples: 0,
                from: None,
                to: None,
                error: Some(error.clone()),
            },
        })
        .collect();
    // Un relevé périodique couvre tout son intervalle, et pas seulement son timestamp.
    for source in &mut coverage {
        let periodic: Vec<_> = meters
            .iter()
            .filter_map(|meter| match &meter.kind {
                crate::energy::MeterKind::PeriodConsumption {
                    context_path,
                    period,
                    timezone,
                } if context_path == &source.path => Some((*period, timezone)),
                _ => None,
            })
            .collect();
        if !periodic.is_empty() {
            if let (Some(Ok(samples)), Some(start), Some(end)) = (
                series.get(&source.path),
                from.checked_mul(1000),
                to.checked_mul(1000),
            ) {
                let complete = periodic.iter().all(|(period, timezone)| {
                    super::period_consumption::consumption(samples, start, end, *period, timezone)
                        .is_ok()
                });
                if complete {
                    source.from = Some(from);
                    source.to = Some(to);
                }
            }
        }
    }
    coverage.sort_by(|left, right| left.path.cmp(&right.path));
    for (definition, result) in config.indicators.iter().zip(&mut results) {
        let Some(target) = &definition.objective else {
            continue;
        };
        let windows = calendar::windows(
            from,
            to,
            definition.calculation_period,
            &definition.timezone,
        );
        result.objective = Some(match windows {
            Ok(windows) if windows.len() == 1 => {
                let window = windows[0];
                // Une valeur calculée sur une couverture incomplète reste visible,
                // mais ne doit pas recevoir un verdict d'objectif atteint/manqué.
                let incomplete = trend_calc::dependencies(config, &definition.id)
                    .map(|selected| {
                        selected.indicators.iter().any(|item| {
                            item.inputs.iter().any(|input| {
                                let Ok(Some(path)) = sources::path(&input.source, meters) else {
                                    return false;
                                };
                                let Some(source) = coverage.iter().find(|c| c.path == path) else {
                                    return false;
                                };
                                source.from.is_none_or(|v| v > from)
                                    || source.to.is_none_or(|v| v < to)
                            })
                        })
                    })
                    .unwrap_or(false);
                let partial = window.partial || window.to > now || incomplete;
                let reference = if matches!(target, KpiObjective::PreviousYear { .. }) && !partial {
                    objective::previous_year(
                        window,
                        definition.calculation_period,
                        &definition.timezone,
                    )
                    .and_then(|reference_window| {
                        trend_calc::calculate_window(
                            config,
                            reference_window,
                            reference_series,
                            meters,
                        )
                        .into_iter()
                        .find(|item| item.id == definition.id)
                        .and_then(|item| {
                            result.warnings.extend(
                                item.warnings
                                    .into_iter()
                                    .map(|w| format!("Référence N-1 : {w}")),
                            );
                            item.value
                        })
                    })
                } else {
                    None
                };
                objective::compare(target, result.value, reference, partial)
            }
            _ => objective::unavailable(ObjectiveStatus::IncompatiblePeriod),
        });
    }
    KpiEvaluation {
        from,
        to,
        results,
        coverage,
    }
}

#[cfg(test)]
mod tests {
    use super::super::trend;
    use super::*;

    #[test]
    fn period_consumption_compares_with_indexes_and_has_complete_coverage() {
        let from = ts("2026-01-01T00:00:00Z");
        let to = ts("2026-02-01T00:00:00Z");
        let meters: Vec<EnergyMeter> = serde_json::from_value(serde_json::json!([
            {"id":"bill","name":"Bill","unit":"kWh","source":"questdb",
             "kind":{"PeriodConsumption":{"context_path":"bill","period":"monthly","timezone":"UTC"}}},
            {"id":"meter","name":"Meter","unit":"kWh",
             "kind":{"Cumulative":{"context_path":"index","unit_per_count":1.0}}}
        ])).unwrap();
        let config: KpiConfig = serde_json::from_value(serde_json::json!({"indicators":[
            {"id":"gap","name":"Gap","unit":"kWh","formula":"bill - measured",
             "calculation_period":"monthly","timezone":"UTC",
             "inputs":[{"name":"bill","type":"meter","meter_id":"bill"},
                       {"name":"measured","type":"meter","meter_id":"meter"}],
             "objective":{"mode":"fixed","value":10,"direction":"at_most"}}
        ]}))
        .unwrap();
        let series = HashMap::from([
            (
                "bill".into(),
                Ok(vec![(ts("2026-01-15T12:00:00Z") * 1000, Some(100.0))]),
            ),
            (
                "index".into(),
                Ok(vec![(from * 1000, Some(500.0)), (to * 1000, Some(595.0))]),
            ),
        ]);
        let evaluation = evaluate_loaded(&config, from, to, &meters, &series, &HashMap::new(), to);
        assert_eq!(evaluation.results[0].value, Some(5.0));
        assert!(matches!(
            evaluation.results[0].objective.as_ref().unwrap().status,
            ObjectiveStatus::Met
        ));
        let coverage = evaluation
            .coverage
            .iter()
            .find(|c| c.path == "bill")
            .unwrap();
        assert_eq!(
            (coverage.samples, coverage.from, coverage.to),
            (1, Some(from), Some(to))
        );
        let day = evaluate_loaded(
            &config,
            from,
            from + 86_400_000,
            &meters,
            &series,
            &HashMap::new(),
            to,
        );
        assert!(day.results[0].value.is_none());
    }

    fn ts(value: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(value)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn cards_compute_available_data_when_requested_bounds_are_not_covered() {
        let config: KpiConfig = serde_json::from_str(
            r#"{"indicators":[
            {"id":"energy","name":"Energy","unit":"kWh","formula":"index",
             "inputs":[{"name":"index","type":"context","path":"index","aggregation":"delta"}],
             "objective":{"mode":"fixed","value":100,"direction":"at_most"}},
            {"id":"cost","name":"Cost","unit":"EUR","formula":"energy * 2",
             "inputs":[{"name":"energy","type":"kpi","kpi_id":"energy"}]}
        ]}"#,
        )
        .unwrap();
        let from = ts("2026-01-01T00:00:00Z");
        let to = ts("2026-01-02T00:00:00Z");
        let first = (from + 60_000) * 1000;
        let last = (to - 60_000) * 1000;
        let mut series = HashMap::from([(
            "index".into(),
            Ok(vec![(first, Some(10.0)), (last, Some(40.0))]),
        )]);
        let result = evaluate_loaded(&config, from, to, &[], &series, &HashMap::new(), to);
        assert_eq!(result.results[0].value, Some(30.0));
        assert_eq!(result.results[1].value, Some(60.0));
        assert!(result.results.iter().all(|item| item.error.is_none()));
        assert_eq!(
            result.results[0].objective.as_ref().unwrap().status,
            ObjectiveStatus::Partial
        );
        assert_eq!(result.coverage[0].from, Some(first / 1000));
        assert_eq!(result.coverage[0].to, Some(last / 1000));
        // Une période en cours reste calculable si sa borne finale est dans le futur.
        let ongoing = evaluate_loaded(
            &config,
            from + 60_000,
            to,
            &[],
            &series,
            &HashMap::new(),
            to - 30_000,
        );
        assert_eq!(ongoing.results[0].value, Some(30.0));
        // La tolérance aux bornes ne masque pas une mesure invalide dans la période.
        series
            .get_mut("index")
            .unwrap()
            .as_mut()
            .unwrap()
            .insert(1, ((first + last) / 2, None));
        let invalid = evaluate_loaded(&config, from, to, &[], &series, &HashMap::new(), to);
        assert!(invalid
            .results
            .iter()
            .all(|item| item.value.is_none() && item.error.is_some()));
        // Ne pas récupérer les mesures voisines d'une sélection entièrement vide.
        let empty = evaluate_loaded(
            &config,
            to + 1,
            to + 60_000,
            &[],
            &series,
            &HashMap::new(),
            to,
        );
        assert!(empty.results.iter().all(|item| item.value == Some(0.0)
            && item.error.is_none()
            && !item.warnings.is_empty()));
    }

    #[test]
    fn objectives_preserve_values_dependencies_and_missing_reference() {
        let mut config: KpiConfig = serde_json::from_str(r#"{"indicators":[
            {"id":"cost","name":"Cost","unit":"EUR","formula":"energy * 2",
             "inputs":[{"name":"energy","type":"kpi","kpi_id":"energy"}]},
            {"id":"energy","name":"Energy","unit":"kWh","calculation_period":"monthly",
             "formula":"index","inputs":[{"name":"index","type":"context","path":"index","aggregation":"delta"}],
             "objective":{"mode":"previous_year","change_percent":-5,"direction":"at_most"}}
        ]}"#).unwrap();
        config.validate().unwrap();
        let from = ts("2026-01-01T00:00:00Z");
        let to = ts("2026-02-01T00:00:00Z");
        let series = HashMap::from([(
            "index".into(),
            Ok(vec![
                ((from - 1000) * 1000, Some(0.0)),
                ((from + 1000) * 1000, Some(20.0)),
                (to * 1000, Some(110.0)),
            ]),
        )]);
        let missing_reference =
            HashMap::from([("index".into(), Err("Historique N-1 indisponible".into()))]);
        let result = evaluate_loaded(&config, from, to, &[], &series, &missing_reference, to);
        assert_eq!(result.results[1].value, Some(100.0));
        assert_eq!(result.results[0].value, Some(200.0));
        assert!(result.results.iter().all(|item| item.error.is_none()));
        assert_eq!(
            result.results[1].objective.as_ref().unwrap().status,
            ObjectiveStatus::Unavailable
        );
        let window = calendar::Window {
            from,
            to,
            partial: false,
        };
        let reference_from = ts("2025-01-01T00:00:00Z");
        let reference_to = ts("2025-02-01T00:00:00Z");
        let reference = HashMap::from([(
            "index".into(),
            Ok(vec![
                (reference_from * 1000, Some(0.0)),
                (reference_to * 1000, Some(100.0)),
            ]),
        )]);
        let with_reference = evaluate_loaded(&config, from, to, &[], &series, &reference, to);
        let comparison = with_reference.results[1].objective.as_ref().unwrap();
        assert_eq!(comparison.target, Some(95.0));
        assert_eq!(comparison.reference, Some(100.0));
        assert_eq!(comparison.status, ObjectiveStatus::Missed);
        assert_eq!(with_reference.results[0].value, Some(200.0));
        for (id, expected) in [("energy", 100.0), ("cost", 200.0)] {
            assert_eq!(
                trend_calc::evaluate(&config, id, &[window], &series, &[])[0].1,
                Some(expected)
            );
        }
        // Ajouter ou retirer un objectif ne change ni la mesure ni ses dépendants.
        config.indicators[1].objective = None;
        let without = evaluate_loaded(&config, from, to, &[], &series, &missing_reference, to);
        assert_eq!(without.results[0].value, result.results[0].value);
        assert_eq!(without.results[1].value, result.results[1].value);
        // Une source courante invalide affecte également la carte et sa dépendance.
        let bad = HashMap::from([("index".into(), Err("Lecture indisponible".into()))]);
        let unavailable = evaluate_loaded(&config, from, to, &[], &bad, &missing_reference, to);
        assert!(unavailable
            .results
            .iter()
            .all(|item| item.value.is_none() && item.error.is_some()));
    }

    #[tokio::test]
    async fn cards_and_trends_share_targets_and_period_rules() {
        let config: KpiConfig = serde_json::from_str(r#"{"indicators":[
            {"id":"fixed","name":"Fixed","unit":"","calculation_period":"monthly","formula":"100","inputs":[],
             "objective":{"mode":"fixed","value":100,"direction":"at_most"}},
            {"id":"relative","name":"Relative","unit":"","calculation_period":"monthly","formula":"100","inputs":[],
             "objective":{"mode":"previous_year","change_percent":-5,"direction":"at_most"}}
        ]}"#).unwrap();
        let from = ts("2026-01-01T00:00:00Z");
        let to = ts("2026-02-01T00:00:00Z");
        let result = evaluate(&config, None, from, to, &[]).await;
        assert_eq!(
            result.results[0].objective.as_ref().unwrap().status,
            ObjectiveStatus::Met
        );
        let relative = result.results[1].objective.as_ref().unwrap();
        assert_eq!(relative.target, Some(95.0));
        assert_eq!(relative.reference, Some(100.0));
        assert_eq!(relative.status, ObjectiveStatus::Missed);
        let curve = trend::evaluate_trend(&config, None, "relative", from, to, &[])
            .await
            .unwrap();
        let objective = curve.objective.unwrap();
        assert_eq!(
            objective.samples,
            vec![(from, Some(95.0)), (to - 1, Some(95.0)), (to, Some(95.0))]
        );
        assert_eq!(objective.comparisons[0].1.target, relative.target);
        let partial = evaluate(&config, None, from + 1, to, &[]).await;
        assert_eq!(
            partial.results[0].objective.as_ref().unwrap().status,
            ObjectiveStatus::Partial
        );
        let multiple = evaluate(&config, None, from, ts("2026-03-01T00:00:00Z"), &[]).await;
        assert_eq!(
            multiple.results[0].objective.as_ref().unwrap().status,
            ObjectiveStatus::IncompatiblePeriod
        );
    }
}
