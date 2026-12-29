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
//! Handlers pour la gestion des vues du designer graphique

use axum::extract::{Json, Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use walkdir::WalkDir;

use super::editor_service_error;
pub(crate) use crate::editor::graphics::GraphicLibrary;
use crate::editor::graphics::{self, graphics_dir, relative_toolset, views_dir, VIEW_LIBRARY_LOCK};
#[cfg(test)]
use crate::editor::graphics::{create_assistant_faceplate_in, MAX_VIEW_THUMBNAIL_BYTES};
use crate::editor::graphics::{valid_thumbnail, SaveViewRequest, SaveViewResponse};
use crate::rest::auth_guard::AuthUser;

fn find_library_view(
    project: &std::path::Path,
    shared: &std::path::Path,
    filename: &str,
) -> Result<Option<(GraphicLibrary, PathBuf)>, (StatusCode, String)> {
    graphics::find_library_view(project, shared, filename).map_err(editor_service_error)
}

fn view_files(root: &std::path::Path) -> Result<Vec<PathBuf>, (StatusCode, String)> {
    graphics::view_files(root).map_err(editor_service_error)
}

fn find_view(
    root: &std::path::Path,
    filename: &str,
) -> Result<Option<PathBuf>, (StatusCode, String)> {
    graphics::find_view(root, filename).map_err(editor_service_error)
}

fn normalized_filename(filename: &str) -> Result<String, (StatusCode, String)> {
    graphics::normalized_filename(filename).map_err(editor_service_error)
}

fn write_view_file(
    path: &std::path::Path,
    content: &serde_json::Value,
) -> Result<(), (StatusCode, String)> {
    graphics::write_view_file(path, content).map_err(editor_service_error)
}

/// Lecture des vues : designer (édition) ou runtime (affichage opérateur)
fn require_view_read(auth: &AuthUser) -> Result<(), Response> {
    auth.require_password_changed()
        .map_err(IntoResponse::into_response)?;
    if auth.has_builtin("designer.view") || auth.has_builtin("runtime.view") {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'designer.view' ou 'runtime.view'".to_string(),
        )
            .into_response())
    }
}

// Fonction pour obtenir le chemin du dossier views adapté au répertoire d'exécution
fn ensure_graphic_not_associated(filename: &str) -> Result<(), Response> {
    ensure_graphic_not_associated_in(filename, &crate::editor::faceplates::faceplates_dir())
}

fn ensure_graphic_not_associated_in(
    filename: &str,
    directory: &std::path::Path,
) -> Result<(), Response> {
    let name = filename.strip_suffix(".json").unwrap_or(filename);
    match crate::editor::faceplates::read_faceplates_from(directory) {
        Ok(definitions)
            if definitions.iter().any(|definition| {
                definition.symbol_name == name
                    && matches!(definition.symbol_library.as_str(), "project" | "shared")
            }) =>
        {
            return Err((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "Ce graphique est associé à un faceplate et doit être modifié depuis celui-ci."
                    })),
                )
                    .into_response());
        }
        Ok(_) => {}
        Err(error) => {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Impossible de vérifier les faceplates: {error}")
                })),
            )
                .into_response());
        }
    }
    Ok(())
}

#[derive(Default, Deserialize)]
pub struct LibrarySelection {
    #[serde(default)]
    pub library: GraphicLibrary,
}

pub(crate) fn delete_faceplate_with_source(id: &str) -> Result<(), (StatusCode, String)> {
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    super::faceplates::delete_faceplate_record(
        &super::faceplates::faceplates_dir(),
        id,
        |definition| {
            let library = if definition.symbol_library == "shared" {
                GraphicLibrary::Shared
            } else {
                GraphicLibrary::Project
            };
            let root = graphics_dir(library);
            find_view(
                std::path::Path::new(&root),
                &normalized_filename(&definition.symbol_name)?,
            )
        },
    )
}

fn save_library_view(
    project: &std::path::Path,
    shared: &std::path::Path,
    filename: &str,
    request: SaveViewRequest,
) -> Result<SaveViewResponse, (StatusCode, String)> {
    graphics::save_library_view(project, shared, filename, request).map_err(editor_service_error)
}

fn toolset_path(root: &std::path::Path, toolset: &str) -> Result<PathBuf, (StatusCode, String)> {
    graphics::toolset_path(root, toolset).map_err(editor_service_error)
}

#[cfg(test)]
fn save_view_file(
    root: &std::path::Path,
    filename: &str,
    request: SaveViewRequest,
) -> Result<SaveViewResponse, (StatusCode, String)> {
    graphics::save_view_file(root, filename, request).map_err(editor_service_error)
}

fn library_error((status, message): (StatusCode, String)) -> Response {
    (status, Json(serde_json::json!({ "success": false, "exists": false, "error": message, "message": message }))).into_response()
}

fn io_error(error: std::io::Error) -> (StatusCode, String) {
    (StatusCode::INTERNAL_SERVER_ERROR, error.to_string())
}

fn toolsets(root: &std::path::Path) -> Result<Vec<String>, (StatusCode, String)> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut folders = Vec::new();
    for entry in WalkDir::new(root).follow_links(false).min_depth(1) {
        let entry =
            entry.map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
        if entry.file_type().is_dir() {
            folders.push(relative_toolset(root, entry.path()));
        }
    }
    folders.sort();
    Ok(folders)
}

fn create_toolset(root: &std::path::Path, name: &str) -> Result<(), (StatusCode, String)> {
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Nom de toolset vide".to_string()));
    }
    let path = toolset_path(root, name)?;
    if path.exists() {
        return Err((StatusCode::CONFLICT, "Ce toolset existe déjà".to_string()));
    }
    fs::create_dir_all(path).map_err(io_error)
}

fn rename_toolset(
    root: &std::path::Path,
    name: &str,
    new_name: &str,
) -> Result<(), (StatusCode, String)> {
    if name.is_empty() || new_name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "La racine ne peut pas être renommée".to_string(),
        ));
    }
    let source = toolset_path(root, name)?;
    let target = toolset_path(root, new_name)?;
    if !source.exists() {
        return Err((StatusCode::NOT_FOUND, "Toolset non trouvé".to_string()));
    }
    if target.exists() {
        return Err((StatusCode::CONFLICT, "Ce toolset existe déjà".to_string()));
    }
    let source_parts: Vec<_> = name.split('/').collect();
    let target_parts: Vec<_> = new_name.split('/').collect();
    if target_parts.len() > source_parts.len()
        && source_parts
            .iter()
            .zip(&target_parts)
            .all(|(source, target)| source.eq_ignore_ascii_case(target))
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Un toolset ne peut pas être déplacé dans lui-même".to_string(),
        ));
    }
    fs::create_dir_all(target.parent().unwrap()).map_err(io_error)?;
    fs::rename(source, target).map_err(io_error)
}

fn delete_toolset(root: &std::path::Path, name: &str) -> Result<(), (StatusCode, String)> {
    if name.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "La racine ne peut pas être supprimée".to_string(),
        ));
    }
    let path = toolset_path(root, name)?;
    if !path.exists() {
        return Err((StatusCode::NOT_FOUND, "Toolset non trouvé".to_string()));
    }
    if fs::read_dir(&path)
        .map_err(io_error)?
        .next()
        .transpose()
        .map_err(io_error)?
        .is_some()
    {
        return Err((
            StatusCode::CONFLICT,
            "Le toolset doit être vide pour être supprimé".to_string(),
        ));
    }
    fs::remove_dir(path).map_err(io_error)
}

fn move_view_file(
    root: &std::path::Path,
    filename: &str,
    toolset: &str,
) -> Result<(), (StatusCode, String)> {
    let filename = normalized_filename(filename)?;
    let source = find_view(root, &filename)?
        .ok_or((StatusCode::NOT_FOUND, "Vue non trouvée".to_string()))?;
    let folder = toolset_path(root, toolset)?;
    if !folder.is_dir() {
        return Err((StatusCode::NOT_FOUND, "Toolset non trouvé".to_string()));
    }
    let target = folder.join(source.file_name().unwrap());
    if source == target {
        return Ok(());
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err((
            StatusCode::CONFLICT,
            "La destination contient déjà une vue avec ce nom".to_string(),
        ));
    }
    fs::rename(source, target).map_err(io_error)
}

fn move_library_view(
    project: &std::path::Path,
    shared: &std::path::Path,
    filename: &str,
    toolset: &str,
    destination: Option<GraphicLibrary>,
) -> Result<(), (StatusCode, String)> {
    let filename = normalized_filename(filename)?;
    let (source_library, source) = find_library_view(project, shared, &filename)?
        .ok_or((StatusCode::NOT_FOUND, "Graphique non trouvé".to_string()))?;
    let library = destination.unwrap_or(source_library);
    let root = if library == GraphicLibrary::Shared {
        shared
    } else {
        project
    };
    if library == source_library {
        return move_view_file(root, &filename, toolset);
    }
    fs::create_dir_all(root).map_err(io_error)?;
    let folder = toolset_path(root, toolset)?;
    if !folder.is_dir() {
        return Err((StatusCode::NOT_FOUND, "Toolset non trouvé".to_string()));
    }
    let target = folder.join(source.file_name().unwrap());
    if source == target {
        return Ok(());
    }
    if fs::symlink_metadata(&target).is_ok() {
        return Err((
            StatusCode::CONFLICT,
            "Destination déjà utilisée".to_string(),
        ));
    }
    fs::rename(source, target).map_err(io_error)
}

#[derive(Deserialize)]
pub struct MoveViewRequest {
    pub filename: String,
    pub toolset: String,
    #[serde(default)]
    pub library: Option<GraphicLibrary>,
}

pub async fn move_view_handler(auth: AuthUser, Json(request): Json<MoveViewRequest>) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    if let Err(error) = ensure_graphic_not_associated(&request.filename) {
        return error;
    }
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match move_library_view(
        std::path::Path::new(&views_dir()),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &request.filename,
        &request.toolset,
        request.library,
    ) {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err(error) => library_error(error),
    }
}

#[derive(Deserialize)]
pub struct ToolsetRequest {
    pub path: String,
    #[serde(default)]
    pub new_path: Option<String>,
    #[serde(default)]
    pub library: GraphicLibrary,
}

pub async fn list_toolsets_handler(
    auth: AuthUser,
    Query(selection): Query<LibrarySelection>,
) -> Response {
    if let Err(error) = require_view_read(&auth) {
        return error;
    }
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match toolsets(std::path::Path::new(&graphics_dir(selection.library))) {
        Ok(paths) => Json(paths).into_response(),
        Err(error) => library_error(error),
    }
}

pub async fn create_toolset_handler(
    auth: AuthUser,
    Json(request): Json<ToolsetRequest>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match create_toolset(
        std::path::Path::new(&graphics_dir(request.library)),
        &request.path,
    ) {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err(error) => library_error(error),
    }
}

pub async fn rename_toolset_handler(
    auth: AuthUser,
    Json(request): Json<ToolsetRequest>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let Some(new_path) = request.new_path else {
        return library_error((
            StatusCode::BAD_REQUEST,
            "Nouveau nom de toolset requis".to_string(),
        ));
    };
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match rename_toolset(
        std::path::Path::new(&graphics_dir(request.library)),
        &request.path,
        &new_path,
    ) {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err(error) => library_error(error),
    }
}

pub async fn delete_toolset_handler(
    auth: AuthUser,
    Json(request): Json<ToolsetRequest>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match delete_toolset(
        std::path::Path::new(&graphics_dir(request.library)),
        &request.path,
    ) {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err(error) => library_error(error),
    }
}

#[derive(Serialize, Deserialize)]
pub struct ViewInfo {
    pub filename: String,
    pub name: String,
    pub title: String,
    pub toolset: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    pub library: GraphicLibrary,
}

/// Liste toutes les vues disponibles
pub async fn list_views_handler(auth: AuthUser) -> Response {
    if let Err(e) = require_view_read(&auth) {
        return e;
    }
    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    // Créer le dossier s'il n'existe pas
    if let Err(e) = fs::create_dir_all(&dir) {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Impossible de créer le dossier des vues: {}", e)
            })),
        )
            .into_response();
    }

    // Lire le contenu du dossier
    let mut entries = Vec::new();
    for library in [GraphicLibrary::Project, GraphicLibrary::Shared] {
        let root = graphics_dir(library);
        let files = match view_files(std::path::Path::new(&root)) {
            Ok(files) => files,
            Err(error) => return library_error(error),
        };
        entries.extend(files.into_iter().map(|path| (library, root.clone(), path)));
    }

    let mut views = Vec::new();
    let mut names = std::collections::HashSet::new();
    for (library, root, path) in entries {
        // Vérifier que c'est un fichier JSON
        if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("json") {
            let filename = path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();

            if !names.insert(filename.to_ascii_lowercase()) {
                return library_error((
                    StatusCode::CONFLICT,
                    format!("Plusieurs vues portent le nom {filename}"),
                ));
            }

            // Lire le fichier pour extraire name et title
            if let Ok(content) = fs::read_to_string(&path) {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
                    let name = json
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&filename)
                        .to_string();

                    let title = json
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or(&name)
                        .to_string();

                    let thumbnail = json
                        .get("thumbnail")
                        .and_then(|value| value.as_str())
                        .filter(|value| valid_thumbnail(value))
                        .map(str::to_string);

                    views.push(ViewInfo {
                        filename,
                        name,
                        title,
                        toolset: relative_toolset(
                            std::path::Path::new(&root),
                            path.parent().unwrap(),
                        ),
                        thumbnail,
                        library,
                    });
                }
            }
        }
    }

    // Trier par titre
    views.sort_by(|a, b| a.title.cmp(&b.title));

    (StatusCode::OK, Json(views)).into_response()
}

/// Récupère le contenu d'une vue
pub async fn get_view_handler(auth: AuthUser, Path(filename): Path<String>) -> Response {
    if let Err(e) = require_view_read(&auth) {
        return e;
    }
    // Sécurité: éviter les attaques de traversée de répertoire
    if filename.contains("..") || filename.contains("/") || filename.contains("\\") {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Nom de fichier invalide"
            })),
        )
            .into_response();
    }

    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let (library, path) = match find_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &filename,
    ) {
        Ok(Some(result)) => result,
        Ok(None) => return library_error((StatusCode::NOT_FOUND, "Vue non trouvée".to_string())),
        Err(error) => return library_error(error),
    };
    let dir = graphics_dir(library);

    if !path.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "Vue non trouvée"
            })),
        )
            .into_response();
    }

    match fs::read_to_string(&path) {
        Ok(content) => match serde_json::from_str::<serde_json::Value>(&content) {
            Ok(mut json) => {
                if let Some(object) = json.as_object_mut() {
                    object.insert("library".to_string(), serde_json::json!(library));
                    object.insert(
                        "toolset".to_string(),
                        serde_json::json!(relative_toolset(
                            std::path::Path::new(&dir),
                            path.parent().unwrap()
                        )),
                    );
                }
                (StatusCode::OK, Json(json)).into_response()
            }
            Err(e) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Fichier JSON invalide: {}", e)
                })),
            )
                .into_response(),
        },
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Impossible de lire le fichier: {}", e)
            })),
        )
            .into_response(),
    }
}

/// Sauvegarde une vue
pub async fn save_view_handler(
    auth: AuthUser,
    Path(filename): Path<String>,
    Json(request): Json<SaveViewRequest>,
) -> Response {
    if let Err(e) = auth.require_builtin("designer.edit_views") {
        return e.into_response();
    }
    if let Err(error) = ensure_graphic_not_associated(&filename) {
        return error;
    }
    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match save_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &filename,
        request,
    ) {
        Ok(result) => (
            if result.success {
                StatusCode::OK
            } else {
                StatusCode::CONFLICT
            },
            Json(result),
        )
            .into_response(),
        Err(error) => library_error(error),
    }
}

pub async fn save_faceplate_symbol_handler(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(mut request): Json<SaveViewRequest>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let definition = match crate::rest::handlers::faceplates::get_faceplate(&id) {
        Ok(Some(definition)) => definition,
        Ok(None) => {
            return library_error((StatusCode::NOT_FOUND, "Faceplate introuvable".to_string()))
        }
        Err(error) => return library_error((StatusCode::INTERNAL_SERVER_ERROR, error)),
    };
    let expected_library = if definition.symbol_library == "shared" {
        GraphicLibrary::Shared
    } else {
        GraphicLibrary::Project
    };
    let content_name = request
        .content
        .get("name")
        .and_then(serde_json::Value::as_str);
    if content_name != Some(definition.symbol_name.as_str())
        || request.library.unwrap_or(GraphicLibrary::Project) != expected_library
    {
        return library_error((
            StatusCode::CONFLICT,
            "Le mode Faceplate ne peut enregistrer que son graphique associé".to_string(),
        ));
    }
    request.library = Some(expected_library);
    request.overwrite = Some(true);
    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match save_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &definition.symbol_name,
        request,
    ) {
        Ok(result) => (
            if result.success {
                StatusCode::OK
            } else {
                StatusCode::CONFLICT
            },
            Json(result),
        )
            .into_response(),
        Err(error) => library_error(error),
    }
}

/// Renomme une vue
pub async fn rename_view_handler(
    auth: AuthUser,
    Path((old_filename, new_filename)): Path<(String, String)>,
) -> Response {
    if let Err(e) = auth.require_builtin("designer.edit_views") {
        return e.into_response();
    }
    if let Err(error) = ensure_graphic_not_associated(&old_filename) {
        return error;
    }
    // Sécurité: éviter les attaques de traversée de répertoire
    if old_filename.contains("..")
        || old_filename.contains("/")
        || old_filename.contains("\\")
        || new_filename.contains("..")
        || new_filename.contains("/")
        || new_filename.contains("\\")
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Nom de fichier invalide"
            })),
        )
            .into_response();
    }

    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let new_filename = match normalized_filename(&new_filename) {
        Ok(name) => name,
        Err(error) => return library_error(error),
    };
    let old_path = match find_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &old_filename,
    ) {
        Ok(Some((_, path))) => path,
        Ok(None) => return library_error((StatusCode::NOT_FOUND, "Vue non trouvée".to_string())),
        Err(error) => return library_error(error),
    };
    let existing = match find_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &new_filename,
    ) {
        Ok(result) => result.map(|(_, path)| path),
        Err(error) => return library_error(error),
    };
    let new_path = old_path.parent().unwrap().join(&new_filename);

    if !old_path.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "Vue non trouvée"
            })),
        )
            .into_response();
    }

    if existing.as_ref().is_some_and(|path| path != &old_path) {
        return (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "Une vue avec ce nom existe déjà"
            })),
        )
            .into_response();
    }

    // Lire le contenu du fichier pour mettre à jour le champ "name"
    let content = match fs::read_to_string(&old_path) {
        Ok(c) => c,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Impossible de lire le fichier: {}", e)
                })),
            )
                .into_response();
        }
    };

    // Parser le JSON pour mettre à jour le nom
    let mut view_data: serde_json::Value = match serde_json::from_str(&content) {
        Ok(v) => v,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({
                    "error": format!("Impossible de parser le JSON: {}", e)
                })),
            )
                .into_response();
        }
    };

    // Extraire le nouveau nom sans l'extension .json
    let new_name = new_filename.trim_end_matches(".json");

    // Mettre à jour le champ "name" dans le JSON
    if let Some(obj) = view_data.as_object_mut() {
        obj.insert(
            "name".to_string(),
            serde_json::Value::String(new_name.to_string()),
        );
    }

    if let Err(error) = write_view_file(&old_path, &view_data) {
        return library_error(error);
    }
    if old_path != new_path {
        if let Err(error) = fs::rename(&old_path, &new_path) {
            return library_error(io_error(error));
        }
    }

    (
        StatusCode::OK,
        Json(serde_json::json!({
            "success": true,
            "message": "Vue renommée avec succès"
        })),
    )
        .into_response()
}

/// Supprime une vue
pub async fn delete_view_handler(auth: AuthUser, Path(filename): Path<String>) -> Response {
    if let Err(e) = auth.require_builtin("designer.edit_views") {
        return e.into_response();
    }
    if let Err(error) = ensure_graphic_not_associated(&filename) {
        return error;
    }
    // Sécurité: éviter les attaques de traversée de répertoire
    if filename.contains("..") || filename.contains("/") || filename.contains("\\") {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Nom de fichier invalide"
            })),
        )
            .into_response();
    }

    let dir = views_dir();
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = match find_library_view(
        std::path::Path::new(&dir),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &filename,
    ) {
        Ok(Some((_, path))) => path,
        Ok(None) => return library_error((StatusCode::NOT_FOUND, "Vue non trouvée".to_string())),
        Err(error) => return library_error(error),
    };

    if !path.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({
                "error": "Vue non trouvée"
            })),
        )
            .into_response();
    }

    match fs::remove_file(&path) {
        Ok(_) => (
            StatusCode::OK,
            Json(serde_json::json!({
                "success": true,
                "message": "Vue supprimée avec succès"
            })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({
                "error": format!("Impossible de supprimer le fichier: {}", e)
            })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;

    fn test_auth(rights: &[&str], must_change_password: bool) -> AuthUser {
        AuthUser {
            username: "toolset_test".to_string(),
            profiles: Vec::new(),
            builtin_rights: rights.iter().map(|right| right.to_string()).collect(),
            custom_rights: Default::default(),
            must_change_password,
            session_id: "toolset_test_session".to_string(),
        }
    }

    #[test]
    fn editor_proposal_creates_faceplate_without_replacing_an_existing_source() {
        let directory = tempfile::tempdir().unwrap();
        let project = directory.path().join("views");
        let shared = directory.path().join("shared");
        let definitions = directory.path().join("faceplates");
        let toolset = project.join("SCADA").join("Electricite");
        fs::create_dir_all(&toolset).unwrap();
        let source = toolset.join("faceplate_disjoncteur_source.json");
        let fixture =
            br#"{"name":"faceplate_disjoncteur_source","width":300,"height":220,"shapes":[]}"#;
        fs::write(&source, fixture).unwrap();
        let mut definition = crate::rest::handlers::faceplates::FaceplateDefinition {
            id: "disjoncteur-unifilaire".into(),
            name: "Disjoncteur".into(),
            template: "Disjoncteur".into(),
            symbol_name: "faceplate_disjoncteur_source".into(),
            symbol_library: "project".into(),
            mappings: vec![],
            state_binding: None,
        };
        create_assistant_faceplate_in(&project, &shared, &definitions, &definition, None).unwrap();
        let persisted = fs::read(definitions.join("disjoncteur-unifilaire.json")).unwrap();
        assert_eq!(
            serde_json::from_slice::<crate::rest::handlers::faceplates::FaceplateDefinition>(
                &persisted
            )
            .unwrap(),
            definition
        );
        assert_eq!(fs::read(&source).unwrap(), fixture);
        assert_eq!(
            create_assistant_faceplate_in(&project, &shared, &definitions, &definition, None)
                .unwrap_err()
                .0,
            crate::editor::service::ErrorKind::Conflict
        );
        definition.symbol_name = "autre_source".into();
        let new_view = serde_json::json!({"name": definition.symbol_name, "width": 300,
            "height": 200, "shapes": []});
        assert_eq!(
            create_assistant_faceplate_in(
                &project,
                &shared,
                &definitions,
                &definition,
                Some(new_view.clone())
            )
            .unwrap_err()
            .0,
            crate::editor::service::ErrorKind::Conflict
        );
        assert!(!project.join("autre_source.json").exists());
        definition.id = "nouveau-faceplate".into();
        create_assistant_faceplate_in(&project, &shared, &definitions, &definition, Some(new_view))
            .unwrap();
        assert!(project.join("autre_source.json").exists());
        assert!(definitions.join("nouveau-faceplate.json").exists());
    }

    #[test]
    fn associated_faceplate_graphic_is_rejected_by_ordinary_mutation_guard() {
        let directory = std::path::Path::new("examples/demo/faceplates");
        let error = ensure_graphic_not_associated_in("FaceplatePump.json", directory).unwrap_err();
        assert_eq!(error.status(), StatusCode::CONFLICT);
        assert!(ensure_graphic_not_associated_in("FaceplateDemo.json", directory).is_ok());
    }

    #[tokio::test]
    async fn all_view_mutations_reject_read_only_users_and_required_password_changes() {
        for must_change_password in [false, true] {
            let rights: &[&str] = if must_change_password {
                &["designer.view", "runtime.view", "designer.edit_views"]
            } else {
                &["designer.view", "runtime.view"]
            };
            let auth = || test_auth(rights, must_change_password);
            let toolset = || {
                Json(ToolsetRequest {
                    path: "../invalid".to_string(),
                    new_path: Some("../invalid".to_string()),
                    library: GraphicLibrary::Shared,
                })
            };
            let responses = [
                create_toolset_handler(auth(), toolset()).await,
                rename_toolset_handler(auth(), toolset()).await,
                delete_toolset_handler(auth(), toolset()).await,
                move_view_handler(
                    auth(),
                    Json(MoveViewRequest {
                        filename: "../invalid".to_string(),
                        toolset: "../invalid".to_string(),
                        library: Some(GraphicLibrary::Shared),
                    }),
                )
                .await,
                save_view_handler(
                    auth(),
                    Path("../invalid".to_string()),
                    Json(save_request(None, true)),
                )
                .await,
                rename_view_handler(
                    auth(),
                    Path(("../invalid".to_string(), "../invalid".to_string())),
                )
                .await,
                delete_view_handler(auth(), Path("../invalid".to_string())).await,
            ];
            for response in responses {
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
            }
        }
    }

    #[tokio::test]
    async fn view_reads_require_a_read_right_and_a_changed_password() {
        assert!(require_view_read(&test_auth(&["designer.view"], false)).is_ok());
        assert!(require_view_read(&test_auth(&["runtime.view"], false)).is_ok());
        for must_change_password in [false, true] {
            let rights: &[&str] = if must_change_password {
                &["designer.view", "runtime.view"]
            } else {
                &[]
            };
            let auth = || test_auth(rights, must_change_password);
            for response in [
                list_toolsets_handler(auth(), Query(LibrarySelection::default())).await,
                list_views_handler(auth()).await,
                get_view_handler(auth(), Path("../invalid".to_string())).await,
            ] {
                assert_eq!(response.status(), StatusCode::FORBIDDEN);
            }
        }
    }

    fn save_request(toolset: Option<&str>, overwrite: bool) -> SaveViewRequest {
        SaveViewRequest {
            content: serde_json::json!({ "name": "ignored", "referencePoint": { "x": 40, "y": 80 }, "shapes": [] }),
            toolset: toolset.map(str::to_string),
            overwrite: Some(overwrite),
            library: None,
        }
    }

    #[test]
    fn shared_graphics_resolve_by_name_and_cannot_duplicate_project_names() {
        let project = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        let mut request = save_request(Some("Pumps"), false);
        request.library = Some(GraphicLibrary::Shared);
        let result = save_library_view(project.path(), shared.path(), "Pump", request).unwrap();
        assert_eq!(result.library, GraphicLibrary::Shared);
        assert_eq!(
            find_library_view(project.path(), shared.path(), "Pump").unwrap(),
            Some((
                GraphicLibrary::Shared,
                shared.path().join("Pumps/Pump.json")
            ))
        );
        let mut duplicate = save_request(None, false);
        duplicate.library = Some(GraphicLibrary::Project);
        assert_eq!(
            save_library_view(project.path(), shared.path(), "Pump", duplicate)
                .err()
                .unwrap()
                .0,
            StatusCode::CONFLICT
        );
        assert!(view_files(project.path()).unwrap().is_empty());
    }

    #[test]
    fn publishing_a_graphic_preserves_content_and_resolves_from_another_project() {
        let project = tempfile::tempdir().unwrap();
        let shared = tempfile::tempdir().unwrap();
        let other_project = tempfile::tempdir().unwrap();
        save_view_file(project.path(), "Pump", save_request(None, false)).unwrap();
        let content = fs::read(project.path().join("Pump.json")).unwrap();
        move_library_view(
            project.path(),
            shared.path(),
            "Pump",
            "",
            Some(GraphicLibrary::Shared),
        )
        .unwrap();
        assert!(!project.path().join("Pump.json").exists());
        assert_eq!(fs::read(shared.path().join("Pump.json")).unwrap(), content);
        assert_eq!(
            find_library_view(other_project.path(), shared.path(), "Pump").unwrap(),
            Some((GraphicLibrary::Shared, shared.path().join("Pump.json")))
        );
        assert_eq!(
            move_library_view(
                project.path(),
                shared.path(),
                "Pump",
                "../escape",
                Some(GraphicLibrary::Shared)
            )
            .unwrap_err()
            .0,
            StatusCode::BAD_REQUEST
        );
        assert_eq!(fs::read(shared.path().join("Pump.json")).unwrap(), content);
    }

    #[test]
    fn thumbnails_are_png_data_uris_bounded_to_256_kib() {
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        png.extend_from_slice(b"preview");
        let valid = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        assert!(valid_thumbnail(&valid));
        assert!(!valid_thumbnail("data:image/svg+xml,<svg></svg>"));
        assert!(!valid_thumbnail("data:image/png;base64,bm90LWEtcG5n"));
        let oversized = format!(
            "data:image/png;base64,{}",
            "A".repeat((MAX_VIEW_THUMBNAIL_BYTES / 3 + 1) * 4)
        );
        assert!(!valid_thumbnail(&oversized));
    }

    #[test]
    fn save_rejects_unsafe_thumbnails_and_persists_bounded_png_previews() {
        let root = tempfile::tempdir().unwrap();
        let mut invalid = save_request(None, false);
        invalid.content["thumbnail"] = serde_json::json!("data:image/svg+xml,<svg></svg>");
        let error = save_view_file(root.path(), "Pump", invalid).err().unwrap();
        assert_eq!(error.0, StatusCode::BAD_REQUEST);
        assert!(view_files(root.path()).unwrap().is_empty());

        let png = [b"\x89PNG\r\n\x1a\n".as_slice(), b"preview"].concat();
        let thumbnail = format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(png)
        );
        let mut request = save_request(None, false);
        request.content["thumbnail"] = serde_json::json!(thumbnail);
        save_view_file(root.path(), "Pump", request).unwrap();
        let path = find_view(root.path(), "Pump").unwrap().unwrap();
        let stored: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(stored["thumbnail"], thumbnail);
    }

    #[test]
    fn toolsets_are_physical_nested_folders_and_can_be_renamed() {
        let root = tempfile::tempdir().unwrap();
        create_toolset(root.path(), "Process/Pumps/Primary").unwrap();
        assert_eq!(
            toolsets(root.path()).unwrap(),
            vec!["Process", "Process/Pumps", "Process/Pumps/Primary"]
        );
        save_view_file(
            root.path(),
            "Pump",
            save_request(Some("Process/Pumps/Primary"), false),
        )
        .unwrap();
        rename_toolset(root.path(), "Process/Pumps", "Process/Equipment").unwrap();
        assert_eq!(
            find_view(root.path(), "Pump").unwrap(),
            Some(root.path().join("Process/Equipment/Primary/Pump.json"))
        );
        assert_eq!(
            delete_toolset(root.path(), "Process/Equipment")
                .unwrap_err()
                .0,
            StatusCode::CONFLICT
        );
        fs::remove_file(root.path().join("Process/Equipment/Primary/Pump.json")).unwrap();
        delete_toolset(root.path(), "Process/Equipment/Primary").unwrap();
        delete_toolset(root.path(), "Process/Equipment").unwrap();
    }

    #[test]
    fn moving_a_view_preserves_its_name_reference_point_and_global_uniqueness() {
        let root = tempfile::tempdir().unwrap();
        save_view_file(
            root.path(),
            "Pump",
            save_request(Some("Process/Pumps"), false),
        )
        .unwrap();
        let result = save_view_file(
            root.path(),
            "Pump",
            save_request(Some("Library/Symbols"), true),
        )
        .unwrap();
        assert!(result.success && result.exists);
        assert_eq!(result.toolset, "Library/Symbols");
        assert_eq!(view_files(root.path()).unwrap().len(), 1);
        assert!(!root.path().join("Process/Pumps/Pump.json").exists());
        let path = find_view(root.path(), "Pump").unwrap().unwrap();
        let document: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(document["name"], "Pump");
        assert_eq!(
            document["referencePoint"],
            serde_json::json!({ "x": 40, "y": 80 })
        );
        assert!(document.get("toolset").is_none());
        let legacy_save = save_view_file(root.path(), "Pump", save_request(None, true)).unwrap();
        assert_eq!(legacy_save.toolset, "Library/Symbols");
    }

    #[test]
    fn a_duplicate_creation_does_not_overwrite_or_move_the_existing_view() {
        let root = tempfile::tempdir().unwrap();
        save_view_file(
            root.path(),
            "Pump",
            save_request(Some("Process/Pumps"), false),
        )
        .unwrap();
        let path = root.path().join("Process/Pumps/Pump.json");
        let before = fs::read(&path).unwrap();
        let result =
            save_view_file(root.path(), "pump", save_request(Some("Other"), false)).unwrap();
        assert!(!result.success && result.exists);
        assert_eq!(fs::read(path).unwrap(), before);
        assert!(!root.path().join("Other").exists());
    }

    #[test]
    fn traversal_absolute_paths_and_windows_reserved_names_are_rejected() {
        let root = tempfile::tempdir().unwrap();
        for name in [
            "../outside",
            "/absolute",
            "C:/outside",
            "Process/../outside",
            "Process//Pumps",
            "Process\\Pumps",
            "CON",
            "Pumps.",
            "Pumps ",
            "Pumps/NUL.json",
        ] {
            assert_eq!(
                toolset_path(root.path(), name).unwrap_err().0,
                StatusCode::BAD_REQUEST,
                "{name}"
            );
        }
        for filename in ["../Pump", "C:Pump", "CON.json", "", ".json"] {
            assert_eq!(
                normalized_filename(filename).unwrap_err().0,
                StatusCode::BAD_REQUEST,
                "{filename}"
            );
        }
        assert_eq!(
            delete_toolset(root.path(), "").unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
        create_toolset(root.path(), "Pumps").unwrap();
        assert_eq!(
            rename_toolset(root.path(), "Pumps", "Pumps/Inside")
                .unwrap_err()
                .0,
            StatusCode::BAD_REQUEST
        );
        assert!(!root.path().join("Pumps/Inside").exists());
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_cannot_escape_the_view_library() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("Pump.json"), "{}").unwrap();
        std::os::unix::fs::symlink(outside.path(), root.path().join("Linked")).unwrap();
        assert!(view_files(root.path()).unwrap().is_empty());
        assert_eq!(
            toolset_path(root.path(), "Linked").unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn nested_view_is_resolved_by_name_without_its_toolset_path() {
        let root = tempfile::tempdir().unwrap();
        let toolset = root.path().join("Process/Pumps/Primary");
        fs::create_dir_all(&toolset).unwrap();
        let path = toolset.join("Pump.json");
        fs::write(&path, "{}").unwrap();
        assert_eq!(find_view(root.path(), "Pump").unwrap(), Some(path.clone()));
        assert_eq!(
            find_view(root.path(), "Pump.json").unwrap(),
            Some(path.clone())
        );
        assert_eq!(find_view(root.path(), "pump").unwrap(), Some(path));
        assert_eq!(find_view(root.path(), "Missing").unwrap(), None);
    }

    #[test]
    fn duplicate_names_are_rejected_across_toolsets() {
        let root = tempfile::tempdir().unwrap();
        fs::create_dir(root.path().join("Pumps")).unwrap();
        fs::write(root.path().join("Pump.json"), "{}").unwrap();
        fs::write(root.path().join("Pumps/pump.json"), "{}").unwrap();
        assert_eq!(
            find_view(root.path(), "Pump").unwrap_err().0,
            StatusCode::CONFLICT
        );
    }

    #[test]
    fn missing_library_is_empty() {
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            find_view(&root.path().join("missing"), "Pump").unwrap(),
            None
        );
    }

    #[test]
    fn moving_an_existing_view_preserves_its_exact_file_content() {
        let root = tempfile::tempdir().unwrap();
        create_toolset(root.path(), "Process/Pumps").unwrap();
        let original = b"{\"name\":\"Pump\",\"referencePoint\":{\"x\":40,\"y\":80},\"shapes\":[]}";
        fs::write(root.path().join("Pump.json"), original).unwrap();
        move_view_file(root.path(), "Pump.json", "Process/Pumps").unwrap();
        let path = find_view(root.path(), "Pump").unwrap().unwrap();
        assert_eq!(fs::read(&path).unwrap(), original);
        assert!(!root.path().join("Pump.json").exists());
        move_view_file(root.path(), "Pump", "").unwrap();
        assert_eq!(fs::read(root.path().join("Pump.json")).unwrap(), original);
        assert_eq!(view_files(root.path()).unwrap().len(), 1);
    }

    #[test]
    fn moving_to_a_missing_or_invalid_toolset_keeps_the_source() {
        let root = tempfile::tempdir().unwrap();
        fs::write(root.path().join("Pump.json"), "{}").unwrap();
        assert_eq!(
            move_view_file(root.path(), "Pump", "Missing")
                .unwrap_err()
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            move_view_file(root.path(), "Pump", "../outside")
                .unwrap_err()
                .0,
            StatusCode::BAD_REQUEST
        );
        assert!(root.path().join("Pump.json").exists());
    }
}
