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
//! Chargement des fichiers de configuration du module Energy Manager (localisations +
//! usages), propres au PROJET (project/config/*.json, même logique que
//! acquisition::config / project/security/*.json) et non au serveur. `load_or_default`
//! tolérant à l'absence de fichier (projet sans Energy Manager configuré).

use serde::{Deserialize, Serialize};

pub(crate) mod csv;
pub(crate) mod service;
pub(crate) mod validation;

static CONFIG_WRITE_LOCK: crate::lock::Mutex<()> = crate::lock::Mutex::new(());

/// Sérialise la lecture, la validation et la sauvegarde du référentiel.
pub(crate) fn write_lock() -> Result<
    crate::lock::MutexGuard<'static, ()>,
    std::sync::PoisonError<crate::lock::MutexGuard<'static, ()>>,
> {
    CONFIG_WRITE_LOCK.lock()
}

use super::model::{EnergyMeter, EnergyUsage, LocationNode};

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct EnergyLocations {
    #[serde(default)]
    pub locations: Vec<LocationNode>,
}

impl EnergyLocations {
    /// Chemin propre au projet (pas cherché dans config/ du serveur).
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/energy_locations.json")
    }

    /// Lit le chemin fourni et désérialise le JSON ; propage les erreurs d'accès
    /// et de format, sans vérifier la cohérence de la hiérarchie.
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let locations: EnergyLocations = serde_json::from_str(&content)?;
        Ok(locations)
    }

    /// Retourne une liste vide pour toute erreur, y compris un JSON invalide.
    /// Utiliser `load` lorsque l'appelant doit distinguer absence et corruption.
    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(locations) => locations,
            Err(_) => {
                println!(
                    "[AVERTISSEMENT] Aucune localisation énergie configurée (fichier non trouvé)"
                );
                Self::default()
            }
        }
    }

    /// Persiste tel quel au chemin déjà résolu (même chemin que celui utilisé pour `load`).
    pub fn save(&self, path: &str) -> std::io::Result<()> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct EnergyUsages {
    #[serde(default)]
    pub usages: Vec<EnergyUsage>,
}

impl EnergyUsages {
    /// Chemin propre au projet (pas cherché dans config/ du serveur).
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/energy_usages.json")
    }

    /// Lit les usages au chemin fourni, sans validation métier supplémentaire.
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let usages: EnergyUsages = serde_json::from_str(&content)?;
        Ok(usages)
    }

    /// Retourne une liste vide pour toute erreur de lecture ou de désérialisation.
    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(usages) => usages,
            Err(_) => {
                println!("[AVERTISSEMENT] Aucun usage énergie configuré (fichier non trouvé)");
                Self::default()
            }
        }
    }

    /// Persiste tel quel au chemin déjà résolu (même chemin que celui utilisé pour `load`).
    pub fn save(&self, path: &str) -> std::io::Result<()> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct EnergyMeters {
    #[serde(default)]
    pub meters: Vec<EnergyMeter>,
}

impl EnergyMeters {
    /// Chemin propre au projet (pas cherché dans config/ du serveur).
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/energy_meters.json")
    }

    /// Désérialise les compteurs ; la validation des règles et des références
    /// appartient aux couches qui utilisent ou enregistrent cette configuration.
    pub fn load(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = std::fs::read_to_string(path)?;
        let meters: EnergyMeters = serde_json::from_str(&content)?;
        Ok(meters)
    }

    /// Retourne une liste vide pour toute erreur, sans distinguer fichier absent,
    /// illisible ou mal formé. `load` permet de conserver le diagnostic exact.
    pub fn load_or_default(path: &str) -> Self {
        match Self::load(path) {
            Ok(meters) => meters,
            Err(_) => {
                println!("[AVERTISSEMENT] Aucun compteur énergie configuré (fichier non trouvé)");
                Self::default()
            }
        }
    }

    /// Persiste tel quel au chemin déjà résolu (même chemin que celui utilisé pour `load`).
    pub fn save(&self, path: &str) -> std::io::Result<()> {
        if let Some(parent) = std::path::Path::new(path).parent() {
            std::fs::create_dir_all(parent)?;
        }
        // Un fichier temporaire voisin permet un renommage atomique sur le même volume.
        use std::io::Write;
        let target = std::path::Path::new(path);
        let temporary = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
        let result = (|| {
            let mut options = std::fs::OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options.open(&temporary)?;
            file.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
            file.sync_all()?;
            std::fs::rename(&temporary, target)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }
}
