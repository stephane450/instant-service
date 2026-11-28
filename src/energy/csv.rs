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
//! CSV Energy v1 : analyse et préparation sans effets de bord.
//! Le transport HTTP et la persistance restent dans des modules distincts.
pub mod export;
mod fields;
pub mod store;
pub mod table;
#[cfg(test)]
mod tests;
mod validation;

use crate::energy::{
    config::{EnergyLocations, EnergyMeters, EnergyUsages},
    EnergyMeter,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub const COLUMNS: &[&str] = &[
    "id",
    "name",
    "description",
    "parent_meter_id",
    "usage_ids",
    "location_id",
    "kind",
    "unit",
    "input_unit",
    "integration_factor",
    "source",
    "context_path",
    "unit_per_count",
    "formula",
    "enabled",
    "sampling_interval_ms",
    "alert_rules_json",
    "period",
    "timezone",
];

/// Diagnostic localisé : code stable, gravité et message destiné au rapport d’import.
#[derive(Debug, Serialize)]
pub struct Diagnostic {
    pub level: &'static str,
    pub code: &'static str,
    pub line: usize,
    pub column: String,
    pub meter_id: Option<String>,
    pub message: String,
}
impl Diagnostic {
    pub fn error(
        line: usize,
        column: &str,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            level: "error",
            code,
            line,
            column: column.into(),
            meter_id: None,
            message: message.into(),
        }
    }
    pub fn warning(
        line: usize,
        column: &str,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            level: "warning",
            ..Self::error(line, column, code, message)
        }
    }
}

/// État avant/après d’une ligne importée, présenté avant toute sauvegarde.
#[derive(Serialize)]
pub struct Change {
    pub line: usize,
    pub action: &'static str,
    pub before: Option<EnergyMeter>,
    pub after: EnergyMeter,
}
/// Résultat complet de préparation ; les compteurs finaux restent internes au serveur.
#[derive(Default, Serialize)]
pub struct Plan {
    pub diagnostics: Vec<Diagnostic>,
    pub changes: Vec<Change>,
    pub proposed_usages: Vec<crate::energy::model::EnergyUsage>,
    #[serde(skip)]
    pub new_usages: Vec<crate::energy::model::EnergyUsage>,
    #[serde(skip)]
    pub meters: Vec<EnergyMeter>,
}
impl Plan {
    pub fn valid(&self) -> bool {
        !self.diagnostics.iter().any(|d| d.level == "error")
    }
}

/// Les identifiants dérivés du contenu restent stables entre aperçu et application.
/// Aucun brouillon n’est enregistré. La révision change après une création réussie.
pub fn generated_id(seed: &str, key: &str) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(format!("{seed}\0{key}"));
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&digest[..16]);
    uuid::Uuid::from_bytes(bytes).to_string()
}

/// Prépare un import sans modifier les fichiers ni les données reçues.
/// Les références sont vérifiées après fusion, indépendamment de l’ordre des lignes.
pub fn prepare(
    text: &str,
    revision: &str,
    current: &EnergyMeters,
    usages: &EnergyUsages,
    locations: &EnergyLocations,
) -> Plan {
    prepare_with_usage_creation(text, revision, current, usages, locations, false)
}

pub fn prepare_with_usage_creation(
    text: &str,
    revision: &str,
    current: &EnergyMeters,
    usages: &EnergyUsages,
    locations: &EnergyLocations,
    create_usages: bool,
) -> Plan {
    let mut plan = Plan {
        meters: current.meters.clone(),
        ..Plan::default()
    };
    let records = match table::parse(text) {
        Ok(r) => r,
        Err(e) => {
            plan.diagnostics.push(e);
            return plan;
        }
    };
    let Some(header) = records.first() else {
        plan.diagnostics.push(Diagnostic::error(
            1,
            "",
            "IMPORT_EMPTY",
            "Aucun compteur à importer",
        ));
        return plan;
    };
    let headers: Vec<_> = header.cells.iter().map(|s| s.trim()).collect();
    let mut seen = HashSet::new();
    for h in &headers {
        if !COLUMNS.contains(h) && *h != "usage_names" && *h != "location_name" {
            plan.diagnostics.push(Diagnostic::error(
                header.line,
                h,
                "HEADER_UNKNOWN",
                "Colonne inconnue ou vide",
            ));
        }
        if !seen.insert(*h) {
            plan.diagnostics.push(Diagnostic::error(
                header.line,
                h,
                "HEADER_DUPLICATE",
                "Colonne répétée",
            ));
        }
    }
    if !plan.valid() {
        return plan;
    }
    if records.len() == 1 {
        plan.diagnostics.push(Diagnostic::error(
            header.line,
            "",
            "IMPORT_EMPTY",
            "Aucun compteur à importer",
        ));
    }
    let mut resolved_usages = usages.clone();
    if let Some(column) = headers.iter().position(|h| *h == "usage_names") {
        let ids_column = headers.iter().position(|h| *h == "usage_ids");
        for record in records
            .iter()
            .skip(1)
            .filter(|r| r.cells.len() == headers.len())
        {
            if ids_column.is_some_and(|i| !record.cells[i].trim().is_empty()) {
                continue;
            }
            for name in record.cells[column]
                .split('|')
                .map(str::trim)
                .filter(|n| !n.is_empty())
            {
                if usages.usages.iter().any(|u| u.name.trim() == name)
                    || plan.proposed_usages.iter().any(|u| u.name == name)
                {
                    continue;
                }
                let mut id = generated_id(revision, &format!("usage:{name}"));
                while resolved_usages.usages.iter().any(|u| u.id == id) {
                    id = generated_id(&id, name);
                }
                let usage = crate::energy::model::EnergyUsage {
                    id,
                    name: name.into(),
                    color: Some("#667eea".into()),
                };
                plan.proposed_usages.push(usage.clone());
                if create_usages {
                    resolved_usages.usages.push(usage.clone());
                    plan.new_usages.push(usage);
                }
            }
        }
    }
    let usages = &resolved_usages;
    let index: HashMap<_, _> = current
        .meters
        .iter()
        .enumerate()
        .map(|(i, m)| (m.id.clone(), i))
        .collect();
    let seed = format!("{revision}\0{text}");
    let mut ids = HashSet::new();
    let mut imported = HashMap::new();
    for record in records.iter().skip(1) {
        if record.cells.len() != headers.len() {
            plan.diagnostics.push(Diagnostic::error(
                record.line,
                "",
                "CSV_COLUMN_COUNT",
                format!(
                    "{} cellules attendues, {} reçues",
                    headers.len(),
                    record.cells.len()
                ),
            ));
            continue;
        }
        let values: HashMap<_, _> = headers
            .iter()
            .copied()
            .zip(record.cells.iter().map(|s| s.trim()))
            .collect();
        let raw_id = values.get("id").copied().unwrap_or("");
        let id = if raw_id.is_empty() {
            plan.diagnostics.push(Diagnostic::warning(
                record.line,
                "id",
                "GENERATED_IDS",
                "Identifiant prévu pour la création : rien n’est enregistré avant l’application de l’import. Réimporter ce fichier créera un autre compteur",
            ));
            generated_id(&seed, &record.line.to_string())
        } else {
            raw_id.to_string()
        };
        if !ids.insert(id.clone()) {
            plan.diagnostics.push(Diagnostic::error(
                record.line,
                "id",
                "ID_DUPLICATE",
                format!("Identifiant répété : {id}"),
            ));
            continue;
        }
        let before = index.get(&id).map(|&i| &current.meters[i]);
        let start = plan.diagnostics.len();
        if let Some(meter) = fields::merge(
            &values,
            &id,
            before,
            usages,
            locations,
            record.line,
            &seed,
            &mut plan.diagnostics,
        ) {
            imported.insert(id.clone(), record.line);
            let action = match before {
                None => "created",
                Some(old)
                    if serde_json::to_value(old).ok() == serde_json::to_value(&meter).ok() =>
                {
                    "unchanged"
                }
                _ => "updated",
            };
            if let Some(&i) = index.get(&id) {
                plan.meters[i] = meter.clone();
            } else {
                plan.meters.push(meter.clone());
            }
            plan.changes.push(Change {
                line: record.line,
                action,
                before: before.cloned(),
                after: meter,
            });
        }
        for diagnostic in &mut plan.diagnostics[start..] {
            diagnostic.meter_id = Some(id.clone());
        }
    }
    validation::validate(&mut plan, &imported, usages, locations);
    plan
}
