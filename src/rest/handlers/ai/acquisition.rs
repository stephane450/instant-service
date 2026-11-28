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

//! Expose la proposition et la confirmation des changements Acquisition via HTTP.

use super::NO_STORE;
use super::{
    chatgpt::local_chatgpt,
    request::{validate_request, EditorProposalRequest, Provider},
    session::assistant_session,
    ApiError, AppState,
};
use crate::{
    acquisition::{changes::EditRights, AcquisitionManager},
    ai::skills::acquisition::proposal as acquisition,
    rest::handlers::acquisition::service_error,
};
use crate::{
    ai::agent::engine::Engine as AgentEngine, rest::auth_guard::AuthUser,
    rights::auth::SessionStore,
};
use axum::{
    extract::{ConnectInfo, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;

/// Vérifie les droits et soumet la demande à la compétence Acquisition.
pub async fn propose(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(manager): State<Arc<AcquisitionManager>>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(payload): Json<EditorProposalRequest>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    auth.require_builtin("acquisition.view")?;
    auth.require_builtin("assistant.chat")?;
    let (instruction, _, attachments) = validate_request(&payload)?;
    let connection = match payload.provider {
        Provider::Ollama => None,
        Provider::Chatgpt => Some(local_chatgpt(&auth, &sessions, &ctx, &ai, peer)?),
    };
    let engine = AgentEngine {
        ai: &ai,
        connection: connection.as_ref().map(|connection| connection.session()),
        model: &payload.model,
        attachments: &attachments,
    };
    let assistant = assistant_session(&auth, &sessions)?;
    let mut assistant = assistant.lock().await;
    let response = acquisition::propose(
        &mut assistant,
        &engine,
        &manager,
        edit_rights(&auth),
        |right| auth.has_builtin(right),
        instruction,
        payload
            .revision
            .as_ref()
            .map(|revision| revision.code.as_str()),
    )
    .await
    .map_err(|error| match error {
        acquisition::ProposalError::Acquisition(error) => service_error(error),
        acquisition::ProposalError::Provider(message) => (StatusCode::BAD_GATEWAY, message),
    })?;
    Ok((NO_STORE, Json(response)))
}

/// Transmet à la compétence les droits de modification des connexions et des mappings.
fn edit_rights(auth: &AuthUser) -> EditRights {
    EditRights {
        connections: auth.has_builtin("acquisition.edit_connections"),
        mappings: auth.has_builtin("acquisition.edit_mappings"),
    }
}

#[derive(Deserialize)]
pub struct ApplyRequest {
    id: uuid::Uuid,
}

/// Confirme la proposition identifiée dans la session courante.
pub async fn apply(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    State(sessions): State<SessionStore>,
    Json(request): Json<ApplyRequest>,
) -> Result<Json<Value>, ApiError> {
    auth.require_builtin("acquisition.view")?;
    let assistant = assistant_session(&auth, &sessions)?;
    let mut assistant = assistant.lock().await;
    acquisition::apply(&mut assistant, &manager, edit_rights(&auth), request.id)
        .map_err(service_error)?;
    Ok(Json(json!({"applied": true})))
}
