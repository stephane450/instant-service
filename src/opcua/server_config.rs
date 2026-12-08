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
//! Configuration du serveur OPC UA

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct OpcuaServerConfig {
    /// Activer le serveur OPC UA
    pub enabled: bool,

    /// Endpoint du serveur (ex: "opc.tcp://0.0.0.0:4840")
    pub endpoint: String,

    /// Nom du serveur OPC UA
    pub server_name: String,

    /// URI du namespace personnalisé
    pub namespace_uri: String,

    /// Configuration de la sécurité
    pub security: SecurityConfig,

    /// Exposer automatiquement toutes les variables du contexte
    #[serde(default = "default_expose_all")]
    pub expose_all_variables: bool,

    /// Durée (secondes) au-delà de laquelle une variable dont la donnée reste
    /// verrouillée est publiée avec sa dernière valeur en `UncertainLastUsableValue`.
    #[serde(default = "default_uncertain_after_secs")]
    pub uncertain_after_secs: u64,

    /// Dossiers personnalisés pour organiser les variables
    #[serde(default)]
    pub custom_folders: Vec<CustomFolder>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct SecurityConfig {
    /// Autoriser les connexions anonymes (lecture seule par défaut).
    #[serde(default = "default_expose_all")]
    pub allow_anonymous: bool,
    #[serde(default)]
    pub anonymous_write: bool,
    /// Mode de sécurité: "None", "Sign", "SignAndEncrypt"
    pub mode: String,

    /// Politique de sécurité: "None", "Basic128Rsa15", "Basic256", "Basic256Sha256"
    pub policy: String,

    /// Chemin vers le certificat du serveur (optionnel)
    pub certificate_path: Option<PathBuf>,

    /// Chemin vers la clé privée (optionnel)
    pub private_key_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct CustomFolder {
    /// Nom du dossier dans l'arbre OPC UA
    pub name: String,

    /// Patterns de variables à inclure (glob-like)
    pub variables: Vec<String>,
}

fn default_expose_all() -> bool {
    true
}

fn default_uncertain_after_secs() -> u64 {
    10
}

impl Default for OpcuaServerConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "opc.tcp://0.0.0.0:4840".to_string(),
            server_name: "InstantService OPC UA Server".to_string(),
            namespace_uri: "urn:instantservice:context".to_string(),
            security: SecurityConfig {
                allow_anonymous: true,
                anonymous_write: false,
                mode: "None".to_string(),
                policy: "None".to_string(),
                certificate_path: None,
                private_key_path: None,
            },
            expose_all_variables: true,
            uncertain_after_secs: default_uncertain_after_secs(),
            custom_folders: vec![],
        }
    }
}

impl OpcuaServerConfig {
    /// Seuil de passage en Uncertain ; 0 est relevé à 1 s pour éviter qu'un
    /// verrou de quelques microsecondes ne dégrade la qualité.
    pub fn uncertain_after(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.uncertain_after_secs.max(1))
    }

    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let config_path = crate::config_paths::find_config_file(path);
        let content = std::fs::read_to_string(&config_path)?;
        let config: OpcuaServerConfig = serde_json::from_str(&content)?;
        println!(
            "[OK] Configuration serveur OPC UA chargée depuis: {}",
            config_path.display()
        );
        Ok(config)
    }

    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(cfg) => cfg,
            Err(_) => {
                println!(
                    "[AVERTISSEMENT] Utilisation de la configuration OPC UA par défaut (fichier non trouvé)"
                );
                Self::default()
            }
        }
    }
}
