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
//! Application d'un brouillon complet : validation avant écriture, contrôle de
//! concurrence optimiste et un seul redémarrage par connexion réellement modifiée.
use super::*;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
pub struct MappingBatch {
    pub baseline: Vec<MappingEntry>,
    pub mappings: Vec<MappingEntry>,
}

fn snapshot(points: &[MappingEntry]) -> HashMap<String, serde_json::Value> {
    points
        .iter()
        .map(|p| (p.id.clone(), serde_json::to_value(p).unwrap()))
        .collect()
}

#[derive(Serialize)]
pub struct ValidationReport {
    pub issues: Vec<super::validation::ValidationIssue>,
    pub unresolved_type_count: usize,
}

/// Aucun accès en écriture : valide aussi un brouillon sans modification.
pub async fn validate_mappings_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Json(payload): Json<MappingBatch>,
) -> Result<Json<ValidationReport>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let _write = configuration_write()?;
    let connections = load_connections();
    Ok(Json(ValidationReport {
        issues: super::validation::inspect(
            &payload.mappings,
            &connections,
            manager.registry(),
        ),
        unresolved_type_count: payload
            .mappings
            .iter()
            .filter(|point| point.io_type.is_none() && !connections.connections.iter().any(|connection|
                connection.id == point.connection_id
                    && acquisition::drivers::bacnet::schedule_link::mapped_object(connection, point).is_some()
            ))
            .count(),
    }))
}

pub enum BatchFailure {
    Message(StatusCode, String),
    Validation(Vec<super::validation::ValidationIssue>),
}
impl From<(StatusCode, String)> for BatchFailure {
    fn from((status, message): (StatusCode, String)) -> Self {
        Self::Message(status, message)
    }
}
impl axum::response::IntoResponse for BatchFailure {
    fn into_response(self) -> axum::response::Response {
        match self {
            Self::Message(status, message) => (status, message).into_response(),
            Self::Validation(issues) => (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "issues": issues })),
            )
                .into_response(),
        }
    }
}

pub async fn apply_mappings_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Json(payload): Json<MappingBatch>,
) -> Result<Json<Vec<MappingEntry>>, BatchFailure> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let _write = configuration_write()?;
    // L'absence est autorisée ; un JSON illisible ne doit jamais être remplacé
    // silencieusement par un lot construit sur une configuration vide.
    let mut current = match std::fs::read_to_string(mappings_path()) {
        Ok(content) => serde_json::from_str::<acquisition::config::AcquisitionMappings>(&content)
            .map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Configuration des mappings illisible : {e}"),
            )
        })?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
        Err(e) => return Err(save_err(e).into()),
    };
    let connections = load_connections();
    current.import_legacy_links(&connections);
    let before = snapshot(&current.mappings);
    if before != snapshot(&payload.baseline) {
        return Err((StatusCode::CONFLICT, "Les mappings ont changé. Rechargez la configuration avant de réappliquer votre brouillon.".into()).into());
    }
    let issues = super::validation::inspect(&payload.mappings, &connections, manager.registry());
    if !issues.is_empty() {
        return Err(BatchFailure::Validation(issues));
    }
    let affected = changed_connections(&current.mappings, &payload.mappings);
    if affected.is_empty() {
        return Ok(Json(current.mappings));
    }
    let updated = acquisition::config::AcquisitionMappings {
        mappings: payload.mappings,
        ..current
    };
    // Le remplacement atomique évite de laisser un JSON partiel après une panne.
    let path = mappings_path();
    let temporary = format!("{}.{}.tmp", path, uuid::Uuid::new_v4());
    updated.save(&temporary).map_err(save_err)?;
    if let Err(error) = std::fs::rename(&temporary, &path) {
        let _ = std::fs::remove_file(&temporary);
        return Err(save_err(error).into());
    }
    for id in affected {
        restart_connection_if_known(&manager, &connections, &updated.mappings, &id);
    }
    Ok(Json(updated.mappings))
}

fn changed_connections(current: &[MappingEntry], points: &[MappingEntry]) -> HashSet<String> {
    let before = snapshot(current);
    let after = snapshot(points);
    current
        .iter()
        .chain(points)
        .filter(|p| before.get(&p.id) != after.get(&p.id))
        .map(|p| p.connection_id.clone())
        .collect()
}

#[cfg(test)]
fn validate_changes(
    current: &[MappingEntry],
    points: &[MappingEntry],
    connections: &acquisition::config::AcquisitionConnections,
    registry: &acquisition::registry::DriverRegistry,
) -> Result<HashSet<String>, (StatusCode, String)> {
    let issues = super::validation::inspect(points, connections, registry);
    if let Some(issue) = issues.first() {
        return Err((StatusCode::BAD_REQUEST, issue.message.clone()));
    }
    Ok(changed_connections(current, points))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn point(id: &str, connection: &str) -> MappingEntry {
        serde_json::from_value(serde_json::json!({
            "id": id, "connection_id": connection, "context_path": "sensors.value",
            "address": "ns=2;i=42", "direction": "read"
        }))
        .unwrap()
    }
    fn setup() -> (
        acquisition::config::AcquisitionConnections,
        acquisition::registry::DriverRegistry,
    ) {
        let connections = serde_json::from_value(serde_json::json!({"connections":[
            {"id":"ua", "name":"UA", "protocol":"opcua", "enabled":true,
             "config":{"endpoint":"opc.tcp://localhost:4840"}}
        ]}))
        .unwrap();
        let mut registry = acquisition::registry::DriverRegistry::new();
        registry.register(Box::new(acquisition::drivers::opcua::OpcuaDriverFactory));
        (connections, registry)
    }
    #[test]
    fn batches_restart_each_changed_connection_once() {
        let (connections, registry) = setup();
        let points = vec![point("a", "ua"), point("b", "ua")];
        let affected = validate_changes(&[], &points, &connections, &registry).unwrap();
        assert_eq!(affected.len(), 1);
        assert!(affected.contains("ua"));
        assert!(validate_changes(&points, &points, &connections, &registry)
            .unwrap()
            .is_empty());
        assert!(validate_changes(&points, &[], &connections, &registry)
            .unwrap()
            .contains("ua"));
    }
    #[test]
    fn invalid_points_reject_the_whole_batch() {
        let (connections, registry) = setup();
        let good = point("a", "ua");
        let mut bad = point("b", "missing");
        assert!(
            validate_changes(&[], &[good.clone(), bad.clone()], &connections, &registry).is_err()
        );
        bad.connection_id = "ua".into();
        bad.address = "invalid".into();
        assert!(
            validate_changes(&[], &[good.clone(), bad.clone()], &connections, &registry).is_err()
        );
        assert!(validate_changes(&[], &[good.clone(), good], &connections, &registry).is_err());
    }
    #[test]
    fn moving_a_point_includes_its_previous_connection() {
        let (connections, registry) = setup();
        let old = point("a", "old");
        let new = point("a", "ua");
        let affected = validate_changes(&[old], &[new], &connections, &registry).unwrap();
        assert!(affected.contains("old"));
        assert!(affected.contains("ua"));
    }
    #[test]
    fn modbus_checks_frame_coverage_before_apply() {
        let connections = serde_json::from_value(serde_json::json!({"connections":[
            {"id":"plc", "name":"PLC", "protocol":"modbus_tcp", "enabled":true,
             "config":{"host":"localhost", "unit_id":1, "read_frames":[
                 {"function":"holding_registers", "start":0, "quantity":10, "poll_ms":500}
             ]}}
        ]}))
        .unwrap();
        let mut registry = acquisition::registry::DriverRegistry::new();
        registry.register(Box::new(acquisition::drivers::modbus::ModbusDriverFactory));
        let mut p = point("a", "plc");
        p.address = "HR9:INT16".into();
        assert!(validate_changes(&[], &[p.clone()], &connections, &registry).is_ok());
        p.address = "HR9:FLOAT32".into();
        assert!(validate_changes(&[], &[p.clone()], &connections, &registry).is_err());
        p.address = "HR1:INT16".into();
        p.direction = acquisition::model::MappingDirection::Write;
        assert!(validate_changes(&[], &[p], &connections, &registry).is_err());
    }
    #[test]
    fn validation_reports_all_points_and_fields_including_unchanged_points() {
        let (connections, registry) = setup();
        let mut first = point("a", "ua");
        first.context_path = "".into();
        first.address = "invalid".into();
        first.deadband = -1.0;
        let second = point("b", "missing");
        let issues =
            super::super::validation::inspect(&[first.clone(), second], &connections, &registry);
        assert_eq!(issues.len(), 4);
        assert!(issues.iter().any(|e| e.id == "a" && e.field == "address"));
        assert!(issues
            .iter()
            .any(|e| e.id == "b" && e.field == "connection_id"));
        assert!(validate_changes(&[first.clone()], &[first], &connections, &registry).is_err());
    }
}
