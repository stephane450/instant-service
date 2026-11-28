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
//! Moteur de calcul de consommation : fonctions pures, sans aucune IO (pas de QuestDB, pas
//! de contexte), testables unitairement. Les séries de points bruts (déjà lues depuis
//! Historian par l'appelant) sont passées sous forme de paires `(timestamp_micros, valeur)`
//! triées par timestamp croissant.

use std::collections::{HashMap, HashSet};

use crate::energy::model::{EnergyMeter, LocationNode};

/// Consommation d'un compteur cumulatif (index croissant) sur une série de relevés triés par
/// timestamp croissant. Chaque fois que la valeur redescend par rapport au relevé précédent,
/// on considère que le compteur physique est reparti de zéro (remise à zéro ou dépassement de
/// capacité) et on compte uniquement la progression depuis ce nouveau départ : on perd
/// l'information exacte de l'ancien maximum (pas modélisé), jugé acceptable pour un index
/// logiciel sans borne connue.
///
/// Par exemple, les index 95, 100 puis 5 donnent (5 + 5) × `unit_per_count`.
/// Moins de deux relevés donnent zéro. L'appelant assure le tri et la validité
/// des valeurs : cette primitive ne filtre pas les mesures de mauvaise qualité.
pub fn cumulative_consumption(samples: &[(i64, f64)], unit_per_count: f64) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0;
    for pair in samples.windows(2) {
        let (_, prev) = pair[0];
        let (_, next) = pair[1];
        if next >= prev {
            total += next - prev;
        } else {
            // Rollover/RAZ : la progression repart de 0 jusqu'à `next`.
            total += next;
        }
    }
    total * unit_per_count
}

/// Intégrale trapézoïdale en heures entre points consécutifs, timestamps en microsecondes.
/// L'appelant applique `EnergyMeter::integration_factor` pour convertir la quantité
/// dans l'unité du résultat. Une puissance en kW intégrée une heure donne des kWh.
///
/// Suppose une variation linéaire entre les relevés. Un grand trou peut sous-estimer
/// ou surestimer la consommation réelle ; cette primitive ne limite pas ces écarts.
/// L'appelant assure le tri et la qualité des mesures. Moins de deux relevés donnent zéro.
pub fn power_integration(samples: &[(i64, f64)]) -> f64 {
    if samples.len() < 2 {
        return 0.0;
    }
    let mut total = 0.0;
    for pair in samples.windows(2) {
        let (t0, p0) = pair[0];
        let (t1, p1) = pair[1];
        let dt_hours = (t1 - t0) as f64 / 1_000_000.0 / 3600.0;
        total += (p0 + p1) / 2.0 * dt_hours;
    }
    total
}

/// Consommation du parent qui n'est pas expliquée par ses sous-compteurs directs.
/// Le résultat négatif est conservé pour signaler un dépassement des sous-compteurs.
/// La clé est l'identifiant du compteur : deux compteurs distincts restent comptés même
/// s'ils lisent la même source Historian.
pub fn remaining_to_count<K: Eq + std::hash::Hash>(
    parent_total: f64,
    direct_child_totals: impl IntoIterator<Item = (K, f64)>,
) -> f64 {
    let mut counted_sources = HashSet::new();
    parent_total
        - direct_child_totals
            .into_iter()
            .filter_map(|(source, total)| counted_sources.insert(source).then_some(total))
            .sum::<f64>()
}

/// Ramène une consommation calculée sur une série à une unité par heure.
/// Retourne `None` si la série ne couvre pas une durée positive.
pub fn rate_per_hour(samples: &[(i64, f64)], consumption: f64) -> Option<f64> {
    let (first, _) = samples.first()?;
    let (last, _) = samples.last()?;
    let elapsed_micros = last - first;
    if elapsed_micros <= 0 {
        return None;
    }
    Some(consumption * 3_600_000_000.0 / elapsed_micros as f64)
}

/// Identifiants du sous-arbre de localisation enraciné en `root_id` (lui-même inclus) :
/// permet d'agréger la consommation de tous les compteurs d'un bâtiment, zones comprises.
pub fn location_subtree_ids(
    locations: &[LocationNode],
    root_id: &str,
) -> std::collections::HashSet<String> {
    let mut ids = std::collections::HashSet::new();
    ids.insert(root_id.to_string());
    let mut changed = true;
    while changed {
        changed = false;
        for loc in locations {
            if let Some(parent) = &loc.parent_id {
                if ids.contains(parent) && !ids.contains(&loc.id) {
                    ids.insert(loc.id.clone());
                    changed = true;
                }
            }
        }
    }
    ids
}

/// Agrège par usage les consommations déjà calculées par compteur (`consumption_by_meter`,
/// dans l'unité native de chaque compteur), en ne retenant que les compteurs rattachés au
/// sous-arbre de localisation `location_id` (toute la hiérarchie en dessous) — ou tous les
/// compteurs si `location_id` est `None`.
pub fn aggregate_by_usage(
    meters: &[EnergyMeter],
    locations: &[LocationNode],
    consumption_by_meter: &HashMap<String, f64>,
    location_id: Option<&str>,
) -> HashMap<String, f64> {
    let subtree = location_id.map(|id| location_subtree_ids(locations, id));
    let mut totals: HashMap<String, f64> = HashMap::new();
    for meter in meters {
        if let Some(subtree) = &subtree {
            match &meter.location_id {
                Some(loc_id) if subtree.contains(loc_id) => {}
                _ => continue,
            }
        }
        if let Some(value) = consumption_by_meter.get(&meter.id) {
            for usage_id in &meter.usage_ids {
                *totals.entry(usage_id.clone()).or_insert(0.0) += value;
            }
        }
    }
    totals
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::energy::model::MeterKind;

    fn meter(id: &str, usage_ids: &[&str], location_id: Option<&str>) -> EnergyMeter {
        EnergyMeter {
            id: id.to_string(),
            name: id.to_string(),
            description: String::new(),
            unit: "kWh".to_string(),
            usage_ids: usage_ids.iter().map(|id| id.to_string()).collect(),
            location_id: location_id.map(|s| s.to_string()),
            parent_meter_id: None,
            kind: MeterKind::Cumulative {
                context_path: format!("ctx.{}", id),
                unit_per_count: 1.0,
            },
            enabled: true,
            source: crate::energy::model::MeterSource::Context,
            sampling_interval_ms: 60_000,
            alert_rules: Vec::new(),
        }
    }

    fn location(id: &str, parent_id: Option<&str>) -> LocationNode {
        LocationNode {
            id: id.to_string(),
            name: id.to_string(),
            parent_id: parent_id.map(|s| s.to_string()),
            node_type: "Zone".to_string(),
        }
    }

    #[test]
    fn cumulative_consumption_simple_increase() {
        let samples = vec![(0, 100.0), (60_000_000, 110.0), (120_000_000, 125.0)];
        assert_eq!(cumulative_consumption(&samples, 1.0), 25.0);
    }

    #[test]
    fn cumulative_consumption_applies_unit_per_count() {
        let samples = vec![(0, 100.0), (60_000_000, 110.0)];
        assert_eq!(cumulative_consumption(&samples, 0.1), 1.0);
    }

    #[test]
    fn cumulative_consumption_handles_rollover() {
        // Le compteur monte à 100 puis repart de 0 (RAZ) et atteint 5.
        let samples = vec![(0, 95.0), (60_000_000, 100.0), (120_000_000, 5.0)];
        // 100-95 = 5, puis rollover : on ajoute 5 directement (pas de delta négatif)
        assert_eq!(cumulative_consumption(&samples, 1.0), 10.0);
    }

    #[test]
    fn cumulative_consumption_needs_at_least_two_points() {
        assert_eq!(cumulative_consumption(&[], 1.0), 0.0);
        assert_eq!(cumulative_consumption(&[(0, 10.0)], 1.0), 0.0);
    }

    #[test]
    fn power_integration_constant_power() {
        // 2 kW pendant 1h -> 2 kWh
        let samples = vec![(0, 2.0), (3_600_000_000, 2.0)];
        assert_eq!(power_integration(&samples), 2.0);
    }

    #[test]
    fn power_integration_trapezoid() {
        // Monte de 0 à 4 kW en 2h -> moyenne 2kW * 2h = 4 kWh
        let samples = vec![(0, 0.0), (7_200_000_000, 4.0)];
        assert_eq!(power_integration(&samples), 4.0);
    }

    #[test]
    fn remaining_to_count_uses_meter_identity_and_preserves_negative_values() {
        assert_eq!(
            remaining_to_count(1811.0, [("eclairage", 1120.0), ("cvc", 1120.0)]),
            -429.0
        );
        assert_eq!(
            remaining_to_count(100.0, [("counter.a", 60.0), ("counter.b", 45.0)]),
            -5.0
        );
        assert_eq!(
            remaining_to_count(100.0, [("child.a", 60.0), ("child.a", 60.0)]),
            40.0
        );
    }

    #[test]
    fn rate_per_hour_uses_observed_sample_duration() {
        let samples = [(0, 100.0), (600_000_000, 160.0)];
        let consumption = cumulative_consumption(&samples, 1.0);
        assert_eq!(rate_per_hour(&samples, consumption), Some(360.0));
        assert_eq!(rate_per_hour(&[(0, 10.0)], 0.0), None);
    }

    #[test]
    fn location_subtree_includes_descendants_only() {
        let locations = vec![
            location("site", None),
            location("batiment", Some("site")),
            location("zone", Some("batiment")),
            location("autre_site", None),
        ];
        let subtree = location_subtree_ids(&locations, "batiment");
        assert!(subtree.contains("batiment"));
        assert!(subtree.contains("zone"));
        assert!(!subtree.contains("site"));
        assert!(!subtree.contains("autre_site"));
    }

    #[test]
    fn aggregate_by_usage_groups_and_filters_by_location() {
        let locations = vec![
            location("batiment", None),
            location("zone", Some("batiment")),
        ];
        let meters = vec![
            meter("m1", &["chauffage"], Some("zone")),
            meter("m2", &["chauffage"], Some("batiment")),
            meter("m3", &["eclairage"], None),
        ];
        let mut consumption = HashMap::new();
        consumption.insert("m1".to_string(), 10.0);
        consumption.insert("m2".to_string(), 5.0);
        consumption.insert("m3".to_string(), 3.0);

        let totals = aggregate_by_usage(&meters, &locations, &consumption, Some("batiment"));
        assert_eq!(totals.get("chauffage"), Some(&15.0));
        assert_eq!(totals.get("eclairage"), None);

        let totals_all = aggregate_by_usage(&meters, &locations, &consumption, None);
        assert_eq!(totals_all.get("chauffage"), Some(&15.0));
        assert_eq!(totals_all.get("eclairage"), Some(&3.0));
    }

    #[test]
    fn aggregate_by_usage_assigns_meter_to_each_usage() {
        let meters = vec![meter("m1", &["chauffage", "ecs"], None)];
        let consumption = HashMap::from([("m1".to_string(), 12.0)]);

        let totals = aggregate_by_usage(&meters, &[], &consumption, None);

        assert_eq!(totals.get("chauffage"), Some(&12.0));
        assert_eq!(totals.get("ecs"), Some(&12.0));
    }
}
