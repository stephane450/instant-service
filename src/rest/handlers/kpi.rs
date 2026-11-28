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
//! Adapte la configuration et les évaluations KPI privées au contrat HTTP.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::Json;

use crate::energy::kpi::{
    config,
    project::{self, KpiPeriod},
    KpiConfig, KpiEvaluation, KpiSource,
};
use crate::historian::HistorianConfig;
use crate::rest::auth_guard::AuthUser;

type ApiError = (StatusCode, String);

mod public;
pub mod trend;
pub use public::public_kpis_handler;

/// Vérifie les droits privés et l’accès aux variables si une formule en dépend.
fn require_read(auth: &AuthUser, config: &KpiConfig) -> Result<(), ApiError> {
    auth.require_builtin("energy.view")?;
    if config
        .indicators
        .iter()
        .flat_map(|kpi| &kpi.inputs)
        .any(|input| matches!(input.source, KpiSource::Context { .. }))
    {
        auth.require_builtin("context.read_variables")?;
    }
    Ok(())
}

/// Retourne la configuration après vérification des droits sur ses sources.
pub async fn get_kpi_config_handler(auth: AuthUser) -> Result<Json<KpiConfig>, ApiError> {
    auth.require_builtin("energy.view")?;
    let config = KpiConfig::load().map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    require_read(&auth, &config)?;
    Ok(Json(config))
}

/// Enregistre la configuration après vérification des droits de modification.
pub async fn save_kpi_config_handler(
    auth: AuthUser,
    Json(config): Json<KpiConfig>,
) -> Result<Json<KpiConfig>, ApiError> {
    auth.require_builtin("energy.edit_meters")?;
    require_read(&auth, &config)?;
    config::save_project(&config).map_err(project_error)?;
    Ok(Json(config))
}

/// Évalue les KPI de la configuration du projet.
pub async fn evaluate_kpis_handler(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Query(period): Query<KpiPeriod>,
) -> Result<Json<KpiEvaluation>, ApiError> {
    auth.require_builtin("energy.view")?;
    let config = KpiConfig::load().map_err(|error| (StatusCode::INTERNAL_SERVER_ERROR, error))?;
    evaluate(&auth, historian, period, config).await.map(Json)
}

/// Évalue la configuration proposée sans l’enregistrer.
pub async fn preview_kpis_handler(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Query(period): Query<KpiPeriod>,
    Json(config): Json<KpiConfig>,
) -> Result<Json<KpiEvaluation>, ApiError> {
    evaluate(&auth, historian, period, config).await.map(Json)
}

/// Contrôle les droits sur la configuration avant de lancer son évaluation.
async fn evaluate(
    auth: &AuthUser,
    historian: Option<HistorianConfig>,
    period: KpiPeriod,
    config: KpiConfig,
) -> Result<KpiEvaluation, ApiError> {
    require_read(auth, &config)?;
    project::evaluate_private(&config, historian.as_ref(), period)
        .await
        .map_err(project_error)
}

/// Traduit les erreurs de l’évaluation et du référentiel en statuts HTTP.
fn project_error((kind, message): project::Error) -> ApiError {
    let status = match kind {
        project::ErrorKind::Invalid => StatusCode::BAD_REQUEST,
        project::ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
        project::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        project::ErrorKind::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(rights: &[&str]) -> AuthUser {
        AuthUser {
            username: "test".into(),
            profiles: vec![],
            builtin_rights: rights.iter().map(|right| right.to_string()).collect(),
            custom_rights: Default::default(),
            must_change_password: false,
            session_id: "test".into(),
        }
    }

    #[test]
    fn arbitrary_context_sources_require_variable_read_right() {
        let config: KpiConfig = serde_json::from_str(
            r#"{"indicators":[{
            "id":"a","name":"A","unit":"","formula":"x","inputs":[
                {"name":"x","type":"context","path":"private.value","aggregation":"last"}]}]}"#,
        )
        .unwrap();
        assert_eq!(
            require_read(&user(&["energy.view"]), &config)
                .unwrap_err()
                .0,
            StatusCode::FORBIDDEN
        );
        assert!(require_read(&user(&["energy.view", "context.read_variables"]), &config).is_ok());
        assert!(require_read(&user(&["energy.view_public"]), &KpiConfig::default()).is_err());
    }

    #[tokio::test]
    async fn constant_preview_does_not_need_historian() {
        let config: KpiConfig = serde_json::from_str(
            r#"{"indicators":[{
            "id":"a","name":"A","unit":"L/piece","formula":"120 / 40","inputs":[]}]}"#,
        )
        .unwrap();
        let result = evaluate(
            &user(&["energy.view"]),
            None,
            KpiPeriod { from: 0, to: 1000 },
            config,
        )
        .await
        .unwrap();
        assert_eq!(result.results[0].value, Some(3.0));
        assert!(result.coverage.is_empty());
    }
}
