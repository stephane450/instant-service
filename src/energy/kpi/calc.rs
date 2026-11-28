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
//! Calculs purs des sources et formules KPI, sans acces Historian.
//! La resolution ordonne les dependances et conserve les erreurs par indicateur.

use std::collections::{HashMap, HashSet};

use super::expression;
use super::model::{Aggregation, KpiConfig, KpiResult, KpiSource, ResolvedInputs};

pub(super) fn source_value(
    source: &KpiSource,
    samples: &[(i64, f64)],
    meters: &[crate::energy::EnergyMeter],
) -> Result<f64, String> {
    match source {
        KpiSource::Context {
            aggregation,
            sample_formula,
            factor,
            ..
        } => aggregate(samples, *aggregation, sample_formula.as_deref(), *factor),
        KpiSource::Meter { meter_id } => {
            let meter = meters
                .iter()
                .find(|meter| &meter.id == meter_id && meter.enabled)
                .ok_or("Compteur absent ou desactive")?;
            match meter.kind {
                crate::energy::MeterKind::Cumulative { unit_per_count, .. } => {
                    aggregate(samples, Aggregation::Delta, None, 1.0)?;
                    let value =
                        crate::energy::calc::cumulative_consumption(samples, unit_per_count);
                    value
                        .is_finite()
                        .then_some(value)
                        .ok_or_else(|| "Consommation non finie".into())
                }
                crate::energy::MeterKind::Power { .. } => aggregate(
                    samples,
                    Aggregation::IntegralHours,
                    None,
                    meter.integration_factor()?,
                ),
                _ => Err("Compteur estime non pris en charge".into()),
            }
        }
        _ => Err("Source sans serie historique".into()),
    }
}

/// Agrège des relevés à timestamps strictement croissants, en microsecondes.
///
/// Applique `sample_formula` à chaque valeur (variable `value`), puis l'agrégation,
/// puis `factor`. `Sum` additionne les relevés sans pondération temporelle ; `Mean`
/// est une moyenne temporelle obtenue par intégration trapézoïdale.
/// `IntegralHours` intègre en heures : une puissance en kW produit des kWh.
/// `Delta` soustrait le premier relevé du dernier, sans correction de remise à zéro
/// (celle-ci est propre aux sources de type compteur cumulatif).
///
/// Une série vide, des dates non croissantes ou des valeurs non finies sont rejetées.
/// `Delta`, `Mean` et `IntegralHours` exigent au moins deux relevés.
/// Aucune limite d'écart entre relevés n'est imposée ici.
pub fn aggregate(
    samples: &[(i64, f64)],
    aggregation: Aggregation,
    sample_formula: Option<&str>,
    factor: f64,
) -> Result<f64, String> {
    if samples.is_empty() {
        return Err("Aucune donnee sur la periode".into());
    }
    if samples.windows(2).any(|pair| pair[1].0 <= pair[0].0) {
        return Err("Les echantillons doivent avoir des dates strictement croissantes".into());
    }
    let transform = sample_formula
        .map(|formula| expression::compile(formula, &["value"]))
        .transpose()?;
    let points = samples
        .iter()
        .map(|&(timestamp, value)| {
            if !value.is_finite() {
                return Err("Echantillon non fini".to_string());
            }
            let transformed = match &transform {
                Some(expr) => expr
                    .eval_with_context(([("value", value)], meval::Context::new()))
                    .map_err(|err| err.to_string())?,
                None => value,
            };
            if !transformed.is_finite() {
                return Err("Transformation non finie".into());
            }
            Ok((timestamp, transformed))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let first = points[0];
    let last = points[points.len() - 1];
    let result = match aggregation {
        Aggregation::Last => last.1,
        Aggregation::Sum => points.iter().map(|point| point.1).sum(),
        Aggregation::Min => points
            .iter()
            .map(|point| point.1)
            .fold(f64::INFINITY, f64::min),
        Aggregation::Max => points
            .iter()
            .map(|point| point.1)
            .fold(f64::NEG_INFINITY, f64::max),
        Aggregation::Delta | Aggregation::Mean | Aggregation::IntegralHours => {
            if points.len() < 2 {
                return Err("Au moins deux echantillons requis".into());
            }
            match aggregation {
                Aggregation::Delta => last.1 - first.1,
                Aggregation::IntegralHours => crate::energy::calc::power_integration(&points),
                _ => {
                    crate::energy::calc::power_integration(&points)
                        / ((last.0 - first.0) as f64 / 3_600_000_000.0)
                }
            }
        }
    } * factor;
    if !result.is_finite() {
        return Err("Agregation non finie".into());
    }
    Ok(result)
}

/// Évalue les KPI dans l'ordre de configuration en résolvant leurs dépendances.
/// Les sources historiques sont déjà agrégées dans `inputs` ; constantes et
/// références à d'autres KPI sont résolues ici. Une erreur se propage aux KPI
/// dépendants sans empêcher le calcul des indicateurs indépendants.
/// Les comparaisons d'objectifs sont ajoutées par la couche d'orchestration.
pub fn calculate(config: &KpiConfig, inputs: &ResolvedInputs) -> Vec<KpiResult> {
    let mut inputs = inputs.clone();
    let mut missing = HashMap::new();
    for (key, value) in &mut inputs {
        if let Err(error) = value {
            if matches!(
                error.as_str(),
                "Aucune donnee sur la periode"
                    | "Donnees insuffisantes sur la periode"
                    | "Borne non couverte"
                    | "Consommation manquante sur une période"
                    | "Au moins deux echantillons requis"
            ) {
                missing.insert(
                    key.clone(),
                    format!(
                        "{} : valeur absente sur la période, remplacée par 0 ({error})",
                        key.1
                    ),
                );
                *value = Ok(0.0);
            }
        }
    }
    let mut cache = HashMap::new();
    config
        .indicators
        .iter()
        .map(|definition| {
            match resolve(
                &definition.id,
                config,
                &inputs,
                &mut cache,
                &mut HashSet::new(),
            ) {
                Ok(value) => KpiResult {
                    id: definition.id.clone(),
                    value: Some(value),
                    error: None,
                    warnings: source_warnings(
                        &definition.id,
                        config,
                        &missing,
                        &mut HashSet::new(),
                    ),
                    objective: None,
                },
                Err(error) => KpiResult {
                    id: definition.id.clone(),
                    value: None,
                    error: Some(error),
                    warnings: source_warnings(
                        &definition.id,
                        config,
                        &missing,
                        &mut HashSet::new(),
                    ),
                    objective: None,
                },
            }
        })
        .collect()
}

fn source_warnings(
    id: &str,
    config: &KpiConfig,
    missing: &HashMap<(String, String), String>,
    visited: &mut HashSet<String>,
) -> Vec<String> {
    if !visited.insert(id.to_string()) {
        return Vec::new();
    }
    let mut warnings = Vec::new();
    if let Some(definition) = config.indicators.iter().find(|item| item.id == id) {
        for input in &definition.inputs {
            if let Some(warning) = missing.get(&(id.to_string(), input.name.clone())) {
                warnings.push(format!("{} / {warning}", definition.name));
            }
            if let KpiSource::Kpi { kpi_id } = &input.source {
                warnings.extend(source_warnings(kpi_id, config, missing, visited));
            }
        }
    }
    warnings
}

// `active` suit la pile de résolution pour détecter les cycles ; le cache conserve
// aussi les erreurs pour ne pas recalculer une dépendance indisponible.
fn resolve(
    id: &str,
    config: &KpiConfig,
    inputs: &ResolvedInputs,
    cache: &mut HashMap<String, Result<f64, String>>,
    active: &mut HashSet<String>,
) -> Result<f64, String> {
    if let Some(value) = cache.get(id) {
        return value.clone();
    }
    if !active.insert(id.to_string()) {
        return Err(format!("Dependance circulaire : {id}"));
    }
    let result = (|| {
        let definition = config
            .indicators
            .iter()
            .find(|kpi| kpi.id == id)
            .ok_or_else(|| format!("KPI inconnu : {id}"))?;
        let mut values = HashMap::new();
        for input in &definition.inputs {
            let value = match &input.source {
                KpiSource::Constant { value } => *value,
                KpiSource::Kpi { kpi_id } => resolve(kpi_id, config, inputs, cache, active)?,
                _ => inputs
                    .get(&(id.to_string(), input.name.clone()))
                    .cloned()
                    .unwrap_or_else(|| Err(format!("Source absente : {}", input.name)))?,
            };
            values.insert(input.name.clone(), value);
        }
        expression::evaluate(&definition.formula, &values)
    })();
    active.remove(id);
    cache.insert(id.to_string(), result.clone());
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_source_is_zero_with_warning_and_propagates_to_dependencies() {
        let config: KpiConfig = serde_json::from_value(serde_json::json!({"indicators":[
            {"id":"sum","name":"Total","unit":"kWh","formula":"a+b","inputs":[
                {"name":"a","type":"context","path":"a","aggregation":"sum"},
                {"name":"b","type":"context","path":"b","aggregation":"sum"}]},
            {"id":"derived","name":"Derived","unit":"kWh","formula":"total*2","inputs":[
                {"name":"total","type":"kpi","kpi_id":"sum"}]}
        ]}))
        .unwrap();
        let mut inputs = ResolvedInputs::from([
            (("sum".into(), "a".into()), Ok(12.0)),
            (
                ("sum".into(), "b".into()),
                Err("Aucune donnee sur la periode".into()),
            ),
        ]);
        let results = calculate(&config, &inputs);
        assert_eq!(results[0].value, Some(12.0));
        assert_eq!(results[1].value, Some(24.0));
        assert!(results
            .iter()
            .all(|r| r.error.is_none() && r.warnings.len() == 1));
        assert!(results[0].warnings[0].contains("b :"));
        inputs.insert(("sum".into(), "b".into()), Ok(0.0));
        assert!(calculate(&config, &inputs)
            .iter()
            .all(|r| r.warnings.is_empty()));
        inputs.insert(
            ("sum".into(), "b".into()),
            Err("Lecture Historian indisponible".into()),
        );
        assert!(calculate(&config, &inputs)
            .iter()
            .all(|r| r.value.is_none()));
    }

    #[test]
    fn temporal_aggregations_and_generic_degree_days() {
        let samples = [(0, 10.0), (86_400_000_000, 10.0)];
        assert_eq!(
            aggregate(&samples, Aggregation::Mean, None, 1.0).unwrap(),
            10.0
        );
        assert_eq!(
            aggregate(
                &samples,
                Aggregation::IntegralHours,
                Some("max(18 - value, 0)"),
                1.0 / 24.0
            )
            .unwrap(),
            8.0
        );
        assert!(aggregate(&[], Aggregation::Sum, None, 1.0).is_err());
        assert!(aggregate(&samples[..1], Aggregation::Delta, None, 1.0).is_err());
        assert!(aggregate(&[(0, f64::NAN)], Aggregation::Last, None, 1.0).is_err());
        assert!(aggregate(&[(0, 1.0), (0, 2.0)], Aggregation::Mean, None, 1.0).is_err());
    }

    #[test]
    fn dependent_indicators_propagate_unavailability_without_blocking_others() {
        let config: KpiConfig = serde_json::from_str(
            r#"{"indicators":[
            {"id":"ratio","name":"Ratio","unit":"L/piece","formula":"water / count","inputs":[
                {"name":"water","type":"context","path":"water","aggregation":"delta"},
                {"name":"count","type":"constant","value":20}]},
            {"id":"cost","name":"Cout","unit":"EUR/piece","formula":"ratio * 2","inputs":[
                {"name":"ratio","type":"kpi","kpi_id":"ratio"}]},
            {"id":"fixed","name":"Fixe","unit":"m2","formula":"10","inputs":[]}
        ]}"#,
        )
        .unwrap();
        config.validate().unwrap();
        let inputs = HashMap::from([(("ratio".into(), "water".into()), Ok(100.0))]);
        let results = calculate(&config, &inputs);
        assert_eq!(results[0].value, Some(5.0));
        assert_eq!(results[1].value, Some(10.0));
        let results = calculate(&config, &HashMap::new());
        assert!(results[0].error.is_some());
        assert!(results[1].error.is_some());
        assert_eq!(results[2].value, Some(10.0));
    }
}
