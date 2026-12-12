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
//! Configuration du serveur REST

use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

#[derive(Serialize, Deserialize, Clone)]
pub struct ServerConfig {
    pub server: ServerSettings,
    pub cors: CorsSettings,
    #[serde(default)]
    pub modules: ModulesConfig,
    #[serde(default)]
    pub security: WebSecurityConfig,
    #[serde(default)]
    pub ui: UiConfig,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiLanguage {
    #[serde(rename = "en")]
    En,
    #[default]
    #[serde(rename = "fr", other)]
    Fr,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct UiConfig {
    pub default_language: UiLanguage,
    pub allow_language_selection: bool,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            default_language: UiLanguage::Fr,
            allow_language_selection: true,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ServerSettings {
    pub host: String,
    pub port: u16,
    #[serde(default = "default_execution_timeout_secs")]
    pub execution_timeout_secs: NonZeroU32,
    /// Taille maximale, en Mio, d'une vue envoyée à l'enregistrement. Elle borne la mémoire
    /// qu'une requête peut mobiliser tout en laissant la place aux images intégrées à la vue,
    /// dont les fonds de plan DXF.
    #[serde(default = "default_max_view_size_mb")]
    pub max_view_size_mb: NonZeroU32,
    /// Taille maximale, en Mio, d'un fichier DXF envoyé à l'import de fond de plan. Les plans
    /// d'architecte dépassent couramment 100 Mio ; le fichier n'est gardé en mémoire que le
    /// temps de sa lecture.
    #[serde(default = "default_max_dxf_upload_mb")]
    pub max_dxf_upload_mb: NonZeroU32,
    /// Taille maximale en Mio d’une requête de proposition de l’assistant du Designer.
    #[serde(default = "default_max_designer_proposal_mb")]
    pub max_designer_proposal_mb: NonZeroU32,
}

pub(crate) const fn default_execution_timeout_secs() -> NonZeroU32 {
    NonZeroU32::new(20).unwrap()
}

pub(crate) const fn default_max_view_size_mb() -> NonZeroU32 {
    NonZeroU32::new(32).unwrap()
}

pub(crate) const fn default_max_dxf_upload_mb() -> NonZeroU32 {
    NonZeroU32::new(256).unwrap()
}

pub(crate) const fn default_max_designer_proposal_mb() -> NonZeroU32 {
    NonZeroU32::new(20).unwrap()
}

impl ServerSettings {
    pub(crate) fn max_designer_proposal_bytes(&self) -> usize {
        (self.max_designer_proposal_mb.get() as usize).saturating_mul(1024 * 1024)
    }

    /// Limite de corps de requête d'enregistrement d'une vue, en octets.
    pub(crate) fn max_view_bytes(&self) -> usize {
        self.max_view_size_mb.get() as usize * 1024 * 1024
    }

    /// Limite de corps de requête d'un import DXF, en octets.
    pub(crate) fn max_dxf_upload_bytes(&self) -> usize {
        self.max_dxf_upload_mb.get() as usize * 1024 * 1024
    }
}

/// Certificat/clé TLS du serveur web, chemins relatifs à `pki/` (même convention que
/// `opcua_server_config.json`). Ces fichiers sont dédiés au serveur web (extension X.509
/// `serverAuth` seule), distincts de ceux de l'OPC UA.
#[derive(Serialize, Deserialize, Clone)]
pub struct WebSecurityConfig {
    pub certificate_path: String,
    pub private_key_path: String,
    #[serde(default)]
    pub login_rate_limit: crate::rights::rate_limit::LoginRateLimitConfig,
    #[serde(default = "default_persistent_login_max_duration_hours")]
    pub persistent_login_max_duration_hours: u64,
}

fn default_persistent_login_max_duration_hours() -> u64 {
    crate::rights::persistent::DEFAULT_MAX_HOURS
}

impl Default for WebSecurityConfig {
    fn default() -> Self {
        Self {
            certificate_path: "own/web_cert.pem".to_string(),
            private_key_path: "private/web_key.pem".to_string(),
            login_rate_limit: Default::default(),
            persistent_login_max_duration_hours: default_persistent_login_max_duration_hours(),
        }
    }
}

/// Origines/méthodes/en-têtes CORS autorisés, en liste séparée par des virgules, ou "*"
/// pour tout autoriser (comportement historique, à restreindre en production).
#[derive(Serialize, Deserialize, Clone)]
pub struct CorsSettings {
    pub allow_origin: String,
    pub allow_methods: String,
    pub allow_headers: String,
}

/// Activation des modules du serveur
#[derive(Serialize, Deserialize, Clone)]
pub struct ModulesConfig {
    /// Module éditeur de code IS (project/code/, hot reload, arborescence du contexte)
    pub editor: bool,
    /// Module designer + runtime (vues, variables bindables, WebSocket)
    pub designer: bool,
    /// Module planificateurs (StateScheduler, Holidays)
    pub schedulers: bool,
    /// Module Instant Assistant (IA, RAG, documents)
    pub assistant: bool,
    /// Module administration WebSocket
    pub admin: bool,
    /// Module acquisition terrain (connexions/mappings Modbus, BACnet, ...)
    #[serde(default)]
    pub acquisition: bool,
    /// Module Energy Manager (localisations, usages énergétiques, compteurs, RT2012)
    #[serde(default)]
    pub energy_manager: bool,
    /// Barre de debug dans le runtime viewer (affiche les erreurs WebSocket)
    #[serde(default = "default_runtime_debug_bar")]
    pub runtime_debug_bar: bool,
    /// Explorateur de contexte en lecture seule, protégé par deux droits.
    #[serde(default = "default_runtime_debug_bar")]
    pub debug: bool,
}

fn default_runtime_debug_bar() -> bool {
    true
}

impl Default for ModulesConfig {
    fn default() -> Self {
        Self {
            editor: true,
            designer: true,
            schedulers: true,
            assistant: true,
            admin: false,
            acquisition: true,
            energy_manager: false,
            runtime_debug_bar: true,
            debug: true,
        }
    }
}

#[derive(Deserialize, Clone)]
pub struct EndpointConfig {
    pub call_function: String,
    pub list_schedulers: String,
    pub scheduler_method: String,
    pub get_scheduler_holidays: String,
    pub save_scheduler_holidays: String,
}

impl ServerConfig {
    /// Charge la configuration depuis un fichier.
    /// Si le fichier n'existe pas, le crée avec les valeurs par défaut et retourne celles-ci.
    pub fn load_or_create(path: &str) -> std::io::Result<Self> {
        Self::load_or_create_at(&crate::config_paths::find_config_file(path))
    }

    fn load_or_create_at(path: &std::path::Path) -> std::io::Result<Self> {
        use std::io::{Error, ErrorKind};
        match std::fs::read_to_string(path) {
            Ok(content) => {
                let config = serde_json::from_str(&content).map_err(|error| {
                    Error::new(
                        ErrorKind::InvalidData,
                        format!(
                            "Configuration serveur {} invalide : {}. Démarrage interrompu.",
                            path.display(),
                            error
                        ),
                    )
                })?;
                println!(
                    "[OK] Configuration serveur REST chargée depuis: {}",
                    path.display()
                );
                Ok(config)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let config = Self::default();
                let json = serde_json::to_string_pretty(&config)
                    .map_err(|error| Error::new(ErrorKind::InvalidData, error))?;
                if let Some(parent) = path
                    .parent()
                    .filter(|parent| !parent.as_os_str().is_empty())
                {
                    std::fs::create_dir_all(parent).map_err(|error| {
                        Error::new(
                            error.kind(),
                            format!("Impossible de créer {} : {}", parent.display(), error),
                        )
                    })?;
                }
                std::fs::write(path, json).map_err(|error| {
                    Error::new(
                        error.kind(),
                        format!("Impossible de créer {} : {}", path.display(), error),
                    )
                })?;
                println!(
                    "[OK] Fichier {} créé avec la configuration par défaut.",
                    path.display()
                );
                Ok(config)
            }
            Err(error) => {
                Err(Error::new(
                    error.kind(),
                    format!(
                "Impossible de lire la configuration serveur {} : {}. Démarrage interrompu.",
                path.display(), error),
                ))
            }
        }
    }
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let config_path = crate::config_paths::find_config_file(path);
        let content = std::fs::read_to_string(&config_path)?;
        let config: ServerConfig = serde_json::from_str(&content)?;
        Ok(config)
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            server: ServerSettings {
                host: "127.0.0.1".to_string(),
                port: 3000,
                execution_timeout_secs: default_execution_timeout_secs(),
                max_view_size_mb: default_max_view_size_mb(),
                max_dxf_upload_mb: default_max_dxf_upload_mb(),
                max_designer_proposal_mb: default_max_designer_proposal_mb(),
            },
            cors: CorsSettings {
                allow_origin: "*".to_string(),
                allow_methods: "*".to_string(),
                allow_headers: "*".to_string(),
            },
            modules: ModulesConfig::default(),
            security: WebSecurityConfig::default(),
            ui: UiConfig::default(),
        }
    }
}

impl EndpointConfig {
    pub fn default() -> Self {
        Self {
            call_function: "/api/call".to_string(),
            list_schedulers: "/api/schedulers".to_string(),
            scheduler_method: "/api/schedulers/{name}/{method}".to_string(),
            get_scheduler_holidays: "/api/scheduler/{name}/holidays".to_string(),
            save_scheduler_holidays: "/api/scheduler/{name}/holidays".to_string(),
        }
    }
}

#[cfg(test)]
mod ui_config_tests {
    use super::*;

    #[test]
    fn invalid_configuration_is_rejected_without_rewriting_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("server_config.json");
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        json["server"]["port"] = 3030.into();
        json["modules"]["admin"] = true.into();
        json["security"]["certificate_path"] = serde_json::Value::Null;
        let content = serde_json::to_string(&json).unwrap();
        std::fs::write(&path, &content).unwrap();
        let error = ServerConfig::load_or_create_at(&path)
            .err()
            .expect("invalid configuration must fail");
        assert_eq!(error.kind(), std::io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("server_config.json"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        json["security"]["certificate_path"] = "own/web_cert.pem".into();
        std::fs::write(&path, serde_json::to_string(&json).unwrap()).unwrap();
        let config = ServerConfig::load_or_create_at(&path).unwrap();
        assert_eq!(config.server.port, 3030);
        assert!(config.modules.admin);
    }

    #[test]
    fn only_a_missing_configuration_is_created() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config/server_config.json");
        ServerConfig::load_or_create_at(&path).unwrap();
        assert!(path.is_file());
        let error = ServerConfig::load_or_create_at(dir.path())
            .err()
            .expect("an unreadable path must fail");
        assert_ne!(error.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn execution_timeout_defaults_to_20_and_accepts_a_positive_override() {
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        json["server"].as_object_mut().unwrap().remove("execution_timeout_secs");
        let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(config.server.execution_timeout_secs.get(), 20);
        json["server"]["execution_timeout_secs"] = 60.into();
        let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(config.server.execution_timeout_secs.get(), 60);
        json["server"]["execution_timeout_secs"] = 0.into();
        assert!(serde_json::from_value::<ServerConfig>(json).is_err());
    }

    #[test]
    fn upload_limits_have_defaults_and_accept_a_positive_override() {
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        let server = json["server"].as_object_mut().unwrap();
        server.remove("max_view_size_mb");
        server.remove("max_dxf_upload_mb");
        let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(config.server.max_view_bytes(), 32 * 1024 * 1024);
        assert_eq!(config.server.max_dxf_upload_bytes(), 256 * 1024 * 1024);
        json["server"]["max_view_size_mb"] = 64.into();
        let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(config.server.max_view_bytes(), 64 * 1024 * 1024);
        json["server"]["max_dxf_upload_mb"] = 0.into();
        assert!(serde_json::from_value::<ServerConfig>(json).is_err());
    }

    #[test]
    fn designer_proposal_limit_defaults_and_accepts_a_positive_override() {
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        json["server"].as_object_mut().unwrap().remove("max_designer_proposal_mb");
        let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(config.server.max_designer_proposal_bytes(), 20 * 1024 * 1024);
        for size in [8, 48] {
            json["server"]["max_designer_proposal_mb"] = size.into();
            let config: ServerConfig = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(config.server.max_designer_proposal_bytes(), size as usize * 1024 * 1024);
        }
        json["server"]["max_designer_proposal_mb"] = 0.into();
        assert!(serde_json::from_value::<ServerConfig>(json).is_err());
    }

    #[test]
    fn legacy_server_config_keeps_french() {
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        json.as_object_mut().unwrap().remove("ui");
        let config: ServerConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.ui.default_language, UiLanguage::Fr);
        assert!(config.ui.allow_language_selection);
    }

    #[test]
    fn english_default_is_independent_of_french_fallback() {
        let config: UiConfig =
            serde_json::from_str(r#"{"default_language":"en","allow_language_selection":false}"#)
                .unwrap();
        assert_eq!(config.default_language, UiLanguage::En);
        assert!(!config.allow_language_selection);
        assert_eq!(
            serde_json::to_value(config).unwrap()["default_language"],
            "en"
        );
    }

    #[test]
    fn unknown_language_falls_back_without_resetting_server_settings() {
        let mut json = serde_json::to_value(ServerConfig::default()).unwrap();
        json["server"]["port"] = 3030.into();
        json["ui"] = serde_json::json!({"default_language": "de"});
        let config: ServerConfig = serde_json::from_value(json).unwrap();
        assert_eq!(config.server.port, 3030);
        assert_eq!(config.ui.default_language, UiLanguage::Fr);
        assert!(config.ui.allow_language_selection);
    }
}
