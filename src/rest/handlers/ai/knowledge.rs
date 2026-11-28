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

//! Expose la consultation et la gestion des entrées de la base de connaissances.

use super::AppState;
use crate::rest::auth_guard::AuthUser;
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize)]
pub struct KnowledgeInfo {
    pub id: i64,
    pub topic_id: i64,
    pub topic_name: String,
    pub title: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Deserialize)]
pub struct CreateKnowledgeRequest {
    pub topic_id: i64,
    pub title: String,
    pub content: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateKnowledgeRequest {
    pub title: String,
    pub content: String,
}

/// Liste les entrées, avec un filtre facultatif par sujet.
pub async fn list_knowledge_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Query(params): axum::extract::Query<std::collections::HashMap<String, String>>,
) -> Result<Json<Vec<KnowledgeInfo>>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let topic_id = params.get("topic_id").and_then(|s| s.parse::<i64>().ok());

    let knowledge_items = ai_state
        .database
        .list_knowledge(topic_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    let infos = knowledge_items
        .into_iter()
        .map(|k| KnowledgeInfo {
            id: k.id,
            topic_id: k.topic_id,
            topic_name: k.topic_name,
            title: k.title,
            content: k.content,
            created_at: k.created_at.to_rfc3339(),
            updated_at: k.updated_at.to_rfc3339(),
        })
        .collect();

    Ok(Json(infos))
}

/// Crée une entrée dans le sujet demandé.
pub async fn create_knowledge_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    Json(req): Json<CreateKnowledgeRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_knowledge")?;
    // Vérifier que le topic existe
    let topic = ai_state
        .database
        .get_topic(req.topic_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((
            StatusCode::NOT_FOUND,
            format!("Topic {} introuvable", req.topic_id),
        ))?;

    // Insérer la connaissance
    let id = ai_state
        .database
        .insert_knowledge(req.topic_id, &req.title, &req.content)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Indexer comme chunk RAG (en tâche de fond)
    let database = ai_state.database.clone();
    let ollama = ai_state.ollama.clone();
    let title = req.title.clone();
    let content = req.content.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::ai::knowledge::index_knowledge_as_chunk(
            &database,
            &ollama,
            id,
            req.topic_id,
            &title,
            &content,
        )
        .await
        {
            eprintln!("[ERREUR] Erreur indexation connaissance #{}: {}", id, e);
        }
    });

    Ok(Json(serde_json::json!({
        "id": id,
        "topic_id": req.topic_id,
        "topic_name": topic.name,
        "title": req.title
    })))
}

/// Lit une entrée par son identifiant.
pub async fn get_knowledge_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(knowledge_id): axum::extract::Path<i64>,
) -> Result<Json<KnowledgeInfo>, (StatusCode, String)> {
    auth.require_builtin("assistant.view")?;
    let knowledge = ai_state
        .database
        .get_knowledge(knowledge_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((
            StatusCode::NOT_FOUND,
            format!("Connaissance {} introuvable", knowledge_id),
        ))?;

    Ok(Json(KnowledgeInfo {
        id: knowledge.id,
        topic_id: knowledge.topic_id,
        topic_name: knowledge.topic_name,
        title: knowledge.title,
        content: knowledge.content,
        created_at: knowledge.created_at.to_rfc3339(),
        updated_at: knowledge.updated_at.to_rfc3339(),
    }))
}

/// Met à jour le titre et le contenu d’une entrée.
pub async fn update_knowledge_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(knowledge_id): axum::extract::Path<i64>,
    Json(req): Json<UpdateKnowledgeRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_knowledge")?;
    // Vérifier que la connaissance existe
    let knowledge = ai_state
        .database
        .get_knowledge(knowledge_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?
        .ok_or((
            StatusCode::NOT_FOUND,
            format!("Connaissance {} introuvable", knowledge_id),
        ))?;

    // Mettre à jour dans la base
    ai_state
        .database
        .update_knowledge(knowledge_id, &req.title, &req.content)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Réindexer comme chunk RAG (en tâche de fond)
    let database = ai_state.database.clone();
    let ollama = ai_state.ollama.clone();
    let title = req.title.clone();
    let content = req.content.clone();
    let topic_id = knowledge.topic_id;
    tokio::spawn(async move {
        if let Err(e) = crate::ai::knowledge::index_knowledge_as_chunk(
            &database,
            &ollama,
            knowledge_id,
            topic_id,
            &title,
            &content,
        )
        .await
        {
            eprintln!(
                "[ERREUR] Erreur réindexation connaissance #{}: {}",
                knowledge_id, e
            );
        }
    });

    Ok(Json(
        serde_json::json!({ "status": "updated", "id": knowledge_id }),
    ))
}

/// Supprime une entrée de la base de connaissances.
pub async fn delete_knowledge_handler(
    auth: AuthUser,
    State((_, ai_state)): State<AppState>,
    axum::extract::Path(knowledge_id): axum::extract::Path<i64>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("assistant.manage_knowledge")?;
    // Supprimer de la base
    ai_state
        .database
        .delete_knowledge(knowledge_id)
        .await
        .map_err(|e| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;

    // Retirer de l'index RAG (en tâche de fond)
    let database = ai_state.database.clone();
    tokio::spawn(async move {
        if let Err(e) =
            crate::ai::knowledge::remove_knowledge_from_index(&database, knowledge_id).await
        {
            eprintln!(
                "[ERREUR] Erreur suppression index connaissance #{}: {}",
                knowledge_id, e
            );
        }
    });

    Ok(Json(
        serde_json::json!({ "status": "deleted", "id": knowledge_id }),
    ))
}
