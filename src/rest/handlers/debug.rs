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
//! Adaptateur REST de l’explorateur : autorisation, délégation et traduction des erreurs.
//! Le parcours du runtime appartient au module `debug_context`.
#[cfg(test)]
mod tests;

use crate::{
    context::Context,
    debug_context::{self, BrowseError, BrowseQuery, BrowseResponse},
    rest::auth_guard::AuthUser,
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use std::sync::Arc;
use crate::lock::Mutex;

type ApiError = (StatusCode, String);

/// Traduit les erreurs du service sans introduire de dépendance HTTP dans le métier.
fn api_error(error: BrowseError) -> ApiError {
    match error {
        BrowseError::InvalidPath => (StatusCode::BAD_REQUEST, "Chemin JSON invalide".into()),
        BrowseError::QueryTooLong => (
            StatusCode::BAD_REQUEST,
            "Recherche ou chemin trop long".into(),
        ),
        BrowseError::Busy => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Objet occupé, réessayez au prochain rafraîchissement".into(),
        ),
        BrowseError::NotFound => (StatusCode::NOT_FOUND, "Chemin absent du contexte".into()),
    }
}

/// Les deux droits sont contrôlés avant toute lecture du contexte, même lors d’une recherche.
pub async fn browse_context_handler(
    auth: AuthUser,
    State(ctx): State<Arc<Mutex<Context>>>,
    Query(query): Query<BrowseQuery>,
) -> Result<Json<BrowseResponse>, ApiError> {
    auth.require_builtin("debug.view_context")?;
    auth.require_builtin("context.read_variables")?;
    browse_with_retry(&ctx, query)
        .await
        .map(Json)
        .map_err(api_error)
}

/// Une collision brève avec le moteur ne doit pas faire échouer tout le cycle UI.
/// Chaque parcours libère ses verrous avant le retour : l'attente asynchrone ne
/// conserve donc aucun verrou et reste bornée pour les objets durablement occupés.
async fn browse_with_retry(
    ctx: &Arc<Mutex<Context>>,
    query: BrowseQuery,
) -> Result<BrowseResponse, BrowseError> {
    use std::time::Duration;
    use tokio::time::{sleep, Instant};

    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match debug_context::browse(ctx, query.clone()) {
            Err(BrowseError::Busy) if Instant::now() < deadline => {
                sleep(Duration::from_millis(20)).await;
            }
            result => return result,
        }
    }
}
