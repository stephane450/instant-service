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
//! Prépare le catalogue et les tendances brutes des compteurs Énergie.
//! La lecture Historian est partagée avec les courbes génériques. La réponse
//! Énergie expose l’identifiant du compteur et ses unités de mesure.

use crate::energy::{
    self,
    config::{EnergyLocations, EnergyMeters},
    EnergyMeter, LocationNode, MeterKind,
};
use crate::historian::{
    trend::{self as historian, TrendQuery, TrendSamples},
    HistorianConfig,
};
use serde::Deserialize;

#[derive(Debug)]
pub(crate) enum Error {
    NotFound,
    Unmeasured,
    Invalid(String),
    Historian(historian::Error),
}

#[derive(serde::Serialize)]
pub struct EnergyMeterTrend {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub is_cumulative: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption_period: Option<energy::kpi::CalculationPeriod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption_timezone: Option<String>,
    pub consumption_unit: String,
    pub integration_factor: f64,
}

#[derive(serde::Serialize)]
pub struct EnergyTrendTag {
    pub id: String,
    pub label: String,
    pub unit: String,
    pub group: Vec<String>,
    pub is_cumulative: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption_period: Option<energy::kpi::CalculationPeriod>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub consumption_timezone: Option<String>,
    pub consumption_unit: String,
    pub integration_factor: f64,
}

/// Construit le catalogue filtré et ordonne les libellés de localisation.
fn energy_trend_tags(meters: &[EnergyMeter], locations: &[LocationNode]) -> Vec<EnergyTrendTag> {
    meters
        .iter()
        .filter(|meter| trend_source(meter).is_ok() && meter.integration_factor().is_ok())
        .map(|meter| {
            let mut group = Vec::new();
            let mut visited = std::collections::HashSet::new();
            let mut current = meter.location_id.as_deref();
            while let Some(id) = current {
                if !visited.insert(id) {
                    break;
                }
                let Some(location) = locations.iter().find(|location| location.id == id) else {
                    break;
                };
                group.push(location.name.clone());
                current = location.parent_id.as_deref();
            }
            group.reverse();
            if group.is_empty() {
                group.push("Sans localisation".into());
            }
            EnergyTrendTag {
                id: meter.id.clone(),
                label: meter.name.clone(),
                is_cumulative: matches!(meter.kind, MeterKind::Cumulative { .. }),
                consumption_period: match &meter.kind {
                    MeterKind::PeriodConsumption { period, .. } => Some(*period),
                    _ => None,
                },
                consumption_timezone: match &meter.kind {
                    MeterKind::PeriodConsumption { timezone, .. } => Some(timezone.clone()),
                    _ => None,
                },
                unit: meter.measured_unit().into(),
                consumption_unit: meter.unit.clone(),
                integration_factor: meter.integration_factor().unwrap(),
                group,
            }
        })
        .collect()
}

#[derive(Deserialize)]
pub struct EnergyMeterTrendRange {
    pub from: i64,
    pub to: i64,
}

/// Résout un compteur du projet par identifiant.
fn trend_meter(id: &str) -> Result<EnergyMeter, Error> {
    EnergyMeters::load_or_default(&EnergyMeters::path())
        .meters
        .into_iter()
        .find(|meter| meter.id == id)
        .ok_or_else(|| Error::NotFound)
}

/// Sélectionne la série et son facteur d’échelle pour les échantillons bruts.
fn trend_source(meter: &EnergyMeter) -> Result<(&str, f64), Error> {
    match &meter.kind {
        MeterKind::Cumulative {
            context_path,
            unit_per_count,
        } => Ok((context_path, *unit_per_count)),
        MeterKind::Power { context_path, .. }
        | MeterKind::PeriodConsumption { context_path, .. } => Ok((context_path, 1.0)),
        MeterKind::Estimated { .. } => Err(Error::Unmeasured),
    }
}

/// Retourne les compteurs mesurables du projet et leurs métadonnées.
pub(crate) fn tags() -> Vec<EnergyTrendTag> {
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path());
    let locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    energy_trend_tags(&meters.meters, &locations.locations)
}

/// Décrit les unités et l’intégration du compteur sans exposer son chemin.
pub(crate) fn metadata(id: &str) -> Result<EnergyMeterTrend, Error> {
    let meter = trend_meter(id)?;
    trend_source(&meter)?;
    let unit = meter.measured_unit().to_string();
    let integration_factor = meter
        .integration_factor()
        .map_err(|error| Error::Invalid(error))?;
    Ok(EnergyMeterTrend {
        id: meter.id,
        label: meter.name,
        is_cumulative: matches!(meter.kind, MeterKind::Cumulative { .. }),
        consumption_period: match &meter.kind {
            MeterKind::PeriodConsumption { period, .. } => Some(*period),
            _ => None,
        },
        consumption_timezone: match &meter.kind {
            MeterKind::PeriodConsumption { timezone, .. } => Some(timezone.clone()),
            _ => None,
        },
        unit,
        consumption_unit: meter.unit,
        integration_factor,
    })
}

/// Lit la série du compteur et applique son échelle sans exposer son chemin.
pub(crate) async fn samples(
    config: Option<&HistorianConfig>,
    id: &str,
    range: EnergyMeterTrendRange,
) -> Result<TrendSamples, Error> {
    let meter = trend_meter(id)?;
    let (path, factor) = trend_source(&meter)?;
    let mut result = historian::read_trend_samples(
        config,
        TrendQuery {
            path: path.into(),
            from: range.from,
            to: range.to,
        },
    )
    .await
    .map_err(Error::Historian)?;
    result.path = meter.id.clone();
    for (_, value) in &mut result.samples {
        *value = value.and_then(|value| {
            let scaled = value * factor;
            scaled.is_finite().then_some(scaled)
        });
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::energy::{
        config::{service::ErrorKind, validation::validate_meter_refs, EnergyUsages},
        EnergyUsage,
    };

    #[test]
    fn energy_tags_hide_sources_and_estimated_meters_and_keep_location_hierarchy() {
        let measured: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id": "meter-1", "name": "Compteur", "unit": "mWh", "usage_ids": ["usage"], "location_id": "zone",
            "kind": { "Cumulative": { "context_path": "private.counter", "unit_per_count": 1.0 } }
        })).unwrap();
        let mut estimated = measured.clone();
        estimated.kind = MeterKind::Estimated {
            formula: "0".into(),
        };
        let locations = vec![
            LocationNode {
                id: "site".into(),
                name: "Site".into(),
                parent_id: None,
                node_type: "Site".into(),
            },
            LocationNode {
                id: "zone".into(),
                name: "Niveau 0".into(),
                parent_id: Some("site".into()),
                node_type: "Zone".into(),
            },
        ];
        let tags = energy_trend_tags(&[measured, estimated], &locations);
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].group, vec!["Site", "Niveau 0"]);
        assert_eq!(tags[0].unit, "mWh");
        assert!(!serde_json::to_string(&tags)
            .unwrap()
            .contains("private.counter"));
    }

    #[test]
    fn meter_trend_resolves_its_own_source_and_rejects_estimated_meters() {
        let mut meter: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id": "meter-1", "name": "Compteur", "unit": "mWh", "usage_ids": ["usage"],
            "kind": { "Cumulative": { "context_path": "private.counter", "unit_per_count": 0.5 } }
        }))
        .unwrap();
        assert_eq!(trend_source(&meter).unwrap(), ("private.counter", 0.5));
        meter.kind = MeterKind::Estimated {
            formula: "0".into(),
        };
        assert!(matches!(trend_source(&meter), Err(Error::Unmeasured)));
    }

    #[test]
    fn rate_trend_tags_keep_instantaneous_units_and_publish_integral_conversion() {
        let meter: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id":"flow", "name":"Water", "unit":"m³", "usage_ids":["water"],
            "kind":{"Power":{"context_path":"private.flow", "input_unit":"L/min", "integration_factor":null}}
        })).unwrap();
        let tags = energy_trend_tags(std::slice::from_ref(&meter), &[]);
        assert_eq!(tags[0].unit, "L/min");
        assert_eq!(tags[0].consumption_unit, "m³");
        assert_eq!(tags[0].integration_factor, 0.06);
        assert!(!tags[0].is_cumulative);
        // La lecture des relevés ne doit pas appliquer le facteur de l'intégrale.
        assert_eq!(trend_source(&meter).unwrap(), ("private.flow", 1.0));
        assert!(validate_meter_refs(
            &meter,
            &EnergyUsages {
                usages: vec![EnergyUsage {
                    id: "water".into(),
                    name: "Water".into(),
                    color: None,
                }],
            },
            &EnergyLocations::default(),
            &EnergyMeters::default(),
            None
        )
        .is_ok());
        let mut invalid = meter;
        invalid.unit = "kg".into();
        assert_eq!(
            validate_meter_refs(
                &invalid,
                &EnergyUsages::default(),
                &EnergyLocations::default(),
                &EnergyMeters::default(),
                None
            )
            .unwrap_err()
            .0,
            ErrorKind::Invalid
        );
    }

    #[test]
    fn public_meter_trend_metadata_has_no_context_path() {
        let metadata = EnergyMeterTrend {
            id: "meter-1".into(),
            label: "Compteur".into(),
            unit: "mWh".into(),
            is_cumulative: true,
            consumption_period: None,
            consumption_timezone: None,
            consumption_unit: "mWh".into(),
            integration_factor: 1.0,
        };
        let json = serde_json::to_value(metadata).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"id": "meter-1", "label": "Compteur", "unit": "mWh", "is_cumulative": true, "consumption_unit": "mWh", "integration_factor": 1.0})
        );
    }
}
