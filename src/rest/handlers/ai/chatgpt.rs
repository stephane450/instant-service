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

//! Adapte les opérations de connexion ChatGPT au contrat HTTP de l’assistant.
//! Vérifie les droits InstantService et transmet l’adresse réelle du pair au service local.

use super::{ApiError, AppState, NO_STORE};
use crate::{
    ai::{
        providers::chatgpt::local_connection::{AccessError, LocalConnection},
        AiState,
    },
    context::Context,
    rest::auth_guard::AuthUser,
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
use crate::lock::Mutex;

/// Applique les mêmes droits aux opérations de connexion et aux propositions ChatGPT.
/// Le contrôle local utilise l’adresse de la connexion TCP fournie par Axum.
pub(super) fn local_chatgpt<'a>(
    auth: &AuthUser,
    sessions: &SessionStore,
    ctx: &Mutex<Context>,
    ai: &'a AiState,
    peer: SocketAddr,
) -> Result<LocalConnection<'a>, ApiError> {
    if !auth.has_builtin("designer.view") && !auth.has_builtin("acquisition.view") {
        auth.require_builtin("editor.view")?;
    }
    auth.require_builtin("assistant.chat")?;
    LocalConnection::resolve(peer.ip(), sessions, &auth.session_id, ctx, &ai.chatgpt).map_err(
        |error| match error {
            AccessError::Remote => (
                StatusCode::FORBIDDEN,
                "La connexion ChatGPT est disponible depuis l'application locale.".into(),
            ),
            AccessError::ExpiredSession => (
                StatusCode::UNAUTHORIZED,
                "Session InstantService expiree.".into(),
            ),
            #[cfg(windows)]
            AccessError::UnavailableAccount => (
                StatusCode::UNAUTHORIZED,
                "Compte InstantService indisponible.".into(),
            ),
        },
    )
}

#[derive(Deserialize)]
pub struct ChatGptStart {
    #[serde(default)]
    new_account: bool,
}

/// Ouvre une tentative OAuth et renvoie son URL sans mise en cache HTTP.
pub async fn start(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(request): Json<ChatGptStart>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let connection = local_chatgpt(&auth, &sessions, &ctx, &ai, peer)?;
    let url = connection
        .start(request.new_account)
        .await
        .map_err(|error| (StatusCode::CONFLICT, error))?;
    Ok((NO_STORE, Json(json!({"url": url.as_str()}))))
}

/// Renvoie l’état de la connexion du compte associé à la session courante.
pub async fn status(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let connection = local_chatgpt(&auth, &sessions, &ctx, &ai, peer)?;
    Ok((NO_STORE, Json(connection.status().await)))
}

/// Déconnecte le compte local et renvoie le résultat de la révocation.
/// Le corps JSON fait partie du contrat HTTP de cette route.
pub async fn disconnect(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(_): Json<Value>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let connection = local_chatgpt(&auth, &sessions, &ctx, &ai, peer)?;
    let revoked = connection
        .disconnect()
        .await
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    Ok((NO_STORE, Json(json!({"revoked": revoked}))))
}
