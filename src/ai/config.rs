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

use serde::{Deserialize, Serialize};

/// Configuration du module Instant Assistant
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiConfig {
    /// Activer le module AI
    pub enabled: bool,

    /// Chemin du répertoire contenant les documents à ingérer
    pub to_ingest_path: String,

    /// Chemin du répertoire où archiver les documents ingérés
    pub indexed_path: String,

    /// Chemin de la base de données SQLite
    pub database_path: String,

    /// URL du serveur Ollama
    pub ollama_url: String,

    /// Nom du modèle Ollama à utiliser pour la génération
    pub ollama_model: String,

    /// Nom du modèle Ollama à utiliser pour les embeddings
    pub embedding_model: String,

    /// Chemin vers le fichier tokenizer.json (HuggingFace format)
    pub tokenizer_path: String,

    /// Taille des chunks en tokens
    pub chunk_size: usize,

    /// Overlap entre chunks en tokens
    pub chunk_overlap: usize,

    /// Formats de fichiers supportés
    pub supported_formats: Vec<String>,

    /// Nombre de résultats à retourner lors d'une recherche (RAG documentaire classique,
    /// et coupure finale du mode combiné RAG + base de connaissance)
    pub top_k: usize,

    /// Score de similarité cosinus minimum (0.0 à 1.0) pour inclure un chunk documentaire
    pub min_similarity: f32,

    /// Nombre de résultats à retourner lors d'une recherche sur la base de connaissance seule
    /// (chaque connaissance = 1 chunk condensé ; on en garde davantage que `top_k` pour
    /// compenser la perte de granularité sémantique par rapport à des chunks de documents)
    pub top_k_knowledge: usize,

    /// Score de similarité minimum pour inclure un chunk de base de connaissance
    /// (seuil plus bas que `min_similarity` car le contenu condensé produit des scores
    /// cosinus généralement plus faibles qu'un passage de document détaillé)
    pub min_similarity_knowledge: f32,

    /// Activer la recherche hybride (embedding + BM25)
    pub hybrid_search: bool,

    /// Poids du score BM25 dans le score hybride (0.0 = pur embedding, 1.0 = pur BM25)
    /// Le poids de l'embedding est automatiquement (1.0 - bm25_weight)
    pub bm25_weight: f32,

    /// Paramètre k1 de BM25 (saturation de la fréquence des termes, typiquement 1.2–2.0)
    pub bm25_k1: f32,

    /// Paramètre b de BM25 (normalisation par longueur du document, typiquement 0.75)
    pub bm25_b: f32,

    /// Timeout pour les requêtes Ollama en secondes
    pub ollama_timeout_secs: u64,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            to_ingest_path: "documents/to_ingest".to_string(),
            indexed_path: "documents/indexed".to_string(),
            database_path: "data/ai/index.db".to_string(),
            ollama_url: "http://localhost:11434".to_string(),
            ollama_model: "qwen3:8b".to_string(),
            embedding_model: "nomic-embed-text:latest".to_string(),
            tokenizer_path: "data/ai/tokenizer.json".to_string(),
            chunk_size: 512,
            chunk_overlap: 128,
            supported_formats: vec!["pdf".to_string(), "txt".to_string(), "md".to_string()],
            top_k: 5,
            min_similarity: 0.60,
            top_k_knowledge: 20,
            min_similarity_knowledge: 0.50,
            hybrid_search: true,
            bm25_weight: 0.3,
            bm25_k1: 1.2,
            bm25_b: 0.75,
            ollama_timeout_secs: 30,
        }
    }
}

impl AiConfig {
    /// Charge la configuration depuis un fichier JSON si il existe,
    /// sinon écrit le fichier avec les valeurs par défaut et retourne celles-ci.
    ///
    /// `path` doit déjà être résolu par l'appelant (ex. `config_paths::find_config_file_str`) :
    /// ne PAS le passer à `adapt_relative_path_str` ici, sinon un chemin déjà préfixé par
    /// "../" (cas service Windows, cwd = bin/) se retrouve préfixé une seconde fois et pointe
    /// un niveau trop haut, ce qui fait toujours échouer la recherche du fichier.
    pub fn load_or_create(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        if std::path::Path::new(path).exists() {
            let content = std::fs::read_to_string(path)?;
            let mut config: Self = serde_json::from_str(&content)?;
            config.adapt_paths();
            println!("[OK] Configuration AI chargée depuis: {}", path);
            Ok(config)
        } else {
            let mut config = Self::default();
            config.adapt_paths();
            if let Some(parent) = std::path::Path::new(path).parent() {
                std::fs::create_dir_all(parent)?;
            }
            let content = serde_json::to_string_pretty(&config)?;
            std::fs::write(path, content)?;
            println!("[OK] Configuration AI créée: {}", path);
            Ok(config)
        }
    }

    /// Adapte tous les chemins relatifs en fonction du répertoire d'exécution
    /// (ajoute "../" si on est dans un dossier bin/)
    pub fn adapt_paths(&mut self) {
        self.to_ingest_path = crate::config_paths::adapt_relative_path_str(&self.to_ingest_path);
        self.indexed_path = crate::config_paths::adapt_relative_path_str(&self.indexed_path);
        self.database_path = crate::config_paths::adapt_relative_path_str(&self.database_path);
        self.tokenizer_path = crate::config_paths::adapt_relative_path_str(&self.tokenizer_path);
    }

    /// Charge la configuration depuis un fichier TOML
    pub fn from_file(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Sauvegarde la configuration vers un fichier TOML
    pub fn to_file(&self, path: &str) -> Result<(), Box<dyn std::error::Error>> {
        let content = toml::to_string_pretty(self)?;
        std::fs::write(path, content)?;
        Ok(())
    }
}
