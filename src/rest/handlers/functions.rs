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
//! Handlers pour les appels de fonctions

use super::super::models::{FunctionCallRequest, FunctionCallResponse};
use crate::ai::AiState;
use crate::ast::Value;
use crate::context::Context;
use crate::rest::auth_guard::AuthUser;
use axum::{extract::State, http::StatusCode, Json};
use std::sync::Arc;
use crate::lock::Mutex;

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);

/// Convertit une valeur JSON en Value du langage
pub fn json_to_value(json: &serde_json::Value) -> Value {
    match json {
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Integer(i)
            } else if let Some(f) = n.as_f64() {
                Value::Float(f)
            } else {
                Value::Integer(0)
            }
        }
        serde_json::Value::String(s) => Value::String(s.clone()),
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        _ => Value::Integer(0),
    }
}

/// Exécute une fonction dans le contexte
pub fn run_function(
    ctx: &mut Context,
    nom_fonction: &str,
    args: Vec<Value>,
) -> Result<Value, String> {
    ctx.call_function(nom_fonction, args)
        .map_err(|e| format!("{:?}", e))
}

/// Handler pour appeler une fonction
pub async fn call_function_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Json(payload): Json<FunctionCallRequest>,
) -> Result<Json<FunctionCallResponse>, (StatusCode, String)> {
    auth.require_builtin("context.call_functions")?;
    let mut ctx = ctx.lock().map_err(|_| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Impossible de verrouiller le contexte".to_string(),
        )
    })?;

    let args: Vec<Value> = payload.args.iter().map(json_to_value).collect();

    Ok(match run_function(&mut ctx, &payload.function, args) {
        Ok(result) => Json(FunctionCallResponse {
            success: true,
            result: Some(format!("{:?}", result)),
            error: None,
        }),
        Err(e) => Json(FunctionCallResponse {
            success: false,
            result: None,
            error: Some(e),
        }),
    })
}
