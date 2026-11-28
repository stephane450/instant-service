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
use std::fs;
use std::path::Path;

/// Configuration du module Historian
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistorianConfig {
    /// Module activé ou non
    pub enabled: bool,
    /// Configuration QuestDB
    pub questdb: QuestDBConfig,
    /// Configuration du writer
    pub writer: WriterConfig,
    /// Configuration de rétention
    pub retention: RetentionConfig,
}

/// Configuration de connexion à QuestDB
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestDBConfig {
    /// Adresse ILP pour l'écriture (ex: "127.0.0.1:9009")
    pub ilp_address: String,
    /// Adresse PostgreSQL pour la lecture (ex: "127.0.0.1:8812")
    pub pg_address: String,
    /// URL de l'API REST (ex: "http://127.0.0.1:9000")
    pub rest_url: String,
    #[serde(default)]
    pub pool: PoolConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolConfig {
    pub max_size: usize,
    pub connect_timeout_ms: u64,
    pub wait_timeout_ms: u64,
    pub create_timeout_ms: u64,
    pub recycle_timeout_ms: u64,
}

impl Default for PoolConfig {
    fn default() -> Self {
        Self {
            max_size: 4,
            connect_timeout_ms: 5000,
            wait_timeout_ms: 5000,
            create_timeout_ms: 5000,
            recycle_timeout_ms: 5000,
        }
    }
}

/// Configuration du writer ILP
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WriterConfig {
    /// Taille maximale d'un batch
    pub batch_size: usize,
    /// Intervalle de flush en millisecondes
    pub flush_interval_ms: u64,
    /// Nombre de tentatives en cas d'erreur
    pub retry_attempts: usize,
    pub connect_timeout_ms: u64,
    pub write_timeout_ms: u64,
    pub retry_delay_ms: u64,
}

impl Default for WriterConfig {
    fn default() -> Self {
        Self {
            batch_size: 1000,
            flush_interval_ms: 1000,
            retry_attempts: 3,
            connect_timeout_ms: 5000,
            write_timeout_ms: 5000,
            retry_delay_ms: 100,
        }
    }
}

/// Configuration de rétention des données
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetentionConfig {
    /// Rétention activée
    pub enabled: bool,
    /// Durée de rétention en jours
    pub days: u32,
}

impl Default for HistorianConfig {
    fn default() -> Self {
        Self {
            enabled: false, // Désactivé par défaut
            questdb: QuestDBConfig {
                ilp_address: "127.0.0.1:9009".to_string(),
                pg_address: "127.0.0.1:8812".to_string(),
                rest_url: "http://127.0.0.1:9000".to_string(),
                pool: PoolConfig::default(),
            },
            writer: WriterConfig::default(),
            retention: RetentionConfig {
                enabled: true,
                days: 365,
            },
        }
    }
}

impl HistorianConfig {
    /// Charge la configuration depuis un fichier JSON
    pub fn load_from_file<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let content =
            fs::read_to_string(path).map_err(|e| format!("Erreur lecture fichier: {}", e))?;

        let config: Self =
            serde_json::from_str(&content).map_err(|e| format!("Erreur parse JSON: {}", e))?;

        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        for (name, value) in [
            ("questdb.pool.max_size", self.questdb.pool.max_size as u64),
            (
                "questdb.pool.connect_timeout_ms",
                self.questdb.pool.connect_timeout_ms,
            ),
            (
                "questdb.pool.wait_timeout_ms",
                self.questdb.pool.wait_timeout_ms,
            ),
            (
                "questdb.pool.create_timeout_ms",
                self.questdb.pool.create_timeout_ms,
            ),
            (
                "questdb.pool.recycle_timeout_ms",
                self.questdb.pool.recycle_timeout_ms,
            ),
            ("writer.batch_size", self.writer.batch_size as u64),
            ("writer.flush_interval_ms", self.writer.flush_interval_ms),
            ("writer.retry_attempts", self.writer.retry_attempts as u64),
            ("writer.connect_timeout_ms", self.writer.connect_timeout_ms),
            ("writer.write_timeout_ms", self.writer.write_timeout_ms),
        ] {
            if value == 0 {
                return Err(format!("{} doit être supérieur à zéro", name));
            }
        }
        Ok(())
    }

    /// Sauvegarde la configuration dans un fichier JSON
    pub fn save_to_file<P: AsRef<Path>>(&self, path: P) -> Result<(), String> {
        self.validate()?;
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Erreur sérialisation JSON: {}", e))?;

        fs::write(path, json).map_err(|e| format!("Erreur écriture fichier: {}", e))?;

        Ok(())
    }

    /// Charge ou crée la configuration par défaut
    pub fn load_or_create<P: AsRef<Path>>(path: P) -> Result<Self, String> {
        let path_ref = path.as_ref();

        if path_ref.exists() {
            Self::load_from_file(path)
        } else {
            let config = Self::default();
            let path_display = path_ref.display().to_string();
            config.save_to_file(path)?;
            println!(
                "[Historian] Configuration par défaut créée: {}",
                path_display
            );
            Ok(config)
        }
    }

    /// Parse l'adresse PostgreSQL pour extraire host et port
    pub fn pg_host_port(&self) -> (&str, u16) {
        let parts: Vec<&str> = self.questdb.pg_address.split(':').collect();
        if parts.len() == 2 {
            let port = parts[1].parse::<u16>().unwrap_or(8812);
            (parts[0], port)
        } else {
            ("127.0.0.1", 8812)
        }
    }

    /// Retourne la durée de flush comme Duration
    pub fn flush_duration(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.writer.flush_interval_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    #[test]
    fn test_default_config() {
        let config = HistorianConfig::default();
        assert!(!config.enabled);
        assert_eq!(config.writer.batch_size, 1000);
        assert_eq!(config.retention.days, 365);
    }

    #[test]
    fn test_legacy_config_uses_connection_defaults() {
        let mut json = serde_json::to_value(HistorianConfig::default()).unwrap();
        json["questdb"].as_object_mut().unwrap().remove("pool");
        for field in ["connect_timeout_ms", "write_timeout_ms", "retry_delay_ms"] {
            json["writer"].as_object_mut().unwrap().remove(field);
        }
        let config: HistorianConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.questdb.pool, PoolConfig::default());
        assert_eq!(config.writer.connect_timeout_ms, 5000);
        assert_eq!(config.writer.write_timeout_ms, 5000);
        assert_eq!(config.writer.retry_delay_ms, 100);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn test_partial_connection_settings_override_defaults() {
        let mut json = serde_json::to_value(HistorianConfig::default()).unwrap();
        json["questdb"]["pool"] = serde_json::json!({"max_size": 2, "wait_timeout_ms": 25});
        json["writer"] = serde_json::json!({"retry_attempts": 5, "retry_delay_ms": 20});
        let config: HistorianConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.questdb.pool.max_size, 2);
        assert_eq!(config.questdb.pool.wait_timeout_ms, 25);
        assert_eq!(config.questdb.pool.connect_timeout_ms, 5000);
        assert_eq!(config.writer.retry_attempts, 5);
        assert_eq!(config.writer.retry_delay_ms, 20);
        assert_eq!(config.writer.write_timeout_ms, 5000);
    }

    #[test]
    fn test_invalid_connection_settings_are_rejected_when_loading() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("historian.json");
        let mut json = serde_json::to_value(HistorianConfig::default()).unwrap();
        for (section, field) in [
            ("pool", "max_size"),
            ("pool", "wait_timeout_ms"),
            ("writer", "connect_timeout_ms"),
            ("writer", "write_timeout_ms"),
            ("writer", "retry_attempts"),
        ] {
            let mut invalid = json.clone();
            if section == "pool" {
                invalid["questdb"]["pool"][field] = serde_json::json!(0);
            } else {
                invalid["writer"][field] = serde_json::json!(0);
            }
            fs::write(&path, serde_json::to_string(&invalid).unwrap()).unwrap();
            assert!(HistorianConfig::load_from_file(&path)
                .unwrap_err()
                .contains(field));
        }
        json["writer"]["retry_delay_ms"] = serde_json::json!(0);
        let config: HistorianConfig = serde_json::from_value(json).unwrap();
        assert!(config.validate().is_ok());
    }

    #[test]
    fn test_save_and_load() {
        let temp_dir = TempDir::new().unwrap();
        let config_path = temp_dir.path().join("historian_config.json");

        let config = HistorianConfig::default();
        config.save_to_file(&config_path).unwrap();

        assert!(config_path.exists());

        let loaded = HistorianConfig::load_from_file(&config_path).unwrap();
        assert_eq!(loaded.writer.batch_size, config.writer.batch_size);
    }

    #[test]
    fn test_pg_host_port() {
        let config = HistorianConfig::default();
        let (host, port) = config.pg_host_port();
        assert_eq!(host, "127.0.0.1");
        assert_eq!(port, 8812);
    }
}
