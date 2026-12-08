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

/// Module Instant Assistant - RAG avec ingestion documentaire
pub(crate) mod agent;
pub mod config;
pub mod database;
pub mod ingestion;
pub mod knowledge;
pub(crate) mod providers;
pub(crate) mod skills;
pub mod rag;

pub use config::AiConfig;
pub use database::AiDatabase;
pub use ingestion::DocumentProcessor;
pub use providers::ollama::OllamaClient;
pub use rag::RagStep;
use rag::session::SessionStore;

use std::sync::Arc;
use tokio::sync::Mutex;

/// Historique des métriques des dernières requêtes RAG
#[derive(Default)]
pub struct QueryHistory {
    pub entries: Vec<QueryMetrics>,
}

/// Métriques d'une requête RAG
#[derive(Clone)]
pub struct QueryMetrics {
    pub question: String,
    pub total_ms: u128,
    pub steps: Vec<RagStep>,
    pub chunks_found: usize,
    pub topic_name: Option<String>,
}

/// État partagé du module AI
#[derive(Clone)]
pub struct AiState {
    pub config: Arc<AiConfig>,
    pub database: Arc<AiDatabase>,
    pub ollama: Arc<OllamaClient>,
    pub(crate) chatgpt: providers::chatgpt::ChatGptClient,
    pub processor: Arc<DocumentProcessor>,
    /// Historique des métriques des dernières requêtes (FIFO, max 100)
    pub query_history: Arc<Mutex<QueryHistory>>,
    /// Sessions de conversation par utilisateur (clé = UUID cookie)
    pub sessions: SessionStore,
}

impl AiState {
    pub async fn new(config: AiConfig) -> Result<Self, Box<dyn std::error::Error>> {
        let config_arc = Arc::new(config);
        let database = Arc::new(AiDatabase::new(&config_arc.database_path).await?);
        let ollama = Arc::new(OllamaClient::new(
            &config_arc.ollama_url,
            &config_arc.ollama_model,
            &config_arc.embedding_model,
        ));
        let processor = Arc::new(DocumentProcessor::new(config_arc.clone(), ollama.clone()));

        Ok(Self {
            config: config_arc,
            database,
            ollama,
            chatgpt: providers::chatgpt::ChatGptClient::new()?,
            processor,
            query_history: Arc::new(Mutex::new(QueryHistory::default())),
            sessions: SessionStore::new(),
        })
    }

    /// Démarre la tâche de purge des sessions inactives
    pub fn start_session_cleanup(&self) {
        let sessions_clone = self.sessions.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(std::time::Duration::from_secs(300));
            loop {
                interval.tick().await;
                let purge = sessions_clone.purge_inactive(30);
                crate::supervision::guarded_async("Purge des sessions IA", purge).await;
            }
        });
    }
}
