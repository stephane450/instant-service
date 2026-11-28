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
//! Expose les routes Énergie pour les lieux, les usages, les compteurs et les alertes.
//! Délègue la configuration et le calcul des consommations aux services Energy.

use std::sync::Arc;

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;

use crate::energy::config::{
    service::{self as configuration, ErrorKind},
    EnergyLocations, EnergyMeters, EnergyUsages,
};
use crate::energy::{
    self,
    consumption::{self, ConsumptionQuery, ConsumptionResponse},
    trend::{self, EnergyMeterTrend, EnergyMeterTrendRange, EnergyTrendTag},
    EnergyMeter, EnergyUsage, LocationNode,
};
use crate::historian::HistorianManager;
use crate::rest::auth_guard::AuthUser;

/// Traduit les erreurs de configuration en conservant les statuts du CRUD.
fn configuration_error((kind, message): configuration::Error) -> (StatusCode, String) {
    let status = match kind {
        ErrorKind::Invalid => StatusCode::BAD_REQUEST,
        ErrorKind::Conflict => StatusCode::CONFLICT,
        ErrorKind::NotFound => StatusCode::NOT_FOUND,
        ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, message)
}

/// Lecture seule accessible à la fois à l'admin (`energy.view`) et à la vue occupant
/// (`energy.view_public`, sans accès à la configuration des compteurs/connexions).
pub(super) fn require_energy_read(auth: &AuthUser) -> Result<(), (StatusCode, String)> {
    auth.require_password_changed()?;
    if auth.has_builtin("energy.view") || auth.has_builtin("energy.view_public") {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'energy.view' ou 'energy.view_public'".to_string(),
        ))
    }
}

// ─── Localisations ──────────────────────────────────────────────────────────────

pub async fn list_locations_handler(
    auth: AuthUser,
) -> Result<Json<Vec<LocationNode>>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    Ok(Json(
        EnergyLocations::load_or_default(&EnergyLocations::path()).locations,
    ))
}

/// Crée une localisation et vérifie son parent.
pub async fn create_location_handler(
    auth: AuthUser,
    Json(payload): Json<LocationNode>,
) -> Result<Json<LocationNode>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_locations")?;
    configuration::create_location(payload)
        .map(Json)
        .map_err(configuration_error)
}

/// Met à jour une localisation et contrôle sa filiation.
pub async fn update_location_handler(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(payload): Json<LocationNode>,
) -> Result<Json<LocationNode>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_locations")?;
    configuration::update_location(id, payload)
        .map(Json)
        .map_err(configuration_error)
}

/// Supprime une localisation sans enfant ni compteur associé.
pub async fn delete_location_handler(
    auth: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_locations")?;
    configuration::delete_location(id).map_err(configuration_error)?;
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Usages énergétiques ────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateUsageRequest {
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

pub async fn list_usages_handler(
    auth: AuthUser,
) -> Result<Json<Vec<EnergyUsage>>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    Ok(Json(
        EnergyUsages::load_or_default(&EnergyUsages::path()).usages,
    ))
}

/// Ajoute un usage énergétique au référentiel.
pub async fn create_usage_handler(
    auth: AuthUser,
    Json(payload): Json<CreateUsageRequest>,
) -> Result<Json<EnergyUsage>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_usages")?;
    configuration::create_usage(payload.name, payload.color)
        .map(Json)
        .map_err(configuration_error)
}

/// Met à jour le nom et la couleur d’un usage.
pub async fn update_usage_handler(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(payload): Json<CreateUsageRequest>,
) -> Result<Json<EnergyUsage>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_usages")?;
    configuration::update_usage(id, payload.name, payload.color)
        .map(Json)
        .map_err(configuration_error)
}

/// Vérifie les références des compteurs et des tableaux de bord avant suppression.
pub async fn delete_usage_handler(
    auth: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_usages")?;
    configuration::delete_usage(id).map_err(configuration_error)?;
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Compteurs d'énergie ─────────────────────────────────────────────────────────

pub async fn integration_units_handler(
    auth: AuthUser,
) -> Result<Json<Vec<energy::units::Conversion>>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    Ok(Json(energy::units::catalogue()))
}

pub async fn list_meters_handler(
    auth: AuthUser,
) -> Result<Json<Vec<EnergyMeter>>, (StatusCode, String)> {
    auth.require_builtin("energy.view")?;
    Ok(Json(
        EnergyMeters::load_or_default(&EnergyMeters::path()).meters,
    ))
}

/// Valide et enregistre un nouveau compteur avant de l’abonner à Historian.
pub async fn create_meter_handler(
    auth: AuthUser,
    State(historian): State<Option<Arc<HistorianManager>>>,
    Json(payload): Json<EnergyMeter>,
) -> Result<Json<EnergyMeter>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_meters")?;
    configuration::create_meter(historian.as_deref(), payload)
        .map(Json)
        .map_err(configuration_error)
}

/// Remplace un compteur et réconcilie les abonnements après sauvegarde.
pub async fn update_meter_handler(
    auth: AuthUser,
    State(historian): State<Option<Arc<HistorianManager>>>,
    Path(id): Path<String>,
    Json(payload): Json<EnergyMeter>,
) -> Result<Json<EnergyMeter>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_meters")?;
    configuration::update_meter(historian.as_deref(), id, payload)
        .map(Json)
        .map_err(configuration_error)
}

/// Supprime un compteur sans enfant puis rétablit les abonnements partagés.
pub async fn delete_meter_handler(
    auth: AuthUser,
    State(historian): State<Option<Arc<HistorianManager>>>,
    Path(id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    auth.require_builtin("energy.edit_meters")?;
    configuration::delete_meter(historian.as_deref(), id).map_err(configuration_error)?;
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Consommation ────────────────────────────────────────────────────────────────

pub async fn list_energy_alerts_handler(
    auth: AuthUser,
    State(manager): State<Option<Arc<energy::alerting::EnergyAlertManager>>>,
) -> Result<Json<Vec<energy::alerting::EnergyAlertEvent>>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    let manager = manager.ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Registre d'alertes indisponible".to_string(),
    ))?;
    Ok(Json(manager.events().into_iter().map(Into::into).collect()))
}

/// Retourne le catalogue Énergie pour les utilisateurs autorisés à le consulter.
pub async fn energy_trend_tags_handler(
    auth: AuthUser,
) -> Result<Json<Vec<EnergyTrendTag>>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    Ok(Json(trend::tags()))
}

/// Retourne les métadonnées de tendance du compteur demandé.
pub async fn energy_meter_trend_handler(
    auth: AuthUser,
    Path(id): Path<String>,
) -> Result<Json<EnergyMeterTrend>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    trend::metadata(&id).map(Json).map_err(energy_trend_error)
}

/// Retourne les échantillons du compteur en conservant les droits Énergie.
pub async fn energy_meter_samples_handler(
    auth: AuthUser,
    State(config): State<Option<crate::historian::HistorianConfig>>,
    Path(id): Path<String>,
    Query(range): Query<EnergyMeterTrendRange>,
) -> Result<Json<crate::historian::trend::TrendSamples>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    trend::samples(config.as_ref(), &id, range)
        .await
        .map(Json)
        .map_err(energy_trend_error)
}

/// Traduit les erreurs Énergie et partage la traduction des erreurs Historian.
fn energy_trend_error(error: trend::Error) -> (StatusCode, String) {
    match error {
        trend::Error::NotFound => (StatusCode::NOT_FOUND, "Compteur introuvable".into()),
        trend::Error::Unmeasured => (
            StatusCode::CONFLICT,
            "Ce compteur ne possède pas de série mesurée".into(),
        ),
        trend::Error::Invalid(message) => (StatusCode::BAD_REQUEST, message),
        trend::Error::Historian(error) => super::historian::trend_error(error),
    }
}

/// Vérifie les droits de lecture puis délègue le calcul des consommations.
pub async fn get_consumption_handler(
    auth: AuthUser,
    State(historian): State<Option<crate::historian::HistorianConfig>>,
    Query(query): Query<ConsumptionQuery>,
) -> Result<Json<ConsumptionResponse>, (StatusCode, String)> {
    require_energy_read(&auth)?;
    consumption::evaluate(historian.as_ref(), query)
        .await
        .map(Json)
        .map_err(consumption_error)
}

/// Traduit les erreurs de calcul et de lecture Historian selon le contrat existant.
pub(super) fn consumption_error((kind, message): consumption::Error) -> (StatusCode, String) {
    let status = match kind {
        consumption::ErrorKind::Invalid => StatusCode::BAD_REQUEST,
        consumption::ErrorKind::Read => StatusCode::INTERNAL_SERVER_ERROR,
        consumption::ErrorKind::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
    };
    (status, message)
}

#[cfg(test)]
mod trend_tests {
    use super::*;

    #[tokio::test]
    async fn energy_tag_catalogue_denies_users_without_energy_read_rights() {
        let auth = AuthUser {
            username: "viewer".into(),
            profiles: vec![],
            builtin_rights: Default::default(),
            custom_rights: Default::default(),
            must_change_password: false,
            session_id: "test".into(),
        };
        assert_eq!(
            energy_trend_tags_handler(auth).await.err().unwrap().0,
            StatusCode::FORBIDDEN
        );
    }
}
