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
//! Validation des références et du graphe après fusion des lignes importées
//! avec les compteurs conservés dans le projet.
use super::{Diagnostic, Plan};
use crate::energy::{
    config::{
        validation::{period_issue, MeterReferences},
        EnergyLocations, EnergyUsages,
    },
    MeterKind,
};
use std::collections::{HashMap, HashSet};

pub(super) fn validate(
    plan: &mut Plan,
    imported: &HashMap<String, usize>,
    usages: &EnergyUsages,
    locations: &EnergyLocations,
) {
    let references = MeterReferences::new(usages, locations, &plan.meters);
    let mut names = HashMap::new();
    for meter in &plan.meters {
        *names.entry(meter.name.as_str()).or_insert(0usize) += 1;
    }
    for meter in &plan.meters {
        let Some(&line) = imported.get(&meter.id) else {
            continue;
        };
        let start = plan.diagnostics.len();
        if let MeterKind::Power { input_unit, .. } = &meter.kind {
            if let Some(warning) = crate::energy::units::conversion_warning(input_unit, &meter.unit)
            {
                plan.diagnostics.push(Diagnostic::warning(
                    line,
                    "input_unit",
                    "UNIT_CONVERSION_WARNING",
                    warning,
                ));
            }
        }
        if period_issue(meter).is_some() {
            plan.diagnostics.push(Diagnostic::error(
                line,
                "timezone",
                "PERIOD_SOURCE_INVALID",
                "Fuseau valide et source questdb requis pour les consommations par période",
            ));
        }
        if let Err(error) = meter.integration_factor() {
            plan.diagnostics.push(Diagnostic::error(
                line,
                "input_unit",
                "UNIT_CONVERSION_INVALID",
                error,
            ));
        }
        for usage in &meter.usage_ids {
            if !references.has_usage(usage) || usage.contains('|') {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "usage_ids",
                    "REFERENCE_UNKNOWN",
                    format!("Usage inconnu ou non représentable : {usage}"),
                ));
            }
        }
        if let Some(location) = &meter.location_id {
            if !references.has_location(location) {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "location_id",
                    "REFERENCE_UNKNOWN",
                    format!("Localisation inconnue : {location}"),
                ));
            }
        }
        if let Some(parent) = &meter.parent_meter_id {
            if parent == &meter.id {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "parent_meter_id",
                    "PARENT_SELF",
                    "Un compteur ne peut pas être son propre parent",
                ));
            } else if !references.meters.contains_key(parent.as_str()) {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "parent_meter_id",
                    "REFERENCE_UNKNOWN",
                    format!("Parent inconnu : {parent}"),
                ));
            }
        }
        let mut rule_ids = HashSet::new();
        for rule in &meter.alert_rules {
            if !rule_ids.insert(&rule.id) {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "alert_rules_json",
                    "ALERT_RULE_INVALID",
                    format!("Identifiant de règle répété : {}", rule.id),
                ));
            }
            if let Err(error) = crate::energy::alerts::rules::validate(meter, rule) {
                plan.diagnostics.push(Diagnostic::error(
                    line,
                    "alert_rules_json",
                    "ALERT_RULE_INVALID",
                    format!("{} : {error}", rule.name),
                ));
            }
        }
        if matches!(meter.kind, MeterKind::Estimated { .. }) {
            plan.diagnostics.push(Diagnostic::warning(
                line,
                "kind",
                "ESTIMATED_LIMITATION",
                "Compteur estimé : calculs KPI et fenêtres d'alerte non pris en charge",
            ));
        }
        if names.get(meter.name.as_str()).copied().unwrap_or(0) > 1 {
            plan.diagnostics.push(Diagnostic::warning(
                line,
                "name",
                "NAME_DUPLICATE",
                "Ce nom est partagé par un autre compteur",
            ));
        }
        for d in &mut plan.diagnostics[start..] {
            d.meter_id = Some(meter.id.clone());
        }
    }
    // Le parcours itératif des parents évite la récursion sur les arbres profonds.
    // Chaque nœud est terminé une seule fois ; les compteurs non importés
    // participent également à la détection des cycles.
    let mut complete = HashSet::new();
    for meter in &plan.meters {
        let mut path = Vec::new();
        let mut positions = HashMap::new();
        let mut cursor = Some(meter.id.as_str());
        while let Some(id) = cursor {
            if complete.contains(id) {
                break;
            }
            if let Some(&position) = positions.get(id) {
                let mut cycle = path[position..].to_vec();
                cycle.push(id);
                let line = cycle
                    .iter()
                    .find_map(|id| imported.get(*id))
                    .copied()
                    .unwrap_or(0);
                if cycle.len() > 2 || !imported.contains_key(id) {
                    plan.diagnostics.push(Diagnostic::error(
                        line,
                        "parent_meter_id",
                        "PARENT_CYCLE",
                        format!("Filiation circulaire : {}", cycle.join(" → ")),
                    ));
                }
                break;
            }
            positions.insert(id, path.len());
            path.push(id);
            cursor = references.parent(id);
        }
        complete.extend(path);
    }
}
