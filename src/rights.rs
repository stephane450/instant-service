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
//! Modèle de droits et profils.
//!
//! Deux catalogues de droits se combinent dans des profils paramétrables :
//! - les droits **builtin** : catalogue fixe déclaré en dur par le système, à deux niveaux
//!   (un module applicatif, ex. `schedulers`, et une action à l'intérieur, ex. `edit_holidays`).
//!   Utilisables aussi bien côté serveur (garde d'un endpoint REST) que côté UI (affichage
//!   d'un module/bouton).
//! - les droits **custom** : déclarés par le projet, hors DSL, dans `RightsConfig`, mais
//!   dont le nom reste exploitable depuis le DSL (ex. une future fonction builtin `hasRight`).
//!
//! Un `Profile` est la seule brique qui combine les deux catalogues ; il est défini par
//! projet (persisté dans `project/security/rights_config.json`), pas globalement au serveur.
//!
//! Tous les fichiers Rust relatifs aux droits/profils vivent dans ce module (`src/rights.rs`
//! + sous-modules dans `src/rights/`).

// Le flux de connexion (src/rights/auth.rs) et la console d'admin (src/rest/handlers/rights.rs)
// consomment ce modèle ; l'autorisation sur les routes métier (pas seulement admin) reste
// à brancher, d'où cet allow global sur les items encore inutilisés à ce stade.
#![allow(dead_code)]

pub mod auth;
pub mod persistent;
pub mod rate_limit;
#[cfg(test)]
mod tests;
pub mod users;

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Module applicatif concerné par un droit builtin (cf. `rest::config::ModulesConfig`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Module {
    Context,
    Debug,
    Runtime,
    Editor,
    Designer,
    Schedulers,
    Assistant,
    Admin,
    Acquisition,
    Energy,
    Opcua,
    Security,
}

impl Module {
    fn key(self) -> &'static str {
        match self {
            Module::Context => "context",
            Module::Debug => "debug",
            Module::Runtime => "runtime",
            Module::Editor => "editor",
            Module::Designer => "designer",
            Module::Schedulers => "schedulers",
            Module::Assistant => "assistant",
            Module::Admin => "admin",
            Module::Acquisition => "acquisition",
            Module::Energy => "energy",
            Module::Opcua => "opcua",
            Module::Security => "security",
        }
    }
}

/// Droit builtin identifié par un module et une action au sein de ce module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BuiltinRight {
    pub module: Module,
    pub action: &'static str,
    /// Libellé affiché dans la console d'administration des profils
    pub description: &'static str,
    /// Indique si le droit est sensible et nécessite un avertissement.
    pub warning_flag: bool,
}

impl BuiltinRight {
    const fn new(
        module: Module,
        action: &'static str,
        description: &'static str,
        warning_flag: bool,
    ) -> Self {
        Self {
            module,
            action,
            description,
            warning_flag,
        }
    }

    /// Identifiant stable "module.action" utilisé dans les profils et la config JSON.
    pub fn id(&self) -> String {
        format!("{}.{}", self.module.key(), self.action)
    }

    /// Indique si le droit est sensible et nécessite un avertissement.
    pub fn is_warning_flag(&self) -> bool {
        self.warning_flag
    }
}

/// Catalogue fixe des droits builtin, indépendant du projet chargé.
pub struct BuiltinRightsCatalog;

impl BuiltinRightsCatalog {
    pub fn all() -> Vec<BuiltinRight> {
        vec![
            BuiltinRight::new(Module::Opcua, "connect", "Se connecter au serveur OPC UA", false),
            BuiltinRight::new(Module::Context, "acknowledge_alarms", "Acquitter les alarmes du runtime", false),
            BuiltinRight::new(Module::Context, "read_variables", "Lire les variables du contexte (REST, WebSocket)", false),
            BuiltinRight::new(Module::Context, "write_variables", "Modifier les variables du contexte (REST, WebSocket)", false),
            BuiltinRight::new(Module::Context, "call_functions", "Appeler une fonction du projet (API /api/call)", false),

            BuiltinRight::new(Module::Debug, "view_context", "Consulter l’explorateur de contexte (requiert aussi context.read_variables)", false),

            BuiltinRight::new(Module::Runtime, "view", "Accéder au runtime des vues (boîtes de dialogue opérateur)", false ),

            BuiltinRight::new(Module::Editor, "view", "Consulter le code et le contexte", false),
            BuiltinRight::new(Module::Editor, "deploy", "Exécuter / déployer du code", false),
            BuiltinRight::new(Module::Editor, "manage_libraries", "Gérer les fichiers de code du projet", false),
            BuiltinRight::new(Module::Editor, "restart", "Redémarrer le contexte", false),
            BuiltinRight::new(Module::Editor, "create_version", "Créer une version", false),

            BuiltinRight::new(Module::Designer, "view", "Consulter les vues", false),
            BuiltinRight::new(Module::Designer, "edit_views", "Créer, modifier, renommer et supprimer des vues", false),
            BuiltinRight::new(Module::Designer, "bind_variables", "Lier des widgets à des variables", false),

            BuiltinRight::new(Module::Schedulers, "view", "Consulter les planificateurs", false),
            BuiltinRight::new(Module::Schedulers, "edit_intervals", "Modifier les plages horaires", false),
            BuiltinRight::new(Module::Schedulers, "edit_states", "Modifier les définitions d'états", false),
            BuiltinRight::new(Module::Schedulers, "edit_holidays", "Modifier les jours fériés", false),

            BuiltinRight::new(Module::Assistant, "view", "Consulter les sujets, documents et connaissances", false),
            BuiltinRight::new(Module::Assistant, "chat", "Interroger l'assistant", false),
            BuiltinRight::new(Module::Assistant, "manage_documents", "Gérer les sujets et documents indexés", false),
            BuiltinRight::new(Module::Assistant, "manage_knowledge", "Gérer la base de connaissances", false),

            BuiltinRight::new(Module::Admin, "view", "Consulter la console d'administration", false),
            BuiltinRight::new(Module::Admin, "manage_websocket", "Configurer le WebSocket et exécuter ses actions", false),
            BuiltinRight::new(Module::Admin, "manage_configuration", "Consulter et modifier les configurations web, OPC UA, IA et historisation", false),
            BuiltinRight::new(Module::Admin, "manage_profiles", "Gérer utilisateurs, profils et droits", false),

            BuiltinRight::new(Module::Acquisition, "view", "Consulter les connexions et mappings d'acquisition terrain", false),
            BuiltinRight::new(Module::Acquisition, "edit_connections", "Créer, modifier et supprimer des connexions terrain", false),
            BuiltinRight::new(Module::Acquisition, "edit_mappings", "Créer, modifier et supprimer des mappings terrain", false),

            BuiltinRight::new(Module::Energy, "view", "Consulter les localisations et usages énergétiques", false),
            BuiltinRight::new(Module::Energy, "view_public", "Consulter uniquement la consommation (vue occupant, sans accès à la configuration)", false),
            BuiltinRight::new(Module::Energy, "edit_locations", "Créer, modifier et supprimer des localisations (sites, bâtiments, zones)", false),
            BuiltinRight::new(Module::Energy, "edit_usages", "Créer, modifier et supprimer des usages énergétiques", false),
            BuiltinRight::new(Module::Energy, "edit_meters", "Créer, modifier et supprimer des compteurs d'énergie", false),
            BuiltinRight::new(Module::Energy, "import_readings", "Importer des relevés CSV dans QuestDB (requiert energy.view)", false),
            BuiltinRight::new(Module::Energy, "edit_readings", "Corriger manuellement les relevés QuestDB (requiert energy.view)", false),
            BuiltinRight::new(Module::Energy, "acknowledge_alerts", "Acquitter les alertes du gestionnaire d'énergie", false),

            BuiltinRight::new(Module::Security, "persistent_login", "Autoriser la connexion persistante (Attention : sécurité réduite)", true),
        ]
    }

    /// Droits builtin déclarés pour un module donné.
    pub fn for_module(module: Module) -> Vec<BuiltinRight> {
        Self::all()
            .into_iter()
            .filter(|r| r.module == module)
            .collect()
    }

    pub fn exists(id: &str) -> bool {
        Self::all().iter().any(|r| r.id() == id)
    }
}

/// Droit personnalisé déclaré par le projet, hors DSL mais lisible depuis le DSL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomRight {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

/// Profil paramétrable : regroupe des droits builtin et/ou custom accordés ensemble.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Identifiants "module.action" des droits builtin accordés (ex. "schedulers.edit_holidays")
    #[serde(default)]
    pub builtin_rights: BTreeSet<String>,
    /// Noms des droits custom accordés (déclarés dans `RightsConfig::custom_rights`)
    #[serde(default)]
    pub custom_rights: BTreeSet<String>,
}

impl Profile {
    pub fn has_builtin(&self, right: &BuiltinRight) -> bool {
        self.builtin_rights.contains(&right.id())
    }

    pub fn has_custom(&self, name: &str) -> bool {
        self.custom_rights.contains(name)
    }
}

/// Configuration des droits/profils d'un projet.
/// Persistée dans `project/security/rights_config.json`, rechargée avec le reste du projet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RightsConfig {
    #[serde(default)]
    pub custom_rights: Vec<CustomRight>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Durée d'une session de connexion avant expiration (fenêtre glissante), en heures.
    #[serde(default = "default_session_duration_hours")]
    pub session_duration_hours: u64,
    /// Durée de vie maximale d'une session, même active, en heures (reconnexion obligatoire ensuite).
    #[serde(default = "default_session_max_duration_hours")]
    pub session_max_duration_hours: u64,
}

fn default_session_duration_hours() -> u64 {
    8
}

fn default_session_max_duration_hours() -> u64 {
    24
}

impl Default for RightsConfig {
    fn default() -> Self {
        Self {
            custom_rights: Vec::new(),
            profiles: Vec::new(),
            session_duration_hours: default_session_duration_hours(),
            session_max_duration_hours: default_session_max_duration_hours(),
        }
    }
}

impl RightsConfig {
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/security/rights_config.json")
    }

    /// Charge la configuration depuis le projet, ou la crée avec des valeurs par défaut
    /// (aucun droit custom, aucun profil) si le fichier n'existe pas encore.
    pub fn load_or_create() -> Self {
        Self::load_or_create_at(Path::new(&Self::path()))
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(Path::new(&Self::path()))
    }

    /// Comme `load_or_create`, mais sur un chemin explicite (utilisé pour les tests).
    fn load_or_create_at(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str::<RightsConfig>(&content) {
                Ok(cfg) => cfg,
                Err(e) => {
                    eprintln!(
                        "Avertissement: {} invalide ({}), utilisation des valeurs par défaut",
                        path.display(),
                        e
                    );
                    RightsConfig::default()
                }
            },
            Err(_) => {
                let default_cfg = RightsConfig::default();
                let _ = default_cfg.save_to(path);
                default_cfg
            }
        }
    }

    /// Comme `save`, mais sur un chemin explicite (utilisé pour les tests).
    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.name == name)
    }

    pub fn custom_right_names(&self) -> Vec<String> {
        self.custom_rights.iter().map(|r| r.name.clone()).collect()
    }
}

/// Nom du profil bootstrap créé automatiquement pour que le tout premier compte admin
/// puisse utiliser la console droits/utilisateurs (elle-même protégée par
/// "admin.manage_profiles" — sans ça, un admin bootstrap sans profil ne pourrait rien faire).
const BOOTSTRAP_ADMIN_PROFILE: &str = "administrateur";

/// S'assure qu'un profil avec tous les droits builtin existe et que le compte "admin"
/// (créé par `users::UsersConfig::load_or_create` s'il n'a encore aucun profil) s'y voit
/// assigné. Idempotent : ne fait rien si le profil existe déjà ou si l'admin a déjà un profil.
pub fn ensure_bootstrap_admin(rights: &mut RightsConfig, users: &mut users::UsersConfig) {
    let mut rights_changed = false;
    if rights.profile(BOOTSTRAP_ADMIN_PROFILE).is_none() {
        let all_builtin_ids: BTreeSet<String> = BuiltinRightsCatalog::all()
            .iter()
            .filter(|x| !x.is_warning_flag())
            .map(|r| r.id())
            .collect();
        rights.profiles.push(Profile {
            name: BOOTSTRAP_ADMIN_PROFILE.to_string(),
            description: "Tous les droits builtin (profil créé automatiquement au bootstrap)"
                .to_string(),
            builtin_rights: all_builtin_ids,
            custom_rights: BTreeSet::new(),
        });
        rights_changed = true;
    }

    let mut users_changed = false;
    if let Some(admin) = users.users.iter_mut().find(|u| u.username == "admin") {
        if admin.profiles.is_empty() {
            admin.profiles.push(BOOTSTRAP_ADMIN_PROFILE.to_string());
            users_changed = true;
        }
    }

    if rights_changed {
        let _ = rights.save();
    }
    if users_changed {
        let _ = users.save();
    }
}
