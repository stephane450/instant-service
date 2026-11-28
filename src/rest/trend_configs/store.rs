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
//! Contrat et stockage transactionnel des configurations, sans handlers HTTP
//! ni contexte interprete pour pouvoir etre testes sans demarrer le serveur.

use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::collections::HashSet;

pub(super) type ApiError = (StatusCode, String);

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Period {
    Relative { duration_ms: i64 },
    Fixed { from: i64, to: i64 },
}

/// Seules les preferences sont persistees. Les metadonnees des compteurs/KPI
/// seront relues via leurs catalogues autorises au rappel de la configuration.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Series {
    pub path: String,
    pub source_kind: String,
    pub source_id: Option<String>,
    pub unit: String,
    pub color: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Configuration {
    pub title: String,
    pub energy: bool,
    pub display_mode: String,
    pub period: Period,
    pub series: Vec<Series>,
}

impl Configuration {
    /// Refuse les configurations incoherentes avant toute ecriture en base.
    fn validate(&mut self) -> Result<(), ApiError> {
        self.title = self.title.trim().to_owned();
        let valid_period = match self.period {
            Period::Relative { duration_ms } => (1..=8_640_000_000_000_000).contains(&duration_ms),
            Period::Fixed { from, to } => {
                from < to && from >= -8_640_000_000_000_000 && to <= 8_640_000_000_000_000
            }
        };
        let has_kpi = self.series.iter().any(|s| s.source_kind == "kpi");
        let valid_mode = if has_kpi {
            self.display_mode == "period"
        } else if self.energy {
            matches!(
                self.display_mode.as_str(),
                "consumption" | "daily" | "index"
            )
        } else {
            self.display_mode == "index"
        };
        let mut identities = HashSet::new();
        let valid_series = self.series.iter().all(|s| {
            let identity_valid = match s.source_kind.as_str() {
                "context" => !self.energy && s.source_id.is_none(),
                "meter" | "kpi" => {
                    (s.source_kind != "meter" || self.energy)
                        && s.source_id.as_ref().is_some_and(|id| {
                            !id.trim().is_empty()
                                && id.len() <= 1024
                                && s.path == format!("{}:{id}", s.source_kind)
                        })
                }
                _ => false,
            };
            identity_valid
                && !s.path.trim().is_empty()
                && s.path.len() <= 1024
                && s.unit.chars().count() <= 32
                && s.color.len() == 7
                && s.color.starts_with('#')
                && s.color[1..].bytes().all(|c| c.is_ascii_hexdigit())
                && identities.insert(&s.path)
        });
        if self.title.is_empty()
            || self.title.chars().count() > 120
            || self.title.chars().any(char::is_control)
            || !valid_period
            || !valid_mode
            || !(1..=8).contains(&self.series.len())
            || !valid_series
        {
            return Err((
                StatusCode::BAD_REQUEST,
                "Configuration invalide : titre (120 caracteres maximum), courbes ou periode"
                    .into(),
            ));
        }
        Ok(())
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub struct SavedConfiguration {
    pub id: String,
    #[serde(flatten)]
    pub configuration: Configuration,
}

/// Un pool par serveur, hors du Context recree lors des rechargements de code.
#[derive(Clone)]
pub struct Store(SqlitePool);

impl Store {
    pub async fn open(path: &std::path::Path) -> Result<Self, Box<dyn std::error::Error>> {
        if let Some(parent) = path.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(true),
            )
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS trend_configurations (
                id TEXT PRIMARY KEY, owner TEXT NOT NULL, configuration TEXT NOT NULL
            )",
        )
        .execute(&pool)
        .await?;
        Ok(Self(pool))
    }

    pub(super) async fn list(&self, owner: &str) -> Result<Vec<SavedConfiguration>, ApiError> {
        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT id, configuration FROM trend_configurations WHERE owner = ? ORDER BY rowid",
        )
        .bind(owner)
        .fetch_all(&self.0)
        .await
        .map_err(storage_error)?;
        rows.into_iter()
            .map(|(id, json)| {
                Ok(SavedConfiguration {
                    id,
                    configuration: serde_json::from_str(&json).map_err(storage_error)?,
                })
            })
            .collect()
    }

    pub(super) async fn save(
        &self,
        owner: &str,
        id: Option<String>,
        mut configuration: Configuration,
    ) -> Result<SavedConfiguration, ApiError> {
        configuration.validate()?;
        let json = serde_json::to_string(&configuration).map_err(storage_error)?;
        let id = if let Some(id) = id {
            // L'appartenance fait partie de la mutation : aucun acces par ID seul.
            let changed = sqlx::query(
                "UPDATE trend_configurations SET configuration = ? WHERE id = ? AND owner = ?",
            )
            .bind(&json)
            .bind(&id)
            .bind(owner)
            .execute(&self.0)
            .await
            .map_err(storage_error)?;
            require_found(changed.rows_affected())?;
            id
        } else {
            let id = uuid::Uuid::new_v4().to_string();
            sqlx::query(
                "INSERT INTO trend_configurations (id, owner, configuration) VALUES (?, ?, ?)",
            )
            .bind(&id)
            .bind(owner)
            .bind(&json)
            .execute(&self.0)
            .await
            .map_err(storage_error)?;
            id
        };
        Ok(SavedConfiguration { id, configuration })
    }

    pub(super) async fn delete(&self, owner: &str, id: &str) -> Result<(), ApiError> {
        let changed = sqlx::query("DELETE FROM trend_configurations WHERE id = ? AND owner = ?")
            .bind(id)
            .bind(owner)
            .execute(&self.0)
            .await
            .map_err(storage_error)?;
        require_found(changed.rows_affected())
    }
}

fn require_found(count: u64) -> Result<(), ApiError> {
    if count == 0 {
        Err((StatusCode::NOT_FOUND, "Configuration introuvable".into()))
    } else {
        Ok(())
    }
}

pub(super) fn storage_error(error: impl std::fmt::Display) -> ApiError {
    eprintln!("[Courbes] Stockage des configurations : {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Stockage des configurations de courbes indisponible".into(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn configuration() -> Configuration {
        Configuration {
            title: " Chauffage ".into(),
            energy: false,
            display_mode: "index".into(),
            period: Period::Relative {
                duration_ms: 3_600_000,
            },
            series: vec![Series {
                path: "building.temperature".into(),
                source_kind: "context".into(),
                source_id: None,
                unit: "C".into(),
                color: "#65b5ff".into(),
            }],
        }
    }

    #[test]
    fn validates_titles_periods_sources_and_presentation() {
        let mut valid = configuration();
        valid.validate().unwrap();
        assert_eq!(valid.title, "Chauffage");
        let invalid = [
            Configuration {
                title: " ".into(),
                ..configuration()
            },
            Configuration {
                title: "x".repeat(121),
                ..configuration()
            },
            Configuration {
                period: Period::Relative { duration_ms: 0 },
                ..configuration()
            },
            Configuration {
                period: Period::Fixed { from: 2, to: 1 },
                ..configuration()
            },
            Configuration {
                series: vec![],
                ..configuration()
            },
            Configuration {
                series: vec![configuration().series[0].clone(); 9],
                ..configuration()
            },
            Configuration {
                energy: true,
                ..configuration()
            },
            Configuration {
                display_mode: "unknown".into(),
                ..configuration()
            },
        ];
        for mut config in invalid {
            assert_eq!(config.validate().unwrap_err().0, StatusCode::BAD_REQUEST);
        }
        let mut duplicate = configuration();
        duplicate.series.push(duplicate.series[0].clone());
        assert!(duplicate.validate().is_err());
        let mut color = configuration();
        color.series[0].color = "#<bad/>".into();
        assert!(color.validate().is_err());
    }

    #[test]
    fn accepts_eight_distinct_series_and_rejects_inconsistent_source_ids() {
        let mut config = configuration();
        config.title = "x".repeat(120);
        config.series = (0..8)
            .map(|index| Series {
                path: format!("building.sensor{index}"),
                ..configuration().series.remove(0)
            })
            .collect();
        config.validate().unwrap();
        config.series[0].source_kind = "meter".into();
        config.series[0].source_id = Some("meter-id".into());
        assert!(config.validate().is_err());
        config.energy = true;
        config.series = vec![Series {
            path: "meter:meter-id".into(),
            source_kind: "meter".into(),
            source_id: Some("meter-id".into()),
            unit: String::new(),
            color: "#abcdef".into(),
        }];
        config.validate().unwrap();
        config.series[0].source_kind = "kpi".into();
        config.series[0].path = "kpi:meter-id".into();
        assert!(config.validate().is_err());
        config.display_mode = "period".into();
        config.validate().unwrap();
    }

    #[tokio::test]
    async fn invalid_writes_leave_persisted_configuration_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("trends.sqlite"))
            .await
            .unwrap();
        let original = store.save("alice", None, configuration()).await.unwrap();
        let mut invalid = configuration();
        invalid.title.clear();
        assert!(store
            .save("alice", Some(original.id), invalid.clone())
            .await
            .is_err());
        assert!(store.save("alice", None, invalid).await.is_err());
        let saved = store.list("alice").await.unwrap();
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].configuration.title, "Chauffage");
        store.0.close().await;
    }

    #[tokio::test]
    async fn persists_crud_and_isolates_owners() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("trends.sqlite");
        let store = Store::open(&path).await.unwrap();
        let saved = store.save("alice", None, configuration()).await.unwrap();
        assert!(store.list("bob").await.unwrap().is_empty());
        assert_eq!(
            store
                .save("bob", Some(saved.id.clone()), configuration())
                .await
                .unwrap_err()
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            store.delete("bob", &saved.id).await.unwrap_err().0,
            StatusCode::NOT_FOUND
        );
        let mut updated = configuration();
        updated.title = "Incident".into();
        updated.period = Period::Fixed {
            from: 1000,
            to: 2000,
        };
        store
            .save("alice", Some(saved.id.clone()), updated)
            .await
            .unwrap();
        store.0.close().await;
        let reopened = Store::open(&path).await.unwrap();
        let list = reopened.list("alice").await.unwrap();
        assert_eq!(list[0].configuration.title, "Incident");
        assert!(matches!(
            list[0].configuration.period,
            Period::Fixed {
                from: 1000,
                to: 2000
            }
        ));
        reopened.delete("alice", &saved.id).await.unwrap();
        assert!(reopened.list("alice").await.unwrap().is_empty());
        reopened.0.close().await;
    }
}
