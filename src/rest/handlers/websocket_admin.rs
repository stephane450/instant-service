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
//! Endpoints admin pour le monitoring WebSocket

use crate::rest::auth_guard::AuthUser;
use crate::rest::websocket::metrics::{ClientMetrics, MetricsSnapshot};
use crate::rest::websocket::WebSocketState;
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};

type AuthResult<T> = Result<Json<T>, (StatusCode, String)>;

/// Lecture du monitoring : "admin.view" ou "admin.manage_websocket"
fn require_websocket_read(auth: &AuthUser) -> Result<(), (StatusCode, String)> {
    auth.require_password_changed()?;
    if auth.has_builtin("admin.view") || auth.has_builtin("admin.manage_websocket") {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'admin.view' ou 'admin.manage_websocket'".to_string(),
        ))
    }
}

/// Configuration du système WebSocket
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebSocketConfig {
    pub heartbeat_interval_sec: u64,
    pub event_buffer_size: usize,
    pub max_connections: usize,
    pub debug_mode: bool,
}

impl Default for WebSocketConfig {
    fn default() -> Self {
        Self {
            heartbeat_interval_sec: 5,
            event_buffer_size: 1000,
            max_connections: 100,
            debug_mode: false,
        }
    }
}

/// Paramètres pour les actions admin
#[derive(Debug, Deserialize)]
pub struct AdminAction {
    pub action: String,
    #[serde(default)]
    pub client_id: Option<String>,
}

/// Résultat d'une action admin
#[derive(Debug, Serialize)]
pub struct AdminActionResult {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// Handler: Récupère les métriques temps réel
pub async fn get_metrics_handler(
    auth: AuthUser,
    State(ws_state): State<WebSocketState>,
) -> AuthResult<MetricsSnapshot> {
    require_websocket_read(&auth)?;
    let snapshot = ws_state.metrics.snapshot();
    Ok(Json(snapshot))
}

/// Handler: Récupère la liste des clients connectés
pub async fn get_clients_handler(
    auth: AuthUser,
    State(ws_state): State<WebSocketState>,
) -> AuthResult<Vec<ClientMetrics>> {
    require_websocket_read(&auth)?;
    let clients = ws_state.metrics.get_clients();
    Ok(Json(clients))
}

/// Handler: Récupère la configuration actuelle
pub async fn get_config_handler(auth: AuthUser) -> AuthResult<WebSocketConfig> {
    require_websocket_read(&auth)?;
    // Pour le moment, on retourne la config par défaut
    // TODO: Charger depuis un fichier de config persistant
    Ok(Json(WebSocketConfig::default()))
}

/// Handler: Met à jour la configuration
pub async fn update_config_handler(
    auth: AuthUser,
    Json(config): Json<WebSocketConfig>,
) -> AuthResult<AdminActionResult> {
    auth.require_builtin("admin.manage_websocket")?;
    // TODO: Sauvegarder la config dans un fichier
    // Pour le moment, on accepte mais on ne persiste pas

    println!("[INFO] Configuration WebSocket mise à jour:");
    println!("  - Heartbeat: {}s", config.heartbeat_interval_sec);
    println!("  - Buffer: {} événements", config.event_buffer_size);
    println!("  - Max connexions: {}", config.max_connections);
    println!("  - Debug: {}", config.debug_mode);

    Ok(Json(AdminActionResult {
        success: true,
        message: "Configuration mise à jour (redémarrage requis pour appliquer)".to_string(),
        data: None,
    }))
}

/// Handler: Exécute des actions admin
pub async fn admin_actions_handler(
    auth: AuthUser,
    State(ws_state): State<WebSocketState>,
    Json(action): Json<AdminAction>,
) -> AuthResult<AdminActionResult> {
    auth.require_builtin("admin.manage_websocket")?;
    Ok(match action.action.as_str() {
        "force_resync_all" => {
            let clients = ws_state.subscription_manager.force_resync_all();
            Json(AdminActionResult {
                success: true,
                message: format!("Resync demandé pour {} clients", clients.len()),
                data: Some(serde_json::json!({ "client_count": clients.len() })),
            })
        }

        "clear_buffer" => {
            ws_state.subscription_manager.clear_buffer();
            Json(AdminActionResult {
                success: true,
                message: "Buffer d'événements vidé".to_string(),
                data: None,
            })
        }

        "disconnect_client" => {
            if let Some(client_id) = action.client_id {
                // TODO: Implémenter la déconnexion forcée
                // Nécessite de stocker les handles de connexion
                Json(AdminActionResult {
                    success: false,
                    message: format!("Déconnexion de {} non implémentée encore", client_id),
                    data: None,
                })
            } else {
                Json(AdminActionResult {
                    success: false,
                    message: "client_id requis pour cette action".to_string(),
                    data: None,
                })
            }
        }

        _ => Json(AdminActionResult {
            success: false,
            message: format!("Action inconnue: {}", action.action),
            data: None,
        }),
    })
}

/// Handler: Statistiques du buffer d'événements
pub async fn get_buffer_stats_handler(
    auth: AuthUser,
    State(ws_state): State<WebSocketState>,
) -> AuthResult<serde_json::Value> {
    require_websocket_read(&auth)?;
    let buffer_size = ws_state.subscription_manager.get_buffer_size();
    let last_event_id = ws_state.subscription_manager.get_last_event_id();

    Ok(Json(serde_json::json!({
        "current_size": buffer_size,
        "last_event_id": last_event_id,
        "capacity": 1000, // TODO: Rendre configurable
    })))
}
