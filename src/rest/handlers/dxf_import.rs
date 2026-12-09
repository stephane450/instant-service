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

//! Points d'entrée HTTP de l'import de fond de plan DXF du designer.
//!
//! Les handlers se contentent de vérifier le droit, de décoder la requête et de déporter
//! le travail, qui peut durer plus d'une seconde sur un gros plan, hors de l'exécuteur
//! asynchrone. Toute la logique est dans `editor::dxf_import`.

use super::editor_service_error;
use crate::dxf::Recipe;
use crate::editor::dxf_import;
use crate::editor::service::ServiceError;
use crate::rest::auth_guard::AuthUser;
use axum::body::Bytes;
use axum::extract::{Json, Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use serde::{Deserialize, Serialize};

/// Droit requis : l'import ne sert qu'à poser un fond dans une vue en édition.
const RIGHT: &str = "designer.edit_views";

#[derive(Deserialize)]
pub struct OpenQuery {
    /// Nom du fichier, conservé dans la recette pour mémoire.
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
pub struct RecipeRequest {
    recipe: Recipe,
}

#[derive(Deserialize)]
pub struct PickRequest {
    recipe: Recipe,
    x: f64,
    y: f64,
    #[serde(default = "default_tolerance")]
    tolerance: f64,
}

fn default_tolerance() -> f64 {
    5.0
}

#[derive(Serialize)]
struct PickResponse {
    picked: Option<crate::dxf::Picked>,
}

/// Exécute une opération du service hors de l'exécuteur et met en forme sa réponse.
async fn run<T: Serialize + Send + 'static>(work: impl FnOnce() -> Result<T, ServiceError> + Send + 'static) -> Response {
    match tokio::task::spawn_blocking(work).await {
        Ok(Ok(value)) => Json(value).into_response(),
        Ok(Err(error)) => editor_service_error(error).into_response(),
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "L'import DXF a été interrompu.".to_string()).into_response(),
    }
}

/// Le fichier arrive brut dans le corps : pas d'enveloppe multipart à décoder ni à copier.
pub async fn open_handler(auth: AuthUser, Query(query): Query<OpenQuery>, body: Bytes) -> Response {
    if let Err(error) = auth.require_builtin(RIGHT) {
        return error.into_response();
    }
    if body.is_empty() {
        return (StatusCode::BAD_REQUEST, "Le fichier DXF est vide.".to_string()).into_response();
    }
    let name: String = query.name.chars().filter(|c| !c.is_control()).take(255).collect();
    run(move || dxf_import::open(&auth.username, &name, &body)).await
}

pub async fn preview_handler(auth: AuthUser, Path(id): Path<String>, Json(request): Json<RecipeRequest>) -> Response {
    if let Err(error) = auth.require_builtin(RIGHT) {
        return error.into_response();
    }
    run(move || dxf_import::preview(&auth.username, &id, request.recipe)).await
}

pub async fn pick_handler(auth: AuthUser, Path(id): Path<String>, Json(request): Json<PickRequest>) -> Response {
    if let Err(error) = auth.require_builtin(RIGHT) {
        return error.into_response();
    }
    run(move || {
        dxf_import::pick(&auth.username, &id, request.recipe, [request.x, request.y], request.tolerance)
            .map(|picked| PickResponse { picked })
    })
    .await
}

pub async fn finalize_handler(auth: AuthUser, Path(id): Path<String>, Json(request): Json<RecipeRequest>) -> Response {
    if let Err(error) = auth.require_builtin(RIGHT) {
        return error.into_response();
    }
    run(move || dxf_import::finalize(&auth.username, &id, request.recipe)).await
}

pub async fn close_handler(auth: AuthUser, Path(id): Path<String>) -> Response {
    if let Err(error) = auth.require_builtin(RIGHT) {
        return error.into_response();
    }
    // La libération d'un gros dessin n'est pas instantanée : elle aussi quitte l'exécuteur.
    let _ = tokio::task::spawn_blocking(move || dxf_import::close(&auth.username, &id)).await;
    StatusCode::NO_CONTENT.into_response()
}
