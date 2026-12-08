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
//! Lecture du buffer de l'éditeur : aucune exécution ni persistance ici.
mod source;

use crate::visitors::{runtime_visitor::RuntimeVisitor, visitor::StatementVisitor};
use crate::{ai::AiState, context::Context, rest::auth_guard::AuthUser};
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use std::{collections::HashSet, sync::Arc};
use crate::lock::Mutex;

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);

#[derive(Deserialize)]
pub struct Request {
    code: String,
}

#[derive(Serialize)]
pub struct Response {
    document: source::Document,
    parents: Vec<String>,
    inherited: Vec<source::Document>,
}

/// Le navigateur soumet son buffer, y compris les changements non déployés.
pub async fn describe_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(request): Json<Request>,
) -> Result<Json<Response>, (StatusCode, String)> {
    auth.require_builtin("editor.view")?;
    let document = source::describe(&request.code).map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let ctx = ctx.lock().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Contexte indisponible".into(),
        )
    })?;
    describe_in_context(&ctx, document)
        .map(Json)
        .map_err(|error| (StatusCode::BAD_REQUEST, error))
}

fn describe_in_context(ctx: &Context, mut document: source::Document) -> Result<Response, String> {
    // A draft cannot remove the read-only status of a currently locked/builtin template.
    document.locked |= ctx.templates.get(&document.name).is_some_and(|t| t.locked)
        || crate::runtime::builtin_measurements::is_io_template(&document.name)
        || ctx.builtin_types.contains(&document.name);
    let mut parents = Vec::new();
    for name in ctx.templates.keys() {
        if ctx.builtin_types.contains(name)
            || crate::runtime::builtin_measurements::is_io_template(name)
        {
            continue;
        }
        let mut seen = HashSet::from([document.name.clone()]);
        let mut current = Some(name.as_str());
        let mut valid = true;
        while let Some(candidate) = current {
            if !seen.insert(candidate.to_string()) {
                valid = false;
                break;
            }
            current = ctx
                .templates
                .get(candidate)
                .and_then(|t| t.parent.as_deref());
        }
        if valid {
            parents.push(name.clone());
        }
    }
    parents.sort();
    let mut inherited = Vec::new();
    let mut parent = document.parent.clone();
    let mut seen = HashSet::from([document.name.clone()]);
    while let Some(name) = parent {
        if !seen.insert(name.clone()) {
            break;
        }
        let Some(definition) = ctx.templates.get(&name) else {
            break;
        };
        let mut visitor = RuntimeVisitor::new();
        visitor.visit_template_def(definition);
        inherited.push(source::describe(visitor.get_output())?);
        parent = definition.parent.clone();
    }
    Ok(Response {
        document,
        parents,
        inherited,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_excludes_builtins_descendants_and_cycles_without_mutating_context() {
        let code = "template Base { attribute value: int; } template Pump extends Base {} template Child extends Pump {} template A extends B {} template B extends A {} locked template Locked {}";
        let mut ctx = Context::with_source(code.to_string());
        for statement in crate::validation::parse_code(code).unwrap() {
            if let crate::ast::Statement::TemplateDef(definition) = statement {
                ctx.templates.insert(definition.name.clone(), definition);
            }
        }
        let before = ctx.templates.clone();
        let response = describe_in_context(
            &ctx,
            source::describe("template Pump extends Base { attribute draft: bool; }").unwrap(),
        )
        .unwrap();
        assert_eq!(response.parents, ["Base", "Locked"]);
        assert_eq!(response.inherited.len(), 1);
        assert_eq!(response.inherited[0].name, "Base");
        assert_eq!(ctx.templates, before);
        assert_eq!(ctx.source_code, code);
        assert!(
            describe_in_context(&ctx, source::describe("template Locked {}").unwrap())
                .unwrap()
                .document
                .locked
        );
    }
}
