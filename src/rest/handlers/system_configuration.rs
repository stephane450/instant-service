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
//! Adaptateur HTTP du service applicatif de configuration système.
//!
//! Seuls l’autorisation, l’extraction JSON et le mapping des erreurs sont traités
//! ici. La lecture, la validation et la sauvegarde appartiennent au module
//! `crate::system_configuration` et ne connaissent pas les statuts HTTP.

use crate::{
    rest::auth_guard::AuthUser,
    system_configuration::{self, Configuration, ConfigurationKind, ConfigurationUpdate, Error},
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};

/// La consultation est aussi sensible que l’écriture : `admin.view` ne suffit pas.
const RIGHT: &str = "admin.manage_configuration";
type ApiError = (StatusCode, String);
static SAVE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Centralise l’adaptation des erreurs métier au protocole HTTP.
fn to_http_error(error: Error) -> ApiError {
    let status = match &error {
        Error::UnknownConfiguration => StatusCode::NOT_FOUND,
        Error::Invalid(_) => StatusCode::BAD_REQUEST,
        Error::Conflict => StatusCode::CONFLICT,
        Error::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, error.to_string())
}

/// GET /api/admin/configuration/{name} : contrôle le droit avant tout accès disque.
pub async fn get_configuration(
    auth: AuthUser,
    Path(name): Path<String>,
) -> Result<Json<Configuration>, ApiError> {
    auth.require_builtin(RIGHT)?;
    let kind = ConfigurationKind::parse(&name).map_err(to_http_error)?;
    system_configuration::read(kind)
        .map(Json)
        .map_err(to_http_error)
}

/// PUT /api/admin/configuration/{name} : seule la borne persistante est appliquee a chaud.
pub async fn save_configuration(
    auth: AuthUser,
    State(sessions): State<crate::rights::auth::SessionStore>,
    Path(name): Path<String>,
    Json(request): Json<ConfigurationUpdate>,
) -> Result<Json<Configuration>, ApiError> {
    auth.require_builtin(RIGHT)?;
    let kind = ConfigurationKind::parse(&name).map_err(to_http_error)?;
    let _save_guard = SAVE_LOCK.lock().await;
    let configuration = system_configuration::save(kind, request).map_err(to_http_error)?;
    if let (Some(store), ConfigurationKind::Server) = (&sessions.persistent, kind) {
        let config: crate::rest::config::ServerConfig =
            serde_json::from_value(configuration.config.clone())
                .map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error.to_string()))?;
        store
            .set_max_hours(config.security.persistent_login_max_duration_hours)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    Ok(Json(configuration))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rest::config::ServerConfig;
    use serde_json::Value;
    use std::collections::BTreeSet;

    fn auth(rights: &[&str], must_change_password: bool) -> AuthUser {
        AuthUser {
            username: "test".into(),
            profiles: vec![],
            builtin_rights: rights.iter().map(|r| r.to_string()).collect(),
            custom_rights: BTreeSet::new(),
            must_change_password,
            session_id: "test".into(),
        }
    }
    fn server() -> Value {
        serde_json::to_value(ServerConfig::default()).unwrap()
    }

    #[tokio::test]
    async fn both_handlers_require_dedicated_right_before_accessing_files() {
        for rights in [vec![], vec!["admin.view"], vec!["admin.manage_profiles"]] {
            let error = get_configuration(auth(&rights, false), Path("unknown".into()))
                .await
                .err()
                .unwrap();
            assert_eq!(error.0, StatusCode::FORBIDDEN);
            let error = save_configuration(
                auth(&rights, false),
                State(crate::rights::auth::SessionStore::new(8, 24)),
                Path("unknown".into()),
                Json(ConfigurationUpdate {
                    config: server(),
                    revision: "".into(),
                }),
            )
            .await
            .err()
            .unwrap();
            assert_eq!(error.0, StatusCode::FORBIDDEN);
        }
        assert_eq!(
            get_configuration(auth(&[RIGHT], true), Path("unknown".into()))
                .await
                .err()
                .unwrap()
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            get_configuration(auth(&[RIGHT], false), Path("../../private".into()))
                .await
                .err()
                .unwrap()
                .0,
            StatusCode::NOT_FOUND
        );
        assert!(auth(&[RIGHT], false).require_builtin(RIGHT).is_ok());
    }

    #[test]
    fn translates_application_errors_into_http_responses() {
        for (error, status) in [
            (Error::UnknownConfiguration, StatusCode::NOT_FOUND),
            (
                Error::Invalid("champ invalide".into()),
                StatusCode::BAD_REQUEST,
            ),
            (Error::Conflict, StatusCode::CONFLICT),
            (
                Error::Storage("lecture impossible".into()),
                StatusCode::INTERNAL_SERVER_ERROR,
            ),
        ] {
            let expected_message = error.to_string();
            assert_eq!(to_http_error(error), (status, expected_message));
        }
    }
}
