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
//! Chargement des fichiers de configuration (connexions + mappings), propres au
//! PROJET (project/config/*.json, même logique que project/security/*.json pour
//! les droits) et non au serveur : un même serveur peut recharger un projet
//! différent, chacun avec ses propres connexions/mappings. `load_or_default`
//! tolérant à l'absence de fichier (projet sans acquisition configurée).

use serde::{Deserialize, Serialize};

use super::model::{ConnectionConfig, MappingEntry};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AcquisitionConnections {
    #[serde(default)]
    pub connections: Vec<ConnectionConfig>,
}

impl AcquisitionConnections {
    /// Chemin propre au projet (pas cherché dans config/ du serveur).
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/acquisition_connections.json")
    }

    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let connections: AcquisitionConnections = serde_json::from_str(&content)?;
        Ok(connections)
    }

    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(connections) => connections,
            Err(_) => {
                println!("[AVERTISSEMENT] Aucune connexion d'acquisition configurée (fichier non trouvé)");
                Self::default()
            }
        }
    }

    /// Persiste tel quel au chemin déjà résolu (même chemin que celui utilisé pour `load`).
    pub fn save(&self, path: &str) -> std::io::Result<()> {
        save_json(path, self)
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AcquisitionMappings {
    #[serde(default)]
    pub mappings: Vec<MappingEntry>,
    #[serde(default)]
    pub(crate) legacy_bacnet_links_imported: bool,
}

impl AcquisitionMappings {
    /// Chemin propre au projet (pas cherché dans config/ du serveur).
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/acquisition_mappings.json")
    }

    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let mappings: AcquisitionMappings = serde_json::from_str(&content)?;
        Ok(mappings)
    }

    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(mappings) => mappings,
            Err(_) => {
                println!(
                    "[AVERTISSEMENT] Aucun mapping d'acquisition configuré (fichier non trouvé)"
                );
                Self::default()
            }
        }
    }

    /// Relit la configuration du projet. Les liens hérités sont visibles avant même
    /// la première sauvegarde des mappings, grâce à un identifiant déterministe.
    pub(crate) fn load_project(
        connections: &AcquisitionConnections,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::read_project(connections, false)
    }

    pub(crate) fn migrate_project(
        connections: &AcquisitionConnections,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::read_project(connections, true)
    }

    fn read_project(
        connections: &AcquisitionConnections,
        migrate: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let path = Self::path();
        let mut mappings = match Self::load(&path) {
            Ok(mappings) => mappings,
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                Self::default()
            }
            Err(error) => return Err(error),
        };
        if mappings.import_legacy_links(connections) && migrate {
            mappings.save(&path)?;
        }
        Ok(mappings)
    }

    /// Le marqueur empêche un lien supprimé dans Mappings de réapparaître.
    pub(crate) fn import_legacy_links(&mut self, connections: &AcquisitionConnections) -> bool {
        if self.legacy_bacnet_links_imported {
            return false;
        }
        let mut found = false;
        for connection in &connections.connections {
            if let Some(mapping) = super::drivers::bacnet::schedule_link::legacy_mapping(connection)
            {
                found = true;
                if !self.mappings.iter().any(|existing| {
                    existing.id == mapping.id
                        || (existing.connection_id == mapping.connection_id
                            && existing.address == mapping.address)
                }) {
                    self.mappings.push(mapping);
                }
            }
        }
        self.legacy_bacnet_links_imported = found;
        found
    }

    /// Persiste tel quel au chemin déjà résolu (même chemin que celui utilisé pour `load`).
    pub fn save(&self, path: &str) -> std::io::Result<()> {
        save_json(path, self)
    }
}

/// Remplace le fichier complet une fois le nouveau contenu écrit sur disque.
fn save_json(path: &str, value: &impl Serialize) -> std::io::Result<()> {
    use std::{io::Write, path::Path};

    let content = serde_json::to_vec_pretty(value)?;
    let target = Path::new(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = file.write_all(&content).and_then(|()| file.sync_all());
    drop(file);
    let result = written.and_then(|()| std::fs::rename(&temporary, target));
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}
