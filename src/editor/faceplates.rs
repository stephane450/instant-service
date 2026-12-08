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

//! Définit et valide les faceplates, puis lit et enregistre leurs définitions dans la bibliothèque du projet.

use super::service::{ErrorKind, ServiceError};
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use crate::lock::Mutex;

pub(crate) static FACEPLATE_LIBRARY_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceplateDefinition {
    pub id: String,
    pub name: String,
    pub template: String,
    pub symbol_name: String,
    #[serde(default = "project_library")]
    pub symbol_library: String,
    #[serde(default)]
    pub mappings: Vec<FaceplateMapping>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_binding: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceplateMapping {
    pub template_field: String,
    pub shape_id: String,
    pub property: String,
}

fn project_library() -> String {
    "project".to_string()
}

pub(crate) fn faceplates_dir() -> PathBuf {
    crate::config_paths::adapt_relative_path_str("project/faceplates").into()
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 100
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

pub(crate) fn validate_definition(
    id: &str,
    definition: &FaceplateDefinition,
) -> Result<(), String> {
    if !valid_id(id) || definition.id != id {
        return Err("Identifiant de faceplate invalide".to_string());
    }
    if definition.name.trim().is_empty()
        || definition.template.trim().is_empty()
        || definition.symbol_name.trim().is_empty()
    {
        return Err("Le nom, le template et le symbole sont obligatoires".to_string());
    }
    if !matches!(definition.symbol_library.as_str(), "project" | "shared") {
        return Err("Bibliothèque de symbole invalide".to_string());
    }
    let mut targets = std::collections::HashSet::new();
    for mapping in &definition.mappings {
        if mapping.template_field.trim().is_empty()
            || mapping.shape_id.trim().is_empty()
            || mapping.property.trim().is_empty()
        {
            return Err(
                "Chaque mapping doit préciser un champ, une forme et une propriété".to_string(),
            );
        }
        if !targets.insert((&mapping.shape_id, &mapping.property)) {
            return Err("Une propriété ne peut être mappée qu'une seule fois".to_string());
        }
    }
    Ok(())
}

pub(crate) fn read_faceplates() -> Result<Vec<FaceplateDefinition>, String> {
    read_faceplates_from(&faceplates_dir())
}

pub(crate) fn read_faceplates_from(
    directory: &std::path::Path,
) -> Result<Vec<FaceplateDefinition>, String> {
    fs::create_dir_all(directory).map_err(|error| error.to_string())?;
    let mut definitions = Vec::new();
    for entry in fs::read_dir(directory).map_err(|error| error.to_string())? {
        let entry = entry.map_err(|error| error.to_string())?;
        let file_type = entry.file_type().map_err(|error| error.to_string())?;
        if !file_type.is_file()
            || entry.path().extension().and_then(|ext| ext.to_str()) != Some("json")
        {
            continue;
        }
        let content = fs::read_to_string(entry.path()).map_err(|error| error.to_string())?;
        let definition: FaceplateDefinition =
            serde_json::from_str(&content).map_err(|error| error.to_string())?;
        validate_definition(&definition.id, &definition)?;
        definitions.push(definition);
    }
    definitions.sort_by(|left, right| left.name.cmp(&right.name));
    Ok(definitions)
}

pub(crate) fn save_faceplate(
    id: &str,
    definition: &FaceplateDefinition,
    expected: Option<&FaceplateDefinition>,
) -> Result<(), ServiceError> {
    validate_definition(id, definition).map_err(|error| (ErrorKind::BadRequest, error))?;
    let _guard = FACEPLATE_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let definitions = read_faceplates().map_err(|error| (ErrorKind::Internal, error))?;
    if let Some(expected) = expected {
        if definitions.iter().find(|existing| existing.id == id) != Some(expected) {
            return Err((
                ErrorKind::Conflict,
                "Le faceplate a changé depuis la revue.".into(),
            ));
        }
    }
    if definitions.iter().any(|existing| {
        existing.id != id
            && existing.symbol_name == definition.symbol_name
            && existing.symbol_library == definition.symbol_library
    }) {
        return Err((
            ErrorKind::Conflict,
            "Ce graphique est déjà associé à un faceplate".into(),
        ));
    }
    let path = faceplates_dir().join(format!("{id}.json"));
    if let Ok(metadata) = fs::symlink_metadata(&path) {
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err((
                ErrorKind::BadRequest,
                "Fichier de faceplate invalide".into(),
            ));
        }
    }
    let content = serde_json::to_value(definition)
        .map_err(|error| (ErrorKind::BadRequest, error.to_string()))?;
    super::graphics::write_view_file(&path, &content)
}

pub(crate) fn get_faceplate(id: &str) -> Result<Option<FaceplateDefinition>, String> {
    if !valid_id(id) {
        return Ok(None);
    }
    Ok(read_faceplates()?
        .into_iter()
        .find(|definition| definition.id == id))
}

/// Crée une définition unique et retire le fichier si son écriture échoue.
pub(crate) fn create_faceplate_in(
    directory: &std::path::Path,
    definition: &FaceplateDefinition,
) -> Result<(), ServiceError> {
    let io_error = |error: std::io::Error| (ErrorKind::Internal, error.to_string());
    validate_definition(&definition.id, definition)
        .map_err(|error| (ErrorKind::BadRequest, error))?;
    let _guard = FACEPLATE_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let definitions =
        read_faceplates_from(directory).map_err(|error| (ErrorKind::Internal, error))?;
    if definitions.iter().any(|existing| {
        existing.id == definition.id
            || (existing.symbol_library == definition.symbol_library
                && existing
                    .symbol_name
                    .eq_ignore_ascii_case(&definition.symbol_name))
    }) {
        return Err((
            ErrorKind::Conflict,
            "Ce graphique ou cet identifiant est deja associe a un faceplate.".into(),
        ));
    }
    let path = directory.join(format!("{}.json", definition.id));
    let content = serde_json::to_vec_pretty(definition)
        .map_err(|error| (ErrorKind::BadRequest, error.to_string()))?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                (
                    ErrorKind::Conflict,
                    "Cet identifiant de faceplate est deja utilise.".into(),
                )
            } else {
                io_error(error)
            }
        })?;
    use std::io::Write;
    if let Err(error) = file.write_all(&content) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(io_error(error));
    }
    Ok(())
}
