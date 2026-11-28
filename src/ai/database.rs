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

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use sqlx::Row;
use std::collections::HashMap;
use std::path::Path;

/// Sujet (regroupe un ensemble de documents)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Topic {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub created_at: DateTime<Utc>,
    pub documents_count: i64,
}

/// Entrée de connaissance (donnée structurée saisie manuellement)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Knowledge {
    pub id: i64,
    pub topic_id: i64,
    pub topic_name: String,
    pub title: String,
    pub content: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// Tokenisation BM25 : minuscules + split sur les non-alphanumériques.
/// Utilisée à l'ingestion (pré-calcul) ET à la requête — doit rester identique.
pub fn bm25_tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t: &&str| !t.is_empty())
        .map(|t| t.to_string())
        .collect()
}

/// Représente un document indexé
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: i64,
    pub topic_id: i64,
    pub topic_name: String,
    pub filename: String,
    pub file_hash: String,
    pub file_size: i64,
    pub indexed_at: DateTime<Utc>,
    pub chunks_count: i32,
    pub format: String,
    pub active: bool,
}

/// Chunk avec embedding vectoriel, résultat d'une requête de recherche
#[derive(Debug, Clone)]
pub struct EmbeddedChunk {
    pub id: i64,
    pub document_id: i64,
    pub chunk_index: i32,
    pub page_number: Option<i32>,
    pub text: String,
    pub document_filename: String,
    pub topic_id: i64,
    pub topic_name: String,
    pub embedding: Vec<f32>,
    /// Nombre de tokens BM25 dans ce chunk (longueur dl, précalculée à l'ingestion)
    pub token_count: u32,
    /// Format du document source ("pdf", "txt", "md", "knowledge"...) : permet de
    /// distinguer les chunks de base de connaissance des chunks documentaires classiques
    pub document_format: String,
}

fn embedding_to_blob(embedding: &[f32]) -> Vec<u8> {
    embedding.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn blob_to_embedding(blob: &[u8]) -> Vec<f32> {
    blob.chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// Base de données SQLite pour Instant Assistant
pub struct AiDatabase {
    pool: SqlitePool,
}

impl AiDatabase {
    /// Crée ou ouvre la base de données
    pub async fn new(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        // Créer le répertoire parent si nécessaire
        if let Some(parent) = Path::new(path).parent() {
            tokio::fs::create_dir_all(parent).await?;
        }

        // Utiliser le mode ?mode=rwc pour créer automatiquement le fichier
        let db_url = format!("sqlite:{}?mode=rwc", path);
        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect(&db_url)
            .await?;

        let db = Self { pool };

        // Créer les tables si elles n'existent pas
        db.create_tables().await?;

        Ok(db)
    }

    /// Crée les tables de la base de données
    async fn create_tables(&self) -> Result<(), Box<dyn std::error::Error>> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS topics (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL UNIQUE,
                description TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS documents (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                topic_id INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
                filename TEXT NOT NULL,
                file_hash TEXT NOT NULL UNIQUE,
                file_size INTEGER NOT NULL,
                indexed_at TEXT NOT NULL,
                chunks_count INTEGER NOT NULL,
                format TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS chunks (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                document_id INTEGER NOT NULL,
                chunk_index INTEGER NOT NULL,
                page_number INTEGER,
                text TEXT NOT NULL,
                embedding BLOB,
                token_count INTEGER NOT NULL DEFAULT 0,
                FOREIGN KEY (document_id) REFERENCES documents(id) ON DELETE CASCADE
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        // Index pour accélérer les recherches
        sqlx::query("CREATE INDEX IF NOT EXISTS idx_document_hash ON documents(file_hash)")
            .execute(&self.pool)
            .await?;

        sqlx::query("CREATE INDEX IF NOT EXISTS idx_document_topic ON documents(topic_id)")
            .execute(&self.pool)
            .await?;

        sqlx::query("CREATE INDEX IF NOT EXISTS idx_chunk_document ON chunks(document_id)")
            .execute(&self.pool)
            .await?;

        // Table BM25 : fréquences des termes par chunk (une ligne par (chunk, terme))
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS chunk_terms (
                chunk_id INTEGER NOT NULL REFERENCES chunks(id) ON DELETE CASCADE,
                term TEXT NOT NULL,
                tf INTEGER NOT NULL,
                PRIMARY KEY (chunk_id, term)
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query(
            "CREATE INDEX IF NOT EXISTS idx_chunk_terms_term ON chunk_terms(term, chunk_id)",
        )
        .execute(&self.pool)
        .await?;

        // Table BM25 corpus : df (document frequency) par terme
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS bm25_corpus (
                term TEXT PRIMARY KEY,
                df INTEGER NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        // Table knowledge (saisies manuelles)
        self.create_knowledge_table().await?;

        Ok(())
    }

    /// Vérifie si un document existe déjà (par hash)
    pub async fn document_exists(
        &self,
        file_hash: &str,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM documents WHERE file_hash = ?")
            .bind(file_hash)
            .fetch_one(&self.pool)
            .await?;

        Ok(row.0 > 0)
    }

    /// Insère un nouveau document
    pub async fn insert_document(
        &self,
        topic_id: i64,
        filename: &str,
        file_hash: &str,
        file_size: i64,
        chunks_count: i32,
        format: &str,
    ) -> Result<i64, Box<dyn std::error::Error>> {
        let now = Utc::now();

        let result = sqlx::query(
            r#"INSERT INTO documents (topic_id, filename, file_hash, file_size, indexed_at, chunks_count, format, active)
            VALUES (?, ?, ?, ?, ?, ?, ?, 1)
            "#,
        )
        .bind(topic_id)
        .bind(filename)
        .bind(file_hash)
        .bind(file_size)
        .bind(now.to_rfc3339())
        .bind(chunks_count)
        .bind(format)
        .execute(&self.pool)
        .await?;

        Ok(result.last_insert_rowid())
    }

    /// Insère un chunk avec son embedding vectoriel et son token_count BM25
    pub async fn insert_chunk(
        &self,
        document_id: i64,
        chunk_index: i32,
        page_number: Option<i32>,
        text: &str,
        embedding: &[f32],
        token_count: u32,
    ) -> Result<i64, Box<dyn std::error::Error>> {
        let blob = embedding_to_blob(embedding);
        let result = sqlx::query(
            "INSERT INTO chunks (document_id, chunk_index, page_number, text, embedding, token_count) VALUES (?, ?, ?, ?, ?, ?)"
        )
        .bind(document_id)
        .bind(chunk_index)
        .bind(page_number)
        .bind(text)
        .bind(blob)
        .bind(token_count)
        .execute(&self.pool)
        .await?;

        Ok(result.last_insert_rowid())
    }

    /// Insère les fréquences de termes d'un chunk dans `chunk_terms`
    pub async fn insert_chunk_terms(
        &self,
        chunk_id: i64,
        term_freqs: &HashMap<String, u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for (term, tf) in term_freqs {
            sqlx::query("INSERT INTO chunk_terms (chunk_id, term, tf) VALUES (?, ?, ?)")
                .bind(chunk_id)
                .bind(term)
                .bind(*tf)
                .execute(&self.pool)
                .await?;
        }
        Ok(())
    }

    /// Met à jour `bm25_corpus` en incrémentant le df pour chaque terme du chunk inséré
    pub async fn bm25_corpus_add(
        &self,
        term_freqs: &HashMap<String, u32>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        for term in term_freqs.keys() {
            sqlx::query(
                "INSERT INTO bm25_corpus (term, df) VALUES (?, 1)
                 ON CONFLICT(term) DO UPDATE SET df = df + 1",
            )
            .bind(term)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// Met à jour `bm25_corpus` en décrémentant le df pour les termes des chunks supprimés.
    /// À appeler AVANT de supprimer le document (les chunk_ids doivent encore exister).
    pub async fn bm25_corpus_remove_document(
        &self,
        document_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Décrémente df pour tous les termes des chunks de ce document
        sqlx::query(
            r#"
            UPDATE bm25_corpus
            SET df = df - 1
            WHERE term IN (
                SELECT DISTINCT term FROM chunk_terms
                WHERE chunk_id IN (SELECT id FROM chunks WHERE document_id = ?)
            )
            "#,
        )
        .bind(document_id)
        .execute(&self.pool)
        .await?;

        // Purge les entrées df <= 0
        sqlx::query("DELETE FROM bm25_corpus WHERE df <= 0")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Retourne les df des termes demandés (termes de la requête)
    /// → O(Q) requêtes groupées, indépendant de la taille du corpus
    pub async fn bm25_get_df_for_terms(
        &self,
        terms: &[String],
    ) -> Result<HashMap<String, u32>, Box<dyn std::error::Error>> {
        if terms.is_empty() {
            return Ok(HashMap::new());
        }
        // Construire le IN (?, ?, ...) dynamiquement
        let placeholders = terms.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = format!(
            "SELECT term, df FROM bm25_corpus WHERE term IN ({})",
            placeholders
        );
        let mut q = sqlx::query(&sql);
        for term in terms {
            q = q.bind(term);
        }
        let rows = q.fetch_all(&self.pool).await?;
        let mut result = HashMap::new();
        for row in rows {
            let term: String = row.get("term");
            let df: i64 = row.get("df");
            result.insert(term, df as u32);
        }
        Ok(result)
    }

    /// Retourne les TF par terme et par chunk pour les termes demandés
    /// Structure : term → { chunk_id → tf }
    /// Si topic_id est fourni, filtre uniquement ce sujet.
    pub async fn bm25_get_tfs_for_terms(
        &self,
        terms: &[String],
        topic_id: Option<i64>,
    ) -> Result<HashMap<String, HashMap<i64, u32>>, Box<dyn std::error::Error>> {
        if terms.is_empty() {
            return Ok(HashMap::new());
        }
        let placeholders = terms.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
        let sql = if let Some(tid) = topic_id {
            format!(
                r#"
                SELECT ct.term, ct.chunk_id, ct.tf
                FROM chunk_terms ct
                JOIN chunks c ON ct.chunk_id = c.id
                JOIN documents d ON c.document_id = d.id
                WHERE ct.term IN ({}) AND d.active = 1 AND d.topic_id = {}
                "#,
                placeholders, tid
            )
        } else {
            format!(
                r#"
                SELECT ct.term, ct.chunk_id, ct.tf
                FROM chunk_terms ct
                JOIN chunks c ON ct.chunk_id = c.id
                JOIN documents d ON c.document_id = d.id
                WHERE ct.term IN ({}) AND d.active = 1
                "#,
                placeholders
            )
        };
        let mut q = sqlx::query(&sql);
        for term in terms {
            q = q.bind(term);
        }
        let rows = q.fetch_all(&self.pool).await?;
        let mut result: HashMap<String, HashMap<i64, u32>> = HashMap::new();
        for row in rows {
            let term: String = row.get("term");
            let chunk_id: i64 = row.get("chunk_id");
            let tf: i64 = row.get("tf");
            result.entry(term).or_default().insert(chunk_id, tf as u32);
        }
        Ok(result)
    }

    /// Retourne tous les chunks avec un embedding (pour la recherche vectorielle).
    /// Ne retourne que les chunks des documents actifs.
    /// Si topic_id est fourni, filtre uniquement ce sujet.
    pub async fn get_all_embedded_chunks(
        &self,
        topic_id: Option<i64>,
    ) -> Result<Vec<EmbeddedChunk>, String> {
        let rows = if let Some(tid) = topic_id {
            sqlx::query(
                r#"
                SELECT c.id, c.document_id, c.chunk_index, c.page_number, c.text, c.embedding, c.token_count,
                       d.filename, d.topic_id, d.format as document_format, s.name as topic_name
                FROM chunks c
                JOIN documents d ON c.document_id = d.id
                JOIN topics s ON d.topic_id = s.id
                WHERE c.embedding IS NOT NULL AND d.active = 1 AND d.topic_id = ?
                "#,
            )
            .bind(tid)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?
        } else {
            sqlx::query(
                r#"
                SELECT c.id, c.document_id, c.chunk_index, c.page_number, c.text, c.embedding, c.token_count,
                       d.filename, d.topic_id, d.format as document_format, s.name as topic_name
                FROM chunks c
                JOIN documents d ON c.document_id = d.id
                JOIN topics s ON d.topic_id = s.id
                WHERE c.embedding IS NOT NULL AND d.active = 1
                "#,
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| e.to_string())?
        };

        let mut chunks = Vec::new();
        for row in rows {
            let blob: Vec<u8> = row.get("embedding");
            let token_count: i64 = row.get("token_count");
            chunks.push(EmbeddedChunk {
                id: row.get("id"),
                document_id: row.get("document_id"),
                chunk_index: row.get("chunk_index"),
                page_number: row.get("page_number"),
                text: row.get("text"),
                document_filename: row.get("filename"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                embedding: blob_to_embedding(&blob),
                token_count: token_count as u32,
                document_format: row.get("document_format"),
            });
        }

        Ok(chunks)
    }

    /// Liste tous les documents indexés
    pub async fn list_documents(&self) -> Result<Vec<Document>, Box<dyn std::error::Error>> {
        let rows = sqlx::query(
            r#"SELECT d.id, d.topic_id, s.name as topic_name, d.filename, d.file_hash, d.file_size,
                      d.indexed_at, d.chunks_count, d.format, d.active
               FROM documents d
               JOIN topics s ON d.topic_id = s.id
               ORDER BY d.indexed_at DESC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut documents = Vec::new();
        for row in rows {
            let indexed_at_str: String = row.get("indexed_at");
            let active_int: i64 = row.get("active");
            documents.push(Document {
                id: row.get("id"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                filename: row.get("filename"),
                file_hash: row.get("file_hash"),
                file_size: row.get("file_size"),
                indexed_at: DateTime::parse_from_rfc3339(&indexed_at_str)?.with_timezone(&Utc),
                chunks_count: row.get("chunks_count"),
                format: row.get("format"),
                active: active_int != 0,
            });
        }

        Ok(documents)
    }

    /// Supprime un document et ses chunks (met aussi à jour bm25_corpus)
    pub async fn delete_document(
        &self,
        document_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // Mettre à jour bm25_corpus avant la suppression en cascade
        self.bm25_corpus_remove_document(document_id).await?;

        sqlx::query("DELETE FROM documents WHERE id = ?")
            .bind(document_id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Compte le nombre total de documents
    pub async fn count_documents(&self) -> Result<i64, Box<dyn std::error::Error>> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM documents")
            .fetch_one(&self.pool)
            .await?;

        Ok(row.0)
    }

    /// Compte le nombre total de chunks
    pub async fn count_chunks(&self) -> Result<i64, Box<dyn std::error::Error>> {
        let row: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM chunks")
            .fetch_one(&self.pool)
            .await?;

        Ok(row.0)
    }

    /// Active ou désactive un document
    pub async fn set_document_active(
        &self,
        document_id: i64,
        active: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        sqlx::query("UPDATE documents SET active = ? WHERE id = ?")
            .bind(if active { 1 } else { 0 })
            .bind(document_id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Récupère un document par son ID
    pub async fn get_document(
        &self,
        document_id: i64,
    ) -> Result<Option<Document>, Box<dyn std::error::Error>> {
        let row = sqlx::query(
            r#"SELECT d.id, d.topic_id, s.name as topic_name, d.filename, d.file_hash, d.file_size,
                      d.indexed_at, d.chunks_count, d.format, d.active
               FROM documents d
               JOIN topics s ON d.topic_id = s.id
               WHERE d.id = ?"#,
        )
        .bind(document_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let indexed_at_str: String = row.get("indexed_at");
            let active_int: i64 = row.get("active");
            Ok(Some(Document {
                id: row.get("id"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                filename: row.get("filename"),
                file_hash: row.get("file_hash"),
                file_size: row.get("file_size"),
                indexed_at: DateTime::parse_from_rfc3339(&indexed_at_str)?.with_timezone(&Utc),
                chunks_count: row.get("chunks_count"),
                format: row.get("format"),
                active: active_int != 0,
            }))
        } else {
            Ok(None)
        }
    }

    /// Récupère un document par son hash
    pub async fn get_document_by_hash(
        &self,
        file_hash: &str,
    ) -> Result<Option<Document>, Box<dyn std::error::Error>> {
        let row = sqlx::query(
            r#"SELECT d.id, d.topic_id, s.name as topic_name, d.filename, d.file_hash, d.file_size,
                      d.indexed_at, d.chunks_count, d.format, d.active
               FROM documents d
               JOIN topics s ON d.topic_id = s.id
               WHERE d.file_hash = ?"#,
        )
        .bind(file_hash)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let indexed_at_str: String = row.get("indexed_at");
            let active_int: i64 = row.get("active");
            Ok(Some(Document {
                id: row.get("id"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                filename: row.get("filename"),
                file_hash: row.get("file_hash"),
                file_size: row.get("file_size"),
                indexed_at: DateTime::parse_from_rfc3339(&indexed_at_str)?.with_timezone(&Utc),
                chunks_count: row.get("chunks_count"),
                format: row.get("format"),
                active: active_int != 0,
            }))
        } else {
            Ok(None)
        }
    }

    // ─── Topics ──────────────────────────────────────────────────────────────

    /// Insère un nouveau sujet
    pub async fn insert_topic(
        &self,
        name: &str,
        description: &str,
    ) -> Result<i64, Box<dyn std::error::Error>> {
        let now = Utc::now();
        let result =
            sqlx::query("INSERT INTO topics (name, description, created_at) VALUES (?, ?, ?)")
                .bind(name)
                .bind(description)
                .bind(now.to_rfc3339())
                .execute(&self.pool)
                .await?;
        Ok(result.last_insert_rowid())
    }

    /// Liste tous les sujets avec leur nombre de documents
    pub async fn list_topics(&self) -> Result<Vec<Topic>, Box<dyn std::error::Error>> {
        let rows = sqlx::query(
            r#"SELECT s.id, s.name, s.description, s.created_at,
                      COUNT(d.id) as documents_count
               FROM topics s
               LEFT JOIN documents d ON d.topic_id = s.id
               GROUP BY s.id
               ORDER BY s.created_at DESC"#,
        )
        .fetch_all(&self.pool)
        .await?;

        let mut topics = Vec::new();
        for row in rows {
            let created_at_str: String = row.get("created_at");
            topics.push(Topic {
                id: row.get("id"),
                name: row.get("name"),
                description: row.get("description"),
                created_at: DateTime::parse_from_rfc3339(&created_at_str)?.with_timezone(&Utc),
                documents_count: row.get("documents_count"),
            });
        }
        Ok(topics)
    }

    /// Supprime un sujet (cascade sur documents et chunks)
    pub async fn delete_topic(&self, topic_id: i64) -> Result<(), Box<dyn std::error::Error>> {
        // Met à jour bm25_corpus pour chaque document du sujet avant la suppression en cascade.
        let doc_rows = sqlx::query("SELECT id FROM documents WHERE topic_id = ?")
            .bind(topic_id)
            .fetch_all(&self.pool)
            .await?;
        for row in doc_rows {
            let doc_id: i64 = row.get("id");
            self.bm25_corpus_remove_document(doc_id).await?;
        }
        sqlx::query("DELETE FROM topics WHERE id = ?")
            .bind(topic_id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Récupère un sujet par son ID
    pub async fn get_topic(
        &self,
        topic_id: i64,
    ) -> Result<Option<Topic>, Box<dyn std::error::Error>> {
        let row = sqlx::query(
            r#"SELECT s.id, s.name, s.description, s.created_at,
                      COUNT(d.id) as documents_count
               FROM topics s
               LEFT JOIN documents d ON d.topic_id = s.id
               WHERE s.id = ?
               GROUP BY s.id"#,
        )
        .bind(topic_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let created_at_str: String = row.get("created_at");
            Ok(Some(Topic {
                id: row.get("id"),
                name: row.get("name"),
                description: row.get("description"),
                created_at: DateTime::parse_from_rfc3339(&created_at_str)?.with_timezone(&Utc),
                documents_count: row.get("documents_count"),
            }))
        } else {
            Ok(None)
        }
    }

    // ─── Knowledge Base (saisies manuelles) ─────────────────────────────────

    /// Crée la table knowledge si elle n'existe pas
    async fn create_knowledge_table(&self) -> Result<(), Box<dyn std::error::Error>> {
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS knowledge (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                topic_id INTEGER NOT NULL REFERENCES topics(id) ON DELETE CASCADE,
                title TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )
            "#,
        )
        .execute(&self.pool)
        .await?;

        sqlx::query("CREATE INDEX IF NOT EXISTS idx_knowledge_topic ON knowledge(topic_id)")
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Insère une nouvelle connaissance
    pub async fn insert_knowledge(
        &self,
        topic_id: i64,
        title: &str,
        content: &str,
    ) -> Result<i64, Box<dyn std::error::Error>> {
        let now = Utc::now();
        let result = sqlx::query(
            r#"INSERT INTO knowledge (topic_id, title, content, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?)"#,
        )
        .bind(topic_id)
        .bind(title)
        .bind(content)
        .bind(now.to_rfc3339())
        .bind(now.to_rfc3339())
        .execute(&self.pool)
        .await?;

        Ok(result.last_insert_rowid())
    }

    /// Liste toutes les connaissances, optionnellement filtrées par topic
    pub async fn list_knowledge(
        &self,
        topic_id: Option<i64>,
    ) -> Result<Vec<Knowledge>, Box<dyn std::error::Error>> {
        let rows = if let Some(tid) = topic_id {
            sqlx::query(
                r#"SELECT k.id, k.topic_id, t.name as topic_name, k.title, k.content,
                          k.created_at, k.updated_at
                   FROM knowledge k
                   JOIN topics t ON k.topic_id = t.id
                   WHERE k.topic_id = ?
                   ORDER BY k.updated_at DESC"#,
            )
            .bind(tid)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"SELECT k.id, k.topic_id, t.name as topic_name, k.title, k.content,
                          k.created_at, k.updated_at
                   FROM knowledge k
                   JOIN topics t ON k.topic_id = t.id
                   ORDER BY k.updated_at DESC"#,
            )
            .fetch_all(&self.pool)
            .await?
        };

        let mut knowledge_items = Vec::new();
        for row in rows {
            let created_at_str: String = row.get("created_at");
            let updated_at_str: String = row.get("updated_at");
            knowledge_items.push(Knowledge {
                id: row.get("id"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                title: row.get("title"),
                content: row.get("content"),
                created_at: DateTime::parse_from_rfc3339(&created_at_str)?.with_timezone(&Utc),
                updated_at: DateTime::parse_from_rfc3339(&updated_at_str)?.with_timezone(&Utc),
            });
        }

        Ok(knowledge_items)
    }

    /// Récupère une connaissance par son ID
    pub async fn get_knowledge(
        &self,
        knowledge_id: i64,
    ) -> Result<Option<Knowledge>, Box<dyn std::error::Error>> {
        let row = sqlx::query(
            r#"SELECT k.id, k.topic_id, t.name as topic_name, k.title, k.content,
                      k.created_at, k.updated_at
               FROM knowledge k
               JOIN topics t ON k.topic_id = t.id
               WHERE k.id = ?"#,
        )
        .bind(knowledge_id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = row {
            let created_at_str: String = row.get("created_at");
            let updated_at_str: String = row.get("updated_at");
            Ok(Some(Knowledge {
                id: row.get("id"),
                topic_id: row.get("topic_id"),
                topic_name: row.get("topic_name"),
                title: row.get("title"),
                content: row.get("content"),
                created_at: DateTime::parse_from_rfc3339(&created_at_str)?.with_timezone(&Utc),
                updated_at: DateTime::parse_from_rfc3339(&updated_at_str)?.with_timezone(&Utc),
            }))
        } else {
            Ok(None)
        }
    }

    /// Met à jour une connaissance
    pub async fn update_knowledge(
        &self,
        knowledge_id: i64,
        title: &str,
        content: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let now = Utc::now();
        sqlx::query("UPDATE knowledge SET title = ?, content = ?, updated_at = ? WHERE id = ?")
            .bind(title)
            .bind(content)
            .bind(now.to_rfc3339())
            .bind(knowledge_id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Supprime une connaissance
    pub async fn delete_knowledge(
        &self,
        knowledge_id: i64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        sqlx::query("DELETE FROM knowledge WHERE id = ?")
            .bind(knowledge_id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// Compte le nombre de connaissances
    pub async fn count_knowledge(
        &self,
        topic_id: Option<i64>,
    ) -> Result<i64, Box<dyn std::error::Error>> {
        let row: (i64,) = if let Some(tid) = topic_id {
            sqlx::query_as("SELECT COUNT(*) FROM knowledge WHERE topic_id = ?")
                .bind(tid)
                .fetch_one(&self.pool)
                .await?
        } else {
            sqlx::query_as("SELECT COUNT(*) FROM knowledge")
                .fetch_one(&self.pool)
                .await?
        };

        Ok(row.0)
    }
}
