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

//! Expose la bibliothèque de faceplates et ses opérations de lecture, modification et suppression via HTTP.

use axum::extract::{Json, Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;

use super::editor_service_error;
#[cfg(test)]
use crate::editor::faceplates::{create_faceplate_in, FaceplateMapping};
pub(crate) use crate::editor::faceplates::{
    faceplates_dir, get_faceplate, validate_definition, FaceplateDefinition,
};
use crate::editor::faceplates::{
    read_faceplates, read_faceplates_from, valid_id, FACEPLATE_LIBRARY_LOCK,
};
use crate::rest::auth_guard::AuthUser;

fn library_error(status: StatusCode, error: impl Into<String>) -> Response {
    (status, Json(serde_json::json!({ "error": error.into() }))).into_response()
}

fn require_faceplate_read(auth: &AuthUser) -> Result<(), Response> {
    auth.require_password_changed()
        .map_err(IntoResponse::into_response)?;
    if auth.has_builtin("designer.view") || auth.has_builtin("runtime.view") {
        Ok(())
    } else {
        Err(library_error(
            StatusCode::FORBIDDEN,
            "Droit manquant: 'designer.view' ou 'runtime.view'",
        ))
    }
}

pub async fn list_faceplates_handler(auth: AuthUser) -> Response {
    if let Err(error) = require_faceplate_read(&auth) {
        return error;
    }
    let _guard = FACEPLATE_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match read_faceplates() {
        Ok(definitions) => Json(definitions).into_response(),
        Err(error) => library_error(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
pub enum SaveFaceplateRequest {
    Reviewed {
        definition: FaceplateDefinition,
        expected: FaceplateDefinition,
        view: Option<serde_json::Value>,
        #[serde(rename = "expectedView")]
        expected_view: Option<serde_json::Value>,
    },
    Definition(FaceplateDefinition),
}

pub async fn save_faceplate_handler(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(request): Json<SaveFaceplateRequest>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let result = match request {
        SaveFaceplateRequest::Reviewed {
            definition,
            expected,
            view,
            expected_view,
        } => {
            if definition.template != expected.template
                || definition.symbol_name != expected.symbol_name
                || definition.symbol_library != expected.symbol_library
            {
                Err((
                    StatusCode::BAD_REQUEST,
                    "La source et le template doivent être préservés.".into(),
                ))
            } else {
                match view {
                    Some(view) => crate::editor::graphics::update_reviewed_faceplate_source(
                        &id,
                        &definition,
                        &expected,
                        expected_view.as_ref(),
                        view,
                    )
                    .map_err(editor_service_error),
                    None => save_faceplate(&id, &definition, Some(&expected)),
                }
            }
        }
        SaveFaceplateRequest::Definition(definition) => save_faceplate(&id, &definition, None),
    };
    match result {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err((status, error)) => library_error(status, error),
    }
}

fn save_faceplate(
    id: &str,
    definition: &FaceplateDefinition,
    expected: Option<&FaceplateDefinition>,
) -> Result<(), (StatusCode, String)> {
    crate::editor::faceplates::save_faceplate(id, definition, expected)
        .map_err(editor_service_error)
}

#[derive(Default, Deserialize)]
pub struct DeleteFaceplateOptions {
    #[serde(default)]
    delete_source: bool,
}

pub async fn delete_faceplate_handler(
    auth: AuthUser,
    Path(id): Path<String>,
    Query(options): Query<DeleteFaceplateOptions>,
) -> Response {
    if let Err(error) = auth.require_builtin("designer.edit_views") {
        return error.into_response();
    }
    let result = if options.delete_source {
        super::views::delete_faceplate_with_source(&id)
    } else {
        delete_faceplate_record(&faceplates_dir(), &id, |_| Ok(None))
    };
    match result {
        Ok(()) => Json(serde_json::json!({ "success": true })).into_response(),
        Err((status, error)) => library_error(status, error),
    }
}

pub(crate) fn delete_faceplate_record(
    directory: &std::path::Path,
    id: &str,
    source_path: impl FnOnce(&FaceplateDefinition) -> Result<Option<PathBuf>, (StatusCode, String)>,
) -> Result<(), (StatusCode, String)> {
    if !valid_id(id) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Identifiant de faceplate invalide".into(),
        ));
    }
    let _guard = FACEPLATE_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let io_error = |error: std::io::Error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string());
    let definition_path = directory.join(format!("{id}.json"));
    let definitions = read_faceplates_from(directory)
        .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    let definition = definitions
        .iter()
        .find(|definition| definition.id == id)
        .ok_or((StatusCode::NOT_FOUND, "Faceplate introuvable".into()))?;
    let source = source_path(definition)?;
    if let Some(source) = &source {
        if definitions.iter().any(|other| {
            other.id != id
                && other.symbol_library == definition.symbol_library
                && other
                    .symbol_name
                    .eq_ignore_ascii_case(&definition.symbol_name)
        }) {
            return Err((
                StatusCode::CONFLICT,
                "Ce graphique est utilise par un autre faceplate.".into(),
            ));
        }
        let temporary = source.with_file_name(format!(".faceplate-{}.tmp", uuid::Uuid::new_v4()));
        fs::rename(source, &temporary).map_err(io_error)?;
        if let Err(error) = fs::remove_file(&definition_path) {
            fs::rename(temporary, source).map_err(io_error)?;
            return Err(io_error(error));
        }
        if let Err(error) = fs::remove_file(temporary) {
            eprintln!("Nettoyage du graphique de faceplate differe : {error}");
        }
    } else {
        fs::remove_file(definition_path).map_err(io_error)?;
    }
    Ok(())
}

pub(crate) fn is_symbol_associated(symbol_name: &str, library: &str) -> Result<bool, String> {
    Ok(read_faceplates()?.iter().any(|definition| {
        definition.symbol_name == symbol_name && definition.symbol_library == library
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> FaceplateDefinition {
        FaceplateDefinition {
            state_binding: None,
            id: "pump-compact".to_string(),
            name: "Pompe compacte".to_string(),
            template: "Pump".to_string(),
            symbol_name: "pump-symbol".to_string(),
            symbol_library: "project".to_string(),
            mappings: vec![FaceplateMapping {
                template_field: "running".to_string(),
                shape_id: "lamp".to_string(),
                property: "fill".to_string(),
            }],
        }
    }

    #[test]
    fn editor_proposal_faceplate_dissociation_keeps_source_and_deletion_removes_it() {
        let directory = tempfile::tempdir().unwrap();
        let definitions = directory.path().join("faceplates");
        let source = directory.path().join("pump-symbol.json");
        let faceplate = definition();
        fs::write(&source, b"source").unwrap();
        create_faceplate_in(&definitions, &faceplate).unwrap();
        delete_faceplate_record(&definitions, &faceplate.id, |_| Ok(None)).unwrap();
        assert!(source.exists());
        assert!(read_faceplates_from(&definitions).unwrap().is_empty());
        create_faceplate_in(&definitions, &faceplate).unwrap();
        delete_faceplate_record(&definitions, &faceplate.id, |definition| {
            assert_eq!(definition.symbol_name, "pump-symbol");
            Ok(Some(source.clone()))
        })
        .unwrap();
        assert!(!source.exists());
        assert!(read_faceplates_from(&definitions).unwrap().is_empty());
    }

    #[test]
    fn definition_serializes_with_ui_field_names_and_validates_mapping_targets() {
        let value = definition();
        validate_definition(&value.id, &value).unwrap();
        let serialized = serde_json::to_value(&value).unwrap();
        assert_eq!(serialized["symbolName"], "pump-symbol");
        assert_eq!(serialized["mappings"][0]["templateField"], "running");

        let mut invalid = value.clone();
        invalid.mappings.push(invalid.mappings[0].clone());
        assert!(validate_definition(&invalid.id, &invalid).is_err());
    }

    #[test]
    fn definition_rejects_path_like_identifiers_and_unknown_libraries() {
        let value = definition();
        assert!(!valid_id("../pump"));
        assert!(validate_definition("../pump", &value).is_err());
        let mut invalid = value;
        invalid.symbol_library = "outside".to_string();
        assert!(validate_definition(&invalid.id, &invalid).is_err());
    }

    #[test]
    fn project_demo_templates_instances_and_mappings_are_consistent() {
        let mut templates = crate::validation::parse_code(include_str!(
            "../../../project/templates/FaceplateMotor.is"
        ))
        .unwrap();
        templates.extend(
            crate::validation::parse_code(include_str!(
                "../../../project/templates/FaceplatePump.is"
            ))
            .unwrap(),
        );
        let global = crate::validation::parse_code(include_str!(
            "../../../project/global/faceplate_demo.is"
        ))
        .unwrap();
        assert!(global.iter().any(|statement| matches!(
            statement,
            crate::ast::Statement::GlobalSection(section) if section.name == "faceplate_demo"
        )));
        let pump = templates
            .iter()
            .find_map(|statement| match statement {
                crate::ast::Statement::TemplateDef(template)
                    if template.name == "FaceplatePump" =>
                {
                    Some(template)
                }
                _ => None,
            })
            .unwrap();
        assert!(pump
            .fields
            .iter()
            .any(|field| field.name == "running"
                && field.field_type == crate::ast::FieldType::Boolean));
        assert!(pump.fields.iter().any(|field| field.name == "motor"
            && matches!(&field.field_type, crate::ast::FieldType::Template(name) if name == "FaceplateMotor")));
        let motor = templates
            .iter()
            .find_map(|statement| match statement {
                crate::ast::Statement::TemplateDef(template)
                    if template.name == "FaceplateMotor" =>
                {
                    Some(template)
                }
                _ => None,
            })
            .unwrap();
        assert!(
            motor
                .fields
                .iter()
                .any(|field| field.name == "speed"
                    && field.field_type == crate::ast::FieldType::Float)
        );
        let mut context = crate::context::Context::new();
        crate::validation::validate_and_load_code(&mut context, &templates).unwrap();
        crate::validation::validate_and_load_code(&mut context, &global).unwrap();
        let values = context.variable_values();
        assert!(values
            .iter()
            .any(|value| value.path == "faceplate_demo.pump.running"
                && value.value == serde_json::json!(true)));
        assert!(values.iter().any(
            |value| value.path == "faceplate_demo.pump.motor.speed" && value.value.is_number()
        ));
        assert!(values
            .iter()
            .any(|value| value.path == "faceplate_demo.pump2.motor.speed"
                && value.value == serde_json::json!(1450)));

        let pump2 = context.get_value_by_path("pump2").unwrap();
        match pump2 {
            crate::ast::Value::Template(instance) => {
                instance.lock().unwrap().fields.insert(
                    "motor".to_string(),
                    crate::ast::Value::Map(std::sync::Arc::new(crate::lock::Mutex::new(
                        std::collections::HashMap::new(),
                    ))),
                );
            }
            _ => panic!("pump2 doit être une instance de template"),
        }
        let invalid_access = crate::validation::parse_code(
            "function read_pump2_speed() : float { return pump2.motor.speed; }",
        )
        .unwrap();
        crate::validation::validate_and_load_code(&mut context, &invalid_access).unwrap();
        let error = context
            .run_function("read_pump2_speed")
            .unwrap_err()
            .to_string();
        assert!(error.contains("pump2.motor"));
        assert!(error.contains("FaceplateMotor"));
        assert!(error.contains("map, pas une instance de template"));

        let mut sample: FaceplateDefinition = serde_json::from_str(include_str!(
            "../../../project/faceplates/pump-faceplate-demo.json"
        ))
        .unwrap();
        validate_definition(&sample.id, &sample).unwrap();
        assert_eq!(sample.template, "FaceplatePump");
        assert_eq!(
            sample
                .mappings
                .iter()
                .map(|mapping| mapping.template_field.as_str())
                .collect::<Vec<_>>(),
            ["running", "motor.speed"]
        );
        sample.symbol_name = "".to_string();
        assert!(validate_definition(&sample.id, &sample).is_err());
    }
}

pub async fn get_faceplate_handler(auth: AuthUser, Path(id): Path<String>) -> Response {
    if let Err(error) = require_faceplate_read(&auth) {
        return error;
    }
    let _guard = FACEPLATE_LIBRARY_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match get_faceplate(&id) {
        Ok(Some(definition)) => Json(definition).into_response(),
        Ok(None) => library_error(StatusCode::NOT_FOUND, "Faceplate introuvable"),
        Err(error) => library_error(StatusCode::INTERNAL_SERVER_ERROR, error),
    }
}
