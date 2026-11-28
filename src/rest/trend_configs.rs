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
//! Routes personnelles des configurations ; le stockage et la validation sont
//! delegues au sous-module afin de separer transport et persistance.

mod store;

use super::auth_guard::AuthUser;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
pub use store::Store;
use store::{storage_error, ApiError, Configuration, SavedConfiguration};

/// Ces routes ne donnent aucun droit de lecture des mesures : les endpoints
/// Historian/Energy/KPI conservent leurs propres controles a chaque chargement.
fn authorized_store(auth: &AuthUser, store: Option<Store>) -> Result<Store, ApiError> {
    auth.require_password_changed()?;
    if ![
        "context.read_variables",
        "energy.view",
        "energy.view_public",
    ]
    .iter()
    .any(|right| auth.has_builtin(right))
    {
        return Err((StatusCode::FORBIDDEN, "Acces aux courbes requis".into()));
    }
    store.ok_or_else(|| storage_error("Initialisation du stockage en echec"))
}

pub async fn list(
    auth: AuthUser,
    State(store): State<Option<Store>>,
) -> Result<Json<Vec<SavedConfiguration>>, ApiError> {
    Ok(Json(
        authorized_store(&auth, store)?.list(&auth.username).await?,
    ))
}

pub async fn create(
    auth: AuthUser,
    State(store): State<Option<Store>>,
    Json(configuration): Json<Configuration>,
) -> Result<(StatusCode, Json<SavedConfiguration>), ApiError> {
    let saved = authorized_store(&auth, store)?
        .save(&auth.username, None, configuration)
        .await?;
    Ok((StatusCode::CREATED, Json(saved)))
}

pub async fn update(
    auth: AuthUser,
    State(store): State<Option<Store>>,
    Path(id): Path<String>,
    Json(configuration): Json<Configuration>,
) -> Result<Json<SavedConfiguration>, ApiError> {
    Ok(Json(
        authorized_store(&auth, store)?
            .save(&auth.username, Some(id), configuration)
            .await?,
    ))
}

pub async fn delete(
    auth: AuthUser,
    State(store): State<Option<Store>>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    authorized_store(&auth, store)?
        .delete(&auth.username, &id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}
