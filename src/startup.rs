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
//! Chargement des fichiers IS activés au démarrage (project/code/)

use serde::{Deserialize, Serialize};
use std::fs;

/// Les projets vides ou purement déclaratifs n'ont pas de point d'entrée à exécuter.
pub fn run_main_if_present(
    context: &mut crate::context::Context,
) -> Result<(), crate::error::CompilerError> {
    if context.functions.contains_key("main") {
        context.run_function("main")?;
    }
    Ok(())
}

// Fonctions pour obtenir les chemins adaptés selon le répertoire d'exécution
pub fn code_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/code")
}

pub fn global_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/global")
}

pub fn templates_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/templates")
}

pub fn functions_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/functions")
}

/// Dossier d'archivage des versions précédentes des définitions (append-only)
pub fn history_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/.history")
}

pub fn startup_config_path() -> String {
    crate::config_paths::adapt_relative_path_str("project/code/startup.json")
}

pub fn tests_dir() -> String {
    crate::config_paths::adapt_relative_path_str("tests")
}

// Constantes pour compatibilité (à ne plus utiliser directement)
#[deprecated(note = "Utilisez code_dir() à la place")]
pub const CODE_DIR: &str = "project/code";
#[deprecated(note = "Utilisez startup_config_path() à la place")]
pub const STARTUP_CONFIG: &str = "project/code/startup.json";

/// Configuration de démarrage : quels fichiers .is sont actifs au démarrage
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct StartupConfig {
    pub active: Vec<String>,
}

pub fn load_startup_config() -> StartupConfig {
    let config_path = startup_config_path();
    fs::read_to_string(&config_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_startup_config(cfg: &StartupConfig) -> Result<(), String> {
    let json =
        serde_json::to_string_pretty(cfg).map_err(|e| format!("Erreur sérialisation: {}", e))?;
    let dir = code_dir();
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Impossible de créer le dossier {}: {}", dir, e))?;
    let config_path = startup_config_path();
    fs::write(&config_path, json).map_err(|e| format!("Erreur écriture: {}", e))
}

/// Charge les fichiers IS actifs dans le contexte.
/// Retourne une liste d'erreurs non bloquantes (les autres fichiers continuent d'être chargés).
/// Charge les fichiers IS actifs dans le contexte.
/// `override_locked` : si vrai, les templates/fonctions verrouillés peuvent être écrasés (démarrage/relancement).
/// `force_locked` : si vrai, force tous les templates/fonctions chargés à être verrouillés (pour les bibliothèques).
/// Retourne une liste d'erreurs non bloquantes (les autres fichiers continuent d'être chargés).
pub fn load_startup_files(
    ctx: &mut crate::context::Context,
    override_locked: bool,
    force_locked: bool,
) -> Vec<String> {
    use std::collections::HashMap;

    let cfg = load_startup_config();
    let mut errors = Vec::new();

    // Suivi des définitions pour détecter les conflits entre bibliothèques
    let mut template_sources: HashMap<String, String> = HashMap::new();
    let mut function_sources: HashMap<String, String> = HashMap::new();

    for filename in &cfg.active {
        let dir = code_dir();
        let path = format!("{}/{}", dir, filename);
        let code = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(e) => {
                errors.push(format!("Impossible de lire '{}': {}", filename, e));
                continue;
            }
        };

        let mut ast = match crate::validation::parse_code(&code) {
            Ok(a) => a,
            Err(e) => {
                errors.push(format!("Erreur de parsing dans '{}': {}", filename, e));
                continue;
            }
        };

        // Si force_locked est activé, détecter les conflits AVANT de forcer locked
        if force_locked {
            // Détecter les conflits entre fichiers de bibliothèque
            for stmt in &ast {
                match stmt {
                    crate::ast::Statement::TemplateDef(template_def) => {
                        if let Some(existing_file) = template_sources.get(&template_def.name) {
                            errors.push(format!(
                                "[AVERTISSEMENT] CONFLIT : Le template '{}' est défini dans '{}' ET dans '{}'.\n   Seule la définition de '{}' sera conservée.",
                                template_def.name, existing_file, filename, filename
                            ));
                        }
                        template_sources.insert(template_def.name.clone(), filename.clone());
                    }
                    crate::ast::Statement::FunctionDef(func_def) => {
                        if let Some(existing_file) = function_sources.get(&func_def.name) {
                            errors.push(format!(
                                "[AVERTISSEMENT] CONFLIT : La fonction '{}' est définie dans '{}' ET dans '{}'.\n   Seule la définition de '{}' sera conservée.",
                                func_def.name, existing_file, filename, filename
                            ));
                        }
                        function_sources.insert(func_def.name.clone(), filename.clone());
                    }
                    _ => {}
                }
            }

            force_locked_on_ast(&mut ast);
        }

        let result = if override_locked {
            crate::validation::load_code_full(ctx, &ast)
        } else {
            crate::validation::validate_and_load_code(ctx, &ast)
        };
        if let Err(e) = result {
            errors.push(format!("Erreur dans '{}': {}", filename, e));
        }
    }

    errors
}

/// Charge l'intégralité du projet en assemblant d'abord l'AST complet avant de valider et charger :
/// 1. Bibliothèques actives (project/code/) avec force_locked
/// 2. Templates (project/templates/*.is)
/// 3. Fonctions (project/functions/*.is)
/// 4. Fichier principal de contexte (ex: project/context.is, optionnel si vide)
/// 5. Sections globales (project/global/*.is)
pub fn load_project_context(
    ctx: &mut crate::context::Context,
    main_filepath: &str,
) -> Result<Vec<crate::ast::Statement>, Vec<String>> {
    crate::runtime::system_communications::load_configured(ctx);
    ctx.project_errors.clear();
    let mut errors = Vec::new();
    let mut combined_ast = Vec::new();
    let mut combined_source = String::new();

    // 1. Bibliothèques actives (project/code/)
    let cfg = load_startup_config();
    let mut template_sources: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();
    let mut function_sources: std::collections::HashMap<String, String> =
        std::collections::HashMap::new();

    for filename in &cfg.active {
        let dir = code_dir();
        let path = format!("{}/{}", dir, filename);
        match fs::read_to_string(&path) {
            Ok(code) => {
                combined_source.push_str(&code);
                combined_source.push('\n');
                match crate::validation::parse_code(&code) {
                    Ok(mut ast) => {
                        for stmt in &ast {
                            match stmt {
                                crate::ast::Statement::TemplateDef(template_def) => {
                                    if let Some(existing_file) =
                                        template_sources.get(&template_def.name)
                                    {
                                        errors.push(format!(
                                            "[AVERTISSEMENT] CONFLIT : Le template '{}' est défini dans '{}' ET dans '{}'.\n   Seule la définition de '{}' sera conservée.",
                                            template_def.name, existing_file, filename, filename
                                        ));
                                    }
                                    template_sources
                                        .insert(template_def.name.clone(), filename.clone());
                                }
                                crate::ast::Statement::FunctionDef(func_def) => {
                                    if let Some(existing_file) =
                                        function_sources.get(&func_def.name)
                                    {
                                        errors.push(format!(
                                            "[AVERTISSEMENT] CONFLIT : La fonction '{}' est définie dans '{}' ET dans '{}'.\n   Seule la définition de '{}' sera conservée.",
                                            func_def.name, existing_file, filename, filename
                                        ));
                                    }
                                    function_sources
                                        .insert(func_def.name.clone(), filename.clone());
                                }
                                _ => {}
                            }
                        }
                        force_locked_on_ast(&mut ast);
                        combined_ast.extend(ast);
                    }
                    Err(e) => {
                        errors.push(format!(
                            "Erreur de parsing dans la bibliothèque '{}': {}",
                            filename, e
                        ));
                    }
                }
            }
            Err(e) => {
                errors.push(format!(
                    "Impossible de lire la bibliothèque '{}': {}",
                    filename, e
                ));
            }
        }
    }

    // 2. Templates (project/templates/*.is)
    let templates_dir_path = templates_dir();
    if let Err(e) = fs::create_dir_all(&templates_dir_path) {
        errors.push(format!(
            "Impossible de créer le dossier templates '{}': {}",
            templates_dir_path, e
        ));
    } else if let Ok(entries) = fs::read_dir(&templates_dir_path) {
        let mut is_files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("is") {
                is_files.push(path);
            }
        }
        is_files.sort();

        for file_path in is_files {
            let filename = file_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            match fs::read_to_string(&file_path) {
                Ok(code) => {
                    combined_source.push_str(&code);
                    combined_source.push('\n');
                    if !code.trim().is_empty() {
                        match crate::validation::parse_code(&code) {
                            Ok(ast) => {
                                combined_ast.extend(ast);
                            }
                            Err(e) => {
                                errors.push(format!(
                                    "Erreur de parsing dans le template '{}': {}",
                                    filename, e
                                ));
                            }
                        }
                    }
                }
                Err(e) => {
                    errors.push(format!(
                        "Impossible de lire le template '{}': {}",
                        filename, e
                    ));
                }
            }
        }
    }

    // 3. Fonctions (project/functions/*.is)
    let functions_dir_path = functions_dir();
    if let Err(e) = fs::create_dir_all(&functions_dir_path) {
        errors.push(format!(
            "Impossible de créer le dossier functions '{}': {}",
            functions_dir_path, e
        ));
    } else if let Ok(entries) = fs::read_dir(&functions_dir_path) {
        let mut is_files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("is") {
                is_files.push(path);
            }
        }
        is_files.sort();

        for file_path in is_files {
            let filename = file_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            match fs::read_to_string(&file_path) {
                Ok(code) => {
                    combined_source.push_str(&code);
                    combined_source.push('\n');
                    if !code.trim().is_empty() {
                        match crate::validation::parse_code(&code) {
                            Ok(ast) => {
                                combined_ast.extend(ast);
                            }
                            Err(e) => {
                                errors.push(format!(
                                    "Erreur de parsing dans la fonction '{}': {}",
                                    filename, e
                                ));
                            }
                        }
                    }
                }
                Err(e) => {
                    errors.push(format!(
                        "Impossible de lire la fonction '{}': {}",
                        filename, e
                    ));
                }
            }
        }
    }

    // 4. Fichier principal de contexte (ex: project/context.is, reliquat optionnel)
    match fs::read_to_string(main_filepath) {
        Ok(code) => {
            combined_source.push_str(&code);
            combined_source.push('\n');
            if !code.trim().is_empty() {
                match crate::validation::parse_code(&code) {
                    Ok(ast) => {
                        combined_ast.extend(ast);
                    }
                    Err(e) => {
                        errors.push(format!("Erreur de parsing dans '{}': {}", main_filepath, e));
                    }
                }
            }
        }
        Err(e) => {
            let default_context =
                crate::config_paths::adapt_relative_path_str("project/context.is");
            if main_filepath != default_context {
                errors.push(format!(
                    "Erreur lors de la lecture du fichier '{}': {}",
                    main_filepath, e
                ));
            }
        }
    }

    // 5. Sections globales (project/global/*.is)
    let global_dir_path = global_dir();
    if let Err(e) = fs::create_dir_all(&global_dir_path) {
        errors.push(format!(
            "Impossible de créer le dossier global '{}': {}",
            global_dir_path, e
        ));
    } else if let Ok(entries) = fs::read_dir(&global_dir_path) {
        let mut is_files = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|ext| ext.to_str()) == Some("is") {
                is_files.push(path);
            }
        }
        is_files.sort();

        for file_path in is_files {
            let filename = file_path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();
            match fs::read_to_string(&file_path) {
                Ok(code) => {
                    combined_source.push_str(&code);
                    combined_source.push('\n');
                    if !code.trim().is_empty() {
                        match crate::validation::parse_code(&code) {
                            Ok(ast) => {
                                combined_ast.extend(ast);
                            }
                            Err(e) => {
                                errors.push(format!(
                                    "Erreur de parsing dans le fichier de section global '{}': {}",
                                    filename, e
                                ));
                            }
                        }
                    }
                }
                Err(e) => {
                    errors.push(format!(
                        "Impossible de lire le fichier de section global '{}': {}",
                        filename, e
                    ));
                }
            }
        }
    }

    ctx.source_code = combined_source;

    // Droits/profils du projet (project/security/rights_config.json), rechargés à chaque
    // (re)chargement complet du projet, au même titre que le code/templates/fonctions
    ctx.rights_config = crate::rights::RightsConfig::load_or_create();
    ctx.users_config = crate::rights::users::UsersConfig::load_or_create();
    crate::rights::ensure_bootstrap_admin(&mut ctx.rights_config, &mut ctx.users_config);

    // Si pas d'erreurs de lecture/parsing, validation sémantique et chargement complet
    if errors.is_empty() {
        if let Err(e) = crate::validation::load_code_full(ctx, &combined_ast) {
            errors.push(format!("Erreur de validation/chargement: {}", e));
            ctx.project_errors = errors.clone();
            return Err(errors);
        }
    } else {
        ctx.project_errors = errors.clone();
        return Err(errors);
    }

    Ok(combined_ast)
}

/// Force tous les templates et fonctions d'un AST à être locked
fn force_locked_on_ast(ast: &mut [crate::ast::Statement]) {
    for stmt in ast {
        match stmt {
            crate::ast::Statement::TemplateDef(template_def) => {
                template_def.locked = true;
            }
            crate::ast::Statement::FunctionDef(func_def) => {
                func_def.locked = true;
            }
            _ => {}
        }
    }
}
