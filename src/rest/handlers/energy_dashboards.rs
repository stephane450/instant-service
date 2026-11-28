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
//! Adaptation HTTP des dashboards personnels : autorisation, statut et sérialisation.
//! La propriété est toujours issue de la session ; les accès non autorisés à un
//! identifiant existant répondent comme un identifiant absent.

use crate::{
    energy::dashboards::{
        model::{Dashboard, Definition},
        service, store,
    },
    historian::HistorianConfig,
    rest::auth_guard::AuthUser,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use serde::Deserialize;

type ApiError = (StatusCode, String);

fn error(error: store::Error) -> ApiError {
    match error {
        store::Error::NotFound => (StatusCode::NOT_FOUND, "Dashboard introuvable".into()),
        store::Error::Conflict => (StatusCode::CONFLICT, "Ce dashboard a changé dans un autre onglet. Conservez votre copie puis rechargez la version enregistrée.".into()),
        store::Error::Limit => (StatusCode::BAD_REQUEST, "Maximum 20 dashboards personnels".into()),
        store::Error::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        store::Error::Storage => (StatusCode::INTERNAL_SERVER_ERROR, "Stockage des dashboards indisponible".into()),
    }
}

pub async fn list(auth: AuthUser) -> Result<Json<Vec<Dashboard>>, ApiError> {
    auth.require_builtin("energy.view")?;
    tokio::task::spawn_blocking(move || store::list(&store::path(), &auth.username))
        .await
        .map_err(|_| error(store::Error::Storage))?
        .map(Json)
        .map_err(error)
}

pub async fn create(
    auth: AuthUser,
    Json(definition): Json<Definition>,
) -> Result<(StatusCode, Json<Dashboard>), ApiError> {
    auth.require_builtin("energy.view")?;
    let dashboard = tokio::task::spawn_blocking(move || {
        store::put(&store::path(), &auth.username, None, 0, definition)
    })
    .await
    .map_err(|_| error(store::Error::Storage))?
    .map_err(error)?;
    Ok((StatusCode::CREATED, Json(dashboard)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Update {
    revision: u64,
    definition: Definition,
}

pub async fn update(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(payload): Json<Update>,
) -> Result<Json<Dashboard>, ApiError> {
    auth.require_builtin("energy.view")?;
    tokio::task::spawn_blocking(move || {
        store::put(
            &store::path(),
            &auth.username,
            Some(&id),
            payload.revision,
            payload.definition,
        )
    })
    .await
    .map_err(|_| error(store::Error::Storage))?
    .map(Json)
    .map_err(error)
}

#[derive(Deserialize)]
pub struct Revision {
    revision: u64,
}

pub async fn delete(
    auth: AuthUser,
    Path(id): Path<String>,
    Query(query): Query<Revision>,
) -> Result<StatusCode, ApiError> {
    auth.require_builtin("energy.view")?;
    tokio::task::spawn_blocking(move || {
        store::delete(&store::path(), &auth.username, &id, query.revision)
    })
    .await
    .map_err(|_| error(store::Error::Storage))?
    .map_err(error)?;
    Ok(StatusCode::NO_CONTENT)
}

fn require_public_read(auth: &AuthUser) -> Result<(), ApiError> {
    auth.require_password_changed()?;
    if auth.has_builtin("energy.view") {
        Ok(())
    } else {
        auth.require_builtin("energy.view_public")
    }
}
pub async fn list_public(auth: AuthUser) -> Result<Json<Vec<Dashboard>>, ApiError> {
    require_public_read(&auth)?;
    tokio::task::spawn_blocking(|| store::list_public(&store::path()))
        .await
        .map_err(|_| error(store::Error::Storage))?
        .map(Json)
        .map_err(error)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicRequest {
    widget_id: String,
    period: Option<crate::energy::dashboards::model::Period>,
    location_id: Option<String>,
}
pub async fn evaluate_public(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Json(payload): Json<PublicRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    require_public_read(&auth)?;
    let dashboard = tokio::task::spawn_blocking(move || {
        store::list_public(&store::path())?
            .into_iter()
            .find(|d| d.id == id)
            .ok_or(store::Error::NotFound)
    })
    .await
    .map_err(|_| error(store::Error::Storage))?
    .map_err(error)?;
    let widget = dashboard
        .definition
        .widgets
        .into_iter()
        .find(|w| w.id == payload.widget_id)
        .ok_or_else(|| error(store::Error::NotFound))?;
    let mut settings = dashboard.definition.settings;
    if let Some(period) = payload.period {
        settings.period = period;
    }
    if settings.location_ids.is_empty() {
        if let Some(id) = payload.location_id.filter(|id| !id.is_empty()) {
            settings.location_ids = vec![id];
        }
    }
    evaluate_request(auth, historian, service::Request { settings, widget }).await
}
pub async fn evaluate(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Json(request): Json<service::Request>,
) -> Result<Json<serde_json::Value>, ApiError> {
    auth.require_builtin("energy.view")?;
    evaluate_request(auth, historian, request).await
}
async fn evaluate_request(
    auth: AuthUser,
    historian: Option<HistorianConfig>,
    request: service::Request,
) -> Result<Json<serde_json::Value>, ApiError> {
    request
        .widget
        .validate(&request.settings)
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    if request.widget.kind == "usage_tree" {
        let settings = request.settings.resolve(&request.widget.overrides);
        let bounds = crate::energy::dashboards::period::bounds(
            &settings.period,
            &settings.timezone,
            chrono::Utc::now().timestamp_millis(),
        )
        .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
        super::energy::require_energy_read(&auth)?;
        let result = crate::energy::consumption::evaluate(
            historian.as_ref(),
            crate::energy::consumption::ConsumptionQuery {
                from: bounds.from / 1000,
                to: bounds.to / 1000,
                location_id: settings.location_ids.first().cloned(),
                usage_id: settings.usage_ids.first().cloned(),
            },
        )
        .await
        .map_err(super::energy::consumption_error)?;
        let mut response =
            serde_json::to_value(result).map_err(|_| error(store::Error::Storage))?;
        response["timezone"] = serde_json::Value::String(settings.timezone);
        return Ok(Json(response));
    }
    service::evaluate(request, historian.as_ref())
        .await
        .map(|result| Json(serde_json::to_value(result).expect("serializable dashboard")))
        .map_err(|message| {
            (
                if message.starts_with("Lecture Historian") || message == "Historian desactive" {
                    StatusCode::SERVICE_UNAVAILABLE
                } else {
                    StatusCode::BAD_REQUEST
                },
                message,
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn published_dashboards_require_read_rights_and_changed_password() {
        assert!(require_public_read(&user(&["energy.view_public"], false)).is_ok());
        assert!(require_public_read(&user(&["energy.view"], false)).is_ok());
        assert!(require_public_read(&user(&[], false)).is_err());
        assert!(require_public_read(&user(&["energy.view_public"], true)).is_err());
        assert!(serde_json::from_value::<PublicRequest>(serde_json::json!({
            "widget_id": "w", "settings": {}, "widget": {}
        }))
        .is_err());
    }
    fn user(rights: &[&str], must_change_password: bool) -> AuthUser {
        AuthUser {
            username: "test".into(),
            profiles: vec![],
            builtin_rights: rights.iter().map(|s| s.to_string()).collect(),
            custom_rights: Default::default(),
            must_change_password,
            session_id: "test".into(),
        }
    }
    #[tokio::test]
    async fn occupants_and_forced_password_changes_cannot_access_personal_dashboards() {
        assert_eq!(
            list(user(&["energy.view_public"], false))
                .await
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            list(user(&["energy.view"], true)).await.unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            delete(
                user(&[], false),
                Path("id".into()),
                Query(Revision { revision: 1 })
            )
            .await
            .unwrap_err()
            .0,
            StatusCode::FORBIDDEN
        );
    }
}
