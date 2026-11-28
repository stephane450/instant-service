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

//! Adapte les appels d’embedding, de génération et de conversation au service Ollama.
//!
//! La génération de l’assistant utilise le modèle configuré, le contrat JSON
//! de la compétence et une image facultative. Les appels documentaires
//! assemblent des extraits et l’historique pour l’API de conversation. Le
//! mode continu transmet les fragments et les métriques au consommateur.
//!
//! # Limites
//!
//! Le délai HTTP par défaut est de 120 secondes. La génération structurée
//! demande 300 secondes, une fenêtre de 32 768 jetons, au plus 1 200 jetons
//! en sortie et une température de 0,1.

use futures::stream::Stream;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::ai::rag::session::ChatMessage;

/// Métriques de génération d'Ollama
#[derive(Debug, Clone, Serialize)]
pub struct GenerationMetrics {
    pub prompt_eval_count: i64,
    pub prompt_eval_duration_ns: i64,
    pub eval_count: i64,
    pub eval_duration_ns: i64,
    pub tokens_per_second: f64,
}

/// Événement du stream de génération
#[derive(Debug, Clone)]
pub enum StreamEvent {
    Token(String),
    Metrics(GenerationMetrics),
}

/// Client pour communiquer avec Ollama
pub struct OllamaClient {
    client: Client,
    base_url: String,
    model: String,
    embedding_model: String,
}

#[derive(Debug, Serialize)]
struct EmbedRequest {
    model: String,
    prompt: String,
}

#[derive(Debug, Deserialize)]
struct EmbedResponse {
    embedding: Vec<f32>,
}

#[derive(Debug, Serialize)]
#[allow(dead_code)]
struct GenerateRequest {
    model: String,
    prompt: String,
    stream: bool,
    think: bool,
    format: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    images: Option<[String; 1]>,
    options: GenerateOptions,
}

#[derive(Debug, Serialize)]
struct GenerateOptions {
    num_ctx: u32,
    temperature: f32,
    num_predict: u32,
}

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
struct GenerateResponse {
    response: String,
    done_reason: Option<String>,
}

/// Message pour l'API /api/chat d'Ollama
#[derive(Debug, Serialize)]
struct OllamaChatMessage {
    role: String,
    content: String,
}

#[derive(Debug, Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<OllamaChatMessage>,
    stream: bool,
}

#[derive(Debug, Deserialize)]
struct ChatMessageResponse {
    content: String,
}

/// Réponse streaming d'Ollama (une ligne par token)
#[derive(Debug, Deserialize)]
struct ChatStreamResponse {
    message: ChatMessageResponse,
    done: bool,
    #[serde(default)]
    eval_count: Option<i64>,
    #[serde(default)]
    eval_duration: Option<i64>,
    #[serde(default)]
    prompt_eval_count: Option<i64>,
    #[serde(default)]
    prompt_eval_duration: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct ModelsResponse {
    models: Vec<ModelInfo>,
}

#[derive(Debug, Deserialize)]
struct ModelInfo {
    name: String,
}

impl OllamaClient {
    /// Crée un nouveau client Ollama
    pub fn new(base_url: &str, model: &str, embedding_model: &str) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .unwrap();

        Self {
            client,
            base_url: base_url.to_string(),
            model: model.to_string(),
            embedding_model: embedding_model.to_string(),
        }
    }

    /// Vérifie si Ollama est accessible et si les deux modèles sont disponibles
    pub async fn health_check(&self) -> Result<bool, String> {
        let url = format!("{}/api/tags", self.base_url);

        match self.client.get(&url).send().await {
            Ok(response) if response.status().is_success() => {
                let models: ModelsResponse = response.json().await.map_err(|e| e.to_string())?;
                let gen_ok = models.models.iter().any(|m| m.name.contains(&self.model));
                let emb_ok = models
                    .models
                    .iter()
                    .any(|m| m.name.contains(&self.embedding_model));
                Ok(gen_ok && emb_ok)
            }
            _ => Ok(false),
        }
    }

    /// Génère un vecteur d'embedding pour un texte
    pub async fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        let url = format!("{}/api/embeddings", self.base_url);

        let request = EmbedRequest {
            model: self.embedding_model.clone(),
            prompt: text.to_string(),
        };

        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            return Err(format!("Ollama embed error {}: {}", status, error_text));
        }

        let result: EmbedResponse = response.json().await.map_err(|e| e.to_string())?;
        Ok(result.embedding)
    }

    /// Génère une réponse à partir d'un prompt
    #[allow(dead_code)]
    pub async fn generate(
        &self,
        prompt: &str,
        format: serde_json::Value,
    ) -> Result<String, String> {
        self.generate_with_image(prompt, format, None).await
    }

    /// Demande une réponse structurée en joignant une image de revue si elle est fournie.
    pub(crate) async fn generate_with_image(
        &self,
        prompt: &str,
        format: serde_json::Value,
        image: Option<&str>,
    ) -> Result<String, String> {
        let url = format!("{}/api/generate", self.base_url);

        let request = GenerateRequest {
            model: self.model.clone(),
            prompt: prompt.to_string(),
            stream: false,
            // Une proposition courte suffit pour la prévisualisation de l'éditeur.
            think: false,
            format,
            images: image.map(|image| [image.to_owned()]),
            options: GenerateOptions {
                num_ctx: 32768,
                temperature: 0.1,
                num_predict: 1200,
            },
        };

        let response = self
            .client
            .post(&url)
            .json(&request)
            .timeout(Duration::from_secs(300))
            .send()
            .await
            .map_err(|error| {
                eprintln!("Réponse de génération Ollama : {error}");
                if error.is_timeout() {
                    "Ollama a dépassé le délai de génération.".to_string()
                } else {
                    "La communication avec Ollama a échoué.".to_string()
                }
            })?;

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            eprintln!("Ollama : {status} {error_text}");
            return Err("Ollama a refusé la demande de génération.".into());
        }

        let result: GenerateResponse = response.json().await.map_err(|error| {
            eprintln!("Réponse de génération Ollama : {error}");
            if error.is_timeout() {
                "Ollama a dépassé le délai de génération.".to_string()
            } else {
                "La communication avec Ollama a échoué.".to_string()
            }
        })?;
        if result.done_reason.as_deref() == Some("length") {
            return Err(
                "La proposition dépasse la taille maximale. Réduis le périmètre de la demande."
                    .into(),
            );
        }
        Ok(result.response)
    }

    /// Diffuse la réponse documentaire sous forme d’événements de texte ou de métriques.
    pub async fn generate_with_context_stream(
        &self,
        question: &str,
        context_chunks: &[(String, String, Option<i32>)],
        history: &[ChatMessage],
    ) -> Result<impl Stream<Item = Result<StreamEvent, String>> + Send, String> {
        let url = format!("{}/api/chat", self.base_url);

        // Construit le contexte documentaire transmis au modèle.
        let context = context_chunks
            .iter()
            .map(|(filename, text, page)| {
                if let Some(p) = page {
                    format!("[Source: {} p.{}]\n{}", filename, p, text)
                } else {
                    format!("[Source: {}]\n{}", filename, text)
                }
            })
            .collect::<Vec<_>>()
            .join("\n\n---\n\n");

        let system_content = format!(
            "Tu es un assistant documentaire qui répond toujours en français.

RÈGLES STRICTES :
1. Tu réponds UNIQUEMENT avec les informations trouvées dans la documentation ci-dessous
2. Tu ne fais PAS de cours théorique ou d'explications générales
3. Tu restes CONCIS et DIRECT - tu réponds à la question précise posée
4. Tu cites les documents sources pour appuyer tes réponses
5. Si l'info n'est pas dans la documentation, dis-le clairement et arrête-toi là

FORMAT :
- Utilise du Markdown (titres, listes, gras) pour structurer
- Reste factuel et cite les sources
- Évite les introductions longues et les conclusions génériques

DOCUMENTATION PERTINENTE POUR CETTE QUESTION :
{}",
            context
        );

        let mut messages: Vec<OllamaChatMessage> = Vec::new();

        messages.push(OllamaChatMessage {
            role: "system".to_string(),
            content: system_content,
        });

        for msg in history {
            let role = match msg.role {
                crate::ai::rag::session::Role::User => "user",
                crate::ai::rag::session::Role::Assistant => "assistant",
                crate::ai::rag::session::Role::System => "system",
            };
            messages.push(OllamaChatMessage {
                role: role.to_string(),
                content: msg.content.clone(),
            });
        }

        messages.push(OllamaChatMessage {
            role: "user".to_string(),
            content: question.to_string(),
        });

        let request = ChatRequest {
            model: self.model.clone(),
            messages,
            stream: true, // ← STREAMING ACTIVÉ
        };

        let response = self
            .client
            .post(&url)
            .json(&request)
            .send()
            .await
            .map_err(|e| e.to_string())?;

        if !response.status().is_success() {
            let status = response.status();
            let error_text = response.text().await.unwrap_or_default();
            return Err(format!(
                "Ollama chat stream error {}: {}",
                status, error_text
            ));
        }

        // Convertir le stream de bytes en stream d'événements (tokens ou métriques)
        use futures::StreamExt;

        let token_stream = response
            .bytes_stream()
            .map(move |chunk_result| {
                match chunk_result {
                    Ok(bytes) => {
                        // Les réponses d'Ollama sont des lignes JSON séparées par \n
                        let text = String::from_utf8_lossy(&bytes);
                        let mut events = Vec::new();

                        for line in text.lines() {
                            if line.trim().is_empty() {
                                continue;
                            }

                            match serde_json::from_str::<ChatStreamResponse>(line) {
                                Ok(resp) => {
                                    // Si done=true et qu'on a les métriques, envoyer l'événement Metrics
                                    if resp.done {
                                        if let (Some(eval_count), Some(eval_duration)) =
                                            (resp.eval_count, resp.eval_duration)
                                        {
                                            if eval_count > 0 && eval_duration > 0 {
                                                let tokens_per_second = (eval_count as f64
                                                    * 1_000_000_000.0)
                                                    / eval_duration as f64;
                                                events.push(StreamEvent::Metrics(
                                                    GenerationMetrics {
                                                        prompt_eval_count: resp
                                                            .prompt_eval_count
                                                            .unwrap_or(0),
                                                        prompt_eval_duration_ns: resp
                                                            .prompt_eval_duration
                                                            .unwrap_or(0),
                                                        eval_count,
                                                        eval_duration_ns: eval_duration,
                                                        tokens_per_second,
                                                    },
                                                ));
                                            }
                                        }
                                    } else if !resp.message.content.is_empty() {
                                        // Sinon, envoyer le token
                                        events.push(StreamEvent::Token(resp.message.content));
                                    }
                                }
                                Err(e) => {
                                    return Err(format!("Parse error: {}", e));
                                }
                            }
                        }

                        // Retourner les événements (peut être plusieurs par chunk)
                        Ok(events)
                    }
                    Err(e) => Err(format!("Stream error: {}", e)),
                }
            })
            // Flatten pour avoir un stream d'événements individuels
            .flat_map(|result| match result {
                Ok(events) => futures::stream::iter(events.into_iter().map(Ok)).boxed(),
                Err(e) => futures::stream::once(async move { Err(e) }).boxed(),
            });

        Ok(token_stream)
    }
}
