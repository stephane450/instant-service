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

//! Pipeline RAG : embedding → recherche hybride → génération
//!
//! Ce module contient toute la logique métier de la recherche et génération.
//! Il est indépendant de la couche HTTP.
//!
//! ## Recherche hybride (embedding + BM25)
//!
//! La recherche peut fonctionner en deux modes, configurables via `config.json` :
//!
//! ### Mode vectoriel seul (`hybrid_search: false`)
//! Score = similarité cosinus entre l'embedding de la requête et celui du chunk.
//! Capture bien la similarité sémantique, mais peut rater les correspondances exactes
//! sur des termes métier, noms propres ou identifiants.
//!
//! ### Mode hybride (`hybrid_search: true`)
//! Combine deux signaux complémentaires par score linéaire pondéré :
//!
//! ```
//! score_final = (1 - bm25_weight) × cosine_norm + bm25_weight × bm25_norm
//! ```
//!
//! Les deux scores sont d'abord normalisés en [0, 1] par min-max avant d'être
//! combinés, pour les rendre comparables.
//!
//! **BM25** (Best Match 25) est un modèle probabiliste de recherche lexicale :
//! - Mesure la fréquence des termes de la requête dans chaque chunk (TF)
//! - Pondère par rareté du terme dans le corpus (IDF)
//! - `k1` contrôle la saturation du TF (valeur typique : 1.2)
//! - `b` contrôle la normalisation par longueur du document (valeur typique : 0.75)
//!
//! Le filtre de pertinence n'utilise pas la même échelle selon la provenance du chunk
//! (voir [`passes_relevance`]) :
//! - chunks documentaires classiques : `min_similarity` s'applique au **score final**
//!   (normalisé, éventuellement combiné à BM25) — c'est l'échelle sur laquelle ce seuil a
//!   été calibré, et elle reste stable avec un corpus de taille suffisante ;
//! - chunks de base de connaissance (format "knowledge") : `min_similarity_knowledge`
//!   s'applique au **cosinus brut**, car il y a en général peu d'entrées et une
//!   normalisation min-max par requête y serait instable (le pire du lot tomberait
//!   toujours à 0.0 et le meilleur à 1.0, même si tous sont réellement pertinents).
//! Idem pour la coupure finale : `top_k` (RAG classique) vs `top_k_knowledge` (base de
//! connaissance seule) — le mode combiné RAG + base de connaissance applique le seuil de
//! chaque source puis coupe avec `top_k` classique.
//!
//! ### Paramètres config.json
//! | Paramètre                  | Rôle                                              | Défaut |
//! |-----------------------------|---------------------------------------------------|--------|
//! | `hybrid_search`             | Active la recherche hybride                       | false  |
//! | `bm25_weight`               | Part du BM25 dans le score final (0.0–1.0)        | 0.3    |
//! | `bm25_k1`                   | Saturation TF                                     | 1.2    |
//! | `bm25_b`                    | Normalisation par longueur de document            | 0.75   |
//! | `top_k_knowledge`           | Coupure top-k pour la base de connaissance seule   | 20     |
//! | `min_similarity_knowledge`  | Seuil de similarité pour la base de connaissance   | 0.50   |

use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

use super::config::AiConfig;
use super::database::{bm25_tokenize, AiDatabase, EmbeddedChunk};
pub(crate) mod query;
pub(crate) mod session;

/// Durée d’une étape de la recherche ou de la génération.
#[derive(Debug, Clone, Serialize)]
pub struct RagStep {
    pub name: &'static str,
    pub duration_ms: u128,
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm_a == 0.0 || norm_b == 0.0 {
        0.0
    } else {
        dot / (norm_a * norm_b)
    }
}

/// Tokenisation simple pour BM25 : passage en minuscules et split sur les
/// caractères non-alphanumériques. Identique à `bm25_tokenize` dans database,
/// ré-exportée ici pour tokeniser la requête de la même façon qu'à l'ingestion.
///
/// Calcule les scores BM25 pour chaque chunk à partir des données précalculées.
///
/// Pour chaque terme de la requête :
/// - df lu depuis `bm25_corpus` (requête SQL filtrée sur les termes de la requête)
/// - tf lu depuis `chunk_terms` (idem, filtré)
/// - token_count (dl) chargé avec le chunk depuis la base
/// - avg_dl et N calculés sur les chunks déjà en mémoire
pub async fn bm25_scores_precomputed(
    query: &str,
    chunks: &[EmbeddedChunk],
    database: &Arc<AiDatabase>,
    k1: f32,
    b: f32,
    topic_id: Option<i64>,
) -> Result<Vec<f32>, String> {
    let query_terms = bm25_tokenize(query);
    let n = chunks.len();
    if n == 0 || query_terms.is_empty() {
        return Ok(vec![0.0; n]);
    }

    let avg_dl = chunks.iter().map(|c| c.token_count as f32).sum::<f32>() / n as f32;
    let chunk_pos: HashMap<i64, usize> =
        chunks.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    let df_map = database
        .bm25_get_df_for_terms(&query_terms)
        .await
        .map_err(|e| e.to_string())?;
    let tf_map = database
        .bm25_get_tfs_for_terms(&query_terms, topic_id)
        .await
        .map_err(|e| e.to_string())?;

    let mut scores = vec![0.0f32; n];

    for term in &query_terms {
        let df = *df_map.get(term).unwrap_or(&0) as f32;
        if df == 0.0 {
            continue;
        }
        let idf = ((n as f32 - df + 0.5) / (df + 0.5) + 1.0).ln();

        if let Some(chunk_tfs) = tf_map.get(term) {
            for (&chunk_id, &tf) in chunk_tfs {
                if let Some(&idx) = chunk_pos.get(&chunk_id) {
                    let dl = chunks[idx].token_count as f32;
                    let tf = tf as f32;
                    let tf_norm = (tf * (k1 + 1.0)) / (tf + k1 * (1.0 - b + b * dl / avg_dl));
                    scores[idx] += idf * tf_norm;
                }
            }
        }
    }

    Ok(scores)
}

/// Détermine si un chunk franchit son seuil de pertinence.
///
/// - Chunks de base de connaissance (format "knowledge") : filtrés sur le **cosinus brut**
///   contre `min_similarity_knowledge`. Il y a en général peu d'entrées, donc une
///   normalisation min-max par requête serait instable (le pire du lot tomberait toujours
///   à 0.0 et le meilleur à 1.0, même si tous sont réellement pertinents).
/// - Chunks documentaires classiques : filtrés sur le **score final** (normalisé,
///   éventuellement combiné avec BM25) contre `min_similarity`. Le corpus est en général
///   plus large, la normalisation par requête y est stable, et c'est sur cette échelle que
///   `min_similarity` a été calibré : un chunk avec un cosinus modéré mais une forte
///   correspondance lexicale (BM25) doit pouvoir rester pertinent.
pub fn passes_relevance(
    config: &AiConfig,
    chunk: &EmbeddedChunk,
    raw_cosine: f32,
    final_score: f32,
) -> bool {
    if chunk.document_format == "knowledge" {
        raw_cosine >= config.min_similarity_knowledge
    } else {
        final_score >= config.min_similarity
    }
}

/// Mode de requêtage RAG, choisi par le client pour chaque question.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    /// RAG documentaire classique uniquement (exclut les chunks "knowledge")
    Rag,
    /// Base de connaissance uniquement (chunks "knowledge" seulement)
    Knowledge,
    /// RAG + base de connaissance combinés, coupure finale par `top_k` classique
    #[default]
    Combined,
}

impl SearchMode {
    /// Ne garde que les chunks pertinents pour ce mode (aucun filtrage en mode combiné)
    pub fn filter_chunks(self, chunks: Vec<EmbeddedChunk>) -> Vec<EmbeddedChunk> {
        match self {
            SearchMode::Rag => chunks
                .into_iter()
                .filter(|c| c.document_format != "knowledge")
                .collect(),
            SearchMode::Knowledge => chunks
                .into_iter()
                .filter(|c| c.document_format == "knowledge")
                .collect(),
            SearchMode::Combined => chunks,
        }
    }

    /// Coupure top-k finale : `top_k_knowledge` en mode connaissance seule, `top_k`
    /// classique sinon (RAG seul ou combiné).
    pub fn top_k(self, config: &AiConfig) -> usize {
        match self {
            SearchMode::Knowledge => config.top_k_knowledge,
            SearchMode::Rag | SearchMode::Combined => config.top_k,
        }
    }
}

/// Normalise un vecteur de scores dans [0, 1] par min-max.
/// Nécessaire pour rendre les scores BM25 et cosinus comparables avant combinaison.
pub fn normalize_scores(scores: &[f32]) -> Vec<f32> {
    let min = scores.iter().cloned().fold(f32::INFINITY, f32::min);
    let max = scores.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
    if (max - min) < f32::EPSILON {
        return vec![0.0; scores.len()];
    }
    scores.iter().map(|s| (s - min) / (max - min)).collect()
}
