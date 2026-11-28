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
//! Stockage SQLite versionne des occurrences, journaux et checkpoints d'alerte.
//! Une evaluation est une transaction atomique ; WAL/FULL preserve la durabilite.

use std::path::Path;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{QueryBuilder, Row, Sqlite, SqlitePool};

use super::model::{AlertHistoryFilter, AlertOccurrence, AlertTransition, EvaluationCheckpoint};

#[derive(Clone)]
/// Registre SQLite : colonnes indexées pour les filtres, payloads JSON pour le domaine.
pub struct AlertStore {
    pool: SqlitePool,
}

// Partage les mêmes critères entre liste et comptage. Les valeurs utilisateur
// sont liées comme paramètres SQL ; la projection est une constante interne.
fn history_query<'a>(
    projection: &'static str,
    filter: &'a AlertHistoryFilter,
) -> QueryBuilder<'a, Sqlite> {
    let mut query = QueryBuilder::new("SELECT ");
    query
        .push(projection)
        .push(" FROM energy_alert_occurrences WHERE 1 = 1");
    if let Some(meter_id) = &filter.meter_id {
        query.push(" AND meter_id = ").push_bind(meter_id);
    }
    if let Some(active) = filter.active {
        query.push(" AND active = ").push_bind(active);
    }
    if let Some(acknowledged) = filter.acknowledged {
        query.push(" AND acknowledged = ").push_bind(acknowledged);
    }
    if let Some(from) = filter.from_ms {
        query.push(" AND triggered_at_ms >= ").push_bind(from);
    }
    if let Some(to) = filter.to_ms {
        query.push(" AND triggered_at_ms <= ").push_bind(to);
    }
    query
}

impl AlertStore {
    /// Ouvre ou crée le registre, initialise le schéma et refuse une version future.
    /// Une seule connexion, WAL et synchronisation FULL encadrent les écritures durables.
    pub async fn open(path: &Path) -> Result<Self, String> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(Duration::from_secs(5));
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|error| error.to_string())?;
        let mut transaction = pool.begin().await.map_err(|error| error.to_string())?;
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        if version > 1 {
            return Err(format!(
                "Version du registre non prise en charge: {version}"
            ));
        }
        for statement in [
            "CREATE TABLE IF NOT EXISTS energy_alert_occurrences (id TEXT PRIMARY KEY, meter_id TEXT NOT NULL, triggered_at_ms INTEGER NOT NULL, active INTEGER NOT NULL, acknowledged INTEGER NOT NULL, payload TEXT NOT NULL)",
            "CREATE INDEX IF NOT EXISTS energy_alert_history ON energy_alert_occurrences(triggered_at_ms DESC, id)",
            "CREATE INDEX IF NOT EXISTS energy_alert_meter ON energy_alert_occurrences(meter_id, triggered_at_ms DESC)",
            "CREATE TABLE IF NOT EXISTS energy_alert_checkpoints (meter_id TEXT NOT NULL, rule_id TEXT NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(meter_id, rule_id))",
            "CREATE TABLE IF NOT EXISTS energy_alert_transitions (sequence INTEGER PRIMARY KEY AUTOINCREMENT, occurrence_id TEXT NOT NULL REFERENCES energy_alert_occurrences(id), payload TEXT NOT NULL)",
            "CREATE INDEX IF NOT EXISTS energy_alert_journal ON energy_alert_transitions(occurrence_id, sequence)",
            "PRAGMA user_version = 1",
        ] {
            sqlx::query(statement).execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        }
        transaction
            .commit()
            .await
            .map_err(|error| error.to_string())?;
        Ok(Self { pool })
    }

    /// Recharge les états de reprise ; un payload JSON invalide reste une erreur.
    pub async fn checkpoints(&self) -> Result<Vec<EvaluationCheckpoint>, String> {
        let rows = sqlx::query("SELECT meter_id, rule_id, payload FROM energy_alert_checkpoints")
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        rows.into_iter()
            .map(|row| {
                Ok(EvaluationCheckpoint {
                    meter_id: row.get("meter_id"),
                    rule_id: row.get("rule_id"),
                    state: serde_json::from_str(row.get("payload"))
                        .map_err(|error| error.to_string())?,
                })
            })
            .collect()
    }

    /// Remplace tous les checkpoints, met à jour les épisodes modifiés et ajoute
    /// leurs transitions dans une transaction unique. L'appelant fournit donc
    /// l'ensemble des checkpoints courants, pas seulement ceux qui ont changé.
    pub async fn commit_evaluation(
        &self,
        checkpoints: &[EvaluationCheckpoint],
        occurrences: &[AlertOccurrence],
        transitions: &[AlertTransition],
    ) -> Result<(), String> {
        let mut transaction = self.pool.begin().await.map_err(|error| error.to_string())?;
        sqlx::query("DELETE FROM energy_alert_checkpoints")
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        for checkpoint in checkpoints {
            sqlx::query(
                "INSERT INTO energy_alert_checkpoints(meter_id, rule_id, payload) VALUES (?, ?, ?)",
            )
            .bind(&checkpoint.meter_id)
            .bind(&checkpoint.rule_id)
            .bind(serde_json::to_string(&checkpoint.state).map_err(|error| error.to_string())?)
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        }
        for occurrence in occurrences {
            sqlx::query("INSERT INTO energy_alert_occurrences(id, meter_id, triggered_at_ms, active, acknowledged, payload) VALUES (?, ?, ?, ?, ?, ?) ON CONFLICT(id) DO UPDATE SET active=excluded.active, acknowledged=excluded.acknowledged, payload=excluded.payload")
                .bind(&occurrence.id).bind(&occurrence.meter_id).bind(occurrence.triggered_at_ms)
                .bind(occurrence.active).bind(occurrence.acknowledged_at_ms.is_some())
                .bind(serde_json::to_string(occurrence).map_err(|error| error.to_string())?)
                .execute(&mut *transaction).await.map_err(|error| error.to_string())?;
        }
        for transition in transitions {
            sqlx::query(
                "INSERT INTO energy_alert_transitions(occurrence_id, payload) VALUES (?, ?)",
            )
            .bind(&transition.occurrence_id)
            .bind(serde_json::to_string(transition).map_err(|error| error.to_string())?)
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        }
        transaction
            .commit()
            .await
            .map_err(|error| error.to_string())
    }

    /// Trie par déclenchement décroissant puis identifiant ; limite par défaut 100,
    /// bornée entre 1 et 500. Les filtres temporels sont inclusifs.
    pub async fn history(
        &self,
        filter: &AlertHistoryFilter,
    ) -> Result<Vec<AlertOccurrence>, String> {
        let mut query = history_query("payload", filter);
        query
            .push(" ORDER BY triggered_at_ms DESC, id LIMIT ")
            .push_bind(filter.limit.unwrap_or(100).clamp(1, 500))
            .push(" OFFSET ")
            .push_bind(filter.offset.unwrap_or(0));
        let rows = query
            .build()
            .fetch_all(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        rows.into_iter()
            .map(|row| serde_json::from_str(row.get("payload")).map_err(|error| error.to_string()))
            .collect()
    }

    /// Même filtrage que l'historique, sans appliquer limite ni décalage.
    pub async fn count(&self, filter: &AlertHistoryFilter) -> Result<i64, String> {
        history_query("COUNT(*)", filter)
            .build_query_scalar()
            .fetch_one(&self.pool)
            .await
            .map_err(|error| error.to_string())
    }

    /// Recherche par identité d'épisode ; une absence est distincte d'une erreur SQL/JSON.
    pub async fn occurrence(&self, id: &str) -> Result<Option<AlertOccurrence>, String> {
        let row = sqlx::query("SELECT payload FROM energy_alert_occurrences WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|error| error.to_string())?;
        row.map(|row| serde_json::from_str(row.get("payload")).map_err(|error| error.to_string()))
            .transpose()
    }

    /// Transitions dans l'ordre d'insertion durable, indépendamment de leur date métier.
    pub async fn journal(&self, id: &str) -> Result<Vec<AlertTransition>, String> {
        let rows = sqlx::query("SELECT payload FROM energy_alert_transitions WHERE occurrence_id = ? ORDER BY sequence")
            .bind(id).fetch_all(&self.pool).await.map_err(|error| error.to_string())?;
        rows.into_iter()
            .map(|row| serde_json::from_str(row.get("payload")).map_err(|error| error.to_string()))
            .collect()
    }

    pub async fn acknowledge(
        &self,
        id: &str,
        actor: &str,
        timestamp_ms: i64,
        comment: Option<String>,
    ) -> Result<Option<AlertOccurrence>, String> {
        let mut transaction = self.pool.begin().await.map_err(|error| error.to_string())?;
        let row = sqlx::query("SELECT payload FROM energy_alert_occurrences WHERE id = ?")
            .bind(id)
            .fetch_optional(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        let Some(row) = row else { return Ok(None) };
        let mut occurrence: AlertOccurrence =
            serde_json::from_str(row.get("payload")).map_err(|error| error.to_string())?;
        if occurrence.acknowledged_at_ms.is_none() {
            occurrence.acknowledged_at_ms = Some(timestamp_ms);
            occurrence.acknowledged_by = Some(actor.to_owned());
            occurrence.acknowledgement_comment = comment.clone();
            let transition = AlertTransition {
                occurrence_id: id.to_owned(),
                kind: "acknowledged".into(),
                timestamp_ms,
                actor: Some(actor.to_owned()),
                comment,
            };
            sqlx::query(
                "UPDATE energy_alert_occurrences SET acknowledged = 1, payload = ? WHERE id = ?",
            )
            .bind(serde_json::to_string(&occurrence).map_err(|error| error.to_string())?)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
            sqlx::query(
                "INSERT INTO energy_alert_transitions(occurrence_id, payload) VALUES (?, ?)",
            )
            .bind(id)
            .bind(serde_json::to_string(&transition).map_err(|error| error.to_string())?)
            .execute(&mut *transaction)
            .await
            .map_err(|error| error.to_string())?;
        }
        transaction
            .commit()
            .await
            .map_err(|error| error.to_string())?;
        Ok(Some(occurrence))
    }
}
