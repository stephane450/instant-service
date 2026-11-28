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

//! Lit les sources IS de l’éditeur et fournit les opérations partagées de validation des suppressions et de déploiement à chaud.

use crate::{
    context::Context,
    visitors::{runtime_visitor::RuntimeVisitor, visitor::StatementVisitor},
    xref::describe_symbol,
};

pub(crate) fn source(ctx: &Context, kind: &str, name: &str) -> Result<String, String> {
    if let Some(code) = unloaded_editor_source(ctx, kind, name) {
        return Ok(code);
    }
    let mut visitor = RuntimeVisitor::new();
    match kind {
        "global" => visitor.visit_global_section(
            ctx.global_section_names
                .get(name)
                .ok_or_else(|| format!("Section globale '{}' non trouvée", name))?,
        ),
        "template" => visitor.visit_template_def(
            ctx.templates
                .get(name)
                .ok_or_else(|| format!("Template '{}' non trouvé", name))?,
        ),
        "function" => visitor.visit_function_def(
            ctx.functions
                .get(name)
                .ok_or_else(|| format!("Fonction '{}' non trouvée", name))?,
        ),
        _ => return Err("Type d'objet inconnu (attendu: global, template, function)".to_string()),
    }
    Ok(visitor.get_output().to_string())
}

pub(crate) fn unloaded_editor_source(ctx: &Context, kind: &str, name: &str) -> Option<String> {
    if let Some(code) = ctx.editor_drafts.get(&(kind.to_string(), name.to_string())) {
        return Some(code.clone());
    }
    if ctx.project_errors.is_empty() {
        return None;
    }
    let statements = crate::validation::parse_code(&ctx.source_code).ok()?;
    let mut visitor = RuntimeVisitor::new();
    for statement in &statements {
        match statement {
            crate::ast::Statement::TemplateDef(definition)
                if kind == "template" && definition.name == name =>
            {
                visitor.visit_template_def(definition);
            }
            crate::ast::Statement::FunctionDef(definition)
                if kind == "function" && definition.name == name =>
            {
                visitor.visit_function_def(definition);
            }
            crate::ast::Statement::GlobalSection(definition)
                if kind == "global" && definition.name == name =>
            {
                visitor.visit_global_section(definition);
            }
            _ => continue,
        }
        return Some(visitor.get_output().to_string());
    }
    None
}

pub(crate) fn deploy_hot_reload(
    context: &mut Context,
    ast: &[crate::ast::Statement],
) -> Result<(), String> {
    crate::validation::validate_and_load_code(context, ast).map_err(|error| error.to_string())?;
    if context.functions.contains_key("main") {
        context
            .run_function("main")
            .map_err(|error| format!("Erreur d'exécution: {error}"))?;
    }
    Ok(())
}

pub(crate) fn referenced_removal_error(
    context: &Context,
    ast: &[crate::ast::Statement],
    original_kind: Option<&str>,
    original_name: Option<&str>,
) -> Option<String> {
    let impact = crate::xref::compute_impact(context, ast, original_kind, original_name);
    if impact.is_empty() {
        return None;
    }

    let symbols = impact
        .iter()
        .map(|entry| {
            format!(
                "{} ({} référence(s))",
                describe_symbol(&entry.changed_symbol),
                entry.referrers.len()
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Some(format!(
        "Exécution refusée : suppression ou renommage impossible, des symboles sont encore référencés : {}. Supprimez ou corrigez ces références avant de réessayer.",
        symbols
    ))
}
