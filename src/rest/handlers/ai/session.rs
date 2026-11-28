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

//! Expose l’historique et la réinitialisation de la session de l’assistant.

use super::{ApiError, NO_STORE};
use crate::{
    ai::agent::session::AssistantSession, rest::auth_guard::AuthUser, rights::auth::SessionStore,
};
use axum::{extract::State, http::StatusCode, Json};
use std::sync::Arc;

/// Récupère l’état de l’assistant associé à la session HTTP autorisée.
pub(super) fn assistant_session(
    auth: &AuthUser,
    sessions: &SessionStore,
) -> Result<Arc<tokio::sync::Mutex<AssistantSession>>, ApiError> {
    auth.require_builtin("assistant.chat")?;
    if !auth.has_builtin("designer.view") && !auth.has_builtin("acquisition.view") {
        auth.require_builtin("editor.view")?;
    }
    sessions
        .lookup_session(&auth.session_id, false)
        .map(|session| session.assistant)
        .ok_or((
            StatusCode::UNAUTHORIZED,
            "Session InstantService expiree.".into(),
        ))
}

/// Retourne les tours visibles selon les droits courants de la session.
pub async fn conversation_history(
    auth: AuthUser,
    State(sessions): State<SessionStore>,
) -> Result<impl axum::response::IntoResponse, ApiError> {
    let assistant = assistant_session(&auth, &sessions)?;
    let history = assistant
        .lock()
        .await
        .conversation
        .display_history(|right| auth.has_builtin(right));
    Ok((NO_STORE, Json(history)))
}

/// Efface l’historique, les propositions en attente et les instances mémorisées.
pub async fn reset_conversation(
    auth: AuthUser,
    State(sessions): State<SessionStore>,
) -> Result<StatusCode, ApiError> {
    *assistant_session(&auth, &sessions)?.lock().await = AssistantSession::default();
    Ok(StatusCode::NO_CONTENT)
}
