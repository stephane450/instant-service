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
//! Calcule les consommations par usage et par unité pour la vue Énergie.
//! Le widget Arbre des usages utilise le même service. Les autres widgets
//! appliquent leur propre sélection de compteurs et leur calcul par KPI.

use crate::energy::{
    self,
    config::{EnergyLocations, EnergyMeters, EnergyUsages},
    EnergyMeter, MeterKind,
};
use crate::historian::{HistorianClient, HistorianConfig};
use serde::Deserialize;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Invalid,
    Read,
    Unavailable,
}

pub(crate) type Error = (ErrorKind, String);

#[derive(Debug, Deserialize)]
pub struct ConsumptionQuery {
    /// Début de période, timestamp Unix en secondes.
    pub from: i64,
    /// Fin de période, timestamp Unix en secondes.
    pub to: i64,
    /// Restreint aux compteurs rattachés à ce nœud de localisation et ses descendants.
    #[serde(default)]
    pub location_id: Option<String>,
    /// Charge un usage indépendamment pour permettre un affichage progressif.
    #[serde(default)]
    pub usage_id: Option<String>,
}

#[derive(Debug, serde::Serialize)]
pub struct MeterConsumption {
    pub meter_id: String,
    pub meter_name: String,
    pub total: f64,
    pub partial: bool,
    pub unavailable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remaining_to_count: Option<f64>,
    #[serde(default)]
    pub parent_meter_id: Option<String>,
    /// `false` si le parent partage le même usage et la même unité dans le périmètre :
    /// sa valeur est affichée pour le détail mais N'EST PAS incluse dans le total de
    /// l'usage, car déjà comprise dans la mesure du parent (évite de compter deux fois la
    /// même énergie physique). Si le parent est rattaché à un AUTRE usage (ex: sous-comptage
    /// CVC d'un compteur général élec), ce compteur reste compté normalement : pas de risque
    /// de double comptage puisque le parent contribue à un total différent.
    pub counted_in_total: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct UsageConsumption {
    pub usage_id: String,
    pub usage_name: String,
    pub color: Option<String>,
    pub unit: String,
    pub total: f64,
    pub meters: Vec<MeterConsumption>,
}

/// Détermine si le compteur contribue au total de son groupe usage et unité.
fn counted_in_usage_total(
    meter: &EnergyMeter,
    parent: Option<&EnergyMeter>,
    usage_id: &str,
    subtree: Option<&std::collections::HashSet<String>>,
) -> bool {
    !parent.is_some_and(|parent| {
        parent.usage_ids.iter().any(|id| id == usage_id)
            && parent.unit == meter.unit
            && subtree.is_none_or(|set| {
                parent
                    .location_id
                    .as_ref()
                    .is_some_and(|id| set.contains(id))
            })
    })
}

#[derive(Debug, serde::Serialize)]
pub struct ConsumptionResponse {
    pub from: i64,
    pub to: i64,
    /// `false` si Historian est désactivé : `by_usage` est alors toujours vide, ce n'est pas
    /// une absence de données mais une impossibilité de les lire.
    pub historian_enabled: bool,
    pub by_usage: Vec<UsageConsumption>,
}

/// Lit les séries Historian et agrège les valeurs en conservant le détail des compteurs.
/// Les bornes de la requête sont exprimées en secondes Unix.
pub(crate) async fn evaluate(
    historian_config: Option<&HistorianConfig>,
    query: ConsumptionQuery,
) -> Result<ConsumptionResponse, Error> {
    let Some(config) = historian_config else {
        return Ok(ConsumptionResponse {
            from: query.from,
            to: query.to,
            historian_enabled: false,
            by_usage: vec![],
        });
    };

    let usages = EnergyUsages::load_or_default(&EnergyUsages::path());
    let locations = EnergyLocations::load_or_default(&EnergyLocations::path());
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;

    let subtree = query
        .location_id
        .as_deref()
        .map(|id| energy::calc::location_subtree_ids(&locations.locations, id));
    let filtered: Vec<&EnergyMeter> = meters
        .iter()
        .filter(|m| match &subtree {
            None => true,
            Some(set) => m
                .location_id
                .as_deref()
                .map(|l| set.contains(l))
                .unwrap_or(false),
        })
        .collect();

    // Indexe tous les compteurs pour retrouver les parents, puis vérifie leur présence
    // dans le périmètre et leur groupe d’usage et d’unité avant d’exclure un enfant.
    let meters_by_id: std::collections::HashMap<&str, &EnergyMeter> =
        meters.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut children_by_parent: std::collections::HashMap<&str, Vec<&EnergyMeter>> =
        std::collections::HashMap::new();
    for meter in &filtered {
        if let Some(parent_id) = meter.parent_meter_id.as_deref() {
            children_by_parent.entry(parent_id).or_default().push(meter);
        }
    }

    let (pg_host, pg_port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(pg_host, pg_port, &config.questdb.pool)
        .await
        .map_err(|e| {
            (
                ErrorKind::Unavailable,
                format!("Connexion QuestDB impossible: {}", e),
            )
        })?;

    let start_micros = query.from * 1_000_000;
    let end_micros = query.to * 1_000_000;

    // Clé de regroupement : l'unité est comparée telle quelle (exact match), SANS
    // normaliser la casse. La casse est sémantique pour une unité d'ingénierie (m = milli,
    // M = méga : 'mWh' et 'MWh' diffèrent d'un facteur 10^9) — la fusionner serait dangereux.
    // La cohérence de saisie est encouragée en amont par la datalist de suggestions
    // (web/energy/app.js), pas reconstruite ici après coup.
    let mut by_key: std::collections::HashMap<(String, String), (f64, Vec<MeterConsumption>)> =
        std::collections::HashMap::new();
    let mut meter_totals: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
    let mut totals_by_path = std::collections::HashMap::new();

    for meter in filtered {
        if let Some(usage_id) = &query.usage_id {
            let needed_for_remainder = meter
                .parent_meter_id
                .as_deref()
                .and_then(|id| meters_by_id.get(id))
                .is_some_and(|parent| parent.usage_ids.contains(usage_id));
            if !meter.usage_ids.contains(usage_id) && !needed_for_remainder {
                continue;
            }
        }
        let context_path = match &meter.kind {
            MeterKind::Cumulative { context_path, .. } => context_path,
            MeterKind::Power { context_path, .. }
            | MeterKind::PeriodConsumption { context_path, .. } => context_path,
            MeterKind::Estimated { .. } => continue,
        };
        if !matches!(meter.kind, MeterKind::PeriodConsumption { .. })
            && !totals_by_path.contains_key(context_path)
        {
            let totals = client
                .query_consumption_totals(context_path, start_micros, end_micros)
                .await
                .map_err(|e| {
                    let detail = e
                        .as_db_error()
                        .map(|db| format!("{} ({})", db.message(), db.code().code()))
                        .unwrap_or_else(|| format!("{:?}", e));
                    eprintln!(
                        "[Energy] query_consumption_totals '{}' a échoué: {}",
                        context_path, detail
                    );
                    (
                        ErrorKind::Read,
                        format!(
                            "Lecture Historian échouée pour '{}': {}",
                            context_path, detail
                        ),
                    )
                })?;
            totals_by_path.insert(context_path.clone(), totals);
        }
        let (cumulative, integrated) = totals_by_path
            .get(context_path)
            .copied()
            .unwrap_or_default();

        let mut partial = false;
        let mut unavailable = false;
        let total = match &meter.kind {
            MeterKind::PeriodConsumption {
                period, timezone, ..
            } => {
                let points = energy::kpi::read_period_series(
                    Some(config),
                    context_path,
                    query.from * 1000,
                    query.to * 1000,
                )
                .await
                .map_err(|error| (ErrorKind::Unavailable, error))?;
                let (value, incomplete) = energy::kpi::period_consumption::available_consumption(
                    &points,
                    start_micros,
                    end_micros,
                    *period,
                    timezone,
                )
                .map_err(|error| (ErrorKind::Invalid, error))?;
                partial = incomplete;
                unavailable = value.is_none();
                value.unwrap_or(0.0)
            }
            MeterKind::Cumulative { unit_per_count, .. } => cumulative * unit_per_count,
            MeterKind::Power { .. } => {
                integrated
                    * meter
                        .integration_factor()
                        .map_err(|error| (ErrorKind::Invalid, error))?
            }
            MeterKind::Estimated { .. } => unreachable!(),
        };
        if !total.is_finite() {
            return Err((
                ErrorKind::Invalid,
                format!("Consommation non finie pour '{}'", meter.name),
            ));
        }
        if !partial && !unavailable {
            meter_totals.insert(meter.id.clone(), total);
        }

        for usage_id in &meter.usage_ids {
            if query
                .usage_id
                .as_ref()
                .is_some_and(|requested| requested != usage_id)
            {
                continue;
            }
            let key = (usage_id.clone(), meter.unit.clone());
            let entry = by_key.entry(key).or_insert_with(|| (0.0, Vec::new()));
            // Exclure uniquement si le parent contribue au même groupe usage/unité.
            let parent = meter
                .parent_meter_id
                .as_deref()
                .and_then(|id| meters_by_id.get(id).copied());
            let counted_in_total =
                counted_in_usage_total(meter, parent, usage_id, subtree.as_ref());
            if counted_in_total {
                entry.0 += total;
            }
            entry.1.push(MeterConsumption {
                meter_id: meter.id.clone(),
                meter_name: meter.name.clone(),
                total,
                partial,
                unavailable,
                remaining_to_count: None,
                parent_meter_id: meter.parent_meter_id.clone(),
                counted_in_total,
            });
        }
    }

    // Le reste porte sur les enfants directs, quelle que soit leur catégorie d'usage.
    // On l'omet si une unité diffère ou si l'un des enfants n'a pas de mesure calculée.
    for (_, (_, usage_meters)) in &mut by_key {
        for meter_consumption in usage_meters {
            if meter_consumption.partial || meter_consumption.unavailable {
                continue;
            }
            let Some(meter) = meters_by_id.get(meter_consumption.meter_id.as_str()) else {
                continue;
            };
            let Some(children) = children_by_parent.get(meter.id.as_str()) else {
                continue;
            };
            if children.is_empty()
                || children
                    .iter()
                    .any(|child| child.unit != meter.unit || !meter_totals.contains_key(&child.id))
            {
                continue;
            }
            meter_consumption.remaining_to_count = Some(energy::calc::remaining_to_count(
                meter_consumption.total,
                children
                    .iter()
                    .map(|child| (child.id.as_str(), meter_totals[&child.id])),
            ));
        }
    }

    let mut by_usage: Vec<UsageConsumption> = by_key
        .into_iter()
        .map(|((usage_id, unit), (total, meters))| {
            let usage = usages.usages.iter().find(|u| u.id == usage_id);
            UsageConsumption {
                usage_name: usage
                    .map(|u| u.name.clone())
                    .unwrap_or_else(|| usage_id.clone()),
                color: usage.and_then(|u| u.color.clone()),
                usage_id,
                unit,
                total,
                meters,
            }
        })
        .collect();
    by_usage.sort_by(|a, b| a.usage_name.cmp(&b.usage_name));

    Ok(ConsumptionResponse {
        from: query.from,
        to: query.to,
        historian_enabled: true,
        by_usage,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_total_excludes_children_only_when_parent_is_in_the_same_group() {
        let meter: EnergyMeter = serde_json::from_value(serde_json::json!({
            "id":"child", "name":"Child", "unit":"l", "usage_ids":["water"],
            "location_id":"room", "kind":{"Cumulative":{"context_path":"water", "unit_per_count":1.0}}
        })).unwrap();
        let mut parent = meter.clone();
        assert!(!counted_in_usage_total(
            &meter,
            Some(&parent),
            "water",
            None
        ));
        parent.unit = "m3".into();
        assert!(counted_in_usage_total(&meter, Some(&parent), "water", None));
        parent.unit = "I".into();
        assert!(counted_in_usage_total(&meter, Some(&parent), "water", None));
        parent.unit = meter.unit.clone();
        let subtree = ["room".to_string()].into_iter().collect();
        parent.location_id = Some("outside".into());
        assert!(counted_in_usage_total(
            &meter,
            Some(&parent),
            "water",
            Some(&subtree)
        ));
        parent.location_id = meter.location_id.clone();
        assert!(!counted_in_usage_total(
            &meter,
            Some(&parent),
            "water",
            Some(&subtree)
        ));
        parent.usage_ids = vec!["other".into()];
        assert!(counted_in_usage_total(&meter, Some(&parent), "water", None));
        assert!(counted_in_usage_total(&meter, None, "water", None));
    }

    #[tokio::test]
    async fn energy_consumption_keeps_empty_response_without_historian() {
        let response = evaluate(
            None,
            ConsumptionQuery {
                from: 100,
                to: 200,
                location_id: Some("site".into()),
                usage_id: Some("water".into()),
            },
        )
        .await
        .unwrap();
        assert_eq!(
            serde_json::to_value(response).unwrap(),
            serde_json::json!({"from": 100, "to": 200, "historian_enabled": false, "by_usage": []})
        );
    }
}
