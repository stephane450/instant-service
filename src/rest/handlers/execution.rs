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
//! Handlers pour l'exécution et la prévisualisation de code

use super::super::models::{
    ExecuteCodeRequest, ExecuteCodeResponse, PreviewResponse, RedefinitionInfo, RedefinitionItem,
};
use crate::ai::AiState;
use crate::context::Context;
use crate::rest::auth_guard::AuthUser;
use crate::editor::model::{deploy_hot_reload, referenced_removal_error};
use axum::http::StatusCode;
use axum::{extract::State, Json};
use std::io::Read;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::Instant;

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);

fn retain_editor_draft(context: &mut Context, payload: &ExecuteCodeRequest) {
    if let (Some(kind), Some(name)) = (&payload.original_kind, &payload.original_name) {
        if matches!(kind.as_str(), "global" | "template" | "function") {
            context
                .editor_drafts
                .insert((kind.clone(), name.clone()), payload.code.clone());
        }
    }
}

fn editor_draft_error(kind: &str, name: &str, error: &str) -> String {
    let label = match kind {
        "global" => "Section globale",
        "template" => "Template",
        "function" => "Fonction",
        _ => "Élément",
    };
    format!("{} '{}' : {}", label, name, error)
}

fn recovery_project(
    context: &Context,
    payload: &ExecuteCodeRequest,
) -> Result<Option<(Context, Vec<crate::ast::Statement>)>, String> {
    if context.project_errors.is_empty() {
        return Ok(None);
    }
    let (Some(kind), Some(name)) = (
        payload.original_kind.as_deref(),
        payload.original_name.as_deref(),
    ) else {
        return Err("Projet en erreur : ouvrez l'élément à corriger dans l'explorateur avant de le déployer.".to_string());
    };
    let mut statements = crate::validation::parse_code(&context.source_code)?;
    let matches_original = |statement: &crate::ast::Statement| match statement {
        crate::ast::Statement::TemplateDef(definition) => {
            kind == "template" && definition.name == name
        }
        crate::ast::Statement::FunctionDef(definition) => {
            kind == "function" && definition.name == name
        }
        crate::ast::Statement::GlobalSection(definition) => {
            kind == "global" && definition.name == name
        }
        _ => false,
    };
    if !statements.iter().any(matches_original) {
        return Err(format!(
            "Élément à corriger introuvable dans le projet : {} '{}'.",
            kind, name
        ));
    }
    if !payload.allow_redefinitions {
        return Err("Redéfinitions non autorisées. Autorisez les redéfinitions pour déployer la correction.".to_string());
    }
    let mut declared = Context::new();
    for statement in &mut statements {
        match statement {
            crate::ast::Statement::TemplateDef(definition) => {
                if let Some(loaded) = context.templates.get(&definition.name) {
                    definition.locked |= loaded.locked;
                }
                if kind == "template" && definition.name == name && definition.locked {
                    return Err(format!("Template '{}' verrouillé", name));
                }
                declared
                    .templates
                    .insert(definition.name.clone(), definition.clone());
            }
            crate::ast::Statement::FunctionDef(definition) => {
                if let Some(loaded) = context.functions.get(&definition.name) {
                    definition.locked |= loaded.locked;
                }
                if kind == "function" && definition.name == name && definition.locked {
                    return Err(format!("Fonction '{}' verrouillée", name));
                }
                declared
                    .functions
                    .insert(definition.name.clone(), definition.clone());
            }
            crate::ast::Statement::GlobalSection(definition) => {
                declared
                    .global_section_names
                    .insert(definition.name.clone(), definition.clone());
            }
            _ => {}
        }
    }
    let correction_ast = crate::validation::parse_code(&payload.code)
        .map_err(|error| editor_draft_error(kind, name, &error))?;
    if let Some(error) =
        referenced_removal_error(&declared, &correction_ast, Some(kind), Some(name))
    {
        return Err(error);
    }
    statements.retain(|statement| !matches_original(statement));
    statements.extend(correction_ast);
    for ((draft_kind, draft_name), code) in &context.editor_drafts {
        if draft_kind == kind && draft_name == name {
            continue;
        }
        let draft_ast = crate::validation::parse_code(code)
            .map_err(|error| editor_draft_error(draft_kind, draft_name, &error))?;
        let locked = match draft_kind.as_str() {
            "template" => declared
                .templates
                .get(draft_name)
                .is_some_and(|definition| definition.locked),
            "function" => declared
                .functions
                .get(draft_name)
                .is_some_and(|definition| definition.locked),
            _ => false,
        };
        if locked {
            return Err(format!(
                "Brouillon {} '{}' : élément verrouillé",
                draft_kind, draft_name
            ));
        }
        if let Some(error) =
            referenced_removal_error(&declared, &draft_ast, Some(draft_kind), Some(draft_name))
        {
            return Err(error);
        }
        statements.retain(|statement| match statement {
            crate::ast::Statement::TemplateDef(definition) => {
                !(draft_kind == "template" && definition.name == *draft_name)
            }
            crate::ast::Statement::FunctionDef(definition) => {
                !(draft_kind == "function" && definition.name == *draft_name)
            }
            crate::ast::Statement::GlobalSection(definition) => {
                !(draft_kind == "global" && definition.name == *draft_name)
            }
            _ => true,
        });
        statements.extend(draft_ast);
    }
    use crate::visitors::visitor::StatementAcceptor;
    let mut visitor = crate::visitors::runtime_visitor::RuntimeVisitor::new();
    for statement in &statements {
        statement.accept(&mut visitor);
    }
    let mut candidate = Context::with_source(visitor.get_output().to_string());
    candidate.execution_timeout = context.execution_timeout;
    crate::runtime::system_communications::preserve(context, &mut candidate);
    candidate.rights_config = context.rights_config.clone();
    candidate.users_config = context.users_config.clone();
    candidate.websocket_observer = context.websocket_observer.clone();
    candidate.reload_generation = context.reload_generation.clone();
    candidate.output = context.output.clone();
    let ast = crate::validation::parse_code(&candidate.source_code)?;
    Ok(Some((candidate, ast)))
}

fn prepare_recovery_deployment(
    context: &mut Context,
    payload: &ExecuteCodeRequest,
) -> Result<Option<(Context, Vec<crate::ast::Statement>)>, String> {
    retain_editor_draft(context, payload);
    let Some((candidate, ast)) = recovery_project(context, payload)? else {
        return Ok(None);
    };
    context.source_code = candidate.source_code.clone();
    if let Err(error) = crate::validation::validate_code(&candidate, &ast) {
        let message = error.to_string();
        context.project_errors = vec![message.clone()];
        return Err(format!("Correction conservée en brouillon.\n{}", message));
    }
    Ok(Some((candidate, ast)))
}

/// Handler pour prévisualiser les changements d'un code sans l'exécuter
pub async fn preview_code_handler(
    auth: AuthUser,
    State((ctx_arc, _)): State<AppState>,
    Json(payload): Json<ExecuteCodeRequest>,
) -> Result<Json<PreviewResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let ast = match crate::validation::parse_code(&payload.code) {
        Ok(ast) => ast,
        Err(e) => {
            return Ok(Json(PreviewResponse {
                success: false,
                redefinitions: None,
                impact: None,
                error: Some(e),
            }));
        }
    };

    let guard = ctx_arc.lock().unwrap();

    match recovery_project(&guard, &payload) {
        Ok(Some((candidate, project_ast))) => {
            return Ok(Json(
                match crate::validation::preview_changes(&candidate, &project_ast) {
                    Ok(_) => PreviewResponse {
                        success: true,
                        redefinitions: None,
                        impact: None,
                        error: None,
                    },
                    Err(error) => PreviewResponse {
                        success: false,
                        redefinitions: None,
                        impact: None,
                        error: Some(error.to_string()),
                    },
                },
            ));
        }
        Err(error) => {
            return Ok(Json(PreviewResponse {
                success: false,
                redefinitions: None,
                impact: None,
                error: Some(error),
            }));
        }
        Ok(None) => {}
    }

    match crate::validation::preview_changes(&*guard, &ast) {
        Ok(existence_result) => {
            let redefinitions = RedefinitionInfo {
                functions: existence_result
                    .functions
                    .into_iter()
                    .map(|(name, exists)| RedefinitionItem { name, exists })
                    .collect(),
                templates: existence_result
                    .templates
                    .into_iter()
                    .map(|(name, exists)| RedefinitionItem { name, exists })
                    .collect(),
                global_sections: existence_result
                    .global_sections
                    .into_iter()
                    .map(|(name, exists)| RedefinitionItem { name, exists })
                    .collect(),
            };
            let impact = crate::xref::compute_impact(
                &*guard,
                &ast,
                payload.original_kind.as_deref(),
                payload.original_name.as_deref(),
            );

            Ok(Json(PreviewResponse {
                success: true,
                redefinitions: Some(redefinitions),
                impact: if impact.is_empty() {
                    None
                } else {
                    Some(impact)
                },
                error: None,
            }))
        }
        Err(e) => Ok(Json(PreviewResponse {
            success: false,
            redefinitions: None,
            impact: None,
            error: Some(format!("{}", e)),
        })),
    }
}

/// Handler pour exécuter du code dans le contexte
pub async fn execute_code_handler(
    auth: AuthUser,
    State((ctx_arc, _)): State<AppState>,
    State(sessions): State<crate::rights::auth::SessionStore>,
    Json(payload): Json<ExecuteCodeRequest>,
) -> Result<Json<ExecuteCodeResponse>, (StatusCode, String)> {
    auth.require_builtin("editor.deploy")?;
    let session = sessions.lookup_session(&auth.session_id, false).ok_or((
        StatusCode::UNAUTHORIZED,
        "Session InstantService expiree.".into(),
    ))?;
    let mut assistant = session.assistant.lock().await;
    let start = Instant::now();

    let buf = gag::BufferRedirect::stdout().unwrap();

    let mut guard = ctx_arc.lock().unwrap();
    let before = crate::ai::skills::designer::context::instance_paths(&guard);
    retain_editor_draft(&mut guard, &payload);
    let ast = match crate::validation::parse_code(&payload.code) {
        Ok(ast) => ast,
        Err(e) => {
            drop(buf);
            return Ok(Json(ExecuteCodeResponse {
                success: false,
                output: None,
                error: Some(
                    if let (Some(kind), Some(name)) =
                        (&payload.original_kind, &payload.original_name)
                    {
                        format!(
                            "Texte conservé en brouillon.\n{}",
                            editor_draft_error(kind, name, &e)
                        )
                    } else {
                        e
                    },
                ),
                execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                redefinitions: None,
            }));
        }
    };

    match prepare_recovery_deployment(&mut guard, &payload) {
        Ok(Some((mut candidate, project_ast))) => {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                crate::validation::load_code_full(&mut candidate, &project_ast)
                    .map_err(|error| error.to_string())?;
                let context_path =
                    crate::config_paths::adapt_relative_path_str("project/context.is");
                candidate
                    .save_to_file(&context_path)
                    .map_err(|error| error.to_string())?;
                candidate
                    .alarm_catalog
                    .lock()
                    .unwrap()
                    .inherit_lifecycle(&mut guard.alarm_catalog.lock().unwrap());
                *guard = candidate;
                guard.notify_alarm_catalog(
                    &guard.alarm_catalog.lock().unwrap(),
                    crate::runtime::alarm::CatalogEvent::Replaced,
                );
                guard
                    .reload_generation
                    .fetch_add(1, std::sync::atomic::Ordering::Release);
                if guard.functions.contains_key("main") {
                    if let Err(error) = guard.run_function("main") {
                        let message = format!("Erreur d'exécution: {}", error);
                        guard.project_errors.push(message.clone());
                        return Err(message);
                    }
                }
                Ok::<(), String>(())
            }));
            let mut output = String::new();
            let _ = buf.into_inner().read_to_string(&mut output);
            let error = match result {
                Ok(Ok(())) => None,
                Ok(Err(error)) => Some(error),
                Err(_) => Some("Panic interne lors de la récupération du projet".to_string()),
            };
            if error.is_none() {
                assistant.designer.record_deployment(&before, &guard);
            }
            return Ok(Json(ExecuteCodeResponse {
                success: error.is_none(),
                output: Some(output),
                error,
                execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                redefinitions: None,
            }));
        }
        Err(error) => {
            drop(buf);
            return Ok(Json(ExecuteCodeResponse {
                success: false,
                output: None,
                error: Some(error),
                execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                redefinitions: None,
            }));
        }
        Ok(None) => {}
    }

    if let Some(error) = referenced_removal_error(
        &guard,
        &ast,
        payload.original_kind.as_deref(),
        payload.original_name.as_deref(),
    ) {
        drop(guard);
        drop(buf);
        return Ok(Json(ExecuteCodeResponse {
            success: false,
            output: None,
            error: Some(error),
            execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
            redefinitions: None,
        }));
    }

    let redefinitions = if payload.allow_redefinitions {
        match crate::validation::preview_changes(&*guard, &ast) {
            Ok(existence_result) => {
                let has_redefinitions =
                    existence_result.functions.iter().any(|(_, exists)| *exists)
                        || existence_result.templates.iter().any(|(_, exists)| *exists)
                        || existence_result
                            .global_sections
                            .iter()
                            .any(|(_, exists)| *exists);
                if has_redefinitions {
                    Some(RedefinitionInfo {
                        functions: existence_result
                            .functions
                            .into_iter()
                            .map(|(name, exists)| RedefinitionItem { name, exists })
                            .collect(),
                        templates: existence_result
                            .templates
                            .into_iter()
                            .map(|(name, exists)| RedefinitionItem { name, exists })
                            .collect(),
                        global_sections: existence_result
                            .global_sections
                            .into_iter()
                            .map(|(name, exists)| RedefinitionItem { name, exists })
                            .collect(),
                    })
                } else {
                    None
                }
            }
            Err(e) => {
                drop(buf);
                return Ok(Json(ExecuteCodeResponse {
                    success: false,
                    output: None,
                    error: Some(format!("Erreur de validation: {}", e)),
                    execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                    redefinitions: None,
                }));
            }
        }
    } else {
        match crate::validation::preview_changes(&*guard, &ast) {
            Ok(existence_result) => {
                let has_redefinitions =
                    existence_result.functions.iter().any(|(_, exists)| *exists)
                        || existence_result.templates.iter().any(|(_, exists)| *exists)
                        || existence_result
                            .global_sections
                            .iter()
                            .any(|(_, exists)| *exists);

                if has_redefinitions {
                    drop(buf);
                    return Ok(Json(ExecuteCodeResponse {
                        success: false,
                        output: None,
                        error: Some("Redéfinitions non autorisées. Utilisez 'allow_redefinitions: true' pour forcer.".to_string()),
                        execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                        redefinitions: Some(RedefinitionInfo {
                            functions: existence_result.functions.into_iter()
                                .filter(|(_, exists)| *exists)
                                .map(|(name, exists)| RedefinitionItem { name, exists })
                                .collect(),
                            templates: existence_result.templates.into_iter()
                                .filter(|(_, exists)| *exists)
                                .map(|(name, exists)| RedefinitionItem { name, exists })
                                .collect(),
                            global_sections: existence_result.global_sections.into_iter()
                                .filter(|(_, exists)| *exists)
                                .map(|(name, exists)| RedefinitionItem { name, exists })
                                .collect(),
                        }),
                    }));
                }
                None
            }
            Err(_) => None,
        }
    };

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        deploy_hot_reload(&mut guard, &ast)
    }));

    let mut output = String::new();
    let buf_result = buf.into_inner().read_to_string(&mut output);

    // Sauvegarder le contexte si l'exécution a réussi
    if result.is_ok() && result.as_ref().unwrap().is_ok() {
        if let (Some(kind), Some(name)) = (&payload.original_kind, &payload.original_name) {
            guard.editor_drafts.remove(&(kind.clone(), name.clone()));
        }
        assistant.designer.record_deployment(&before, &guard);
        let context_path = crate::config_paths::adapt_relative_path_str("project/context.is");
        if let Err(e) = guard.save_to_file(&context_path) {
            eprintln!(
                "Avertissement: Impossible de sauvegarder le contexte: {}",
                e
            );
        }
    }

    drop(guard);

    Ok(match result {
        Ok(Ok(())) => match buf_result {
            Ok(_) => Json(ExecuteCodeResponse {
                success: true,
                output: Some(output),
                error: None,
                execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                redefinitions,
            }),
            Err(e) => Json(ExecuteCodeResponse {
                success: false,
                output: None,
                error: Some(format!("Erreur lecture stdout: {}", e)),
                execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
                redefinitions,
            }),
        },
        Ok(Err(e)) => Json(ExecuteCodeResponse {
            success: false,
            output: None,
            error: Some(e),
            execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
            redefinitions,
        }),
        Err(_) => Json(ExecuteCodeResponse {
            success: false,
            output: None,
            error: Some("Panic interne lors de l'exécution du code".to_string()),
            execution_time_ms: Some(start.elapsed().as_secs_f64() * 1000.0),
            redefinitions,
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Expr, GlobalSection};

    fn failed_project() -> Context {
        let mut context = Context::with_source(
            "template Motor { attribute speed: int = 1450; } template Pump { attribute motor: Motor; } global equipment { pump: Pump { motor: new missing {} }; } function main() { println(equipment.pump.motor.speed); }".to_string(),
        );
        context.project_errors.push("Template manquant".to_string());
        context
    }

    fn correction(code: &str) -> ExecuteCodeRequest {
        ExecuteCodeRequest {
            code: code.to_string(),
            allow_redefinitions: true,
            original_kind: Some("global".to_string()),
            original_name: Some("equipment".to_string()),
        }
    }

    #[test]
    fn recovery_replaces_the_invalid_section_and_restores_its_dependencies() {
        let context = failed_project();
        let payload = correction("global equipment { pump: Pump { motor: new Motor {} }; }");
        let (mut candidate, ast) = recovery_project(&context, &payload).unwrap().unwrap();
        assert!(crate::validation::preview_changes(&candidate, &ast).is_ok());
        assert_eq!(
            candidate
                .global_sections
                .lock()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            vec!["system.communications"]
        );
        crate::validation::load_code_full(&mut candidate, &ast).unwrap();
        assert!(candidate.templates.contains_key("Pump"));
        assert!(candidate.functions.contains_key("main"));
        assert!(candidate
            .global_sections
            .lock()
            .unwrap()
            .contains_key("equipment.pump"));
        assert!(candidate.project_errors.is_empty());
        assert!(!candidate.source_code.contains("new missing"));
        assert!(context.templates.get("Pump").is_none());
        assert!(context.source_code.contains("new missing"));
    }

    #[test]
    fn recovery_keeps_invalid_draft_without_changing_runtime() {
        let mut context = failed_project();
        let payload = correction("global equipment { pump: Unknown; }");
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
        assert!(context.source_code.contains("pump: Unknown"));
        assert!(!context.source_code.contains("new missing"));
        assert!(!context.templates.contains_key("Pump"));
        assert_eq!(context.project_errors.len(), 1);
    }

    #[test]
    fn recovery_keeps_healthy_deployment_unchanged() {
        assert!(recovery_project(
            &Context::new(),
            &correction("global equipment { pump: Unknown; }")
        )
        .unwrap()
        .is_none());
    }

    #[test]
    fn recovery_rejects_removing_an_instance_referenced_by_main() {
        let mut context = failed_project();
        let payload = correction("global equipment { other: Pump { motor: new Motor {} }; }");
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
    }

    #[test]
    fn recovery_respects_the_redefinition_option() {
        let context = failed_project();
        let mut payload = correction("global equipment { pump: Pump { motor: new Motor {} }; }");
        payload.allow_redefinitions = false;
        assert!(recovery_project(&context, &payload).is_err());
    }

    #[test]
    fn recovery_cannot_activate_a_previously_rejected_locked_draft() {
        let mut context = Context::with_source(
            "locked function protected() {} function editable() { println(missing); }".to_string(),
        );
        context.project_errors.push("Erreur".to_string());
        context.editor_drafts.insert(
            ("function".to_string(), "protected".to_string()),
            "function protected() { println(1); }".to_string(),
        );
        let payload = ExecuteCodeRequest {
            code: "function editable() { println(2); }".to_string(),
            allow_redefinitions: true,
            original_kind: Some("function".to_string()),
            original_name: Some("editable".to_string()),
        };
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
        assert!(context.functions.is_empty());
        assert_eq!(context.editor_drafts.len(), 2);
    }

    #[test]
    fn recovery_retains_unparsable_text_and_accumulates_other_corrections() {
        let mut context = Context::with_source(
            "function first() { println(first_missing); } function second() { println(second_missing); }".to_string(),
        );
        context.project_errors.push("Deux erreurs".to_string());
        let mut payload = ExecuteCodeRequest {
            code: "function first() {\n println(1)".to_string(),
            allow_redefinitions: true,
            original_kind: Some("function".to_string()),
            original_name: Some("first".to_string()),
        };
        let error = prepare_recovery_deployment(&mut context, &payload)
            .err()
            .unwrap();
        assert!(error.contains("Fonction 'first'"));
        assert_eq!(
            context
                .editor_drafts
                .get(&("function".to_string(), "first".to_string())),
            Some(&payload.code)
        );
        assert!(crate::validation::parse_code(&context.source_code).is_ok());
        payload.original_name = Some("second".to_string());
        payload.code = "function second() { println(2); }".to_string();
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
        assert_eq!(context.editor_drafts.len(), 2);
        assert!(context.functions.is_empty());
        payload.original_name = Some("first".to_string());
        payload.code = "function first() { println(1); }".to_string();
        let (mut candidate, ast) = prepare_recovery_deployment(&mut context, &payload)
            .unwrap()
            .unwrap();
        crate::validation::load_code_full(&mut candidate, &ast).unwrap();
        assert!(candidate.functions.contains_key("first"));
        assert!(candidate.functions.contains_key("second"));
        assert!(!candidate.source_code.contains("missing"));
    }

    #[test]
    fn recovery_keeps_each_correction_until_the_last_error_is_fixed() {
        let mut context = Context::with_source(
            "function broken() { println(first_missing); println(second_missing); }".to_string(),
        );
        context.project_errors.push("Deux erreurs".to_string());
        let mut payload = ExecuteCodeRequest {
            code: "function broken() { println(1); println(second_missing); }".to_string(),
            allow_redefinitions: true,
            original_kind: Some("function".to_string()),
            original_name: Some("broken".to_string()),
        };
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
        assert!(!context.source_code.contains("first_missing"));
        assert!(context.source_code.contains("second_missing"));
        assert!(context.functions.is_empty());
        assert!(context.project_errors[0].contains("second_missing"));
        payload.code = "function broken() { println(1); println(2); }".to_string();
        let (mut candidate, ast) = prepare_recovery_deployment(&mut context, &payload)
            .unwrap()
            .unwrap();
        crate::validation::load_code_full(&mut candidate, &ast).unwrap();
        assert!(candidate.functions.contains_key("broken"));
        assert!(!candidate.source_code.contains("missing"));
        assert!(candidate.project_errors.is_empty());
    }

    #[test]
    fn recovery_accumulates_corrections_across_different_elements() {
        let mut context = Context::with_source(
            "function first() { println(first_missing); } function second() { println(second_missing); }".to_string(),
        );
        context.project_errors.push("Deux erreurs".to_string());
        let mut payload = ExecuteCodeRequest {
            code: "function first() { println(1); }".to_string(),
            allow_redefinitions: true,
            original_kind: Some("function".to_string()),
            original_name: Some("first".to_string()),
        };
        assert!(prepare_recovery_deployment(&mut context, &payload).is_err());
        payload.original_name = Some("second".to_string());
        payload.code = "function second() { println(2); }".to_string();
        let (mut candidate, ast) = prepare_recovery_deployment(&mut context, &payload)
            .unwrap()
            .unwrap();
        crate::validation::load_code_full(&mut candidate, &ast).unwrap();
        assert!(candidate.functions.contains_key("first"));
        assert!(candidate.functions.contains_key("second"));
        assert!(!candidate.source_code.contains("missing"));
    }

    fn context_with_referenced_instance() -> Context {
        let mut context = Context::new();
        context.global_section_names.insert(
            "equipment".to_string(),
            GlobalSection {
                name: "equipment".to_string(),
                instances: vec![("pump".to_string(), "Pump".to_string(), vec![])],
                byte_pos: 0,
                version: None,
            },
        );
        context.global_section_names.insert(
            "controls".to_string(),
            GlobalSection {
                name: "controls".to_string(),
                instances: vec![(
                    "controller".to_string(),
                    "Controller".to_string(),
                    vec![("pump_ref".to_string(), Expr::Identifier("pump".to_string()))],
                )],
                byte_pos: 0,
                version: None,
            },
        );
        context
    }

    #[test]
    fn execution_guard_rejects_removing_a_referenced_instance() {
        let context = context_with_referenced_instance();

        let error = referenced_removal_error(&context, &[], Some("global"), Some("equipment"))
            .expect("removing the section must be rejected while pump is referenced");

        assert!(error.contains("Exécution refusée"));
        assert!(error.contains("instance 'equipment.pump' (1 référence(s))"));
    }

    #[test]
    fn execution_guard_allows_removing_an_unreferenced_instance() {
        let mut context = Context::new();
        context.global_section_names.insert(
            "unused".to_string(),
            GlobalSection {
                name: "unused".to_string(),
                instances: vec![("pump".to_string(), "Pump".to_string(), vec![])],
                byte_pos: 0,
                version: None,
            },
        );

        assert!(referenced_removal_error(&context, &[], Some("global"), Some("unused")).is_none());
    }
}
