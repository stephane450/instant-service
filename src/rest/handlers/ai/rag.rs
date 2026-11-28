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

//! Expose les recherches de l’assistant en flux SSE et leur état de fonctionnement.
//! Le sujet et l’historique de recherche sont associés au cookie de session RAG.

use super::AppState;
use crate::{
    ai::rag::{
        query::{self, QueryEvent},
        session::SessionStore,
    },
    rest::auth_guard::AuthUser,
};
use axum::{
    extract::State,
    http::StatusCode,
    response::{
        sse::{Event, KeepAlive},
        IntoResponse, Json, Response, Sse,
    },
};
use axum_extra::extract::cookie::{Cookie, CookieJar};
use futures::stream::StreamExt;
use serde::{Deserialize, Serialize};
use std::convert::Infallible;

#[derive(Debug, Deserialize)]
pub struct SetTopicRequest {
    pub topic_id: Option<i64>,
    pub topic_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct QueryRequest {
    pub question: String,
    /// Mode de requêtage : "rag" (documentaire seul), "knowledge" (base de connaissance
    /// seule) ou "combined" (les deux, défaut si absent)
    #[serde(default)]
    pub search_mode: crate::ai::rag::SearchMode,
}

#[derive(Debug, Serialize)]
pub struct StepInfo {
    pub name: String,
    pub duration_ms: u128,
}

#[derive(Debug, Serialize)]
pub struct QueryMetricsResponse {
    pub question: String,
    pub total_ms: u128,
    pub chunks_found: usize,
    pub topic_name: Option<String>,
    pub steps: Vec<StepInfo>,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub ollama_ok: bool,
    pub indexed_docs: i64,
    pub total_chunks: i64,
}

/// Retourne la disponibilité d’Ollama et les compteurs d’indexation.
pub async fn health_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
) -> Result<Json<HealthResponse>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let ollama_ok = ai_state.ollama.health_check().await.unwrap_or(false);
    let indexed_docs = ai_state.database.count_documents().await.unwrap_or(0);
    let total_chunks = ai_state.database.count_chunks().await.unwrap_or(0);
    Ok(Json(HealthResponse {
        ollama_ok,
        indexed_docs,
        total_chunks,
    }))
}

/// Sélectionne le sujet de recherche et vide l’historique de la session RAG.
pub async fn set_session_topic_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    jar: CookieJar,
    Json(req): Json<SetTopicRequest>,
) -> Response {
    if let Err(e) = auth.require_builtin("assistant.chat") {
        return e.into_response();
    }
    let session_id = if let Some(cookie) = jar.get("session_id") {
        cookie.value().to_string()
    } else {
        SessionStore::new_session_id()
    };
    ai_state
        .sessions
        .with_session(&session_id, |session| {
            session.topic_id = req.topic_id;
            session.topic_name = req.topic_name.clone();
            session.history.clear();
        })
        .await;
    let mut cookie = Cookie::new("session_id", session_id);
    cookie.set_http_only(true);
    cookie.set_secure(true);
    cookie.set_same_site(axum_extra::extract::cookie::SameSite::Lax);
    cookie.set_path("/");
    (jar.add(cookie), Json(serde_json::json!({ "status": "ok" }))).into_response()
}

/// Vide l’historique de recherche et attribue un nouvel identifiant de session RAG.
pub async fn reset_session_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    jar: CookieJar,
) -> Response {
    if let Err(e) = auth.require_builtin("assistant.chat") {
        return e.into_response();
    }
    if let Some(old_cookie) = jar.get("session_id") {
        let old_id = old_cookie.value().to_string();
        ai_state
            .sessions
            .with_session(&old_id, |session| {
                session.history.clear();
            })
            .await;
    }
    let new_session_id = SessionStore::new_session_id();
    ai_state.sessions.get_or_create(&new_session_id).await;
    let mut cookie = Cookie::new("session_id", new_session_id);
    cookie.set_http_only(true);
    cookie.set_secure(true);
    cookie.set_same_site(axum_extra::extract::cookie::SameSite::Lax);
    cookie.set_path("/");
    (
        jar.add(cookie),
        Json(serde_json::json!({ "status": "reset" })),
    )
        .into_response()
}

/// Lance la recherche autorisée et diffuse ses événements, ses sources et sa réponse en SSE.
pub async fn query_stream_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    jar: CookieJar,
    Json(req): Json<QueryRequest>,
) -> Response {
    if let Err(e) = auth.require_builtin("assistant.chat") {
        return e.into_response();
    }

    let (session_id, is_new_session) = if let Some(cookie) = jar.get("session_id") {
        (cookie.value().to_string(), false)
    } else {
        (SessionStore::new_session_id(), true)
    };

    let rx = query::stream(ai_state, session_id.clone(), req.question, req.search_mode).await;

    let sse_stream = tokio_stream::wrappers::ReceiverStream::new(rx)
        .map(|event| Ok::<_, Infallible>(sse_event(event)));
    let sse_response = Sse::new(sse_stream).keep_alive(KeepAlive::default());

    if is_new_session {
        let mut cookie = Cookie::new("session_id", session_id);
        cookie.set_http_only(true);
        cookie.set_secure(true);
        cookie.set_same_site(axum_extra::extract::cookie::SameSite::Lax);
        cookie.set_path("/");
        (jar.add(cookie), sse_response).into_response()
    } else {
        sse_response.into_response()
    }
}

/// Traduit les événements de la recherche dans le format SSE public.
fn sse_event(event: QueryEvent) -> Event {
    match event {
        QueryEvent::Error(message) => Event::default().event("error").data(message),
        QueryEvent::Token(token) => Event::default().event("token").data(token),
        QueryEvent::Sources(sources) => Event::default()
            .event("sources")
            .data(serde_json::to_string(&sources).unwrap_or_default()),
        QueryEvent::Done(done) => {
            let mut metrics = serde_json::json!({
                "total_ms": done.total_ms,
                "sources_count": done.sources_count,
            });
            if let Some(om) = done.metrics {
                metrics["tokens_per_second"] = serde_json::json!(om.tokens_per_second);
                metrics["eval_count"] = serde_json::json!(om.eval_count);
                metrics["prompt_eval_ms"] =
                    serde_json::json!(om.prompt_eval_duration_ns / 1_000_000);
                metrics["token_gen_ms"] = serde_json::json!(om.eval_duration_ns / 1_000_000);
            }
            Event::default()
                .event("done")
                .data(serde_json::to_string(&metrics).unwrap_or_default())
        }
    }
}

/// Retourne les mesures des recherches récentes et les durées de leurs étapes.
pub async fn metrics_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
) -> Result<Json<Vec<QueryMetricsResponse>>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let history = ai_state.query_history.lock().await;
    Ok(Json(
        history
            .entries
            .iter()
            .map(|m| QueryMetricsResponse {
                question: m.question.clone(),
                total_ms: m.total_ms,
                chunks_found: m.chunks_found,
                topic_name: m.topic_name.clone(),
                steps: m
                    .steps
                    .iter()
                    .map(|s| StepInfo {
                        name: s.name.to_string(),
                        duration_ms: s.duration_ms,
                    })
                    .collect(),
            })
            .collect(),
    ))
}

// Le corps est lu après la fermeture du flux pour comparer le format transmis.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::rag::query::{QueryCompletion, QuerySource};

    #[tokio::test]
    async fn rag_sse_preserves_event_names_and_payloads() {
        let events = [
            QueryEvent::Sources(vec![QuerySource {
                document: "guide.md".into(),
                page: None,
                score: 0.5,
                chunk: "Extrait".into(),
            }]),
            QueryEvent::Token("Bonjour".into()),
            QueryEvent::Done(QueryCompletion {
                total_ms: 12,
                sources_count: 1,
                metrics: None,
            }),
            QueryEvent::Error("Aucun extrait pertinent trouvé.".into()),
        ];
        let stream =
            futures::stream::iter(events.map(|event| Ok::<_, Infallible>(sse_event(event))));
        let body = Sse::new(stream).into_response().into_body();
        let body = axum::body::to_bytes(body, usize::MAX).await.unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert_eq!(
            text,
            concat!(
                "event: sources\ndata: [{\"document\":\"guide.md\",\"page\":null,\"score\":0.5,\"chunk\":\"Extrait\"}]\n\n",
                "event: token\ndata: Bonjour\n\n",
                "event: done\ndata: {\"sources_count\":1,\"total_ms\":12}\n\n",
                "event: error\ndata: Aucun extrait pertinent trouvé.\n\n",
            )
        );
    }
}
