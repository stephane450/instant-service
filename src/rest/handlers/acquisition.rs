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
//! Handlers REST du module acquisition terrain : catalogue des protocoles
//! disponibles (schéma de config + aide d'adresse), CRUD des connexions/mappings
//! (persistés dans acquisition_connections.json/acquisition_mappings.json), et
//! validation d'une adresse textuelle. Les routes CRUD restent immédiates ; la
//! route /mappings/apply applique le brouillon en une fois (voir le module batch).

pub(super) mod assistance;
pub use assistance::prepare_assistance_handler;
mod batch;
pub use batch::{apply_mappings_handler, validate_mappings_handler};

// Sérialise les lectures-modifications-écritures, y compris avec les anciennes routes.
static CONFIG_WRITE: crate::lock::Mutex<()> = crate::lock::Mutex::new(());

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::{Deserialize, Serialize};

use crate::acquisition::{self, AcquisitionManager, ConnectionConfig, MappingEntry};
use crate::rest::auth_guard::AuthUser;
use acquisition::{changes::restart_connection_if_known, service::ErrorKind, validation};

pub(crate) fn service_error(
    (kind, message): acquisition::service::ServiceError,
) -> (StatusCode, String) {
    let status = match kind {
        ErrorKind::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
        ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        ErrorKind::Conflict => StatusCode::CONFLICT,
        ErrorKind::Forbidden => StatusCode::FORBIDDEN,
        ErrorKind::BadRequest => StatusCode::BAD_REQUEST,
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::Busy => StatusCode::TOO_MANY_REQUESTS,
        ErrorKind::Timeout => StatusCode::GATEWAY_TIMEOUT,
    };
    (status, message)
}

fn configuration_write() -> Result<crate::lock::MutexGuard<'static, ()>, (StatusCode, String)> {
    acquisition::changes::configuration_write().map_err(service_error)
}

fn connections_path() -> String {
    acquisition::config::AcquisitionConnections::path()
}

fn mappings_path() -> String {
    acquisition::config::AcquisitionMappings::path()
}

fn load_connections() -> acquisition::config::AcquisitionConnections {
    acquisition::config::AcquisitionConnections::load_or_default(&connections_path())
}

fn load_mappings() -> acquisition::config::AcquisitionMappings {
    acquisition::config::AcquisitionMappings::load_project(&load_connections()).unwrap_or_default()
}

fn save_err(e: std::io::Error) -> (StatusCode, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        format!("Erreur de sauvegarde: {}", e),
    )
}

#[derive(Debug, Serialize)]
pub struct AddressHelpDto {
    pub placeholder: String,
    pub example: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct ProtocolInfo {
    pub protocol_id: String,
    pub connection_config_schema: serde_json::Value,
    pub address_help: AddressHelpDto,
    pub assistance: Vec<acquisition::assistance::AssistanceCapability>,
}

/// Catalogue des protocoles enregistrés, pour générer dynamiquement le formulaire
/// de connexion côté éditeur (aucun code spécifique à un protocole côté UI).
pub async fn list_protocols_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
) -> Result<Json<Vec<ProtocolInfo>>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    let registry = manager.registry();
    let infos = registry
        .protocol_ids()
        .into_iter()
        .filter_map(|id| {
            registry.get(id).map(|factory| {
                let help = factory.address_help();
                ProtocolInfo {
                    protocol_id: id.to_string(),
                    assistance: factory.assistance_capabilities(),
                    connection_config_schema: factory.connection_config_schema(),
                    address_help: AddressHelpDto {
                        placeholder: help.placeholder,
                        example: help.example,
                        description: help.description,
                    },
                }
            })
        })
        .collect();
    Ok(Json(infos))
}

#[derive(Debug, Deserialize)]
pub struct ValidateAddressRequest {
    pub protocol: String,
    #[serde(default)]
    pub config: serde_json::Value,
    pub address: String,
}

#[derive(Debug, Serialize)]
pub struct ValidateAddressResponse {
    pub valid: bool,
    pub error: Option<String>,
}

/// Valide la syntaxe d'une adresse pour un protocole/config donnés, sans qu'une
/// connexion soit encore enregistrée (utile pendant la saisie dans le formulaire).
pub async fn validate_address_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Json(payload): Json<ValidateAddressRequest>,
) -> Result<Json<ValidateAddressResponse>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    let Some(factory) = manager.registry().get(&payload.protocol) else {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Protocole inconnu: '{}'", payload.protocol),
        ));
    };
    let driver = factory
        .build(payload.config)
        .map_err(|e| (StatusCode::BAD_REQUEST, e.0))?;
    match driver.validate_address(&payload.address) {
        Ok(()) => Ok(Json(ValidateAddressResponse {
            valid: true,
            error: None,
        })),
        Err(e) => Ok(Json(ValidateAddressResponse {
            valid: false,
            error: Some(e.0),
        })),
    }
}

// ─── Connexions ─────────────────────────────────────────────────────────────────

pub async fn list_connections_handler(
    auth: AuthUser,
) -> Result<Json<Vec<ConnectionConfig>>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    Ok(Json(load_connections().connections))
}

pub async fn create_connection_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Json(payload): Json<ConnectionConfig>,
) -> Result<Json<ConnectionConfig>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_connections")?;
    let _write = configuration_write()?;
    acquisition::model::validate_connection_id(&payload.id)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_owned()))?;
    let mut connections = load_connections();
    if connections.connections.iter().any(|c| c.id == payload.id) {
        return Err((
            StatusCode::CONFLICT,
            format!("La connexion '{}' existe déjà", payload.id),
        ));
    }
    connections.connections.push(payload.clone());
    connections.save(&connections_path()).map_err(save_err)?;

    let mappings_for_connection = load_mappings()
        .mappings
        .into_iter()
        .filter(|m| m.connection_id == payload.id)
        .collect();
    manager.start_connection(payload.clone(), mappings_for_connection);
    Ok(Json(payload))
}

pub async fn update_connection_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Path(id): Path<String>,
    Json(mut payload): Json<ConnectionConfig>,
) -> Result<Json<ConnectionConfig>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_connections")?;
    let _write = configuration_write()?;
    payload.id = id.clone();
    acquisition::model::validate_connection_id(&payload.id)
        .map_err(|error| (StatusCode::BAD_REQUEST, error.to_owned()))?;

    let mut connections = load_connections();
    if connections.connections.iter().any(|connection| {
        connection.id == id && acquisition::drivers::bacnet::schedule_link::legacy_mapping(connection).is_some()
    }) {
        acquisition::config::AcquisitionMappings::migrate_project(&connections)
            .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
    }
    let existing = connections
        .connections
        .iter_mut()
        .find(|c| c.id == id)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Connexion '{}' introuvable", id),
            )
        })?;
    *existing = payload.clone();
    connections.save(&connections_path()).map_err(save_err)?;

    let mappings_for_connection = load_mappings()
        .mappings
        .into_iter()
        .filter(|m| m.connection_id == id)
        .collect();
    manager.start_connection(payload.clone(), mappings_for_connection);
    Ok(Json(payload))
}

pub async fn delete_connection_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_connections")?;
    let _write = configuration_write()?;

    let mut connections = load_connections();
    let before = connections.connections.len();
    connections.connections.retain(|c| c.id != id);
    if connections.connections.len() == before {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Connexion '{}' introuvable", id),
        ));
    }
    connections.save(&connections_path()).map_err(save_err)?;

    manager.remove_connection(&id);
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Mappings ────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct MappingsQuery {
    pub connection_id: Option<String>,
}

pub async fn list_mappings_handler(
    auth: AuthUser,
    Query(query): Query<MappingsQuery>,
) -> Result<Json<Vec<MappingEntry>>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    let mappings = load_mappings().mappings;
    let filtered = match query.connection_id {
        Some(id) => mappings
            .into_iter()
            .filter(|m| m.connection_id == id)
            .collect(),
        None => mappings,
    };
    Ok(Json(filtered))
}

pub async fn runtime_status_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
) -> Result<Json<Vec<acquisition::runtime::MappingStatus>>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    Ok(Json(manager.runtime_status()))
}

pub async fn connection_status_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
) -> Result<Json<Vec<acquisition::runtime::ConnectionStatus>>, (StatusCode, String)> {
    auth.require_builtin("acquisition.view")?;
    Ok(Json(manager.connection_status()))
}

pub async fn create_mapping_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    // A missing IO declaration is resolved later by the running driver.
    Json(mut payload): Json<MappingEntry>,
) -> Result<Json<MappingEntry>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let _write = configuration_write()?;
    payload.id = uuid::Uuid::new_v4().to_string();

    let connections = load_connections();
    if connections
        .connections
        .iter()
        .all(|c| c.id != payload.connection_id)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Connexion '{}' introuvable", payload.connection_id),
        ));
    }

    let mut mappings = load_mappings();
    mappings.mappings.push(payload.clone());
    mappings.save(&mappings_path()).map_err(save_err)?;

    restart_connection_if_known(
        &manager,
        &connections,
        &mappings.mappings,
        &payload.connection_id,
    );
    Ok(Json(payload))
}

pub async fn update_mapping_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Path(id): Path<String>,
    Json(mut payload): Json<MappingEntry>,
) -> Result<Json<MappingEntry>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let _write = configuration_write()?;
    payload.id = id.clone();

    let mut mappings = load_mappings();
    let index = mappings
        .mappings
        .iter()
        .position(|m| m.id == id)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Mapping '{}' introuvable", id),
            )
        })?;
    let old_connection_id = mappings.mappings[index].connection_id.clone();
    mappings.mappings[index] = payload.clone();
    mappings.save(&mappings_path()).map_err(save_err)?;

    let connections = load_connections();
    let mut affected_connections = vec![old_connection_id, payload.connection_id.clone()];
    affected_connections.dedup();
    for connection_id in affected_connections {
        restart_connection_if_known(&manager, &connections, &mappings.mappings, &connection_id);
    }
    Ok(Json(payload))
}

pub async fn delete_mapping_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let _write = configuration_write()?;

    let mut mappings = load_mappings();
    let position = mappings
        .mappings
        .iter()
        .position(|m| m.id == id)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Mapping '{}' introuvable", id),
            )
        })?;
    let connection_id = mappings.mappings[position].connection_id.clone();
    mappings.mappings.remove(position);
    mappings.save(&mappings_path()).map_err(save_err)?;

    let connections = load_connections();
    restart_connection_if_known(&manager, &connections, &mappings.mappings, &connection_id);
    Ok(Json(serde_json::json!({"success": true})))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::extract::FromRequest;
    use axum::http::Request;

    #[tokio::test]
    async fn mapping_json_extractor_accepts_unresolved_io_type() {
        let mut payload = serde_json::json!({
            "connection_id": "plc",
            "address": "HR100:FLOAT32",
            "context_path": "sensors.temperature",
            "direction": "read"
        });
        for io_type in [None, Some("invalid"), Some("float")] {
            if let Some(io_type) = io_type {
                payload["io_type"] = serde_json::json!(io_type);
            }
            let request = Request::builder()
                .header("content-type", "application/json")
                .body(Body::from(payload.to_string()))
                .unwrap();
            let result = Json::<MappingEntry>::from_request(request, &()).await;
            if io_type != Some("invalid") {
                let Json(mapping) = result.unwrap();
                let expected = io_type.map(|_| acquisition::IoType::Float);
                assert_eq!(mapping.io_type, expected);
                let dir = tempfile::tempdir().unwrap();
                let path = dir.path().join("mappings.json");
                let path = path.to_str().unwrap();
                acquisition::config::AcquisitionMappings {
                    mappings: vec![mapping],
                    ..Default::default()
                }
                .save(path)
                .unwrap();
                let saved = acquisition::config::AcquisitionMappings::load(path).unwrap();
                assert_eq!(saved.mappings[0].io_type, expected);
            } else {
                assert_eq!(
                    result.unwrap_err().status(),
                    StatusCode::UNPROCESSABLE_ENTITY
                );
            }
        }
    }
}
