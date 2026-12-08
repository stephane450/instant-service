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

//! Adapte la génération de propositions de code IS au contrat HTTP de l’éditeur.

use super::{
    chatgpt::local_chatgpt,
    request::{validate_request, EditorProposalRequest, Provider},
    session::assistant_session,
    ApiError, AppState,
};
use crate::ai::skills::is_model::proposal::{self as code, EditorProposal};
use crate::{
    ai::agent::engine::Engine as AgentEngine, rest::auth_guard::AuthUser,
    rights::auth::SessionStore,
};
use axum::{
    extract::{ConnectInfo, State},
    http::StatusCode,
    Json,
};
use std::net::SocketAddr;

/// Valide la requête HTTP et transmet la génération à l’assistant de code IS.
pub async fn propose_editor_code(
    auth: AuthUser,
    State((ctx, ai)): State<AppState>,
    State(sessions): State<SessionStore>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(payload): Json<EditorProposalRequest>,
) -> Result<Json<EditorProposal>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    auth.require_builtin("assistant.chat")?;

    let (instruction, _, attachments) = validate_request(&payload)?;
    let assistant = assistant_session(&auth, &sessions)?;
    let mut assistant = assistant.lock().await;
    let prepared = code::prepare(
        &ctx,
        &assistant
            .conversation
            .history(|right| auth.has_builtin(right)),
        code::Request {
            instruction,
            target: payload.target.as_ref(),
            auto_action: payload.auto_action,
            inspect_project: payload.inspect_project,
            revision: payload
                .revision
                .as_ref()
                .map(|revision| revision.code.as_str()),
            has_attachments: !attachments.is_empty(),
        },
    )
    .map_err(code_error)?;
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
    let reply = code::generate(
        &ctx,
        &engine,
        &mut assistant.conversation,
        prepared,
        |right| auth.require_builtin(right).map_err(|(_, message)| message),
    )
    .await
    .map_err(code_error)?;
    Ok(Json(reply))
}

/// Conserve les statuts HTTP associés aux erreurs de génération IS.
fn code_error(error: code::CodeError) -> ApiError {
    match error {
        code::CodeError::Invalid(message) => (StatusCode::UNPROCESSABLE_ENTITY, message),
        code::CodeError::Provider(message) => (StatusCode::BAD_GATEWAY, message),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{designer::propose_designer_view, session::reset_conversation};
    use crate::context::Context;
    use serde_json::{json, Value};
    use std::sync::Arc;
    use crate::lock::Mutex;
    #[tokio::test]
    async fn editor_proposal_shares_deployed_instance_with_designer_only_in_its_session() {
        use crate::ai::{skills::designer::context::instance_paths, AiConfig, AiState};
        use axum::{routing::post, Router};

        const REQUEST: &str = "Ajoute la pompe du test de conversation";
        const SOURCE: &str = "global Atelier { pompe: Pompe; }";
        const CODE_SUMMARY: &str = "Ajoute une pompe dans la section Atelier.";
        const REVISION: &str = "Agrandis l’affichage";
        const REVISED_SUMMARY: &str = "Ajoute un grand affichage de la pression de la pompe.";
        const VIEW_SUMMARY: &str = "Ajoute un affichage de la pression de la pompe.";

        let mock = Router::new().route("/api/generate", post(|Json(body): Json<Value>| async move {
            let prompt = body["prompt"].as_str().unwrap();
            let reply = if body["format"]["properties"].get("browse").is_none() {
                json!({"code": SOURCE, "message": "", "summary": CODE_SUMMARY})
            } else if prompt.contains("Verifier apres reinitialisation") {
                assert!(prompt.contains(r#""recently_deployed_instances":[]"#));
                json!({"code": "", "answer": "", "clarification": "Quelle instance ?", "browse": []})
            } else if prompt.contains(REQUEST)
                && prompt.contains(r#""recently_deployed_instances":[{"name":"Atelier.pompe","template":"Pompe"}]"#)
                && prompt.contains("pompe.pression")
            {
                let is_revision = prompt.contains(REVISION) && prompt.contains("Retouche la proposition en attente");
                let width = if is_revision { 460 } else { 300 };
                let summary = if is_revision { REVISED_SUMMARY } else { VIEW_SUMMARY };
                let view = json!({"name": "pompe", "width": width, "height": 200, "shapes": [
                    {"id": "pression", "type": "text", "x": 20, "y": 20, "width": 160, "height": 32,
                         "text": "Pression", "bindings": {"text": {"type": "direct", "variable": "pompe.pression"}}}
                ]});
                json!({"code": view.to_string(), "answer": "", "clarification": "", "browse": [], "summary": summary})
            } else {
                json!({"code": "", "answer": "", "clarification": "Quelle instance ?", "browse": []})
            };
            Json(json!({"response": reply.to_string()}))
        }));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move { axum::serve(listener, mock).await.unwrap() });
        let directory = tempfile::tempdir().unwrap();
        let ai = Arc::new(
            AiState::new(AiConfig {
                ollama_url: format!("http://{address}"),
                database_path: directory
                    .path()
                    .join("assistant.db")
                    .to_string_lossy()
                    .into_owned(),
                ..AiConfig::default()
            })
            .await
            .unwrap(),
        );
        let mut context = Context::new();
        let template = crate::validation::parse_code(
            "template Pompe { attribute published pression: int = 0; }",
        )
        .unwrap();
        crate::validation::validate_and_load_code(&mut context, &template).unwrap();
        let state = (Arc::new(Mutex::new(context)), ai);
        let sessions = SessionStore::new(1, 1);
        let make_auth = |username: &str| AuthUser {
            username: username.into(),
            profiles: Vec::new(),
            builtin_rights: [
                "assistant.chat",
                "editor.view",
                "designer.view",
                "context.read_variables",
            ]
            .into_iter()
            .map(str::to_owned)
            .collect(),
            custom_rights: Default::default(),
            must_change_password: false,
            session_id: sessions.create_test_session(username),
        };
        let alice = make_auth("alice");
        let bob = make_auth("bob");
        let other_alice_session = make_auth("alice");
        let alice_for_editor = AuthUser {
            session_id: alice.session_id.clone(),
            ..make_auth("alice")
        };

        let Json(proposal) = propose_editor_code(
            alice_for_editor,
            State(state.clone()),
            State(sessions.clone()),
            ConnectInfo(address),
            Json(serde_json::from_value(json!({"instruction": REQUEST})).unwrap()),
        )
        .await
        .unwrap();
        let proposal = serde_json::to_value(proposal).unwrap();
        let proposed_code = proposal["code"].as_str().unwrap();
        assert_eq!(proposed_code.trim_end(), SOURCE);
        assert_eq!(proposal["summary"], CODE_SUMMARY);
        {
            let assistant = assistant_session(&alice, &sessions).unwrap();
            let mut assistant = assistant.lock().await;
            assert_eq!(
                assistant
                    .conversation
                    .display_history(|right| alice.has_builtin(right))[0]["summary"],
                CODE_SUMMARY
            );
            let mut context = state.0.lock().unwrap();
            let before = instance_paths(&context);
            let ast = crate::validation::parse_code(proposed_code).unwrap();
            crate::validation::validate_and_load_code(&mut context, &ast).unwrap();
            assistant.designer.record_deployment(&before, &context);
        }

        for (auth, should_propose) in [(bob, false), (other_alice_session, false), (alice, true)] {
            let assistant = assistant_session(&auth, &sessions).unwrap();
            assert_eq!(
                assistant
                    .lock()
                    .await
                    .conversation
                    .history(|right| auth.has_builtin(right))
                    .len(),
                usize::from(should_propose)
            );
            let request_auth = AuthUser {
                session_id: auth.session_id.clone(),
                ..make_auth(&auth.username)
            };
            let Json(reply) = propose_designer_view(
                request_auth,
                State(state.clone()),
                State(sessions.clone()),
                ConnectInfo(address),
                Json(
                    serde_json::from_value(
                        json!({"instruction": "Cree une vue pour cette instance"}),
                    )
                    .unwrap(),
                ),
            )
            .await
            .unwrap();
            let reply = json!(reply);
            if should_propose {
                assert_eq!(reply["summary"], VIEW_SUMMARY);
                assert_eq!(
                    assistant
                        .lock()
                        .await
                        .conversation
                        .display_history(|right| auth.has_builtin(right))[1]["summary"],
                    VIEW_SUMMARY
                );
                let view: Value = serde_json::from_str(reply["code"].as_str().unwrap()).unwrap();
                assert_eq!(
                    view["shapes"][0]["bindings"]["text"]["variable"],
                    "pompe.pression"
                );
                let request_auth = AuthUser {
                    session_id: auth.session_id.clone(),
                    ..make_auth(&auth.username)
                };
                let Json(revised) = propose_designer_view(
                    request_auth,
                    State(state.clone()),
                    State(sessions.clone()),
                    ConnectInfo(address),
                    Json(
                        serde_json::from_value(json!({
                            "instruction": REVISION,
                            "auto_action": true,
                            "revision": {"code": view.to_string()},
                        }))
                        .unwrap(),
                    ),
                )
                .await
                .unwrap();
                assert_eq!(revised.view().unwrap()["width"], 460);
                assert_eq!(revised.summary.as_deref(), Some(REVISED_SUMMARY));
                assert_eq!(
                    assistant
                        .lock()
                        .await
                        .conversation
                        .display_history(|right| auth.has_builtin(right))[2]["summary"],
                    REVISED_SUMMARY
                );
                let current_auth = || AuthUser {
                    session_id: auth.session_id.clone(),
                    ..make_auth(&auth.username)
                };
                assert_eq!(
                    reset_conversation(current_auth(), State(sessions.clone()))
                        .await
                        .unwrap(),
                    StatusCode::NO_CONTENT
                );
                assert!(assistant
                    .lock()
                    .await
                    .conversation
                    .history(|right| auth.has_builtin(right))
                    .is_empty());
                let Json(reply) = propose_designer_view(
                    current_auth(),
                    State(state.clone()),
                    State(sessions.clone()),
                    ConnectInfo(address),
                    Json(
                        serde_json::from_value(
                            json!({"instruction": "Verifier apres reinitialisation"}),
                        )
                        .unwrap(),
                    ),
                )
                .await
                .unwrap();
                assert_eq!(json!(reply)["clarification"], "Quelle instance ?");
            } else {
                assert_eq!(reply["clarification"], "Quelle instance ?");
            }
        }
        server.abort();
    }

    use super::*;
}
