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
//! Utilitaires pour gérer les chemins des fichiers de configuration
//!
//! Ce module permet de chercher les fichiers de configuration dans plusieurs emplacements :
//! 1. Si exécuté depuis un dossier bin/, cherche dans ../config/ (pour distribution)
//! 2. Sinon dans le dossier config/ (pour développement)
//! 3. À la racine du répertoire courant (compatibilité avec l'ancien système)

use std::env;
use std::path::{Path, PathBuf};

/// Trouve le chemin d'un fichier de configuration en cherchant dans plusieurs emplacements.
///
/// Ordre de recherche :
/// - Si le répertoire courant se termine par "bin" :
///   1. ../config/{filename}
///   2. ../{filename}
/// - Sinon :
///   1. config/{filename}
///   2. {filename}
///
/// Retourne le premier chemin qui existe, ou le chemin par défaut approprié si aucun n'existe.
///
/// # Arguments
/// * `filename` - Nom du fichier de configuration (ex: "server_config.json")
///
/// # Exemples
/// ```
/// // Depuis la racine du projet
/// let path = find_config_file("server_config.json");
/// // Retourne "config/server_config.json"
///
/// // Depuis le dossier bin/
/// let path = find_config_file("server_config.json");
/// // Retourne "../config/server_config.json"
/// ```
pub fn find_config_file(filename: &str) -> PathBuf {
    // Détecter si on est dans un dossier bin/
    let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let is_in_bin_dir = current_dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n == "bin")
        .unwrap_or(false);

    if is_in_bin_dir {
        // Exécuté depuis bin/ : chercher dans ../config/
        let parent_config_path = Path::new("..").join("config").join(filename);
        if parent_config_path.exists() {
            return parent_config_path;
        }

        // Fallback : chercher dans ../
        let parent_path = Path::new("..").join(filename);
        if parent_path.exists() {
            return parent_path;
        }

        // Par défaut : ../config/{filename}
        parent_config_path
    } else {
        // Exécuté depuis la racine : chercher dans config/
        let config_dir_path = Path::new("config").join(filename);
        if config_dir_path.exists() {
            return config_dir_path;
        }

        // Fallback : chercher à la racine
        let root_path = Path::new(filename);
        if root_path.exists() {
            return root_path.to_path_buf();
        }

        // Par défaut : config/{filename}
        config_dir_path
    }
}

/// Trouve le chemin d'un fichier de configuration en cherchant dans plusieurs emplacements.
/// Retourne le chemin sous forme de String.
pub fn find_config_file_str(filename: &str) -> String {
    find_config_file(filename).to_string_lossy().to_string()
}

/// Trouve le chemin d'un fichier de scheduler/holidays (persisté par instance StateScheduler
/// ou Holidays) en cherchant dans plusieurs emplacements.
///
/// Ordre de recherche :
/// 1. project/config/schedulers/{filename} (emplacement courant, propre au projet — ces
///    fichiers dépendent du projet chargé, pas du serveur, même logique que
///    project/security/*.json pour les droits)
/// 2. config/schedulers/{filename} (ancien emplacement, compatibilité)
/// 3. {filename} à la racine (emplacement historique, compatibilité)
///
/// Si aucun des trois n'existe, retourne le nouvel emplacement
/// (project/config/schedulers/{filename}) afin que les nouveaux fichiers soient créés au bon
/// endroit.
pub fn find_scheduler_file(filename: &str) -> PathBuf {
    let project_path = adapt_relative_path(&format!("project/config/schedulers/{}", filename));
    if project_path.exists() {
        return project_path;
    }

    let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let is_in_bin_dir = current_dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n == "bin")
        .unwrap_or(false);

    let (schedulers_dir, legacy_root): (PathBuf, PathBuf) = if is_in_bin_dir {
        (
            Path::new("..").join("config").join("schedulers"),
            PathBuf::from(".."),
        )
    } else {
        (Path::new("config").join("schedulers"), PathBuf::from("."))
    };

    let old_path = schedulers_dir.join(filename);
    if old_path.exists() {
        return old_path;
    }

    let legacy_path = legacy_root.join(filename);
    if legacy_path.exists() {
        return legacy_path;
    }

    project_path
}

/// Version String de `find_scheduler_file`.
pub fn find_scheduler_file_str(filename: &str) -> String {
    find_scheduler_file(filename).to_string_lossy().to_string()
}

/// Adapte un chemin relatif en fonction du répertoire d'exécution.
/// Si on est dans un dossier bin/, préfixe le chemin avec "../"
///
/// # Arguments
/// * `path` - Chemin relatif (ex: "data/ai/config.json")
///
/// # Exemples
/// ```
/// // Depuis la racine
/// let path = adapt_relative_path("data/file.json");
/// // Retourne "data/file.json"
///
/// // Depuis bin/
/// let path = adapt_relative_path("data/file.json");
/// // Retourne "../data/file.json"
/// ```
pub fn adapt_relative_path(path: &str) -> PathBuf {
    // Basé sur le cwd (comme find_config_file), pas sur env::current_exe() : en `cargo run`
    // (mode non-service) l'exe vit dans target/debug/, un dossier qui n'a rien à voir avec la
    // racine du projet ni avec "bin" ; le cwd, lui, reste la racine du projet dans ce cas et
    // ne devient bin/ qu'en mode service (via set_current_dir dans main.rs).
    let current_dir = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let is_in_bin_dir = current_dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("bin"))
        .unwrap_or(false);

    if is_in_bin_dir {
        Path::new("..").join(path)
    } else {
        PathBuf::from(path)
    }
}

/// Version String de adapt_relative_path
pub fn adapt_relative_path_str(path: &str) -> String {
    adapt_relative_path(path).to_string_lossy().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn test_find_config_file_in_config_dir() {
        // Créer un fichier de test dans config/
        fs::create_dir_all("config").ok();
        fs::write("config/test_config.json", "{}").ok();

        let path = find_config_file("test_config.json");
        assert_eq!(path, PathBuf::from("config/test_config.json"));

        // Nettoyage
        fs::remove_file("config/test_config.json").ok();
    }

    #[test]
    fn test_find_config_file_fallback_to_root() {
        // Créer un fichier à la racine
        fs::write("test_root_config.json", "{}").ok();

        let path = find_config_file("test_root_config.json");
        assert_eq!(path, PathBuf::from("test_root_config.json"));

        // Nettoyage
        fs::remove_file("test_root_config.json").ok();
    }

    #[test]
    fn test_find_config_file_default_to_config_dir() {
        // Fichier qui n'existe nulle part
        let path = find_config_file("nonexistent.json");
        assert_eq!(path, PathBuf::from("config/nonexistent.json"));
    }
}
