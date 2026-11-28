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
//! Schéma SQLite, transactions et lectures du registre d’alarmes.
use super::lifecycle::Occurrence;
use serde::{Deserialize, Serialize};
use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous},
    QueryBuilder, Sqlite, SqlitePool, Transaction,
};
use std::{path::Path, time::Duration};

#[derive(Clone)]
pub(crate) struct AlarmStore(SqlitePool);

#[derive(Default, Deserialize)]
pub(crate) struct HistoryQuery {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub cursor: Option<String>,
    pub limit: Option<usize>,
    pub path: Option<String>,
    pub search: Option<String>,
    pub severities: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct HistoryPage {
    pub rows: Vec<Occurrence>,
    pub next_cursor: Option<String>,
}

pub(crate) fn storage_error(error: impl std::fmt::Display) -> sqlx::Error {
    sqlx::Error::Protocol(error.to_string())
}

impl AlarmStore {
    pub async fn open(path: &Path) -> Result<Self, sqlx::Error> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let options = SqliteConnectOptions::new()
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(Duration::from_secs(3));
        let pool = SqlitePoolOptions::new()
            .max_connections(4)
            .connect_with(options)
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS alarm_open (id TEXT PRIMARY KEY, payload TEXT NOT NULL)",
        )
        .execute(&pool)
        .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS alarm_history (
            id TEXT PRIMARY KEY, changed_at INTEGER NOT NULL, path TEXT NOT NULL,
            severity TEXT NOT NULL, search TEXT NOT NULL, payload TEXT NOT NULL
        )",
        )
        .execute(&pool)
        .await?;
        sqlx::query("CREATE INDEX IF NOT EXISTS alarm_history_cursor ON alarm_history(changed_at DESC, id DESC)")
            .execute(&pool).await?;
        let store = Self(pool);
        store.archive_previous_inactive().await?;
        Ok(store)
    }

    /// Exécute une seule fois le reclassement des lignes créées par l’ancien schéma.
    async fn archive_previous_inactive(&self) -> Result<(), sqlx::Error> {
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(&self.0)
            .await?;
        if version >= 1 {
            return Ok(());
        }
        let mut tx = self.begin().await?;
        let mut after = String::new();
        loop {
            let rows: Vec<(String, String)> = sqlx::query_as(
                "SELECT id, payload FROM alarm_open WHERE id > ? AND json_extract(payload, '$.active') = 0 ORDER BY id LIMIT 128"
            ).bind(&after).fetch_all(&mut *tx).await?;
            if rows.is_empty() {
                break;
            }
            for (id, raw) in rows {
                let row: Occurrence = serde_json::from_str(&raw).map_err(storage_error)?;
                Self::save(&mut tx, &row).await?;
                after = id;
            }
        }
        sqlx::query("PRAGMA user_version = 1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    pub async fn begin(&self) -> Result<Transaction<'_, Sqlite>, sqlx::Error> {
        self.0.begin().await
    }

    pub async fn open_occurrences(&self) -> Result<Vec<Occurrence>, sqlx::Error> {
        let rows: Vec<String> = sqlx::query_scalar("SELECT payload FROM alarm_open")
            .fetch_all(&self.0)
            .await?;
        rows.iter()
            .map(|row| serde_json::from_str(row).map_err(storage_error))
            .collect()
    }

    pub async fn find(
        tx: &mut Transaction<'_, Sqlite>,
        id: uuid::Uuid,
    ) -> Result<Option<Occurrence>, sqlx::Error> {
        let id = id.to_string();
        let row: Option<String> = sqlx::query_scalar(
            "SELECT payload FROM alarm_open WHERE id = ? UNION ALL SELECT payload FROM alarm_history WHERE id = ?"
        ).bind(&id).bind(&id).fetch_optional(&mut **tx).await?;
        row.map(|row| serde_json::from_str(&row).map_err(storage_error))
            .transpose()
    }

    /// Archive toute disparition dans la même transaction, quel que soit l’acquittement.
    pub async fn save(
        tx: &mut Transaction<'_, Sqlite>,
        row: &Occurrence,
    ) -> Result<(), sqlx::Error> {
        let id = row.id.to_string();
        let payload = serde_json::to_string(row).map_err(storage_error)?;
        if !row.alarm.active {
            let path = display_path(&row.alarm.path);
            let search =
                format!("{} {} {}", path, row.alarm.label, row.alarm.display_label).to_lowercase();
            sqlx::query("DELETE FROM alarm_open WHERE id = ?")
                .bind(&id)
                .execute(&mut **tx)
                .await?;
            sqlx::query(
                "INSERT INTO alarm_history VALUES (?, ?, ?, ?, ?, ?)
                ON CONFLICT(id) DO UPDATE SET changed_at=excluded.changed_at, path=excluded.path,
                    severity=excluded.severity, search=excluded.search, payload=excluded.payload",
            )
            .bind(id)
            .bind(row.alarm.timestamp)
            .bind(path)
            .bind(&row.alarm.severity)
            .bind(search)
            .bind(payload)
            .execute(&mut **tx)
            .await?;
        } else {
            sqlx::query("DELETE FROM alarm_history WHERE id = ?")
                .bind(&id)
                .execute(&mut **tx)
                .await?;
            sqlx::query("INSERT INTO alarm_open VALUES (?, ?) ON CONFLICT(id) DO UPDATE SET payload=excluded.payload")
                .bind(id).bind(payload).execute(&mut **tx).await?;
        }
        Ok(())
    }

    pub async fn history(&self, filter: HistoryQuery) -> Result<HistoryPage, sqlx::Error> {
        let limit = filter.limit.unwrap_or(50).clamp(1, 200);
        let mut query = QueryBuilder::<Sqlite>::new("SELECT payload FROM alarm_history WHERE 1=1");
        if let Some(from) = filter.from {
            query.push(" AND changed_at >= ").push_bind(from);
        }
        if let Some(to) = filter.to {
            query.push(" AND changed_at < ").push_bind(to);
        }
        if let Some(cursor) = filter.cursor {
            let (time, id) = cursor
                .split_once(':')
                .ok_or_else(|| storage_error("Curseur invalide"))?;
            let time = time.parse::<i64>().map_err(storage_error)?;
            let id = uuid::Uuid::parse_str(id).map_err(storage_error)?;
            query
                .push(" AND (changed_at, id) < (")
                .push_bind(time)
                .push(", ")
                .push_bind(id.to_string())
                .push(")");
        }
        if let Some(path) = filter.path.filter(|path| !path.is_empty()) {
            query
                .push(" AND (path = ")
                .push_bind(path.clone())
                .push(" OR instr(path, ")
                .push_bind(format!("{path}."))
                .push(") = 1")
                .push(" OR instr(path, ")
                .push_bind(format!("{path}["))
                .push(") = 1)");
        }
        if let Some(search) = filter.search.filter(|search| !search.is_empty()) {
            query
                .push(" AND instr(search, ")
                .push_bind(search.to_lowercase())
                .push(") > 0");
        }
        if let Some(severities) = filter.severities {
            let values: Vec<String> = serde_json::from_str(&severities).map_err(storage_error)?;
            if !values.is_empty() {
                // Un paramètre JSON évite une liste SQL de taille variable.
                query
                    .push(" AND severity IN (SELECT value FROM json_each(")
                    .push_bind(severities)
                    .push("))");
            }
        }
        query
            .push(" ORDER BY changed_at DESC, id DESC LIMIT ")
            .push_bind((limit + 1) as i64);
        let payloads: Vec<String> = query.build_query_scalar().fetch_all(&self.0).await?;
        let more = payloads.len() > limit;
        let rows: Vec<Occurrence> = payloads
            .into_iter()
            .take(limit)
            .map(|row| serde_json::from_str(&row).map_err(storage_error))
            .collect::<Result<_, _>>()?;
        let next_cursor = if more {
            rows.last()
                .map(|row| format!("{}:{}", row.alarm.timestamp, row.id))
        } else {
            None
        };
        Ok(HistoryPage { rows, next_cursor })
    }
}

fn display_path(path: &[String]) -> String {
    let mut result = String::new();
    for part in path {
        if let Some(key) = part.strip_prefix("s:") {
            result.push_str(&format!("[{}]", serde_json::Value::String(key.into())));
        } else if let Some(key) = part.strip_prefix("i:") {
            result.push_str(&format!("[{key}]"));
        } else if !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit()) {
            result.push_str(&format!("[{part}]"));
        } else {
            if !result.is_empty() {
                result.push('.');
            }
            result.push_str(part);
        }
    }
    result
}
