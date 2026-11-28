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

//! Expose le catalogue des sujets et des documents indexés de l’assistant.
//! Les opérations de gestion contrôlent les droits avant de modifier l’index.

use super::AppState;
use crate::rest::auth_guard::AuthUser;
use axum::{extract::State, http::StatusCode, Json};
use base64::Engine as _;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct TopicInfo {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub created_at: String,
    pub documents_count: i64,
}

#[derive(Debug, Deserialize)]
pub struct CreateTopicRequest {
    pub name: String,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct DocumentInfo {
    pub id: i64,
    pub topic_id: i64,
    pub topic_name: String,
    pub filename: String,
    pub indexed_at: String,
    pub chunks_count: i32,
    pub size_mb: f64,
    pub format: String,
    pub active: bool,
}

#[derive(Debug, Deserialize)]
pub struct SetActiveRequest {
    pub active: bool,
}

#[derive(Debug, Deserialize)]
pub struct UploadRequest {
    pub topic_id: i64,
    pub filename: String,
    pub data: String, // Contenu du fichier encodé en Base64.
}

/// Liste les sujets accessibles avec leur nombre de documents.
pub async fn list_topics_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
) -> Result<Json<Vec<TopicInfo>>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let topics = ai_state
        .database
        .list_topics()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let infos = topics
        .into_iter()
        .map(|t| TopicInfo {
            id: t.id,
            name: t.name,
            description: t.description,
            created_at: t.created_at.to_rfc3339(),
            documents_count: t.documents_count,
        })
        .collect();
    Ok(Json(infos))
}

/// Crée un sujet et retourne son identifiant et son nom.
pub async fn create_topic_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    Json(req): Json<CreateTopicRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_documents")?;
    let description = req.description.as_deref().unwrap_or("");
    let id = ai_state
        .database
        .insert_topic(&req.name, description)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "id": id, "name": req.name })))
}

/// Supprime le sujet sélectionné par son identifiant.
pub async fn delete_topic_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(topic_id): axum::extract::Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_documents")?;
    ai_state
        .database
        .delete_topic(topic_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "status": "deleted" })))
}

/// Décode le document reçu et attend la fin de son indexation dans le sujet.
pub async fn upload_document_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    Json(req): Json<UploadRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_documents")?;
    let data = base64::engine::general_purpose::STANDARD
        .decode(&req.data)
        .map_err(|e| (StatusCode::BAD_REQUEST, format!("Base64 invalide: {}", e)))?;

    let topic = ai_state
        .database
        .get_topic(req.topic_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((
            StatusCode::NOT_FOUND,
            format!("Topic {} introuvable", req.topic_id),
        ))?;

    let topic_name = topic.name.clone();
    let processor = ai_state.processor.clone();
    let database = ai_state.database.clone();
    let filename = req.filename.clone();
    let topic_id = topic.id;

    // Lance l'ingestion dans une tâche séparée pour tenir compte des contraintes de Send.
    let result = tokio::task::spawn(async move {
        processor
            .process_bytes(&filename, data, database, topic_id)
            .await
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
    .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e))?;

    let _ = result;
    Ok(Json(
        serde_json::json!({ "status": "indexed", "filename": req.filename, "topic": topic_name }),
    ))
}

/// Liste les documents indexés avec leur sujet et leur état d’activation.
pub async fn list_documents_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
) -> Result<Json<Vec<DocumentInfo>>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let documents = ai_state
        .database
        .list_documents()
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    let infos = documents
        .into_iter()
        .map(|doc| DocumentInfo {
            id: doc.id,
            topic_id: doc.topic_id,
            topic_name: doc.topic_name,
            filename: doc.filename,
            indexed_at: doc.indexed_at.to_rfc3339(),
            chunks_count: doc.chunks_count,
            size_mb: (doc.file_size as f64) / 1_048_576.0,
            format: doc.format,
            active: doc.active,
        })
        .collect();
    Ok(Json(infos))
}

/// Modifie la participation du document aux recherches.
pub async fn set_document_active_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(document_id): axum::extract::Path<i64>,
    Json(req): Json<SetActiveRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_documents")?;
    ai_state
        .database
        .set_document_active(document_id, req.active)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(
        serde_json::json!({ "status": "updated", "active": req.active }),
    ))
}

/// Supprime le document indexé désigné par son identifiant.
pub async fn delete_document_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(document_id): axum::extract::Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_documents")?;
    ai_state
        .database
        .delete_document(document_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok(Json(serde_json::json!({ "status": "deleted" })))
}
