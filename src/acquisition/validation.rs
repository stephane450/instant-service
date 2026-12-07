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
//! Validation hors ligne commune à l'aperçu et à l'application. Tous les points
//! sont contrôlés, sans toucher aux fichiers ni établir de connexion réseau.
use crate::acquisition::{self, MappingEntry};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, Serialize)]
pub struct ValidationIssue {
    pub id: String,
    pub context_path: String,
    pub field: &'static str,
    pub code: &'static str,
    pub message: String,
}

pub fn inspect(
    points: &[MappingEntry],
    connections: &acquisition::config::AcquisitionConnections,
    registry: &acquisition::registry::DriverRegistry,
) -> Vec<ValidationIssue> {
    let mut issues = Vec::new();
    let mut ids = HashSet::new();
    let by_id: HashMap<_, _> = connections.connections.iter().map(|c| (&c.id, c)).collect();
    let mut drivers = HashMap::new();
    let mut schedule_targets = HashSet::new();
    let mut schedule_addresses = HashSet::new();
    for point in points {
        let mut issue = |field, code, message: String| {
            issues.push(ValidationIssue {
                id: point.id.clone(),
                context_path: point.context_path.clone(),
                field,
                code,
                message,
            })
        };
        if point.id.trim().is_empty() || !ids.insert(&point.id) {
            issue("id", "invalid_id", "Identifiant vide ou dupliqué".into());
        }
        if point.context_path.trim().is_empty() {
            issue("context_path", "required", "Chemin contexte requis".into());
        }
        if !point.deadband.is_finite() || point.deadband < 0.0 {
            issue(
                "deadband",
                "invalid_deadband",
                "Deadband positif ou nul requis".into(),
            );
        }
        if let Some(s) = &point.scaling {
            if s.enabled
                && (![s.raw_min, s.raw_max, s.eng_min, s.eng_max]
                    .iter()
                    .all(|v| v.is_finite())
                    || s.raw_min == s.raw_max
                    || s.eng_min == s.eng_max)
            {
                issue(
                    "scaling",
                    "invalid_scaling",
                    "Bornes de mise à l'échelle invalides".into(),
                );
            }
        }
        let Some(connection) = by_id.get(&point.connection_id) else {
            issue(
                "connection_id",
                "unknown_connection",
                "Connexion introuvable".into(),
            );
            continue;
        };
        if let Err(error) = acquisition::model::validate_connection_id(&connection.id) {
            issue("connection_id", "invalid_connection", error.into());
            continue;
        }
        let driver = drivers.entry(connection.id.clone()).or_insert_with(|| {
            registry
                .get(&connection.protocol)
                .ok_or_else(|| "Protocole inconnu".to_string())
                .and_then(|factory| {
                    factory
                        .build(connection.config.clone())
                        .map_err(|e| e.to_string())
                })
        });
        match driver {
            Err(error) => issue("connection_id", "invalid_connection", error.clone()),
            Ok(driver) => {
                if point.address.trim().is_empty() {
                    issue("address", "required", "Adresse requise".into());
                } else if let Err(error) = driver.validate_mapping(point) {
                    issue("address", "invalid_address", error.to_string());
                } else if let Some(object) =
                    acquisition::drivers::bacnet::schedule_link::mapped_object(connection, point)
                {
                    if !schedule_targets.insert(&point.context_path) {
                        issue("context_path", "duplicate_schedule_target", "Ce StateScheduler est déjà lié à un Schedule BACnet".into());
                    }
                    if !schedule_addresses.insert((&point.connection_id, object.raw())) {
                        issue("address", "duplicate_schedule_address", "Ce Schedule BACnet est déjà lié".into());
                    }
                }
            }
        }
    }
    issues
}
