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
//! Preparation des courbes KPI et compteur sur des fenetres calendaires.
//! Les donnees brutes sont lues une fois, puis traitees par les calculateurs purs.

use serde::Serialize;

use crate::{energy::EnergyMeter, historian::HistorianConfig};

use super::{
    calendar,
    model::{CalculationPeriod, KpiConfig, KpiObjective, KpiSource, ObjectiveComparison},
    objective, sources, trend_calc,
};

#[derive(Debug, Serialize)]
/// Courbe calendaire : timestamps en millisecondes UTC et valeurs absentes en `None`.
/// `provisional` contient les débuts des fenêtres tronquées et, pour les KPI avec
/// objectif, des fenêtres non terminées à la date d'évaluation.
pub struct TrendResult {
    pub unit: String,
    pub calculation_period: CalculationPeriod,
    pub timezone: String,
    pub samples: Vec<(i64, Option<f64>)>,
    pub provisional: Vec<i64>,
    pub warnings: Vec<(i64, Vec<String>)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective: Option<ObjectiveTrend>,
}

#[derive(Debug, Serialize)]
/// Cibles tracées en paliers et comparaisons datées au début de chaque fenêtre.
/// Les points de cible sont distincts des points de mesure pour couvrir la période.
pub struct ObjectiveTrend {
    pub definition: KpiObjective,
    pub samples: Vec<(i64, Option<f64>)>,
    pub comparisons: Vec<(i64, ObjectiveComparison)>,
}

/// Construit la courbe du KPI et de ses dépendances sur des bornes en ms.
/// Chaque chemin historique est lu une fois, y compris pour les références N-1.
/// Les erreurs de préparation/lecture interrompent la demande ; les erreurs de
/// calcul propres aux fenêtres deviennent des trous dans les valeurs retournées.
/// Les limites de sources et de relevés bornent le coût d'une demande.
pub async fn evaluate_trend(
    config: &KpiConfig,
    historian: Option<&HistorianConfig>,
    id: &str,
    from: i64,
    to: i64,
    meters: &[EnergyMeter],
) -> Result<TrendResult, String> {
    let selected = trend_calc::dependencies(config, id)?;
    let definition = selected
        .indicators
        .iter()
        .find(|item| item.id == id)
        .ok_or("KPI inconnu")?;
    let windows = calendar::windows(
        from,
        to,
        definition.calculation_period,
        &definition.timezone,
    )?;
    let now = chrono::Utc::now().timestamp_millis();
    let reference_windows: Vec<_> = windows
        .iter()
        .map(|&window| {
            if matches!(
                definition.objective,
                Some(KpiObjective::PreviousYear { .. })
            ) && !window.partial
                && window.to <= now
            {
                objective::previous_year(
                    window,
                    definition.calculation_period,
                    &definition.timezone,
                )
            } else {
                None
            }
        })
        .collect();
    let read_from = reference_windows
        .iter()
        .flatten()
        .map(|window| window.from)
        .min()
        .unwrap_or(from)
        .min(from);
    let mut series = trend_calc::HistoricalSeries::new();
    for item in &selected.indicators {
        for input in &item.inputs {
            if let Some(path) = sources::path(&input.source, meters)? {
                if !series.contains_key(path) {
                    if series.len() == 32 {
                        return Err("Maximum 32 sources historiques par courbe KPI".into());
                    }
                    series.insert(
                        path.to_string(),
                        Ok(sources::read_trend(historian, path, read_from, to).await?),
                    );
                    let samples: usize = series
                        .values()
                        .filter_map(|item| item.as_ref().ok())
                        .map(Vec::len)
                        .sum();
                    if samples > 1_000_000 {
                        return Err("Maximum un million de releves par courbe KPI".into());
                    }
                }
            }
        }
    }
    let mut warnings = Vec::new();
    let samples = windows
        .iter()
        .map(|&window| {
            let result = trend_calc::calculate_window(&selected, window, &series, meters)
                .into_iter()
                .find(|result| result.id == id)
                .expect("Selected KPI");
            if !result.warnings.is_empty() {
                warnings.push((window.from, result.warnings));
            }
            (window.from, result.value)
        })
        .collect::<Vec<_>>();
    let objective = definition.objective.as_ref().map(|objective_config| {
        let comparisons: Vec<_> = windows
            .iter()
            .zip(&samples)
            .zip(&reference_windows)
            .map(|((&window, sample), reference_window)| {
                let reference = reference_window.and_then(|reference_window| {
                    let result =
                        trend_calc::calculate_window(&selected, reference_window, &series, meters)
                            .into_iter()
                            .find(|r| r.id == id)?;
                    if !result.warnings.is_empty() {
                        warnings.push((
                            window.from,
                            result
                                .warnings
                                .into_iter()
                                .map(|w| format!("Référence N-1 : {w}"))
                                .collect(),
                        ));
                    }
                    result.value
                });
                (
                    window.from,
                    objective::compare(
                        objective_config,
                        sample.1,
                        reference,
                        window.partial || window.to > now,
                    ),
                )
            })
            .collect();
        let mut targets: Vec<_> = windows
            .iter()
            .zip(&comparisons)
            .flat_map(|(window, (_, comparison))| {
                let value = if comparison.status == super::model::ObjectiveStatus::Partial {
                    None
                } else {
                    comparison.target
                };
                [(window.from, value), (window.to - 1, value)]
            })
            .collect();
        if let (Some(window), Some(&(_, value))) = (windows.last(), targets.last()) {
            targets.push((window.to, value));
        }
        targets.dedup_by_key(|point| point.0);
        ObjectiveTrend {
            definition: objective_config.clone(),
            samples: targets,
            comparisons,
        }
    });
    Ok(TrendResult {
        unit: definition.unit.clone(),
        calculation_period: definition.calculation_period,
        timezone: definition.timezone.clone(),
        samples,
        warnings,
        objective,
        provisional: windows
            .iter()
            .filter(|window| window.partial || (definition.objective.is_some() && window.to > now))
            .map(|window| window.from)
            .collect(),
    })
}

/// Calcule la consommation du compteur par fenêtre locale, sans objectif KPI.
/// Les bornes sont en millisecondes UTC ; une fenêtre incalculable donne `None`.
/// L'unité affichée est l'unité de résultat configurée sur le compteur.
pub async fn meter_trend(
    historian: Option<&HistorianConfig>,
    meter: &EnergyMeter,
    from: i64,
    to: i64,
    period: CalculationPeriod,
    timezone: &str,
) -> Result<TrendResult, String> {
    let (period, timezone) = meter_calendar(meter, period, timezone);
    let windows = calendar::windows(from, to, period, timezone)?;
    let measurement_windows = windows
        .iter()
        .map(|&window| meter_window(meter, window, timezone))
        .collect::<Result<Vec<_>, _>>()?;
    let source = KpiSource::Meter {
        meter_id: meter.id.clone(),
    };
    let path = sources::path(&source, std::slice::from_ref(meter))?.ok_or("Source absente")?;
    let series = trend_calc::HistoricalSeries::from([(
        path.to_string(),
        Ok(sources::read_trend(
            historian,
            path,
            measurement_windows.first().map_or(from, |w| w.from),
            measurement_windows.last().map_or(to, |w| w.to),
        )
        .await?),
    )]);
    let unit = meter.unit.clone();
    Ok(TrendResult {
        unit,
        calculation_period: period,
        timezone: timezone.into(),
        objective: None,
        warnings: Vec::new(),
        samples: windows
            .iter()
            .zip(&measurement_windows)
            .map(|(&window, &measurement_window)| {
                (
                    window.from,
                    trend_calc::value(
                        &source,
                        measurement_window,
                        &series,
                        std::slice::from_ref(meter),
                    )
                    .ok(),
                )
            })
            .collect(),
        provisional: windows
            .iter()
            .filter(|window| window.partial)
            .map(|window| window.from)
            .collect(),
    })
}

// Les quantités facturées appartiennent au calendrier du compteur, même lorsque
// la comparaison demande la même périodicité dans un autre fuseau.
fn meter_calendar<'a>(
    meter: &'a EnergyMeter,
    requested: CalculationPeriod,
    timezone: &'a str,
) -> (CalculationPeriod, &'a str) {
    if let crate::energy::MeterKind::PeriodConsumption {
        period,
        timezone: own_timezone,
        ..
    } = &meter.kind
    {
        let rank = |period| match period {
            CalculationPeriod::Daily => 0,
            CalculationPeriod::Monthly => 1,
            CalculationPeriod::Yearly => 2,
        };
        if rank(requested) < rank(*period) {
            return (*period, own_timezone);
        }
    }
    (requested, timezone)
}

fn meter_window(
    meter: &EnergyMeter,
    window: calendar::Window,
    timezone: &str,
) -> Result<calendar::Window, String> {
    use chrono::TimeZone;
    let crate::energy::MeterKind::PeriodConsumption { timezone: own, .. } = &meter.kind else {
        return Ok(window);
    };
    let source: chrono_tz::Tz = timezone.parse().map_err(|_| "Fuseau horaire inconnu")?;
    let target: chrono_tz::Tz = own.parse().map_err(|_| "Fuseau horaire inconnu")?;
    let convert = |timestamp| {
        let date = chrono::DateTime::from_timestamp_millis(timestamp)
            .ok_or("Date hors plage")?
            .with_timezone(&source)
            .naive_local();
        target
            .from_local_datetime(&date)
            .single()
            .map(|d| d.timestamp_millis())
            .ok_or("Borne calendaire ambigue dans ce fuseau")
    };
    Ok(calendar::Window {
        from: convert(window.from)?,
        to: convert(window.to)?,
        partial: window.partial,
    })
}

#[cfg(test)]
mod meter_calendar_tests {
    use super::*;

    #[test]
    fn monthly_comparison_aligns_months_across_timezones() {
        let meter: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id":"bill", "name":"Bill", "unit":"kWh",
            "kind":{"PeriodConsumption":{"context_path":"bill", "period":"monthly", "timezone":"Europe/Paris"}}
        })).unwrap();
        let (period, timezone) = meter_calendar(&meter, CalculationPeriod::Monthly, "UTC");
        assert_eq!(period, CalculationPeriod::Monthly);
        assert_eq!(timezone, "UTC");
        let from = chrono::DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z")
            .unwrap()
            .timestamp_millis();
        let to = chrono::DateTime::parse_from_rfc3339("2026-02-01T00:00:00Z")
            .unwrap()
            .timestamp_millis();
        let window = calendar::windows(from, to, period, timezone).unwrap()[0];
        let window = meter_window(&meter, window, timezone).unwrap();
        assert_eq!(window.from, from - 3_600_000);
        assert_eq!(window.to, to - 3_600_000);
        let series = trend_calc::HistoricalSeries::from([(
            "bill".into(),
            Ok(vec![((from + 14 * 86_400_000) * 1000, Some(1200.0))]),
        )]);
        let source = super::super::model::KpiSource::Meter {
            meter_id: "bill".into(),
        };
        assert_eq!(
            trend_calc::value(&source, window, &series, &[meter]).unwrap(),
            1200.0
        );
    }
}
