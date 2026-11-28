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
//! Handlers pour la gestion des fichiers IS dans project/code/

use crate::rest::auth_guard::AuthUser;
use crate::startup::{code_dir, load_startup_config, save_startup_config};
use axum::extract::Path;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use std::fs;

fn ensure_code_dir() -> Result<(), String> {
    let dir = code_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("Impossible de créer le dossier {}: {}", dir, e))
}

fn validate_filename(filename: &str) -> Result<(), Response> {
    if filename.contains("..") || filename.contains('/') || filename.contains('\\') {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Nom de fichier invalide"})),
        )
            .into_response());
    }
    if !filename.ends_with(".is") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Le fichier doit avoir l'extension .is"})),
        )
            .into_response());
    }
    Ok(())
}

/// Informations sur un fichier IS
#[derive(Serialize)]
pub struct CodeFileInfo {
    pub filename: String,
    pub active_on_startup: bool,
}

/// Liste tous les fichiers .is dans project/code/
pub async fn list_code_files_handler(auth: AuthUser) -> Response {
    if let Err(e) = auth.require_builtin("editor.view") {
        return e.into_response();
    }
    if let Err(e) = ensure_code_dir() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e})),
        )
            .into_response();
    }

    let startup = load_startup_config();

    let dir = code_dir();
    let entries = match fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("Impossible de lire le dossier: {}", e)})),
            )
                .into_response();
        }
    };

    let mut files: Vec<CodeFileInfo> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("is") {
                let filename = path.file_name()?.to_str()?.to_string();
                let active = startup.active.contains(&filename);
                Some(CodeFileInfo {
                    filename,
                    active_on_startup: active,
                })
            } else {
                None
            }
        })
        .collect();

    files.sort_by(|a, b| a.filename.cmp(&b.filename));

    (StatusCode::OK, Json(files)).into_response()
}

/// Récupère le contenu d'un fichier .is
pub async fn get_code_file_handler(auth: AuthUser, Path(filename): Path<String>) -> Response {
    if let Err(e) = auth.require_builtin("editor.view") {
        return e.into_response();
    }
    if let Err(e) = validate_filename(&filename) {
        return e;
    }

    let dir = code_dir();
    let path = format!("{}/{}", dir, filename);
    match fs::read_to_string(&path) {
        Ok(content) => (
            StatusCode::OK,
            Json(serde_json::json!({"content": content})),
        )
            .into_response(),
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": format!("Fichier '{}' introuvable", filename)})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SaveCodeFileRequest {
    pub content: String,
}

/// Crée ou sauvegarde un fichier .is (sans compilation)
pub async fn save_code_file_handler(
    auth: AuthUser,
    Path(filename): Path<String>,
    Json(payload): Json<SaveCodeFileRequest>,
) -> Response {
    if let Err(e) = auth.require_builtin("editor.manage_libraries") {
        return e.into_response();
    }
    if let Err(e) = validate_filename(&filename) {
        return e;
    }
    if let Err(e) = ensure_code_dir() {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e})),
        )
            .into_response();
    }

    let dir = code_dir();
    let path = format!("{}/{}", dir, filename);
    match fs::write(&path, &payload.content) {
        Ok(()) => (
            StatusCode::OK,
            Json(serde_json::json!({"success": true, "filename": filename})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("Impossible d'écrire le fichier: {}", e)})),
        )
            .into_response(),
    }
}

/// Supprime un fichier .is
pub async fn delete_code_file_handler(auth: AuthUser, Path(filename): Path<String>) -> Response {
    if let Err(e) = auth.require_builtin("editor.manage_libraries") {
        return e.into_response();
    }
    if let Err(e) = validate_filename(&filename) {
        return e;
    }

    let dir = code_dir();
    let path = format!("{}/{}", dir, filename);
    match fs::remove_file(&path) {
        Ok(()) => {
            // Retirer aussi de la config de démarrage si présent
            let mut cfg = load_startup_config();
            cfg.active.retain(|f| f != &filename);
            let _ = save_startup_config(&cfg);

            (StatusCode::OK, Json(serde_json::json!({"success": true}))).into_response()
        }
        Err(e) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": format!("Impossible de supprimer: {}", e)})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
pub struct SetActiveRequest {
    pub active: bool,
}

/// Active ou désactive un fichier .is au démarrage
pub async fn set_code_file_active_handler(
    auth: AuthUser,
    Path(filename): Path<String>,
    Json(payload): Json<SetActiveRequest>,
) -> Response {
    if let Err(e) = auth.require_builtin("editor.manage_libraries") {
        return e.into_response();
    }
    if let Err(e) = validate_filename(&filename) {
        return e;
    }

    // Vérifier que le fichier existe
    let dir = code_dir();
    let path = format!("{}/{}", dir, filename);
    if !std::path::Path::new(&path).exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": format!("Fichier '{}' introuvable", filename)})),
        )
            .into_response();
    }

    let mut cfg = load_startup_config();
    if payload.active {
        if !cfg.active.contains(&filename) {
            cfg.active.push(filename.clone());
            cfg.active.sort();
        }
    } else {
        cfg.active.retain(|f| f != &filename);
    }

    match save_startup_config(&cfg) {
        Ok(()) => (
            StatusCode::OK,
            Json(serde_json::json!({"success": true, "filename": filename, "active": payload.active})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

/// Récupère la config de démarrage
pub async fn get_startup_config_handler(auth: AuthUser) -> Response {
    if let Err(e) = auth.require_builtin("editor.view") {
        return e.into_response();
    }
    let cfg = load_startup_config();
    (StatusCode::OK, Json(cfg)).into_response()
}
