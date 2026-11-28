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

//! Module Knowledge Base - Indexation des connaissances comme chunks RAG
//!
//! Les connaissances saisies manuellement sont converties en documents/chunks
//! dans la base RAG pour être recherchables par le LLM.

use crate::ai::database::{bm25_tokenize, AiDatabase};
use crate::ai::providers::ollama::OllamaClient;
use std::collections::HashMap;
use std::sync::Arc;

/// Indexe une connaissance comme document/chunk RAG
///
/// Étapes :
/// 1. Crée un "document virtuel" avec format = "knowledge"
/// 2. Génère l'embedding du contenu
/// 3. Insère le chunk avec métadonnées
/// 4. Indexe les termes BM25
pub async fn index_knowledge_as_chunk(
    database: &Arc<AiDatabase>,
    ollama: &Arc<OllamaClient>,
    knowledge_id: i64,
    topic_id: i64,
    title: &str,
    content: &str,
) -> Result<(), String> {
    // Nom de fichier virtuel pour la connaissance
    let virtual_filename = format!("knowledge:{}:{}", knowledge_id, title);

    // Hash unique basé sur l'ID
    let file_hash = format!("knowledge_{}", knowledge_id);

    // Texte complet à indexer (titre + contenu)
    let full_text = format!("{}\n\n{}", title, content);

    // Vérifier si le document existe déjà (mise à jour)
    if database
        .document_exists(&file_hash)
        .await
        .map_err(|e| e.to_string())?
    {
        // Supprimer l'ancien document (sera recréé)
        if let Some(doc) = database
            .get_document_by_hash(&file_hash)
            .await
            .map_err(|e| e.to_string())?
        {
            database
                .delete_document(doc.id)
                .await
                .map_err(|e| e.to_string())?;
        }
    }

    // Insérer le document virtuel
    let document_id = database
        .insert_document(
            topic_id,
            &virtual_filename,
            &file_hash,
            full_text.len() as i64,
            1, // 1 seul chunk par connaissance
            "knowledge",
        )
        .await
        .map_err(|e| e.to_string())?;

    // Générer l'embedding
    let embedding = ollama.embed(&full_text).await.map_err(|e| e.to_string())?;

    // Tokeniser pour BM25
    let tokens = bm25_tokenize(&full_text);
    let token_count = tokens.len() as u32;

    // Calculer les fréquences des termes
    let mut term_freqs: HashMap<String, u32> = HashMap::new();
    for token in &tokens {
        *term_freqs.entry(token.clone()).or_insert(0) += 1;
    }

    // Insérer le chunk
    let chunk_id = database
        .insert_chunk(
            document_id,
            0,    // chunk_index = 0 (un seul chunk)
            None, // pas de page
            &full_text,
            &embedding,
            token_count,
        )
        .await
        .map_err(|e| e.to_string())?;

    // Indexer les termes BM25
    database
        .insert_chunk_terms(chunk_id, &term_freqs)
        .await
        .map_err(|e| e.to_string())?;
    database
        .bm25_corpus_add(&term_freqs)
        .await
        .map_err(|e| e.to_string())?;

    println!("[OK] Connaissance #{} indexée : {}", knowledge_id, title);

    Ok(())
}

/// Supprime l'indexation d'une connaissance
pub async fn remove_knowledge_from_index(
    database: &Arc<AiDatabase>,
    knowledge_id: i64,
) -> Result<(), String> {
    let file_hash = format!("knowledge_{}", knowledge_id);

    if let Some(doc) = database
        .get_document_by_hash(&file_hash)
        .await
        .map_err(|e| e.to_string())?
    {
        database
            .delete_document(doc.id)
            .await
            .map_err(|e| e.to_string())?;
        println!("[OK] Connaissance #{} retirée de l'index", knowledge_id);
    }

    Ok(())
}
