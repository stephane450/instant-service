/*
 * Copyright 2025 StÃ©phane Berruer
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

use crate::ai::database::bm25_tokenize;
use crate::ai::{AiConfig, AiDatabase, OllamaClient};
use chrono::Utc;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use tokenizers::Tokenizer;

/// Processeur de documents
pub struct DocumentProcessor {
    config: Arc<AiConfig>,
    ollama: Arc<OllamaClient>,
    tokenizer: Tokenizer,
}

impl DocumentProcessor {
    pub fn new(config: Arc<AiConfig>, ollama: Arc<OllamaClient>) -> Self {
        let mut tokenizer = Tokenizer::from_file(&config.tokenizer_path).unwrap_or_else(|e| {
            panic!(
                "Impossible de charger le tokeniseur '{}': {}",
                config.tokenizer_path, e
            )
        });
        // DÃ©sactiver la troncature pour que encode() retourne tous les tokens du texte,
        // permettant au chunking avec overlap de fonctionner correctement sur l'intÃ©gralitÃ© du document.
        tokenizer
            .with_truncation(None)
            .unwrap_or_else(|e| panic!("Impossible de dÃ©sactiver la troncature: {}", e));
        Self {
            config,
            ollama,
            tokenizer,
        }
    }

    /// Calcule le hash SHA256 d'un buffer
    pub fn calculate_hash(data: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(data);
        format!("{:x}", hasher.finalize())
    }

    /// Calcule le hash SHA256 d'un fichier
    pub async fn calculate_file_hash(
        &self,
        path: &Path,
    ) -> Result<String, Box<dyn std::error::Error>> {
        let content = tokio::fs::read(path).await?;
        Ok(Self::calculate_hash(&content))
    }

    /// Extrait le texte d'un fichier
    pub async fn extract_text(&self, path: &Path) -> Result<String, Box<dyn std::error::Error>> {
        let extension = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        match extension.as_str() {
            "pdf" => self.extract_pdf_text(path).await,
            "txt" => self.extract_txt_text(path).await,
            "md" => self.extract_txt_text(path).await,
            _ => Err(format!("Format non supporté: {}", extension).into()),
        }
    }

    /// Extrait le texte d'un PDF
    async fn extract_pdf_text(&self, path: &Path) -> Result<String, Box<dyn std::error::Error>> {
        let bytes = tokio::fs::read(path).await?;

        // Isoler l'extraction dans un thread bloquant pour attraper les panics
        let result = tokio::task::spawn_blocking(move || {
            std::panic::catch_unwind(|| pdf_extract::extract_text_from_mem(&bytes))
        })
        .await;

        match result {
            Ok(Ok(Ok(text))) => Ok(text),
            Ok(Ok(Err(e))) => {
                // Erreur normale de pdf-extract
                Err(format!(
                    "Impossible d'extraire le texte du PDF: {}. \
                    Ce PDF peut être chiffré ou utiliser un format non supporté.",
                    e
                )
                .into())
            }
            Ok(Err(_)) => {
                // Panic attrapÃ©
                Err(
                    "Erreur lors de l'extraction du PDF (format corrompu ou invalide). \
                     Le fichier sera ignorÃ©."
                        .into(),
                )
            }
            Err(e) => {
                // Erreur de tokio (trÃ¨s rare)
                Err(format!("Erreur du thread d'extraction: {}", e).into())
            }
        }
    }

    /// Extrait le texte d'un fichier texte (UTF-8 ou Windows-1252 en repli)
    async fn extract_txt_text(&self, path: &Path) -> Result<String, Box<dyn std::error::Error>> {
        let bytes = tokio::fs::read(path).await?;
        // Essayer UTF-8 d'abord
        match String::from_utf8(bytes.clone()) {
            Ok(text) => Ok(text),
            Err(_) => {
                // Repli sur Windows-1252 (encodage courant des fichiers Windows/franÃ§ais)
                let (cow, _encoding, had_errors) = encoding_rs::WINDOWS_1252.decode(&bytes);
                if had_errors {
                    eprintln!(
                        "  -> Conversion depuis Windows-1252 avec des caractÃ¨res non reconnus"
                    );
                }
                println!("  -> Fichier converti depuis Windows-1252 vers UTF-8");
                Ok(cow.into_owned())
            }
        }
    }

    // Mots issus de garbage PDF (base64, hex, blobs) : ignorÃ©s s'ils dÃ©passent cette longueur.
    const MAX_WORD_CHARS: usize = 80;

    /// DÃ©coupe un texte en chunks basÃ©s sur les tokens (WordPiece, compatible nomic-embed-text).
    /// - Les "mots" de plus de MAX_WORD_CHARS sont ignorÃ©s (artefacts PDF).
    /// - chunk_size et chunk_overlap sont en **tokens**.
    pub fn chunk_text(&self, text: &str) -> Vec<String> {
        // Filtrer les artefacts PDF avant tout dÃ©coupage
        let clean: String = text
            .split_whitespace()
            .filter(|w| w.chars().count() <= Self::MAX_WORD_CHARS)
            .collect::<Vec<_>>()
            .join(" ");

        let chunk_size = self.config.chunk_size;
        let overlap = self.config.chunk_overlap;
        let step = if chunk_size > overlap {
            chunk_size - overlap
        } else {
            chunk_size
        };

        // Tokeniser tout le texte nettoyÃ© d'un seul coup (sans troncature)
        let encoding = match self.tokenizer.encode(clean.as_str(), false) {
            Ok(enc) => enc,
            Err(e) => {
                eprintln!("Erreur tokenisation: {}", e);
                return Vec::new();
            }
        };
        let ids = encoding.get_ids();
        // Les offsets (byte_start, byte_end) de chaque token dans `clean`
        let offsets = encoding.get_offsets();
        let total = ids.len();
        if total == 0 {
            return Vec::new();
        }

        let mut chunks = Vec::new();
        let mut start = 0usize;

        while start < total {
            let end = std::cmp::min(start + chunk_size, total);

            // Extraire la tranche de texte original (nettoyÃ©) correspondant aux tokens
            let byte_start = offsets[start].0;
            let byte_end = offsets[end - 1].1;
            let chunk_text = clean[byte_start..byte_end].trim();

            if !chunk_text.is_empty() {
                chunks.push(chunk_text.to_string());
            }

            if end >= total {
                break;
            }
            start += step;
        }

        chunks
    }

    /// Traite des octets reÃ§us en mÃ©moire (upload navigateur)
    pub async fn process_bytes(
        &self,
        filename: &str,
        data: Vec<u8>,
        database: Arc<AiDatabase>,
        topic_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let file_hash = Self::calculate_hash(&data);
        let file_size = data.len() as i64;

        if database.document_exists(&file_hash).await? {
            println!(
                "[{}] DÃ©jÃ  indexÃ©, ignorÃ©",
                Utc::now().format("%H:%M:%S")
            );
            return Ok(());
        }

        // Écrit dans un fichier temporaire pour fournir un chemin à extract_text.
        let tmp_path = std::env::temp_dir().join(filename);
        tokio::fs::write(&tmp_path, &data).await?;
        let text = self.extract_text(&tmp_path).await;
        // Supprime le fichier de façon synchrone pour éviter de conserver `text` (Box<dyn Error>) au-delà d'un await.
        let _ = std::fs::remove_file(&tmp_path);
        let text = text.map_err(|e| e.to_string())?;

        self.process_content(
            filename, &data, file_hash, file_size, text, database, topic_id,
        )
        .await
    }

    /// Traite un fichier complet (extraction + chunking + stockage)
    pub async fn process_file(
        &self,
        path: &Path,
        database: Arc<AiDatabase>,
        topic_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let filename = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Nom de fichier invalide")?;

        println!(
            "[{}] Traitement: {}",
            Utc::now().format("%H:%M:%S"),
            filename
        );

        let content = tokio::fs::read(path).await?;
        let file_hash = Self::calculate_hash(&content);
        let file_size = content.len() as i64;

        if database.document_exists(&file_hash).await? {
            println!(
                "[{}] DÃ©jÃ  indexÃ©, ignorÃ©",
                Utc::now().format("%H:%M:%S")
            );
            return Ok(());
        }

        let text = self.extract_text(path).await?;
        self.process_content(
            filename, &content, file_hash, file_size, text, database, topic_id,
        )
        .await
    }

    /// Indexe le texte extrait, quelle que soit sa provenance.
    async fn process_content(
        &self,
        filename: &str,
        _data: &[u8],
        file_hash: String,
        file_size: i64,
        text: String,
        database: Arc<AiDatabase>,
        topic_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let text_size = text.len();
        println!(
            "[{}]   â†³ Extraction: {} caractÃ¨res",
            Utc::now().format("%H:%M:%S"),
            text_size
        );

        let chunks = self.chunk_text(&text);
        println!(
            "[{}]   â†³ Chunking: {} chunks gÃ©nÃ©rÃ©s",
            Utc::now().format("%H:%M:%S"),
            chunks.len()
        );

        let extension = Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let doc_id = database
            .insert_document(
                topic_id,
                filename,
                &file_hash,
                file_size,
                chunks.len() as i32,
                &extension,
            )
            .await?;

        println!(
            "[{}]   Embedding: {} chunks...",
            Utc::now().format("%H:%M:%S"),
            chunks.len()
        );
        for (i, chunk) in chunks.iter().enumerate() {
            let embedding = self
                .ollama
                .embed(chunk)
                .await
                .map_err(|e| format!("Erreur embedding chunk {}: {}", i, e))?;

            let tokens = bm25_tokenize(chunk);
            let token_count = tokens.len() as u32;
            let mut term_freqs: HashMap<String, u32> = HashMap::new();
            for token in &tokens {
                *term_freqs.entry(token.clone()).or_insert(0) += 1;
            }

            let chunk_id = database
                .insert_chunk(doc_id, i as i32, None, chunk, &embedding, token_count)
                .await?;
            database.insert_chunk_terms(chunk_id, &term_freqs).await?;
            database.bm25_corpus_add(&term_freqs).await?;
        }

        println!("[{}]   â†³ Stockage: OK", Utc::now().format("%H:%M:%S"));
        println!("[{}] TerminÃ©", Utc::now().format("%H:%M:%S"));

        Ok(())
    }
}
