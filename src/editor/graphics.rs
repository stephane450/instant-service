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

//! Résout et enregistre les graphiques des bibliothèques du projet et de l’espace partagé.
//! Rétablit le graphique précédent si l’écriture de sa définition de faceplate échoue.

use super::{
    faceplates,
    service::{ErrorKind, ServiceError},
};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::PathBuf};
use crate::lock::Mutex;
use walkdir::WalkDir;

pub(crate) static VIEW_LIBRARY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GraphicLibrary {
    #[default]
    Project,
    Shared,
}

pub(crate) fn views_dir() -> String {
    crate::config_paths::adapt_relative_path_str("project/views")
}

pub(crate) fn graphics_dir(library: GraphicLibrary) -> String {
    match library {
        GraphicLibrary::Project => views_dir(),
        GraphicLibrary::Shared => crate::config_paths::adapt_relative_path_str("lib/graphics"),
    }
}

pub(crate) fn read_faceplate_source(
    definition: &faceplates::FaceplateDefinition,
) -> Result<serde_json::Value, ServiceError> {
    let library = if definition.symbol_library == "shared" {
        GraphicLibrary::Shared
    } else {
        GraphicLibrary::Project
    };
    let root = graphics_dir(library);
    let root = std::path::Path::new(&root);
    let filename = normalized_filename(&definition.symbol_name)?;
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let path = find_view(root, &filename)?
        .ok_or_else(|| (ErrorKind::NotFound, "Graphique source introuvable.".into()))?;
    let mut view: serde_json::Value = serde_json::from_slice(&fs::read(&path).map_err(io_error)?)
        .map_err(|error| (ErrorKind::Invalid, error.to_string()))?;
    let object = view
        .as_object_mut()
        .ok_or_else(|| (ErrorKind::Invalid, "Graphique source invalide.".into()))?;
    object.insert("library".into(), serde_json::json!(library));
    object.insert(
        "toolset".into(),
        serde_json::json!(relative_toolset(root, path.parent().unwrap())),
    );
    Ok(view)
}

pub(crate) fn find_library_view(
    project: &std::path::Path,
    shared: &std::path::Path,
    filename: &str,
) -> Result<Option<(GraphicLibrary, PathBuf)>, ServiceError> {
    let project_view = find_view(project, filename)?;
    let shared_view = find_view(shared, filename)?;
    match (project_view, shared_view) {
        (Some(_), Some(_)) => Err((
            ErrorKind::Conflict,
            format!("Le nom {filename} existe dans le projet et la bibliothèque partagée"),
        )),
        (Some(path), None) => Ok(Some((GraphicLibrary::Project, path))),
        (None, Some(path)) => Ok(Some((GraphicLibrary::Shared, path))),
        (None, None) => Ok(None),
    }
}

pub(crate) fn view_files(root: &std::path::Path) -> Result<Vec<PathBuf>, ServiceError> {
    if !root.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry.map_err(|error| (ErrorKind::Internal, error.to_string()))?;
        if entry.file_type().is_file()
            && entry.path().extension().and_then(|value| value.to_str()) == Some("json")
        {
            files.push(entry.into_path());
        }
    }
    Ok(files)
}

pub(crate) fn find_view(
    root: &std::path::Path,
    filename: &str,
) -> Result<Option<PathBuf>, ServiceError> {
    let filename = if filename.ends_with(".json") {
        filename.to_string()
    } else {
        format!("{filename}.json")
    };
    let mut found = None;
    for path in view_files(root)? {
        if path
            .file_name()
            .and_then(|value| value.to_str())
            .is_some_and(|name| name.eq_ignore_ascii_case(&filename))
        {
            if found.is_some() {
                return Err((
                    ErrorKind::Conflict,
                    format!("Plusieurs vues portent le nom {filename}"),
                ));
            }
            found = Some(path);
        }
    }
    Ok(found)
}

pub(crate) fn valid_component(value: &str) -> bool {
    let base = value.split('.').next().unwrap_or("").to_ascii_uppercase();
    !value.is_empty()
        && value != "."
        && !value.contains("..")
        && !value.ends_with(['.', ' '])
        && !value
            .chars()
            .any(|character| character.is_control() || "<>:\"/\\|?*".contains(character))
        && !matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && matches!(base.as_bytes()[3], b'1'..=b'9'))
}

pub(crate) fn normalized_filename(filename: &str) -> Result<String, ServiceError> {
    if !valid_component(filename) {
        return Err((ErrorKind::BadRequest, "Nom de vue invalide".to_string()));
    }
    let name = filename.strip_suffix(".json").unwrap_or(filename);
    if name.is_empty() {
        return Err((ErrorKind::BadRequest, "Nom de vue vide".to_string()));
    }
    Ok(format!("{name}.json"))
}

pub(crate) fn relative_toolset(root: &std::path::Path, folder: &std::path::Path) -> String {
    folder
        .strip_prefix(root)
        .unwrap_or(folder)
        .to_string_lossy()
        .replace('\\', "/")
}

pub(crate) fn update_reviewed_faceplate_source(
    id: &str,
    definition: &faceplates::FaceplateDefinition,
    expected: &faceplates::FaceplateDefinition,
    expected_view: Option<&serde_json::Value>,
    mut view: serde_json::Value,
) -> Result<(), ServiceError> {
    let filename = normalized_filename(&expected.symbol_name)?;
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = views_dir();
    let shared = graphics_dir(GraphicLibrary::Shared);
    let (library, path) = find_library_view(
        std::path::Path::new(&project),
        std::path::Path::new(&shared),
        &filename,
    )?
    .ok_or_else(|| (ErrorKind::NotFound, "Graphique source introuvable.".into()))?;
    if serde_json::json!(library) != expected.symbol_library.as_str()
        || view["name"] != expected.symbol_name.as_str()
    {
        return Err((
            ErrorKind::Conflict,
            "Le graphique ne correspond pas au faceplate.".into(),
        ));
    }
    let previous: serde_json::Value = serde_json::from_slice(&fs::read(&path).map_err(io_error)?)
        .map_err(|error| (ErrorKind::Internal, error.to_string()))?;
    let toolset = serde_json::json!(relative_toolset(
        std::path::Path::new(&graphics_dir(library)),
        path.parent().unwrap(),
    ));
    let library = serde_json::json!(library);
    if let Some(expected_view) = expected_view {
        let mut actual = previous.clone();
        let object = actual
            .as_object_mut()
            .ok_or_else(|| (ErrorKind::Conflict, "Graphique source invalide.".into()))?;
        object.insert("library".into(), library.clone());
        object.insert("toolset".into(), toolset.clone());
        if &actual != expected_view {
            return Err((
                ErrorKind::Conflict,
                "Le graphique source a changé depuis la revue.".into(),
            ));
        }
    }
    view["library"] = library;
    view["toolset"] = toolset;
    if let Some(thumbnail) = previous.get("thumbnail") {
        view["thumbnail"] = thumbnail.clone();
    }
    write_view_file(&path, &view)?;
    if let Err(error) = faceplates::save_faceplate(id, definition, Some(expected)) {
        write_view_file(&path, &previous)?;
        return Err(error);
    }
    Ok(())
}

pub(crate) fn write_view_file(
    path: &std::path::Path,
    content: &serde_json::Value,
) -> Result<(), ServiceError> {
    let data = serde_json::to_vec_pretty(content)
        .map_err(|error| (ErrorKind::BadRequest, error.to_string()))?;
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)
        .map_err(io_error)?;
    let result = file.write_all(&data).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = result.and_then(|()| fs::rename(&temporary, path)) {
        let _ = fs::remove_file(&temporary);
        return Err(io_error(error));
    }
    Ok(())
}

fn io_error(error: std::io::Error) -> ServiceError {
    (ErrorKind::Internal, error.to_string())
}

pub(crate) const MAX_VIEW_THUMBNAIL_BYTES: usize = 256 * 1024;

#[derive(Serialize, Deserialize)]
pub struct SaveViewRequest {
    pub content: serde_json::Value,
    #[serde(default)]
    pub toolset: Option<String>,
    #[serde(default)]
    pub overwrite: Option<bool>,
    #[serde(default)]
    pub library: Option<GraphicLibrary>,
}

#[derive(Serialize, Deserialize)]
pub struct SaveViewResponse {
    pub success: bool,
    pub exists: bool,
    pub message: String,
    pub toolset: String,
    pub library: GraphicLibrary,
}

/// Lit un graphique du projet à partir de son nom dans la bibliothèque.
pub(crate) fn read_project_view_by_name(
    name: &str,
) -> Result<Option<serde_json::Value>, ServiceError> {
    let filename = normalized_filename(name)?;
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    find_view(std::path::Path::new(&views_dir()), &filename)?
        .map(|path| {
            let content = fs::read(path).map_err(io_error)?;
            serde_json::from_slice(&content)
                .map_err(|error| (ErrorKind::BadRequest, error.to_string()))
        })
        .transpose()
}

/// Crée un faceplate dans le projet courant, avec un graphique existant ou fourni.
pub(crate) fn create_assistant_faceplate(
    definition: &faceplates::FaceplateDefinition,
    source: Option<serde_json::Value>,
) -> Result<(), ServiceError> {
    create_assistant_faceplate_in(
        std::path::Path::new(&views_dir()),
        std::path::Path::new(&graphics_dir(GraphicLibrary::Shared)),
        &faceplates::faceplates_dir(),
        definition,
        source,
    )
}

/// Vérifie la source et crée le faceplate sous le verrou de la bibliothèque.
/// Si la définition est refusée, retire le graphique créé pour cette opération.
pub(crate) fn create_assistant_faceplate_in(
    project: &std::path::Path,
    shared: &std::path::Path,
    definitions: &std::path::Path,
    definition: &faceplates::FaceplateDefinition,
    source: Option<serde_json::Value>,
) -> Result<(), ServiceError> {
    use super::faceplates::{create_faceplate_in, validate_definition};
    validate_definition(&definition.id, definition)
        .map_err(|error| (ErrorKind::BadRequest, error))?;
    if definition.symbol_library != "project" {
        return Err((
            ErrorKind::BadRequest,
            "Le graphique doit appartenir au projet.".into(),
        ));
    }
    let filename = normalized_filename(&definition.symbol_name)?;
    let _guard = VIEW_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let existing = find_library_view(project, shared, &filename)?;
    let created_path = match (source, existing) {
        (None, Some((GraphicLibrary::Project, path))) => {
            let content: serde_json::Value =
                serde_json::from_slice(&fs::read(path).map_err(io_error)?)
                    .map_err(|error| (ErrorKind::BadRequest, error.to_string()))?;
            if content["name"].as_str() != Some(definition.symbol_name.as_str()) {
                return Err((
                    ErrorKind::BadRequest,
                    "Le nom du graphique source ne correspond pas.".into(),
                ));
            }
            None
        }
        (None, _) => {
            return Err((
                ErrorKind::NotFound,
                "Graphique source du projet introuvable.".into(),
            ))
        }
        (Some(_), Some(_)) => {
            return Err((
                ErrorKind::Conflict,
                "Un graphique de ce nom existe deja.".into(),
            ))
        }
        (Some(content), None) => {
            if content["name"].as_str() != Some(definition.symbol_name.as_str()) {
                return Err((
                    ErrorKind::BadRequest,
                    "Le nom du graphique source ne correspond pas.".into(),
                ));
            }
            let result = save_library_view(
                project,
                shared,
                &filename,
                SaveViewRequest {
                    content,
                    toolset: Some(String::new()),
                    overwrite: Some(false),
                    library: Some(GraphicLibrary::Project),
                },
            )?;
            if !result.success {
                return Err((ErrorKind::Conflict, result.message));
            }
            Some(project.join(filename))
        }
    };
    if let Err(error) = create_faceplate_in(definitions, definition) {
        if let Some(path) = created_path {
            fs::remove_file(path).map_err(io_error)?;
        }
        return Err(error);
    }
    Ok(())
}

/// Enregistre une vue dans sa bibliothèque en vérifiant les collisions de noms.
pub(crate) fn save_library_view(
    project: &std::path::Path,
    shared: &std::path::Path,
    filename: &str,
    request: SaveViewRequest,
) -> Result<SaveViewResponse, ServiceError> {
    let filename = normalized_filename(filename)?;
    let existing = find_library_view(project, shared, &filename)?;
    let library = request.library.unwrap_or(
        existing
            .as_ref()
            .map(|(library, _)| *library)
            .unwrap_or_default(),
    );
    if existing
        .as_ref()
        .is_some_and(|(source, _)| *source != library)
    {
        return Err((
            ErrorKind::Conflict,
            "Ce nom est déjà utilisé dans une autre bibliothèque. Déplacez le graphique existant."
                .to_string(),
        ));
    }
    let mut result = save_view_file(
        if library == GraphicLibrary::Shared {
            shared
        } else {
            project
        },
        &filename,
        request,
    )?;
    result.library = library;
    Ok(result)
}

/// Valide et enregistre le contenu dans le dossier du toolset choisi.
pub(crate) fn save_view_file(
    root: &std::path::Path,
    filename: &str,
    request: SaveViewRequest,
) -> Result<SaveViewResponse, ServiceError> {
    let filename = normalized_filename(filename)?;
    fs::create_dir_all(root).map_err(io_error)?;
    let existing = find_view(root, &filename)?;
    let current_toolset = existing
        .as_ref()
        .map(|path| relative_toolset(root, path.parent().unwrap()))
        .unwrap_or_default();
    let toolset = request.toolset.unwrap_or(current_toolset);
    let folder = toolset_path(root, &toolset)?;
    if existing.is_some() && !request.overwrite.unwrap_or(true) {
        return Ok(SaveViewResponse {
            success: false,
            exists: true,
            message: "Une vue avec ce nom existe déjà".to_string(),
            toolset,
            library: GraphicLibrary::Project,
        });
    }
    let actual_filename = existing
        .as_ref()
        .and_then(|path| path.file_name())
        .and_then(|value| value.to_str())
        .unwrap_or(&filename);
    let target = folder.join(actual_filename);
    if let Ok(metadata) = fs::symlink_metadata(&target) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err((
                ErrorKind::BadRequest,
                "Destination de vue invalide".to_string(),
            ));
        }
    }
    let mut content = request.content;
    let object = content.as_object_mut().ok_or((
        ErrorKind::BadRequest,
        "Le contenu doit être un objet JSON".to_string(),
    ))?;
    match object.get("thumbnail") {
        None | Some(serde_json::Value::Null) => {
            object.remove("thumbnail");
        }
        Some(serde_json::Value::String(value)) if valid_thumbnail(value) => {}
        Some(_) => {
            return Err((
                ErrorKind::BadRequest,
                "Miniature invalide ou supérieure à 256 Kio".to_string(),
            ))
        }
    }
    object.insert(
        "name".to_string(),
        serde_json::json!(actual_filename.trim_end_matches(".json")),
    );
    object.remove("toolset");
    object.remove("library");
    fs::create_dir_all(&folder).map_err(io_error)?;
    let source = existing.as_deref().unwrap_or(&target);
    write_view_file(source, &content)?;
    if source != target {
        fs::rename(source, &target).map_err(io_error)?;
    }
    Ok(SaveViewResponse {
        success: true,
        exists: existing.is_some(),
        message: "Vue enregistrée avec succès".to_string(),
        toolset,
        library: GraphicLibrary::Project,
    })
}

/// Résout le chemin du toolset en vérifiant chaque composant et les liens symboliques.
pub(crate) fn toolset_path(root: &std::path::Path, toolset: &str) -> Result<PathBuf, ServiceError> {
    let mut path = root.to_path_buf();
    if !toolset.is_empty() {
        for component in toolset.split('/') {
            if !valid_component(component) {
                return Err((
                    ErrorKind::BadRequest,
                    "Chemin de toolset invalide".to_string(),
                ));
            }
            path.push(component);
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_symlink() || !metadata.is_dir() => {
                    return Err((
                        ErrorKind::BadRequest,
                        "Le toolset doit être un dossier sans lien symbolique".to_string(),
                    ));
                }
                Ok(_) => {
                    if !fs::canonicalize(&path)
                        .map_err(io_error)?
                        .starts_with(fs::canonicalize(root).map_err(io_error)?)
                    {
                        return Err((
                            ErrorKind::BadRequest,
                            "Toolset hors de la bibliothèque".to_string(),
                        ));
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(io_error(error)),
            }
        }
    }
    Ok(path)
}

/// Vérifie le format PNG et la taille maximale des miniatures.
pub(crate) fn valid_thumbnail(value: &str) -> bool {
    let Some(encoded) = value.strip_prefix("data:image/png;base64,") else {
        return false;
    };
    if encoded.len() > MAX_VIEW_THUMBNAIL_BYTES.div_ceil(3) * 4 {
        return false;
    }
    let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(encoded) else {
        return false;
    };
    bytes.len() <= MAX_VIEW_THUMBNAIL_BYTES && bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}
