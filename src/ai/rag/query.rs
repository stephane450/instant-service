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

//! Exécute la recherche RAG hybride et la génération de réponse en flux.
//! Les sources, fragments, erreurs et mesures sont transmis sous forme d’événements typés.

use super::{RagStep, SearchMode};
use crate::ai::{
    providers::ollama::{GenerationMetrics, StreamEvent},
    AiState, QueryMetrics,
};
use futures::StreamExt;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Informations sur un extrait retenu et présenté à l’utilisateur.
#[derive(Debug, serde::Serialize)]
pub(crate) struct QuerySource {
    pub document: String,
    pub page: Option<i32>,
    pub score: f32,
    pub chunk: String,
}

/// Bilan de la génération transmis après le dernier fragment.
#[derive(Debug)]
pub(crate) struct QueryCompletion {
    pub total_ms: u128,
    pub sources_count: usize,
    pub metrics: Option<GenerationMetrics>,
}

/// Événements produits par la recherche, indépendamment du transport HTTP.
#[derive(Debug)]
pub(crate) enum QueryEvent {
    Sources(Vec<QuerySource>),
    Token(String),
    Done(QueryCompletion),
    Error(String),
}

/// Capture le sujet et l’historique puis lance la recherche dans une tâche.
/// Le canal borne les événements en attente du lecteur.
pub(crate) async fn stream(
    ai_state: Arc<AiState>,
    session_id: String,
    question: String,
    search_mode: SearchMode,
) -> mpsc::Receiver<QueryEvent> {
    // Fige les dix derniers tours et le sujet avant de lancer la tâche.
    let (history, topic_id, topic_name) = ai_state
        .sessions
        .with_session(&session_id, |session| {
            (
                session.recent_history(10).to_vec(),
                session.topic_id,
                session.topic_name.clone(),
            )
        })
        .await;

    let (tx, rx) = mpsc::channel(100);

    tokio::spawn(async move {
        let total_start = std::time::Instant::now();
        let mut steps = Vec::new();

        // Étape 1 : embedding
        let step_start = std::time::Instant::now();
        let query_embedding = match ai_state.ollama.embed(&question).await {
            Ok(emb) => emb,
            Err(e) => {
                let _ = tx.send(QueryEvent::Error(e)).await;
                return;
            }
        };
        steps.push(RagStep {
            name: "embedding",
            duration_ms: step_start.elapsed().as_millis(),
        });

        // Étape 2 : chargement des chunks (filtré par topic si défini, puis par mode de recherche)
        let step_start = std::time::Instant::now();
        let chunks = match ai_state.database.get_all_embedded_chunks(topic_id).await {
            Ok(c) => search_mode.filter_chunks(c),
            Err(e) => {
                let _ = tx.send(QueryEvent::Error(e)).await;
                return;
            }
        };
        steps.push(RagStep {
            name: "load_chunks",
            duration_ms: step_start.elapsed().as_millis(),
        });

        if chunks.is_empty() {
            let _ = tx
                .send(QueryEvent::Error(
                    "Aucun document indexé pour ce mode de recherche.".into(),
                ))
                .await;
            return;
        }

        // Étape 3a : cosine
        let step_start = std::time::Instant::now();
        let embed_scores: Vec<f32> = chunks
            .iter()
            .map(|c| super::cosine_similarity(&query_embedding, &c.embedding))
            .collect();
        steps.push(RagStep {
            name: "cosine_search",
            duration_ms: step_start.elapsed().as_millis(),
        });

        // Étape 3b : BM25 hybride
        let (final_scores, bm25_raw_cached) = if ai_state.config.hybrid_search {
            let step_start = std::time::Instant::now();
            let bm25_raw = match super::bm25_scores_precomputed(
                &question,
                &chunks,
                &ai_state.database,
                ai_state.config.bm25_k1,
                ai_state.config.bm25_b,
                topic_id,
            )
            .await
            {
                Ok(s) => s,
                Err(e) => {
                    let _ = tx.send(QueryEvent::Error(e)).await;
                    return;
                }
            };
            steps.push(RagStep {
                name: "bm25_search",
                duration_ms: step_start.elapsed().as_millis(),
            });
            let embed_norm = super::normalize_scores(&embed_scores);
            let bm25_norm = super::normalize_scores(&bm25_raw);
            let scores = embed_norm
                .iter()
                .zip(bm25_norm.iter())
                .map(|(e, b)| {
                    (1.0 - ai_state.config.bm25_weight) * e + ai_state.config.bm25_weight * b
                })
                .collect();
            (scores, Some(bm25_raw))
        } else {
            (embed_scores.clone(), None)
        };

        let mut scored: Vec<(f32, &_)> = final_scores
            .iter()
            .zip(chunks.iter())
            .map(|(s, c)| (*s, c))
            .collect();
        scored.sort_unstable_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));

        // Cosinus brut par chunk : base du filtrage de pertinence (stable quel que soit le
        // nombre de chunks candidats, contrairement au score hybride normalisé qui ne sert
        // qu'au classement)
        let raw_cosine_by_id: std::collections::HashMap<i64, f32> = chunks
            .iter()
            .zip(embed_scores.iter())
            .map(|(c, s)| (c.id, *s))
            .collect();

        // === DEBUG scores ===
        let step_start = std::time::Instant::now();
        if ai_state.config.hybrid_search {
            let embed_norm = super::normalize_scores(&embed_scores);
            let bm25_raw = bm25_raw_cached.as_ref().unwrap();
            let bm25_norm = super::normalize_scores(bm25_raw);
            println!("\n=== DEBUG HYBRID top-20 ===");
            for (i, (fs, chunk)) in scored.iter().take(20).enumerate() {
                let idx = chunks.iter().position(|c| std::ptr::eq(c, *chunk)).unwrap();
                let m = if super::passes_relevance(&ai_state.config, chunk, embed_scores[idx], *fs)
                    && i < search_mode.top_k(&ai_state.config)
                {
                    "+"
                } else {
                    " "
                };
                println!(
                    "{}{:>2} final={:.5} cos={:.5}(norm={:.5}) bm25={:.4}(norm={:.5}) {}",
                    m,
                    i + 1,
                    fs,
                    embed_scores[idx],
                    embed_norm[idx],
                    bm25_raw[idx],
                    bm25_norm[idx],
                    &chunk.document_filename
                );
            }
        } else {
            println!("\n=== DEBUG COSINE top-20 ===");
            for (i, (fs, chunk)) in scored.iter().take(20).enumerate() {
                let m = if super::passes_relevance(&ai_state.config, chunk, *fs, *fs)
                    && i < search_mode.top_k(&ai_state.config)
                {
                    "+"
                } else {
                    " "
                };
                println!(
                    "{}{:>2} cos={:.5} {}",
                    m,
                    i + 1,
                    fs,
                    chunk.document_filename
                );
            }
        }

        // Filtrage par seuil propre à chaque source (cosinus brut pour la base de connaissance,
        // score final normalisé/combiné pour le RAG documentaire, voir passes_relevance), puis
        // coupure finale par le top_k du mode courant (top_k_knowledge en mode connaissance
        // seule, top_k classique en mode RAG seul ou combiné)
        let top: Vec<_> = scored
            .iter()
            .filter(|(final_score, c)| {
                let raw_cosine = raw_cosine_by_id.get(&c.id).copied().unwrap_or(0.0);
                super::passes_relevance(&ai_state.config, c, raw_cosine, *final_score)
            })
            .take(search_mode.top_k(&ai_state.config))
            .collect();

        if top.is_empty() {
            let _ = tx
                .send(QueryEvent::Error("Aucun extrait pertinent trouvé.".into()))
                .await;
            return;
        }

        // Envoyer les sources
        let sources: Vec<QuerySource> = top
            .iter()
            .map(|(score, c)| QuerySource {
                document: c.document_filename.clone(),
                page: c.page_number,
                score: *score,
                chunk: c.text.chars().take(200).collect(),
            })
            .collect();
        let sources_count = sources.len();
        let _ = tx.send(QueryEvent::Sources(sources)).await;

        // Étape 4 : génération
        let context_chunks: Vec<(String, String, Option<i32>)> = top
            .iter()
            .map(|(_, c)| (c.document_filename.clone(), c.text.clone(), c.page_number))
            .collect();
        steps.push(RagStep {
            name: "prepare_context",
            duration_ms: step_start.elapsed().as_millis(),
        });

        let gen_start = std::time::Instant::now();
        let token_stream = match ai_state
            .ollama
            .generate_with_context_stream(&question, &context_chunks, &history)
            .await
        {
            Ok(s) => s,
            Err(e) => {
                let _ = tx.send(QueryEvent::Error(e)).await;
                return;
            }
        };

        let mut full_answer = String::new();
        let mut ollama_metrics: Option<GenerationMetrics> = None;

        tokio::pin!(token_stream);
        while let Some(ev) = token_stream.next().await {
            match ev {
                Ok(StreamEvent::Token(token)) => {
                    full_answer.push_str(&token);
                    if tx.send(QueryEvent::Token(token)).await.is_err() {
                        return;
                    }
                }
                Ok(StreamEvent::Metrics(m)) => {
                    ollama_metrics = Some(m);
                }
                Err(e) => {
                    let _ = tx.send(QueryEvent::Error(e)).await;
                    return;
                }
            }
        }
        steps.push(RagStep {
            name: "generation",
            duration_ms: gen_start.elapsed().as_millis(),
        });

        // Enregistrer la conversation
        ai_state
            .sessions
            .with_session(&session_id, |session| {
                session.push_turn(&question, &full_answer);
            })
            .await;

        let total_ms = total_start.elapsed().as_millis();
        let _ = tx
            .send(QueryEvent::Done(QueryCompletion {
                total_ms,
                sources_count,
                metrics: ollama_metrics,
            }))
            .await;

        // Conserve les mesures des cent dernières recherches.
        let query_metrics = QueryMetrics {
            question: question.clone(),
            total_ms,
            steps,
            chunks_found: sources_count,
            topic_name: topic_name.clone(),
        };
        let mut hist = ai_state.query_history.lock().await;
        hist.entries.push(query_metrics);
        if hist.entries.len() > 100 {
            hist.entries.remove(0);
        }
    });

    rx
}
