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
//! Configuration et identité du client OPC UA, partagées par le polling et
//! les sessions éphémères de navigation. Ce module ne réalise aucun accès réseau.

use crate::acquisition::driver::ConfigError;
use opcua::client::prelude::*;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    pub(super) endpoint: String,
    #[serde(default = "authentication_default")]
    pub(super) authentication: String,
    #[serde(default)]
    pub(super) username: String,
    #[serde(default)]
    pub(super) password: String,
    #[serde(default = "poll_default")]
    pub(super) poll_ms: u64,
    #[serde(default = "retry_default")]
    pub(super) reconnect_ms: u64,
    #[serde(default)]
    pub(super) trust_server_certs: bool,
    #[serde(default = "security_default")]
    pub(super) security_mode: String,
    #[serde(default)]
    pub(super) pki_dir: Option<String>,
}
fn authentication_default() -> String {
    "anonymous".into()
}
impl Config {
    /// Un champ vide dans le formulaire utilise la PKI dédiée, comme un champ absent.
    /// Polling et assistance doivent présenter le même certificat au serveur.
    pub(super) fn pki_path(&self) -> String {
        self.pki_dir
            .as_ref()
            .filter(|path| !path.trim().is_empty())
            .cloned()
            .unwrap_or_else(|| {
                crate::config_paths::adapt_relative_path_str("pki/acquisition-opcua")
            })
    }

    /// Identité envoyée au serveur distant, indépendante des comptes locaux.
    pub(super) fn identity(&self) -> IdentityToken {
        if self.authentication == "username" {
            IdentityToken::UserName(self.username.clone(), self.password.clone())
        } else {
            IdentityToken::Anonymous
        }
    }
    /// Indique le type demandé ; la découverte fournit la politique réelle du serveur.
    pub(super) fn token_policy(&self) -> UserTokenPolicy {
        let mut policy = UserTokenPolicy::anonymous();
        if self.authentication == "username" {
            policy.token_type = UserTokenType::UserName;
        }
        policy
    }
}
fn security_default() -> String {
    "None".into()
}
fn poll_default() -> u64 {
    1000
}
fn retry_default() -> u64 {
    5000
}

impl Config {
    /// Point d'entrée commun à l'acquisition et à l'assistance : aucun chemin
    /// ne doit contourner la validation du mode ou transmettre un mot de passe
    /// sur un canal non chiffré.
    pub(super) fn parse(raw: serde_json::Value) -> Result<Self, ConfigError> {
        let config: Self = serde_json::from_value(raw).map_err(|e| ConfigError(e.to_string()))?;
        if !matches!(config.authentication.as_str(), "anonymous" | "username") {
            return Err(ConfigError("authentication invalide".into()));
        }
        if config.authentication == "username"
            && (config.username.trim().is_empty()
                || config.password.is_empty()
                || config.security_mode != "SignAndEncrypt")
        {
            return Err(ConfigError(
                "Identifiant, mot de passe et SignAndEncrypt requis".into(),
            ));
        }
        if !matches!(
            config.security_mode.as_str(),
            "None" | "Sign" | "SignAndEncrypt"
        ) {
            return Err(ConfigError("security_mode invalide".into()));
        }
        if !config.endpoint.starts_with("opc.tcp://")
            || config.endpoint.trim_start_matches("opc.tcp://").is_empty()
            || config.poll_ms == 0
            || config.reconnect_ms == 0
        {
            return Err(ConfigError(
                "endpoint opc.tcp:// et cadences strictement positives requis".into(),
            ));
        }
        Ok(config)
    }
}

/// Schéma consommé par le formulaire générique de connexion.
pub(super) fn schema() -> serde_json::Value {
    serde_json::json!({"type":"object","required":["endpoint"],
        "propertyOrder":["endpoint","security_mode","authentication","username","password","poll_ms","reconnect_ms","pki_dir","trust_server_certs"],
        "properties":{
        "endpoint":{"type":"string","title":"Endpoint OPC UA","default":"opc.tcp://127.0.0.1:4840"},
        "authentication":{"type":"string","title":"Authentification","enum":["anonymous","username"],"default":"anonymous"},
        "username":{"type":"string","title":"Identifiant"},
        "password":{"type":"string","title":"Mot de passe","format":"password"},
        "poll_ms":{"type":"integer","minimum":1,"default":1000},
        "reconnect_ms":{"type":"integer","minimum":1,"default":5000},
        "security_mode":{"type":"string","enum":["None","Sign","SignAndEncrypt"],"default":"None"},
        "pki_dir":{"type":"string","title":"Répertoire PKI client","default":crate::config_paths::adapt_relative_path_str("pki/acquisition-opcua")},
        "trust_server_certs":{"type":"boolean","default":false}
    }})
}
