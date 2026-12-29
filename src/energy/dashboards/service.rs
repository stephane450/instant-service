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
//! Préparation des widgets : sélection, calcul Energy/KPI et projection d'affichage.
//! Aucun chemin Historian ni formule n'est renvoyé au navigateur.

use super::{
    model::{Settings, Widget},
    period::{self, Bounds},
    selection, totals,
};
use crate::{
    energy::{
        config::{EnergyLocations, EnergyMeters, EnergyUsages},
        kpi::{self, KpiConfig, KpiSource},
        EnergyMeter, EnergyUsage, LocationNode,
    },
    historian::HistorianConfig,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub settings: Settings,
    pub widget: Widget,
}

#[derive(Debug, Clone, Serialize)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub unit: String,
    pub value: Option<f64>,
    pub partial: bool,
    pub reference: Option<f64>,
    pub reference_partial: bool,
    pub samples: Vec<(i64, Option<f64>)>,
    pub reference_samples: Vec<(i64, Option<f64>)>,
    pub provisional: Vec<i64>,
    pub warnings: Vec<String>,
    pub objective: Option<kpi::ObjectiveComparison>,
    pub calculation_period: kpi::CalculationPeriod,
    pub timezone: String,
}

#[derive(Serialize)]
pub struct Coverage {
    pub name: String,
    pub samples: usize,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub unavailable: bool,
}

#[derive(Serialize)]
pub struct Response {
    pub period: Bounds,
    pub reference_period: Option<Bounds>,
    pub updated_at: i64,
    pub rows: Vec<Row>,
    pub contributors: Vec<(String, String)>,
    pub coverage: Vec<Coverage>,
    pub breakdown: Vec<Row>,
}

/// Sélectionne aussi les dépendances des KPI, sans exposer leur configuration.
fn selected_kpis(config: &KpiConfig, ids: &[String]) -> Result<KpiConfig, String> {
    let mut selected: HashSet<String> = ids.iter().cloned().collect();
    loop {
        let count = selected.len();
        for id in selected.clone() {
            let item = config
                .indicators
                .iter()
                .find(|k| k.id == id)
                .ok_or("Un KPI sélectionné n'est plus disponible")?;
            for input in &item.inputs {
                if let KpiSource::Kpi { kpi_id } = &input.source {
                    selected.insert(kpi_id.clone());
                }
            }
        }
        if selected.len() == count {
            break;
        }
    }
    let mut result = config.clone();
    result.indicators.retain(|k| selected.contains(&k.id));
    result.validate()?;
    Ok(result)
}

fn meter_config(
    meters: &[EnergyMeter],
    settings: &Settings,
    widget: &Widget,
) -> Result<KpiConfig, String> {
    // Une définition éphémère par compteur utilise le calcul existant des cartes.
    // Les entrées sont des identifiants de compteur, jamais des chemins libres client.
    serde_json::from_value(json!({"indicators": meters.iter().map(|m| json!({
        "id": m.id, "name": m.name, "unit": selection::unit(m), "formula": "value",
        "inputs": [{"name":"value", "type":"meter", "meter_id":m.id}],
        "calculation_period":widget.calculation_period, "timezone":settings.timezone
    })).collect::<Vec<_>>() }))
    .map_err(|_| "Configuration de calcul invalide".into())
}

fn dashboard_value(source: &str, result: &kpi::KpiResult) -> Option<f64> {
    // Pour une formule, le moteur KPI remplace les entrées absentes par zéro
    // et signale ces substitutions. Un compteur direct n'a qu'une entrée.
    if source == "meters" && !result.warnings.is_empty() {
        return None;
    }
    result.value.filter(|v| v.is_finite())
}

fn partial(evaluation: &kpi::KpiEvaluation, paths: &[String]) -> bool {
    evaluation
        .coverage
        .iter()
        .filter(|c| paths.contains(&c.path))
        .any(|c| {
            c.error.is_some()
                || c.samples < 1
                || c.from.is_none_or(|v| v > evaluation.from)
                || c.to.is_none_or(|v| v < evaluation.to)
        })
}

fn paths(meter: Option<&EnergyMeter>) -> Vec<String> {
    match meter.map(|m| &m.kind) {
        Some(
            crate::energy::MeterKind::Cumulative { context_path, .. }
            | crate::energy::MeterKind::Power { context_path, .. }
            | crate::energy::MeterKind::PeriodConsumption { context_path, .. },
        ) => vec![context_path.clone()],
        _ => vec![],
    }
}

fn coverage_name(path: &str, config: &KpiConfig, meters: &[EnergyMeter]) -> String {
    let mut names = Vec::new();
    for indicator in &config.indicators {
        for input in &indicator.inputs {
            let name = match &input.source {
                KpiSource::Meter { meter_id } => meters
                    .iter()
                    .find(|m| &m.id == meter_id)
                    .filter(|meter| paths(Some(meter)).iter().any(|p| p == path))
                    .map(|meter| meter.name.clone()),
                KpiSource::Context {
                    path: input_path, ..
                } if input_path == path => Some(indicator.name.clone()),
                _ => None,
            };
            if let Some(name) = name {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    if names.is_empty() {
        "Source".into()
    } else {
        names.join(", ")
    }
}

fn meter_coverage(meters: &[EnergyMeter], evaluation: &kpi::KpiEvaluation) -> Vec<Coverage> {
    meters
        .iter()
        .flat_map(|meter| {
            paths(Some(meter))
                .into_iter()
                .map(|path| {
                    let source = evaluation
                        .coverage
                        .iter()
                        .find(|source| source.path == path);
                    Coverage {
                        name: meter.name.clone(),
                        samples: source.map_or(0, |source| source.samples),
                        from: source.and_then(|source| source.from),
                        to: source.and_then(|source| source.to),
                        unavailable: source.is_none_or(|source| source.error.is_some()),
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Même regroupement pour le contrôle des séries et le résultat final : le
/// plafond concerne les courbes visibles, jamais leurs compteurs contributeurs.
fn series_group(
    meter: &EnergyMeter,
    widget: &Widget,
    settings: &Settings,
    locations: &[LocationNode],
    usages: &[EnergyUsage],
) -> (String, String) {
    if widget.kind == "card" || widget.grouping == "time" {
        ("total".into(), widget.title.clone())
    } else if widget.grouping == "usage" {
        let selected_usages = selection::effective_usages(meter, settings);
        let usage = selected_usages
            .first()
            .and_then(|id| usages.iter().find(|u| u.id == *id));
        (
            usage.map(|u| u.id.clone()).unwrap_or_default(),
            usage
                .map(|u| u.name.clone())
                .unwrap_or_else(|| "Sans usage".into()),
        )
    } else if widget.grouping == "location" {
        let node = selection::location(
            meter.location_id.as_deref(),
            locations,
            widget.location_depth,
        );
        (
            node.map(|n| n.id.clone()).unwrap_or_default(),
            node.map(|n| n.name.clone())
                .unwrap_or_else(|| "Sans localisation".into()),
        )
    } else {
        (meter.id.clone(), meter.name.clone())
    }
}

fn source_paths(config: &KpiConfig, meters: &[EnergyMeter]) -> Vec<String> {
    let mut result = HashSet::new();
    for input in config.indicators.iter().flat_map(|k| &k.inputs) {
        match &input.source {
            KpiSource::Context { path, .. } => {
                result.insert(path.clone());
            }
            KpiSource::Meter { meter_id } => {
                result.extend(paths(meters.iter().find(|m| &m.id == meter_id)));
            }
            _ => {}
        }
    }
    result.into_iter().collect()
}

/// Somme uniquement les valeurs disponibles, avec un état partiel si un terme manque.
fn sum_rows(rows: &[Row], id: String, name: String) -> Row {
    let mut result = rows[0].clone();
    result.id = id;
    result.name = name;
    result.warnings = rows.iter().flat_map(|r| r.warnings.clone()).collect();
    result.warnings.sort();
    result.warnings.dedup();
    result.value = rows
        .iter()
        .filter_map(|r| r.value)
        .reduce(|a, b| a + b)
        .filter(|v| v.is_finite());
    result.partial = rows.iter().any(|r| r.partial || r.value.is_none());
    result.reference = rows
        .iter()
        .filter_map(|r| r.reference)
        .reduce(|a, b| a + b)
        .filter(|v| v.is_finite());
    result.reference_partial = rows
        .iter()
        .any(|r| r.reference_partial || r.reference.is_none());
    if !result.samples.is_empty() {
        result.samples = (0..result.samples.len())
            .map(|i| {
                let time = rows[0].samples[i].0;
                let values: Option<Vec<f64>> = rows
                    .iter()
                    .map(|r| r.samples.get(i).and_then(|p| p.1))
                    .collect();
                (
                    time,
                    values
                        .map(|v| v.iter().sum::<f64>())
                        .filter(|v| v.is_finite()),
                )
            })
            .collect();
        result.reference_samples = (0..result.reference_samples.len())
            .map(|i| {
                let time = rows[0].reference_samples[i].0;
                let values: Option<Vec<f64>> = rows
                    .iter()
                    .map(|r| r.reference_samples.get(i).and_then(|p| p.1))
                    .collect();
                (
                    time,
                    values
                        .map(|v| v.iter().sum::<f64>())
                        .filter(|v| v.is_finite()),
                )
            })
            .collect();
    }
    result
}

/// Une répartition décrit les valeurs effectivement mesurées, sans extrapoler
/// une période incomplète ni assimiler un compteur absent à un zéro mesuré.
/// Les lignes absentes et les indicateurs `partial` sont conservés pour le détail
/// et l'avertissement ; seuls des nombres non négatifs peuvent former des parts.
fn validate_distribution(rows: &[Row]) -> Result<(), String> {
    if rows
        .iter()
        .filter_map(|r| r.value)
        .any(|v| !v.is_finite() || v < 0.0)
    {
        return Err("Répartition indisponible : une valeur est négative ou non finie. Consultez le détail dans un tableau.".into());
    }
    let values: Vec<_> = rows.iter().filter_map(|r| r.value).collect();
    if values.is_empty() {
        return Err("Répartition indisponible : aucune donnée mesurée sur cette période. Choisissez une autre période ou vérifiez la couverture des compteurs.".into());
    }
    let total: f64 = values.iter().sum();
    if !total.is_finite() || total <= 0.0 {
        return Err("Répartition indisponible : le total des valeurs mesurées doit être strictement positif.".into());
    }
    Ok(())
}

pub async fn evaluate(
    request: Request,
    historian: Option<&HistorianConfig>,
) -> Result<Response, String> {
    request.widget.validate(&request.settings)?;
    let widget = &request.widget;
    let settings = request.settings.resolve(&widget.overrides);
    let now = chrono::Utc::now().timestamp_millis();
    let period = period::bounds(&settings.period, &settings.timezone, now)?;
    let reference_period = period::reference(period, &settings.comparison, &settings.timezone)?;
    let locations = EnergyLocations::load_or_default(&EnergyLocations::path()).locations;
    let usages = EnergyUsages::load_or_default(&EnergyUsages::path()).usages;
    let mut meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;
    if settings
        .usage_ids
        .iter()
        .any(|id| !usages.iter().any(|u| &u.id == id))
        && widget.source == "meters"
    {
        return Err("Un usage sélectionné n'est plus disponible".into());
    }
    let selected: Vec<EnergyMeter> = if widget.source == "meters" {
        selection::select(&settings, widget, &meters, &locations)?
            .into_iter()
            .cloned()
            .collect()
    } else {
        vec![]
    };
    let contributors = selected
        .iter()
        .map(|m| (m.id.clone(), m.name.clone()))
        .collect();
    // L'inclusion historique ne modifie pas la configuration : seul ce cliché local
    // est activé pour le moteur, qui refuse normalement les compteurs désactivés.
    if widget.source == "meters" && settings.include_disabled {
        for meter in &mut meters {
            meter.enabled = true;
        }
    }
    let config = if widget.source == "kpi" {
        selected_kpis(&KpiConfig::load()?, &widget.kpi_ids)?
    } else {
        meter_config(&selected, &settings, widget)?
    };
    let batched = selection::batched_totals(widget);
    if !batched && source_paths(&config, &meters).len() > 128 {
        return Err("Maximum 128 sources historiques par widget : réduisez la sélection".into());
    }
    let ids: Vec<_> = if widget.source == "kpi" {
        widget.kpi_ids.clone()
    } else {
        selected.iter().map(|m| m.id.clone()).collect()
    };
    let trends = widget.kind == "line" || (widget.kind == "bar" && widget.grouping == "time");
    let series_count = if widget.source == "meters" {
        selected
            .iter()
            .map(|m| series_group(m, widget, &settings, &locations, &usages).0)
            .collect::<HashSet<_>>()
            .len()
    } else {
        ids.len()
    };
    if trends && series_count > 8 {
        return Err("Maximum 8 séries affichées : regroupez les compteurs par usage ou localisation, ou réduisez le nombre de séries.".into());
    }
    if widget.kind != "table" {
        let units: HashSet<_> = config
            .indicators
            .iter()
            .filter(|k| ids.contains(&k.id))
            .map(|k| &k.unit)
            .collect();
        if units.len() > 1 {
            return Err("Unités incompatibles : utilisez un tableau".into());
        }
    }
    if widget.source == "kpi" && widget.kind == "line" {
        let first = config
            .indicators
            .iter()
            .find(|k| ids.contains(&k.id))
            .ok_or("KPI absent")?;
        if config
            .indicators
            .iter()
            .filter(|k| ids.contains(&k.id))
            .any(|k| {
                k.timezone != first.timezone || k.calculation_period != first.calculation_period
            })
        {
            return Err("Les courbes KPI doivent partager leur périodicité et leur fuseau".into());
        }
    }
    let current = if batched {
        totals::evaluate(&config, historian, period, &meters).await
    } else {
        kpi::evaluate(&config, historian, period.from, period.to, &meters).await
    };
    if !ids.is_empty()
        && current.coverage.iter().any(|c| c.error.is_some())
        && current
            .results
            .iter()
            .filter(|r| ids.contains(&r.id))
            .all(|r| r.value.is_none())
    {
        return Err("Lecture Historian indisponible ou limite de lecture atteinte : réessayez ou réduisez la période".into());
    }
    let reference = if let Some(p) = reference_period {
        Some(if batched {
            totals::evaluate(&config, historian, p, &meters).await
        } else {
            kpi::evaluate(&config, historian, p.from, p.to, &meters).await
        })
    } else {
        None
    };
    let coverage = if widget.source == "meters" {
        meter_coverage(&selected, &current)
    } else {
        current
            .coverage
            .iter()
            .map(|c| Coverage {
                name: coverage_name(&c.path, &config, &meters),
                samples: c.samples,
                from: c.from,
                to: c.to,
                unavailable: c.error.is_some(),
            })
            .collect()
    };
    let mut rows = Vec::new();
    for id in &ids {
        let definition = config
            .indicators
            .iter()
            .find(|k| &k.id == id)
            .ok_or("Source absente")?;
        let result = current.results.iter().find(|r| &r.id == id);
        let meter_paths = if widget.source == "meters" {
            paths(selected.iter().find(|m| &m.id == id))
        } else {
            source_paths(&selected_kpis(&config, std::slice::from_ref(id))?, &meters)
        };
        let reference_result = reference
            .as_ref()
            .and_then(|e| e.results.iter().find(|r| &r.id == id));
        let mut row = Row {
            id: id.clone(),
            name: definition.name.clone(),
            unit: definition.unit.clone(),
            value: result.and_then(|r| dashboard_value(&widget.source, r)),
            partial: partial(&current, &meter_paths),
            reference: reference_result.and_then(|r| dashboard_value(&widget.source, r)),
            reference_partial: reference.as_ref().is_some_and(|e| partial(e, &meter_paths)),
            samples: vec![],
            reference_samples: vec![],
            provisional: vec![],
            warnings: result.map(|r| r.warnings.clone()).unwrap_or_default(),
            objective: result.and_then(|r| r.objective.clone()),
            calculation_period: definition.calculation_period,
            timezone: definition.timezone.clone(),
        };
        if let Some(reference_result) = reference_result {
            row.warnings.extend(
                reference_result
                    .warnings
                    .iter()
                    .map(|w| format!("Référence : {w}")),
            );
        }
        if trends {
            let trend =
                kpi::evaluate_trend(&config, historian, id, period.from, period.to, &meters)
                    .await?;
            row.samples = trend.samples;
            row.provisional = trend.provisional;
            for (timestamp, warnings) in trend.warnings {
                row.warnings
                    .extend(warnings.into_iter().map(|w| format!("{timestamp} : {w}")));
            }
            if let Some(p) = reference_period {
                // Une panne de référence ne masque pas les valeurs courantes.
                if let Ok(trend) =
                    kpi::evaluate_trend(&config, historian, id, p.from, p.to, &meters).await
                {
                    row.reference_samples = trend.samples;
                    for (timestamp, warnings) in trend.warnings {
                        row.warnings.extend(
                            warnings
                                .into_iter()
                                .map(|w| format!("Référence {timestamp} : {w}")),
                        );
                    }
                    // Le 29 février n'a pas de correspondant journalier en N−1.
                    if settings.comparison == "year"
                        && definition.calculation_period == kpi::CalculationPeriod::Daily
                    {
                        use chrono::Datelike;
                        let tz: chrono_tz::Tz =
                            definition.timezone.parse().map_err(|_| "Fuseau inconnu")?;
                        let mut aligned = Vec::new();
                        for (timestamp, _) in &row.samples {
                            let current = chrono::DateTime::from_timestamp_millis(*timestamp)
                                .ok_or("Date invalide")?
                                .with_timezone(&tz);
                            let target = current.date_naive().with_year(current.year() - 1);
                            aligned.push(
                                target
                                    .and_then(|day| {
                                        row.reference_samples
                                            .iter()
                                            .find(|(t, _)| {
                                                chrono::DateTime::from_timestamp_millis(*t)
                                                    .is_some_and(|v| {
                                                        v.with_timezone(&tz).date_naive() == day
                                                    })
                                            })
                                            .copied()
                                    })
                                    .unwrap_or((*timestamp, None)),
                            );
                        }
                        row.reference_samples = aligned;
                    }
                }
            }
        }
        rows.push(row);
    }
    // Le détail conserve les compteurs avant le regroupement du graphique.
    let mut breakdown = if widget.source == "meters" {
        rows.clone()
    } else {
        Vec::new()
    };
    if widget.source == "meters"
        && !rows.is_empty()
        && widget.kind != "table"
        && (widget.kind != "line" || widget.grouping != "meter")
    {
        let mut groups: BTreeMap<String, (String, Vec<Row>)> = BTreeMap::new();
        for row in rows {
            let meter = selected
                .iter()
                .find(|m| m.id == row.id)
                .ok_or("Compteur absent")?;
            let (key, name) = series_group(meter, widget, &settings, &locations, &usages);
            groups
                .entry(key)
                .or_insert_with(|| (name, vec![]))
                .1
                .push(row);
        }
        rows = groups
            .into_iter()
            .map(|(id, (name, rows))| sum_rows(&rows, id, name))
            .collect();
    }
    if widget.kind == "bar" && widget.grouping != "time" && rows.len() > 20 {
        return Err("Maximum 20 catégories : réduisez le périmètre ou utilisez un tableau".into());
    }
    if matches!(widget.kind.as_str(), "donut" | "pie") && !rows.is_empty() {
        validate_distribution(&rows)?;
        rows.sort_by(|a, b| {
            b.value
                .partial_cmp(&a.value)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        if rows.len() > 8 {
            if breakdown.is_empty() {
                breakdown = rows.clone();
            }
            let remaining = rows.split_off(7);
            rows.push(sum_rows(&remaining, "others".into(), "Autres".into()));
        }
    }
    Ok(Response {
        period,
        reference_period,
        updated_at: now,
        rows,
        contributors,
        coverage,
        breakdown,
    })
}

#[cfg(test)]
mod distribution_tests {
    use super::*;

    #[test]
    fn meter_totals_distinguish_measured_zero_from_kpi_fallback() {
        let mut result = kpi::KpiResult {
            id: "meter".into(),
            value: Some(0.0),
            error: None,
            warnings: vec![],
            objective: None,
        };
        assert_eq!(dashboard_value("meters", &result), Some(0.0));
        result.warnings.push("Missing input".into());
        assert_eq!(dashboard_value("meters", &result), None);
        assert_eq!(dashboard_value("kpi", &result), Some(0.0));
    }

    #[tokio::test]
    async fn coverage_keeps_one_named_row_per_meter_even_with_a_shared_source() {
        let meters: Vec<EnergyMeter> = ["Heating B", "Heating A"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                serde_json::from_value(
                    json!({"id":format!("m{i}"),"name":name,"unit":"kWh","enabled":true,
                "kind":{"Cumulative":{"context_path":"shared","unit_per_count":1.0}}}),
                )
                .unwrap()
            })
            .collect();
        let config: KpiConfig = serde_json::from_value(json!({"indicators": [
            {"id":"a","name":"Heating","unit":"kWh","formula":"value","inputs":[
                {"name":"value","type":"context","path":"shared","aggregation":"last"}]}
        ]}))
        .unwrap();
        let evaluation = kpi::evaluate(&config, None, 0, 1000, &meters).await;
        let coverage = meter_coverage(&meters, &evaluation);
        assert_eq!(coverage.len(), 2);
        assert_eq!(coverage[0].name, "Heating B");
        assert_eq!(coverage[1].name, "Heating A");
        assert!(coverage.iter().all(|c| c.unavailable));
    }

    #[test]
    fn coverage_uses_contributor_names_from_source_identity() {
        let config: KpiConfig = serde_json::from_value(json!({"indicators": [
            {"id":"a","name":"Heating A","unit":"kWh","formula":"value","inputs":[
                {"name":"value","type":"context","path":"shared","aggregation":"last"}]},
            {"id":"b","name":"Heating B","unit":"kWh","formula":"value","inputs":[
                {"name":"value","type":"context","path":"shared","aggregation":"last"}]}
        ]}))
        .unwrap();
        assert_eq!(
            coverage_name("shared", &config, &[]),
            "Heating A, Heating B"
        );
        assert_eq!(coverage_name("unknown", &config, &[]), "Source");
    }

    fn row(value: Option<f64>, partial: bool) -> Row {
        Row {
            id: "m".into(),
            name: "Compteur".into(),
            unit: "kWh".into(),
            value,
            partial,
            reference: None,
            reference_partial: false,
            samples: vec![],
            reference_samples: vec![],
            provisional: vec![],
            warnings: vec![],
            objective: None,
            calculation_period: kpi::CalculationPeriod::Daily,
            timezone: "UTC".into(),
        }
    }

    #[test]
    fn measured_values_remain_usable_with_partial_and_missing_meters() {
        let rows = vec![
            row(Some(120.0), false),
            row(Some(40.0), true),
            row(None, true),
            row(Some(0.0), false),
        ];
        assert!(validate_distribution(&rows).is_ok());
        let grouped = sum_rows(&rows, "usage".into(), "Usage".into());
        assert_eq!(grouped.value, Some(160.0));
        assert!(grouped.partial);
        assert_eq!(rows[2].value, None); // L'absence n'est pas réécrite en zéro.
        assert!(validate_distribution(&[grouped]).is_ok());
    }

    #[test]
    fn grouped_rows_preserve_every_missing_source_warning() {
        let mut first = row(Some(0.0), true);
        first.warnings = vec!["Source A vide".into()];
        let mut second = row(Some(12.0), false);
        second.warnings = vec!["Référence : source B vide".into()];
        let grouped = sum_rows(&[first, second], "total".into(), "Total".into());
        assert_eq!(grouped.value, Some(12.0));
        assert_eq!(grouped.warnings.len(), 2);
    }

    #[test]
    fn absent_zero_negative_and_non_finite_totals_have_explicit_errors() {
        assert!(validate_distribution(&[row(None, true)])
            .unwrap_err()
            .contains("aucune donnée"));
        assert!(validate_distribution(&[row(Some(0.0), false), row(None, true)]).is_err());
        assert!(validate_distribution(&[row(Some(-1.0), false), row(Some(20.0), false)]).is_err());
        assert!(validate_distribution(&[row(Some(f64::NAN), false)]).is_err());
        assert!(
            validate_distribution(&[row(Some(f64::MAX), false), row(Some(f64::MAX), false)])
                .is_err()
        );
    }
}
