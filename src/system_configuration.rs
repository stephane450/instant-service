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
//! Service applicatif de configuration persistante des serveurs.
//!
//! Ce module gère les types de configuration autorisés, la validation métier,
//! les révisions et la sauvegarde sur disque. Il ne dépend pas d’Axum ni des
//! sessions utilisateur : l’adaptateur REST assure l’autorisation et le contrat HTTP.
//! Les structures de paramètres existantes restent définies dans rest::config
//! et opcua::server_config, auprès des serveurs qui les consomment.

mod store;
#[cfg(test)]
mod tests;
mod validation;

use crate::{
    ai::AiConfig, historian::config::HistorianConfig, opcua::OpcuaServerConfig,
    rest::config::ServerConfig,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Erreurs applicatives : leur traduction en statut HTTP appartient au handler REST.
#[derive(Debug)]
pub(crate) enum Error {
    UnknownConfiguration,
    Invalid(String),
    Conflict,
    Storage(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnknownConfiguration => formatter.write_str("Configuration inconnue"),
            Self::Invalid(message) => formatter.write_str(message),
            Self::Conflict => {
                formatter.write_str("La configuration a changé. Rechargez-la avant d’enregistrer.")
            }
            Self::Storage(message) => write!(formatter, "Erreur de configuration : {message}"),
        }
    }
}

impl std::error::Error for Error {}

fn bad(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

fn io_error(error: impl std::fmt::Display) -> Error {
    Error::Storage(error.to_string())
}

/// Liste fermée : le paramètre d’URL ne peut jamais devenir un chemin arbitraire.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigurationKind {
    Server,
    Opcua,
    Ai,
    Historian,
}

impl ConfigurationKind {
    pub(crate) fn parse(name: &str) -> Result<Self, Error> {
        match name {
            "server" => Ok(Self::Server),
            "opcua" => Ok(Self::Opcua),
            "ai" => Ok(Self::Ai),
            "historian" => Ok(Self::Historian),
            _ => Err(Error::UnknownConfiguration),
        }
    }

    fn filename(self) -> &'static str {
        match self {
            Self::Server => "server_config.json",
            Self::Opcua => "opcua_server_config.json",
            Self::Ai => "ai_config.json",
            Self::Historian => "historian_config.json",
        }
    }

    fn defaults(self) -> Result<Value, serde_json::Error> {
        match self {
            Self::Server => serde_json::to_value(ServerConfig::default()),
            Self::Opcua => serde_json::to_value(OpcuaServerConfig::default()),
            Self::Ai => serde_json::to_value(AiConfig::default()),
            Self::Historian => serde_json::to_value(HistorianConfig::default()),
        }
    }

    /// Écarte la clé héritée des configurations d’historisation déclaratives.
    fn editable_config(self, mut config: Value) -> Value {
        if self == Self::Historian {
            if let Some(object) = config.as_object_mut() {
                object.remove("subscriptions");
            }
        }
        config
    }
}

/// Copie éditable et informations nécessaires à son enregistrement.
#[derive(Serialize)]
pub(crate) struct Configuration {
    pub(crate) config: Value,
    /// Empreinte du fichier brut ; le client doit la renvoyer sans la recalculer.
    revision: String,
    /// Indique que ces réglages nécessitent un redémarrage, pas son exécution.
    restart_required: bool,
    /// Vrai uniquement si cet enregistrement a sauvegardé un fichier existant.
    backup_created: bool,
}

/// Le client renvoie le document complet ; les extensions omises sont préservées.
#[derive(Deserialize)]
pub(crate) struct ConfigurationUpdate {
    pub(crate) config: Value,
    pub(crate) revision: String,
}

/// Charge les paramètres enregistrés, sans modifier ceux des serveurs actifs.
pub(crate) fn read(kind: ConfigurationKind) -> Result<Configuration, Error> {
    let path = crate::config_paths::find_config_file(kind.filename());
    store::read_at(&path, kind)
}

/// Valide puis enregistre pour le prochain démarrage ; ne redémarre aucun serveur.
pub(crate) fn save(
    kind: ConfigurationKind,
    update: ConfigurationUpdate,
) -> Result<Configuration, Error> {
    let path = crate::config_paths::find_config_file(kind.filename());
    store::save_at(&path, kind, update)
}
