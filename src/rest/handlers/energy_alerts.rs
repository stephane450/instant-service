use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use crate::energy::alerts::index::IndexValidationError;
use crate::energy::alerts::model::{
    AlertHealth, AlertHistoryFilter, AlertOccurrence, AlertTransition, PublicAlertsResponse,
};
use crate::energy::alerts::service::EnergyAlertManager;
use crate::rest::auth_guard::AuthUser;

type ApiError = (StatusCode, String);
type AlertState = State<Option<Arc<EnergyAlertManager>>>;

fn manager(state: Option<Arc<EnergyAlertManager>>) -> Result<Arc<EnergyAlertManager>, ApiError> {
    state.ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Registre d'alertes indisponible".into(),
    ))
}

fn storage_error(error: String) -> ApiError {
    eprintln!("[Energy] Erreur du registre d'alertes: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Operation impossible sur le registre d'alertes".into(),
    )
}

pub async fn alert_history_handler(
    auth: AuthUser,
    State(state): AlertState,
    Query(filter): Query<AlertHistoryFilter>,
) -> Result<Json<Vec<AlertOccurrence>>, ApiError> {
    auth.require_builtin("energy.view")?;
    if filter
        .from_ms
        .zip(filter.to_ms)
        .is_some_and(|(from, to)| from > to)
    {
        return Err((StatusCode::BAD_REQUEST, "Periode invalide".into()));
    }
    Ok(Json(
        manager(state)?
            .history(&filter)
            .await
            .map_err(storage_error)?,
    ))
}

pub async fn alert_journal_handler(
    auth: AuthUser,
    State(state): AlertState,
    Path(id): Path<String>,
) -> Result<Json<Vec<AlertTransition>>, ApiError> {
    auth.require_builtin("energy.view")?;
    manager(state)?
        .journal(&id)
        .await
        .map_err(storage_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Alerte introuvable".into()))
}

#[derive(Deserialize)]
pub struct AcknowledgeAlert {
    pub comment: Option<String>,
}

fn validated_comment(comment: Option<String>) -> Result<Option<String>, ApiError> {
    let comment = comment
        .map(|comment| comment.trim().to_owned())
        .filter(|comment| !comment.is_empty());
    if comment
        .as_ref()
        .is_some_and(|comment| comment.chars().count() > 2000)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Commentaire limite a 2000 caracteres".into(),
        ));
    }
    Ok(comment)
}

pub async fn validate_index_handler(
    auth: AuthUser,
    State(state): AlertState,
    Path(id): Path<String>,
    Json(payload): Json<AcknowledgeAlert>,
) -> Result<Json<AlertOccurrence>, ApiError> {
    auth.require_builtin("energy.acknowledge_alerts")?;
    auth.require_builtin("energy.view")?;
    manager(state)?
        .validate_index(&id, &auth.username, validated_comment(payload.comment)?)
        .await
        .map_err(|error| match error {
            IndexValidationError::Storage(error) => storage_error(error),
            IndexValidationError::NotIndex => (
                StatusCode::CONFLICT,
                "Cette alerte ne concerne pas une baisse d'index".into(),
            ),
            IndexValidationError::NotCurrent => (
                StatusCode::CONFLICT,
                "Cette occurrence n'est plus active pour ce compteur".into(),
            ),
        })?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Alerte introuvable".into()))
}

pub async fn acknowledge_alert_handler(
    auth: AuthUser,
    State(state): AlertState,
    Path(id): Path<String>,
    Json(payload): Json<AcknowledgeAlert>,
) -> Result<Json<AlertOccurrence>, ApiError> {
    auth.require_builtin("energy.acknowledge_alerts")?;
    auth.require_builtin("energy.view")?;
    let comment = validated_comment(payload.comment)?;
    manager(state)?
        .acknowledge(&id, &auth.username, comment)
        .await
        .map_err(storage_error)?
        .map(Json)
        .ok_or((StatusCode::NOT_FOUND, "Alerte introuvable".into()))
}

pub async fn alert_health_handler(
    auth: AuthUser,
    State(state): AlertState,
) -> Result<Json<AlertHealth>, ApiError> {
    auth.require_builtin("energy.view")?;
    Ok(Json(manager(state)?.health()))
}

pub async fn public_alerts_handler(
    auth: AuthUser,
    State(state): AlertState,
    Query(filter): Query<AlertHistoryFilter>,
) -> Result<Json<PublicAlertsResponse>, ApiError> {
    super::energy::require_energy_read(&auth)?;
    if filter
        .from_ms
        .zip(filter.to_ms)
        .is_some_and(|(from, to)| from > to)
    {
        return Err((StatusCode::BAD_REQUEST, "Periode invalide".into()));
    }
    let manager = manager(state)?;
    let events = manager.history(&filter).await.map_err(storage_error)?;
    let total = manager.count(&filter).await.map_err(storage_error)?;
    let active_count = manager
        .count(&AlertHistoryFilter {
            active: Some(true),
            ..Default::default()
        })
        .await
        .map_err(storage_error)?;
    Ok(Json(PublicAlertsResponse {
        events: events.into_iter().map(Into::into).collect(),
        health: manager.health().into(),
        total,
        active_count,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operator(rights: &[&str], must_change_password: bool) -> AuthUser {
        AuthUser {
            username: "operator".into(),
            profiles: Vec::new(),
            builtin_rights: rights.iter().map(|right| (*right).to_owned()).collect(),
            custom_rights: Default::default(),
            must_change_password,
            session_id: "isolated".into(),
        }
    }

    #[tokio::test]
    async fn index_validation_requires_both_rights_and_changed_password() {
        for (rights, password) in [
            (vec!["energy.view"], false),
            (vec!["energy.acknowledge_alerts"], false),
            (vec!["energy.view", "energy.acknowledge_alerts"], true),
        ] {
            let error = validate_index_handler(
                operator(&rights, password),
                State(None),
                Path("isolated".into()),
                Json(AcknowledgeAlert { comment: None }),
            )
            .await
            .unwrap_err();
            assert_eq!(error.0, StatusCode::FORBIDDEN);
        }
    }

    #[test]
    fn alert_comment_validation_trims_and_rejects_oversized_comments() {
        assert_eq!(
            validated_comment(Some("  checked  ".into())).unwrap(),
            Some("checked".into())
        );
        assert_eq!(validated_comment(Some("  ".into())).unwrap(), None);
        assert_eq!(
            validated_comment(Some("x".repeat(2001))).unwrap_err().0,
            StatusCode::BAD_REQUEST
        );
    }

    #[tokio::test]
    async fn index_validation_returns_conflict_for_other_alert_types() {
        let directory = tempfile::tempdir().unwrap();
        let manager = Arc::new(
            EnergyAlertManager::open(&directory.path().join("alerts.sqlite"))
                .await
                .unwrap(),
        );
        let meter: crate::energy::model::EnergyMeter = serde_json::from_value(serde_json::json!({
            "id": "isolated", "name": "Water", "unit": "L",
            "kind": {"Cumulative": {"context_path": "isolated.water", "unit_per_count": 1}},
            "alert_rules": [{"id": "maximum", "name": "Maximum", "metric": "consumption", "threshold": 10, "window_ms": 120000}]
        })).unwrap();
        let staged = manager.staged();
        staged.observe(&meter, &meter.alert_rules[0], 12.0, 1000);
        manager.commit(&staged).await.unwrap();
        let id = manager.events()[0].id.clone();
        let error = validate_index_handler(
            operator(&["energy.view", "energy.acknowledge_alerts"], false),
            State(Some(manager.clone())),
            Path(id.clone()),
            Json(AcknowledgeAlert { comment: None }),
        )
        .await
        .unwrap_err();
        assert_eq!(error.0, StatusCode::CONFLICT);
        assert!(manager.events()[0].active);
        assert_eq!(manager.journal(&id).await.unwrap().unwrap().len(), 1);
    }
}
