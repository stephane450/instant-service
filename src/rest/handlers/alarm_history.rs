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
//! Consultation paginée des occurrences disparues, acquittées ou non.
use crate::{
    context::Context,
    rest::auth_guard::AuthUser,
    runtime::alarm::{HistoryPage, HistoryQuery},
};
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use std::sync::Arc;
use crate::lock::Mutex;

pub(crate) async fn history(
    auth: AuthUser,
    State(context): State<Arc<Mutex<Context>>>,
    Query(filter): Query<HistoryQuery>,
) -> Result<Json<HistoryPage>, (StatusCode, String)> {
    auth.require_builtin("context.read_variables")?;
    let writer = context
        .lock()
        .unwrap()
        .alarm_catalog
        .lock()
        .unwrap()
        .writer()
        .map_err(|message| (StatusCode::SERVICE_UNAVAILABLE, message))?
        .ok_or((
            StatusCode::SERVICE_UNAVAILABLE,
            "Historique des alarmes indisponible".into(),
        ))?;
    writer
        .store
        .history(filter)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("Lecture de l’historique d’alarmes : {error}");
            (
                StatusCode::BAD_REQUEST,
                "Impossible de consulter l’historique des alarmes".into(),
            )
        })
}
