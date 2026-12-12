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

//! Expose les propositions du Designer, la création de faceplates et la confirmation des revues combinées.

use super::{
    chatgpt::local_chatgpt,
    request::{validate_request, EditorProposalRequest, Provider},
    session::assistant_session,
    ApiError, AppState,
};
use crate::{
    ai::agent::engine::Engine as AgentEngine, rest::auth_guard::AuthUser,
    rights::auth::SessionStore,
};
use crate::{
    ai::skills::designer::{proposal as designer, template_review, DesignerProposal},
    rest::handlers::editor_service_error,
};
use axum::{
    extract::{ConnectInfo, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::SocketAddr;
use uuid::Uuid;

/// Valide la demande Designer et rattache la proposition à la conversation HTTP.
pub async fn propose_designer_view(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(payload): Json<EditorProposalRequest>,
) -> Result<Json<DesignerProposal>, ApiError> {
    auth.require_builtin("designer.view")?;
    auth.require_builtin("assistant.chat")?;
    let (instruction, _, mut attachments) = validate_request(&payload)?;
    attachments.extend(payload.view_image_content()?);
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
    let reply = designer::propose(
        &ctx,
        &engine,
        &mut assistant,
        designer::Request {
            instruction,
            auto_action: payload.auto_action,
            view: payload.view.as_ref(),
            library: payload.library.as_ref(),
            visual_review: payload.visual_review.as_ref(),
            revision: payload.revision.as_ref(),
            active_faceplate: payload.active_faceplate.as_deref(),
        },
        |right| auth.has_builtin(right),
        || authorize(&auth),
    )
    .await
    .map_err(designer_error)?;
    Ok(Json(reply))
}

/// Traduit les erreurs de proposition en conservant les réponses d’autorisation.
fn designer_error(error: designer::ProposalError<ApiError>) -> ApiError {
    match error {
        designer::ProposalError::Authorization(error) => error,
        designer::ProposalError::Editor(error) => editor_service_error(error),
        designer::ProposalError::Provider(message) => (StatusCode::BAD_GATEWAY, message),
    }
}

#[derive(Deserialize)]
pub struct CreateAssistantFaceplate {
    definition: crate::editor::faceplates::FaceplateDefinition,
    view: Option<Value>,
}

/// Vérifie les droits de création puis retourne l’identifiant du faceplate enregistré.
pub async fn apply_designer_faceplate(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(request): Json<CreateAssistantFaceplate>,
) -> Result<Json<Value>, ApiError> {
    auth.require_builtin("assistant.chat")?;
    auth.require_builtin("designer.edit_views")?;
    auth.require_builtin("editor.view")?;
    designer::create_faceplate(&ctx, &request.definition, request.view)
        .map_err(editor_service_error)?;
    Ok(Json(json!({"id": request.definition.id})))
}

/// Exige les droits Designer et IS avant de préparer ou publier une revue combinée.
fn authorize(auth: &AuthUser) -> Result<(), ApiError> {
    for right in [
        "assistant.chat",
        "designer.view",
        "designer.edit_views",
        "editor.view",
        "editor.deploy",
    ] {
        auth.require_builtin(right)?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct ApplyRequest {
    id: Uuid,
}

/// Confirme la revue identifiée dans la session HTTP courante.
pub async fn apply_combined(
    auth: AuthUser,
    State((context, _)): State<AppState>,
    State(sessions): State<SessionStore>,
    Json(request): Json<ApplyRequest>,
) -> Result<Json<Value>, ApiError> {
    authorize(&auth)?;
    let assistant = assistant_session(&auth, &sessions)?;
    let mut assistant = assistant.lock().await;
    let id = template_review::apply(&context, &mut assistant, request.id)
        .map_err(editor_service_error)?;
    Ok(Json(json!({ "id": id })))
}
