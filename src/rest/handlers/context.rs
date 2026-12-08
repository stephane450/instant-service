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
//! Handlers pour les opérations liées au contexte

use super::super::models::{
    CommitVersionRequest, CommitVersionResponse, HistoryRequest, HistoryResponse,
    HistorySourceRequest, HistoryVersionItem, ReferencesRequest, ReferencesResponse,
    SourceCodeRequest, SourceCodeResponse,
};
use crate::ai::AiState;
use crate::context::{Context, ContextSnapshot, EditorMetadata};
use crate::rest::auth_guard::AuthUser;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use crate::lock::Mutex;

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);

fn include_unloaded_editor_definitions(ctx: &Context, snapshot: &mut ContextSnapshot) {
    if ctx.project_errors.is_empty() {
        return;
    }
    let Ok(statements) = crate::validation::parse_code(&ctx.source_code) else {
        return;
    };
    for statement in statements {
        match statement {
            crate::ast::Statement::TemplateDef(definition)
                if !snapshot
                    .templates
                    .iter()
                    .any(|item| item.name == definition.name) =>
            {
                snapshot.templates.push(crate::context::TemplateInfo {
                    name: definition.name,
                    is_builtin: false,
                    locked: definition.locked,
                    version: definition.version.map(|version| version.version),
                });
            }
            crate::ast::Statement::FunctionDef(definition)
                if !snapshot
                    .functions
                    .iter()
                    .any(|item| item.name == definition.name) =>
            {
                snapshot.functions.push(crate::context::FunctionInfo {
                    name: definition.name,
                    is_builtin: false,
                    locked: definition.locked,
                    version: definition.version.map(|version| version.version),
                });
            }
            crate::ast::Statement::GlobalSection(definition)
                if !snapshot
                    .global_sections
                    .iter()
                    .any(|item| item.name == definition.name) =>
            {
                snapshot
                    .global_sections
                    .push(crate::context::GlobalSectionInfo {
                        name: definition.name,
                        is_builtin: false,
                        instances: vec![],
                        version: definition.version.map(|version| version.version),
                    });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod unloaded_editor_tests {
    use super::include_unloaded_editor_definitions;
    use crate::editor::model::unloaded_editor_source;
    use crate::context::Context;

    #[test]
    fn semantic_error_keeps_source_visible_without_loading_runtime_definitions() {
        let mut ctx = Context::with_source(
            "template Broken { attribute value: Unknown; } global plant { instance: Broken; } function broken() { missing(); }".to_string(),
        );
        let ast = crate::validation::parse_code(&ctx.source_code).unwrap();
        let error = crate::validation::load_code_full(&mut ctx, &ast).unwrap_err();
        ctx.project_errors.push(error.to_string());
        let mut snapshot = ctx.snapshot();
        include_unloaded_editor_definitions(&ctx, &mut snapshot);
        assert!(snapshot.templates.iter().any(|item| item.name == "Broken"));
        assert!(snapshot
            .global_sections
            .iter()
            .any(|item| item.name == "plant"));
        assert_eq!(snapshot.errors, ctx.project_errors);
        assert!(snapshot.functions.iter().any(|item| item.name == "broken"));
        assert!(unloaded_editor_source(&ctx, "function", "broken")
            .unwrap()
            .contains("missing"));
        assert!(!ctx.functions.contains_key("broken"));
        assert!(unloaded_editor_source(&ctx, "function", "absent").is_none());
    }

    #[test]
    fn draft_source_is_available_even_when_an_older_definition_is_loaded() {
        let mut ctx = Context::with_source("function edited() { println(1); }".to_string());
        let ast = crate::validation::parse_code(&ctx.source_code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        ctx.source_code = "function edited() { println(2); println(remaining_error); }".to_string();
        ctx.project_errors.push("Erreur restante".to_string());
        let source = unloaded_editor_source(&ctx, "function", "edited").unwrap();
        assert!(source.contains("println(2)"));
        assert!(source.contains("remaining_error"));
        assert!(!source.contains("println(1)"));
        assert!(ctx.functions.contains_key("edited"));
    }

    #[test]
    fn source_returns_the_exact_unparsable_draft_without_touching_runtime() {
        let mut ctx = Context::with_source("function edited() { println(1); }".to_string());
        let ast = crate::validation::parse_code(&ctx.source_code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let raw = "function edited() {\n  println(2)".to_string();
        ctx.editor_drafts
            .insert(("function".to_string(), "edited".to_string()), raw.clone());
        assert_eq!(
            unloaded_editor_source(&ctx, "function", "edited"),
            Some(raw)
        );
        ctx.editor_drafts.insert(
            ("function".to_string(), "edited".to_string()),
            String::new(),
        );
        assert_eq!(
            unloaded_editor_source(&ctx, "function", "edited"),
            Some(String::new())
        );
        assert!(ctx.functions.contains_key("edited"));
        assert!(crate::validation::parse_code(&ctx.source_code).is_ok());
    }

    #[test]
    fn healthy_context_does_not_resurrect_deleted_definitions() {
        let ctx = Context::with_source("function deleted() {}".to_string());
        let mut snapshot = ctx.snapshot();
        include_unloaded_editor_definitions(&ctx, &mut snapshot);
        assert!(!snapshot.functions.iter().any(|item| item.name == "deleted"));
        assert!(unloaded_editor_source(&ctx, "function", "deleted").is_none());
    }

    #[test]
    fn execution_error_keeps_loaded_definitions_visible_without_duplicates() {
        let mut ctx = Context::with_source("function main() { var result = 1 / 0; }".to_string());
        let ast = crate::validation::parse_code(&ctx.source_code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let error = ctx.run_function("main").unwrap_err();
        ctx.project_errors.push(error.to_string());
        let mut snapshot = ctx.snapshot();
        include_unloaded_editor_definitions(&ctx, &mut snapshot);
        assert_eq!(
            snapshot
                .functions
                .iter()
                .filter(|item| item.name == "main")
                .count(),
            1
        );
        assert!(!snapshot.errors.is_empty());
    }
}

#[cfg(test)]
mod published_collection_tests {
    use crate::ast::{TemplateInstance, Value};
    use std::collections::HashMap;
    use std::sync::Arc;
    use crate::lock::Mutex;

    #[test]
    fn serializes_list_of_template_values_as_json_objects() {
        let mut context = crate::context::Context::new();
        let source = "template DrillNode { attribute published id: string; attribute published label: string; attribute internal: string; }";
        let ast = crate::validation::parse_code(source).unwrap();
        crate::validation::load_code_full(&mut context, &ast).unwrap();
        let mut fields = HashMap::new();
        fields.insert("internal".into(), Value::String("private".into()));
        fields.insert("id".to_string(), Value::String("sites".to_string()));
        fields.insert("label".to_string(), Value::String("Sites".to_string()));
        let node = Value::Template(Arc::new(Mutex::new(TemplateInstance {
            template_name: "DrillNode".to_string(),
            fields,
            builtin_data: None,
        })));
        let collection = Value::List(Arc::new(Mutex::new(vec![node])));

        assert_eq!(
            crate::context::Context::published_value_to_json(&context.templates, &collection, 0).unwrap(),
            serde_json::json!([{ "id": "sites", "label": "Sites" }])
        );
    }
}

#[cfg(test)]
mod restart_observer_tests {
    use super::attach_existing_websocket_observer;
    use crate::context::Context;
    use crate::rest::websocket::observer::ContextObserver;

    #[test]
    fn restarted_context_reuses_the_websocket_observer_channel() {
        let observer = ContextObserver::new(4);
        let mut source = Context::new();
        source.set_websocket_observer(observer.clone());
        let mut restarted = Context::new();
        attach_existing_websocket_observer(&source, &mut restarted);

        let mut receiver = observer.subscribe();
        restarted
            .websocket_observer
            .as_ref()
            .unwrap()
            .notify_change(
                "faceplate_demo.pump.running".to_string(),
                serde_json::json!(false),
                Some(serde_json::json!(true)),
            );
        assert!(receiver.try_recv().is_ok());
    }
}

/// Convertit le `kind` de l'API (template/function/global) vers le nom de dossier d'archive
fn history_kind_dir(kind: &str) -> Option<&'static str> {
    match kind {
        "template" => Some("templates"),
        "function" => Some("functions"),
        "global" => Some("global"),
        _ => None,
    }
}

/// Handler pour lister les versions archivées d'un symbole
pub async fn history_handler(
    auth: AuthUser,
    Query(params): Query<HistoryRequest>,
) -> Result<Json<HistoryResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let Some(dir) = history_kind_dir(&params.kind) else {
        return Ok(Json(HistoryResponse { versions: vec![] }));
    };
    let versions = crate::versioning::list_versions(dir, &params.name)
        .into_iter()
        .map(|v| HistoryVersionItem {
            version: v.version,
            timestamp: v.timestamp,
            comment: v.comment,
        })
        .collect();
    Ok(Json(HistoryResponse { versions }))
}

/// Handler pour récupérer le code source d'une version archivée précise
pub async fn history_source_handler(
    auth: AuthUser,
    Query(params): Query<HistorySourceRequest>,
) -> Result<Json<SourceCodeResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let Some(dir) = history_kind_dir(&params.kind) else {
        return Ok(Json(SourceCodeResponse {
            success: false,
            code: None,
            error: Some("Type d'objet inconnu (attendu: template, function, global)".to_string()),
        }));
    };
    match crate::versioning::load_version_source(dir, &params.name, params.version) {
        Some(code) => Ok(Json(SourceCodeResponse {
            success: true,
            code: Some(code),
            error: None,
        })),
        None => Ok(Json(SourceCodeResponse {
            success: false,
            code: None,
            error: Some(format!(
                "Version {} introuvable pour '{}'",
                params.version, params.name
            )),
        })),
    }
}

/// Handler pour rechercher les référents actuels d'un symbole (voir docs/internals/find-references.md)
pub async fn references_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Query(params): Query<ReferencesRequest>,
) -> Result<Json<ReferencesResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let symbol = match params.kind.as_str() {
        "template" => Some(crate::xref::SymbolId::Template(params.name.clone())),
        "function" => Some(crate::xref::SymbolId::Function(params.name.clone())),
        "instance" => params
            .section
            .clone()
            .map(|section| crate::xref::SymbolId::GlobalInstance {
                section,
                name: params.name.clone(),
            }),
        _ => None,
    };

    let Some(symbol) = symbol else {
        return Ok(Json(ReferencesResponse {
            success: false,
            references: vec![],
            error: Some("Paramètres invalides (attendu: kind=template|function|instance, name, et section pour instance)".to_string()),
        }));
    };

    let ctx_guard = ctx.lock().unwrap();
    let references = crate::xref::find_references(&ctx_guard, &symbol);
    Ok(Json(ReferencesResponse {
        success: true,
        references,
        error: None,
    }))
}

/// Handler pour créer une nouvelle version archivée (commit explicite, jamais automatique —
/// voir docs/internals/versioning.md). Capture l'état actuellement chargé dans le contexte.
pub async fn commit_version_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(payload): Json<CommitVersionRequest>,
) -> Result<Json<CommitVersionResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.create_version")?;
    if (payload.kind == "global" && payload.name == "system") || (payload.kind == "template" && crate::runtime::system_communications::is_managed_type(&payload.name)) {
        return Err((StatusCode::BAD_REQUEST, crate::runtime::system_communications::READ_ONLY.into()));
    }
    let mut ctx_guard = ctx.lock().unwrap();

    let result =
        match payload.kind.as_str() {
            "template" => ctx_guard.templates.get(&payload.name).cloned().map(|def| {
                crate::versioning::commit_template(&payload.name, &def, payload.comment.clone())
                    .map(|meta| {
                        ctx_guard.templates.get_mut(&payload.name).unwrap().version =
                            Some(meta.clone());
                        meta
                    })
            }),
            "function" => ctx_guard.functions.get(&payload.name).cloned().map(|def| {
                crate::versioning::commit_function(&payload.name, &def, payload.comment.clone())
                    .map(|meta| {
                        ctx_guard.functions.get_mut(&payload.name).unwrap().version =
                            Some(meta.clone());
                        meta
                    })
            }),
            "global" => ctx_guard
                .global_section_names
                .get(&payload.name)
                .cloned()
                .map(|def| {
                    crate::versioning::commit_global_section(
                        &payload.name,
                        &def,
                        payload.comment.clone(),
                    )
                    .map(|meta| {
                        ctx_guard
                            .global_section_names
                            .get_mut(&payload.name)
                            .unwrap()
                            .version = Some(meta.clone());
                        meta
                    })
                }),
            _ => None,
        };

    Ok(match result {
        None => Json(CommitVersionResponse {
            success: false,
            version: None,
            error: Some(format!(
                "'{}' introuvable (kind attendu: template, function, global)",
                payload.name
            )),
        }),
        Some(Err(e)) => Json(CommitVersionResponse {
            success: false,
            version: None,
            error: Some(format!("Impossible d'archiver la version: {}", e)),
        }),
        Some(Ok(meta)) => {
            let context_path = crate::config_paths::adapt_relative_path_str("project/context.is");
            if let Err(e) = ctx_guard.save_to_file(&context_path) {
                eprintln!(
                    "Avertissement: impossible de persister l'annotation de version: {}",
                    e
                );
            }
            Json(CommitVersionResponse {
                success: true,
                version: Some(HistoryVersionItem {
                    version: meta.version,
                    timestamp: meta.timestamp,
                    comment: meta.comment,
                }),
                error: None,
            })
        }
    })
}

/// Handler pour obtenir un snapshot du contexte
pub async fn context_snapshot_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<ContextSnapshot>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    Ok(match ctx.lock() {
        Ok(ctx_guard) => {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ctx_guard.snapshot())) {
                Ok(mut snapshot) => {
                    include_unloaded_editor_definitions(&ctx_guard, &mut snapshot);
                    Json(snapshot)
                }
                Err(_) => {
                    let empty = ContextSnapshot {
                        templates: vec![],
                        global_instances: vec![],
                        global_sections: vec![],
                        functions: vec![],
                        errors: ctx_guard.project_errors.clone(),
                    };
                    Json(empty)
                }
            }
        }
        Err(_) => {
            let empty = ContextSnapshot {
                templates: vec![],
                global_instances: vec![],
                global_sections: vec![],
                functions: vec![],
                errors: vec![],
            };
            Json(empty)
        }
    })
}

/// Handler pour obtenir les métadonnées du contexte
pub async fn context_metadata_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<EditorMetadata>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    Ok(match ctx.lock() {
        Ok(ctx_guard) => Json(ctx_guard.editor_metadata()),
        Err(_) => Json(EditorMetadata {
            builtins: vec![],
            templates: vec![],
        }),
    })
}

/// Handler pour récupérer le code source d'un élément
pub async fn get_source_code_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Query(params): Query<SourceCodeRequest>,
) -> Result<Json<SourceCodeResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    Ok(Json(editor_source(&ctx.lock().unwrap(), &params.kind, &params.name)))
}

pub(super) fn editor_source(ctx: &Context, kind: &str, name: &str) -> SourceCodeResponse {
    match crate::editor::model::source(ctx, kind, name) {
        Ok(code) => SourceCodeResponse { success: true, code: Some(code), error: None },
        Err(error) => SourceCodeResponse { success: false, code: None, error: Some(error) },
    }
}

/// Handler pour obtenir la liste des variables bindables (pour l'autocomplétion du designer)
pub async fn bindable_variables_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<Vec<crate::context::BindableVariable>>, (StatusCode, String)> {
    auth.require_builtin("context.read_variables")?;
    Ok(match ctx.lock() {
        Ok(ctx_guard) => {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ctx_guard.bindable_variables()
            })) {
                Ok(variables) => Json(variables),
                Err(_) => Json(vec![]),
            }
        }
        Err(_) => Json(vec![]),
    })
}

/// Handler pour obtenir les valeurs actuelles des variables bindables
pub async fn variable_values_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<Vec<crate::context::VariableValue>>, (StatusCode, String)> {
    auth.require_builtin("context.read_variables")?;
    Ok(match ctx.lock() {
        Ok(ctx_guard) => {
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                ctx_guard.variable_values()
            })) {
                Ok(values) => Json(values),
                Err(_) => Json(vec![]),
            }
        }
        Err(_) => Json(vec![]),
    })
}

/// Liste les chemins des collections DSL publiées proposées à l’autocomplétion.
pub async fn published_collection_paths_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<Vec<String>>, (StatusCode, String)> {
    auth.require_password_changed()?;
    if !auth.has_builtin("context.read_variables") && !auth.has_builtin("runtime.view") {
        return Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'context.read_variables' ou 'runtime.view'".to_string(),
        ));
    }
    let ctx = ctx.lock().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )
    })?;
    Ok(Json(ctx.published_collection_paths()))
}

#[derive(Deserialize)]
pub struct PublishedCollectionQuery {
    pub path: String,
}

/// Lit une collection DSL explicitement publiée pour la rendre disponible au runtime.
pub async fn published_collection_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Query(query): Query<PublishedCollectionQuery>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_password_changed()?;
    if !auth.has_builtin("context.read_variables") && !auth.has_builtin("runtime.view") {
        return Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'context.read_variables' ou 'runtime.view'".to_string(),
        ));
    }
    let path = query.path.trim();
    if path.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Le paramètre 'path' est requis".to_string(),
        ));
    }

    let ctx = ctx.lock().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )
    })?;
    let value = ctx.get_published_collection_by_path(path).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            format!("Collection '{}' introuvable ou non publiée", path),
        )
    })?;
    let json = Context::published_value_to_json(&ctx.templates, &value, 0)
        .map_err(|error| (StatusCode::UNPROCESSABLE_ENTITY, error))?;
    Ok(Json(json))
}

/// Requête pour modifier une variable
#[derive(Deserialize)]
pub struct SetVariableRequest {
    pub path: String,
    pub value: serde_json::Value,
}

/// Réponse pour la modification d'une variable
#[derive(Serialize)]
pub struct SetVariableResponse {
    pub success: bool,
    pub message: String,
}

/// Handler pour modifier la valeur d'une variable
pub async fn set_variable_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(payload): Json<SetVariableRequest>,
) -> Result<Json<SetVariableResponse>, (StatusCode, String)> {
    auth.require_builtin("context.write_variables")?;
    match ctx.lock() {
        Ok(mut ctx_guard) => match ctx_guard.set_variable_value(&payload.path, payload.value) {
            Ok(()) => Ok(Json(SetVariableResponse {
                success: true,
                message: format!("Variable '{}' modifiée avec succès", payload.path),
            })),
            Err(err) => Err((
                StatusCode::BAD_REQUEST,
                format!("Erreur lors de la modification: {}", err),
            )),
        },
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )),
    }
}

/// Requête pour lister les propriétés d'une instance (vue table d'une section globale)
#[derive(Deserialize)]
pub struct InstancePropertiesRequest {
    pub section: String,
    pub name: String,
}

/// Handler pour supprimer entièrement une section globale (voir
/// `Context::delete_global_section`). La prévisualisation côté front-end sert à informer
/// l'utilisateur, mais le contrôle bloquant est aussi effectué dans la méthode métier afin
/// qu'un appel direct à cette route ne puisse pas supprimer une section encore référencée.
pub async fn delete_section_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Result<Json<SetVariableResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.deploy")?;
    match ctx.lock() {
        Ok(mut ctx_guard) => match ctx_guard.delete_global_section(&name) {
            Ok(()) => Ok(Json(SetVariableResponse {
                success: true,
                message: format!("Section '{}' supprimée", name),
            })),
            Err(err) => Err((StatusCode::BAD_REQUEST, err)),
        },
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )),
    }
}

pub async fn delete_template_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    axum::extract::Path(name): axum::extract::Path<String>,
) -> Result<Json<SetVariableResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.deploy")?;
    let mut context = ctx.lock().map_err(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, "Contexte indisponible".into())
    })?;
    context.delete_template(&name).map_err(|error| (StatusCode::CONFLICT, error))?;
    Ok(Json(SetVariableResponse {
        success: true,
        message: format!("Template '{}' supprimé", name),
    }))
}

/// Handler pour lister les propriétés (natives + références) d'une instance
pub async fn instance_properties_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Query(params): Query<InstancePropertiesRequest>,
) -> Result<Json<Vec<crate::context::InstanceProperty>>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    match ctx.lock() {
        Ok(ctx_guard) => match ctx_guard.instance_properties(&params.section, &params.name) {
            Ok(props) => Ok(Json(props)),
            Err(err) => Err((StatusCode::NOT_FOUND, err)),
        },
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )),
    }
}

/// Une modification en attente d'une propriété d'instance, pour la prévisualisation
#[derive(Deserialize)]
pub struct PendingPropertyChange {
    pub name: String,
    pub field: String,
    pub value: serde_json::Value,
}

/// Une nouvelle instance à ajouter, pour la prévisualisation
#[derive(Deserialize)]
pub struct PendingNewInstance {
    pub name: String,
    pub template: String,
}

/// Requête pour prévisualiser le code d'une section avec des changements appliqués
/// (ajout/suppression d'instances, modification de `field_inits`), sans rien exécuter ni
/// persister (voir docs de la vue table : c'est le bouton "Exécuter" de la toolbar qui
/// applique réellement, comme pour du code tapé dans Monaco).
#[derive(Deserialize)]
pub struct PreviewSectionChangesRequest {
    pub section: String,
    #[serde(default)]
    pub add_instances: Vec<PendingNewInstance>,
    #[serde(default)]
    pub remove_instances: Vec<String>,
    #[serde(default)]
    pub changes: Vec<PendingPropertyChange>,
}

/// Réponse contenant le code source régénéré
#[derive(Serialize)]
pub struct PreviewSectionChangesResponse {
    pub code: String,
}

/// Handler de prévisualisation : régénère le code de la section avec les changements
/// donnés, sans l'appliquer au contexte.
pub async fn preview_section_changes_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(payload): Json<PreviewSectionChangesRequest>,
) -> Result<Json<PreviewSectionChangesResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let add_instances: Vec<(String, String)> = payload
        .add_instances
        .into_iter()
        .map(|a| (a.name, a.template))
        .collect();
    let changes: Vec<(String, String, serde_json::Value)> = payload
        .changes
        .into_iter()
        .map(|c| (c.name, c.field, c.value))
        .collect();
    match ctx.lock() {
        Ok(ctx_guard) => {
            match ctx_guard.preview_section_with_changes(
                &payload.section,
                &add_instances,
                &payload.remove_instances,
                &changes,
            ) {
                Ok(code) => Ok(Json(PreviewSectionChangesResponse { code })),
                Err(err) => Err((StatusCode::BAD_REQUEST, err)),
            }
        }
        Err(_) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )),
    }
}

/// Réponse pour le redémarrage du contexte
#[derive(Serialize)]
pub struct RestartResponse {
    pub success: bool,
    pub errors: Vec<String>,
    pub message: String,
}

fn attach_existing_websocket_observer(source: &Context, target: &mut Context) {
    crate::runtime::system_communications::preserve(source, target);
    if let Some(observer) = source.websocket_observer.as_ref() {
        target.set_websocket_observer(observer.clone());
    }
}

/// Handler pour réinitialiser le contexte et recharger les fichiers IS actifs
/// Équivalent à un redémarrage serveur sans redémarrer le processus
pub async fn restart_context_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    State(sessions): State<crate::rights::auth::SessionStore>,
) -> Result<Json<RestartResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.restart")?;
    use crate::ai::skills::designer::context::instance_paths;
    use crate::context::Context;
    use crate::startup;

    let mut errors: Vec<String> = Vec::new();
    let context_path = crate::config_paths::adapt_relative_path_str("project/context.is");
    let mut new_ctx = Context::new();
    {
        let source = ctx.lock().map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Impossible de verrouiller le contexte".to_string(),
            )
        })?;
        new_ctx.execution_timeout = source.execution_timeout;
        attach_existing_websocket_observer(&source, &mut new_ctx);
    }

    // Charger l'ensemble des fichiers du projet (project/code/, project/context.is, project/global/*.is)
    // L'AST complet est assemblé avant d'être validé sémantiquement et chargé
    match startup::load_project_context(&mut new_ctx, &context_path) {
        Ok(_) => {
            // Exécuter main() une fois tout chargé
            if let Err(e) = startup::run_main_if_present(&mut new_ctx) {
                errors.push(format!("Erreur d'exécution de main(): {}", e));
            }
        }
        Err(errs) => {
            errors.extend(errs);
        }
    }

    new_ctx.project_errors = errors.clone();
    let message = if errors.is_empty() {
        "Contexte réinitialisé avec succès".to_string()
    } else {
        format!("Contexte réinitialisé avec {} erreur(s)", errors.len())
    };

    let session = sessions.lookup_session(&auth.session_id, false)
        .ok_or((StatusCode::UNAUTHORIZED, "Session InstantService expiree.".into()))?;
    let mut assistant = session.assistant.lock().await;
    match ctx.lock() {
        Ok(mut ctx_guard) => {
            crate::runtime::system_communications::preserve(&ctx_guard, &mut new_ctx);
            if errors.is_empty() {
                assistant.designer.record_deployment(&instance_paths(&ctx_guard), &new_ctx);
            }
            *ctx_guard = new_ctx;
            Ok(Json(RestartResponse {
                success: errors.is_empty(),
                errors,
                message,
            }))
        }
        Err(_) => Ok(Json(RestartResponse {
            success: false,
            errors: vec!["Impossible de verrouiller le contexte".to_string()],
            message: "Échec de la réinitialisation".to_string(),
        })),
    }
}
