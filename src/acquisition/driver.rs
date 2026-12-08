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
//! Contrat générique entre le noyau d'acquisition et un driver de protocole.
//!
//! Principe cardinal : le SEUL couplage entre le noyau et un protocole est l'adresse textuelle d'un
//! `MappingEntry`. Trames, codes fonction, COV, cadence de poll, etc. sont 100%
//! internes à chaque implémentation de [`FieldDriver`] — ce module ne doit jamais
//! accueillir de notion propre à un protocole particulier.

use crate::context::Context;
use std::sync::Arc;
use crate::lock::Mutex;
use tokio::sync::watch;

use super::model::MappingEntry;

/// Aide à la saisie de l'adresse textuelle, fournie par le driver pour l'éditeur
/// (placeholder/exemple/description affichés à côté du champ texte libre).
#[derive(Debug, Clone)]
pub struct AddressHelp {
    pub placeholder: String,
    pub example: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct DriverError(pub String);

impl std::fmt::Display for DriverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for DriverError {}

#[derive(Debug, Clone, PartialEq)]
pub struct AddressError(pub String);

impl std::fmt::Display for AddressError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for AddressError {}

#[derive(Debug, Clone, PartialEq)]
pub struct ConfigError(pub String);

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Un driver = une instance connectée (ou en tentative de connexion) à un
/// équipement/serveur, construite par un [`DriverFactory`] à partir de la config
/// opaque d'une connexion. Possède sa propre boucle (`run`) : rythme de poll,
/// reconnexion, regroupement de requêtes... tout ce qui est propre au protocole.
#[async_trait::async_trait]
pub trait FieldDriver: Send {
    /// Les objets structurés peuvent résoudre une cible selon leur propre modèle.
    fn uses_measurement(&self, _mapping: &MappingEntry) -> bool {
        true
    }

    fn set_runtime_reporter(&mut self, _reporter: super::runtime::RuntimeReporter) {}

    /// Human-readable connection name used in driver diagnostics.
    fn set_connection_name(&mut self, _name: &str) {}
    /// Boucle autonome de la connexion, jusqu'à signal d'arrêt (`shutdown` passe à
    /// `true`). Lit/écrit directement dans `context` via context_path pour chaque
    /// mapping (voir `manager::push_to_context`/`pull_from_context`).
    async fn run(
        &mut self,
        mappings: Vec<MappingEntry>,
        context: Arc<Mutex<Context>>,
        shutdown: watch::Receiver<bool>,
    ) -> Result<(), DriverError>;

    /// Valide la syntaxe/résolubilité d'une adresse textuelle pour CE driver déjà
    /// configuré (ex: Modbus vérifie la couverture par une trame configurée).
    fn validate_address(&self, text: &str) -> Result<(), AddressError>;

    /// Validation hors ligne d'un point complet avant application d'un lot.
    /// Chaque protocole peut contrôler ses contraintes sans coupler le REST au driver.
    fn validate_mapping(&self, mapping: &MappingEntry) -> Result<(), AddressError> {
        self.validate_address(&mapping.address)
    }
}

/// Fabrique d'un protocole, enregistrée une fois dans un [`super::registry::DriverRegistry`].
/// Ajouter un protocole = implémenter ce trait + `FieldDriver`, sans toucher au
/// modèle générique (`ConnectionConfig`/`MappingEntry`) ni à l'Acquisition Manager.
pub trait DriverFactory: Send + Sync {
    /// Identifiant stable référencé par `ConnectionConfig::protocol` (ex: "modbus_tcp").
    fn protocol_id(&self) -> &'static str;

    /// Schéma (JSON Schema ou sous-ensemble minimal) de la config de connexion propre
    /// à ce protocole, pour générer dynamiquement le formulaire dans l'éditeur.
    fn connection_config_schema(&self) -> serde_json::Value;

    /// Aide à la saisie de l'adresse textuelle pour ce protocole.
    fn address_help(&self) -> AddressHelp;

    /// Assistance facultative, distincte de l'exécution terrain. Les fabriques
    /// existantes restent compatibles sans implémenter ces deux méthodes.
    fn assistance_capabilities(&self) -> Vec<super::assistance::AssistanceCapability> {
        Vec::new()
    }
    fn build_assistance(
        &self,
        _config: serde_json::Value,
    ) -> Result<Box<dyn super::assistance::DriverAssistance>, ConfigError> {
        Err(ConfigError(
            "Assistance indisponible pour ce protocole".into(),
        ))
    }

    /// Construit un driver à partir de la config opaque d'une connexion.
    fn build(&self, raw_config: serde_json::Value) -> Result<Box<dyn FieldDriver>, ConfigError>;
}
