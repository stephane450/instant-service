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

//! Gère les sessions de recherche RAG et leur sujet actif.
//!
//! L’adaptateur HTTP associe à chaque session un UUID stocké dans le cookie `session_id`.
//! L'historique des messages est conservé en mémoire et purgé après inactivité.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

/// Rôle d'un message dans la conversation
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    System,
    User,
    Assistant,
}

/// Message dans l'historique de conversation
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

/// Session de conversation d'un utilisateur
#[derive(Debug)]
pub struct ConversationSession {
    pub id: String,
    /// Historique des échanges (sans le message system RAG qui est reconstruit à chaque tour)
    pub history: Vec<ChatMessage>,
    pub last_active: DateTime<Utc>,
    /// Sujet actif de la session. `None` inclut tous les sujets.
    pub topic_id: Option<i64>,
    pub topic_name: Option<String>,
}

impl ConversationSession {
    /// Initialise une session de recherche sans sujet ni historique.
    pub fn new(id: String) -> Self {
        Self {
            id,
            history: Vec::new(),
            last_active: Utc::now(),
            topic_id: None,
            topic_name: None,
        }
    }

    /// Ajoute un tour de conversation (question + réponse)
    pub fn push_turn(&mut self, question: &str, answer: &str) {
        self.history.push(ChatMessage {
            role: Role::User,
            content: question.to_string(),
        });
        self.history.push(ChatMessage {
            role: Role::Assistant,
            content: answer.to_string(),
        });
        self.last_active = Utc::now();
    }

    /// Retourne les N derniers messages de l'historique (évite dépassement de contexte)
    pub fn recent_history(&self, max_turns: usize) -> &[ChatMessage] {
        let max_messages = max_turns * 2; // 1 tour = 1 user + 1 assistant
        let len = self.history.len();
        if len <= max_messages {
            &self.history
        } else {
            &self.history[len - max_messages..]
        }
    }
}

/// Store des sessions en mémoire
#[derive(Clone)]
pub struct SessionStore {
    inner: Arc<Mutex<HashMap<String, ConversationSession>>>,
}

impl SessionStore {
    /// Initialise le registre en mémoire des sessions RAG.
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Génère un nouveau session_id UUID v4
    pub fn new_session_id() -> String {
        Uuid::new_v4().to_string()
    }

    /// Récupère ou crée une session pour l'ID donné
    pub async fn get_or_create(&self, session_id: &str) -> () {
        let mut map = self.inner.lock().await;
        map.entry(session_id.to_string())
            .or_insert_with(|| ConversationSession::new(session_id.to_string()));
    }

    /// Exécute une closure avec accès mutable à la session
    pub async fn with_session<F, R>(&self, session_id: &str, f: F) -> R
    where
        F: FnOnce(&mut ConversationSession) -> R,
    {
        let mut map = self.inner.lock().await;
        let session = map
            .entry(session_id.to_string())
            .or_insert_with(|| ConversationSession::new(session_id.to_string()));
        f(session)
    }

    /// Purge les sessions inactives depuis plus de `timeout_minutes` minutes
    pub async fn purge_inactive(&self, timeout_minutes: i64) {
        let mut map = self.inner.lock().await;
        let now = Utc::now();
        map.retain(|_, session| {
            let inactive_duration = now.signed_duration_since(session.last_active);
            inactive_duration.num_minutes() < timeout_minutes
        });
    }
}
