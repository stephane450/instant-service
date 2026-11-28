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
//! Adapte le catalogue et les courbes Historian au contrat HTTP.

use std::sync::Arc;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;

use crate::historian::{
    trend::{self, TrendQuery, TrendSamples},
    HistorianConfig, HistorianManager,
};
use crate::rest::auth_guard::AuthUser;

/// Liste les chemins stockés et abonnés après contrôle des droits.
pub async fn historian_paths_handler(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    State(manager): State<Option<Arc<HistorianManager>>>,
) -> Result<Json<Vec<String>>, (StatusCode, String)> {
    auth.require_builtin("context.read_variables")?;
    let config = config.ok_or_else(|| trend_error(trend::Error::Disabled))?;
    let client = trend::connect(&config).await.map_err(trend_error)?;
    let mut paths = client
        .list_paths()
        .await
        .map_err(|error| trend_error(trend::db_error(error)))?;
    if let Some(manager) = manager {
        paths.extend(
            manager
                .list_subscriptions()
                .into_iter()
                .map(|subscription| subscription.path),
        );
    }
    paths.sort();
    paths.dedup();
    Ok(Json(paths))
}

/// Lit une série arbitraire pour un utilisateur autorisé à lire le contexte.
pub async fn historian_samples_handler(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Query(query): Query<TrendQuery>,
) -> Result<Json<TrendSamples>, (StatusCode, String)> {
    auth.require_builtin("context.read_variables")?;
    trend::read_trend_samples(config.as_ref(), query)
        .await
        .map(Json)
        .map_err(trend_error)
}

/// Traduit les erreurs de lecture Historian en réponses HTTP stables.
pub(super) fn trend_error(error: trend::Error) -> (StatusCode, String) {
    let (status, message) = match error {
        trend::Error::Invalid => (
            StatusCode::BAD_REQUEST,
            "Chemin ou période invalide (timestamps en millisecondes)",
        ),
        trend::Error::Disabled => (StatusCode::SERVICE_UNAVAILABLE, "Historian désactivé"),
        trend::Error::Unavailable => (
            StatusCode::SERVICE_UNAVAILABLE,
            "Lecture Historian indisponible",
        ),
        trend::Error::TooManySamples => (
            StatusCode::UNPROCESSABLE_ENTITY,
            "Plus de 20 000 relevés : réduisez la période ou zoomez",
        ),
    };
    (status, message.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn repeated_connection_failures_still_return_service_unavailable() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        drop(listener);
        let mut config = HistorianConfig::default();
        config.questdb.pg_address = address;
        for _ in 0..2 {
            let error = match trend::connect(&config).await.map_err(trend_error) {
                Ok(_) => panic!("Unexpected successful connection"),
                Err(error) => error,
            };
            assert_eq!(error.0, StatusCode::SERVICE_UNAVAILABLE);
            assert_eq!(error.1, "Lecture Historian indisponible");
        }
    }

    fn energy_only_user() -> AuthUser {
        AuthUser {
            username: "occupant".into(),
            profiles: vec![],
            builtin_rights: ["energy.view_public".to_string()].into_iter().collect(),
            custom_rights: Default::default(),
            must_change_password: false,
            session_id: "test".into(),
        }
    }

    #[tokio::test]
    async fn energy_read_right_does_not_allow_the_generic_tag_catalogue() {
        let result = historian_paths_handler(energy_only_user(), State(None), State(None)).await;
        assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn energy_read_right_does_not_allow_arbitrary_historical_paths() {
        let result = historian_samples_handler(
            energy_only_user(),
            State(None),
            Query(TrendQuery {
                path: "private.variable".into(),
                from: 0,
                to: 1000,
            }),
        )
        .await;
        assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
    }
}
