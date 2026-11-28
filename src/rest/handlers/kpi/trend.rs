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
//! Expose le catalogue KPI et les tendances KPI et compteurs via HTTP.

use super::{project_error, public::require_read, ApiError, KpiPeriod};
use crate::{
    energy::kpi::{
        project::{self, KpiTag, MeterPeriod},
        TrendResult,
    },
    historian::HistorianConfig,
    rest::auth_guard::AuthUser,
};
use axum::{
    extract::{Path, Query, State},
    Json,
};

/// Retourne les KPI proposés dans le catalogue des tendances.
pub async fn tags(auth: AuthUser) -> Result<Json<Vec<KpiTag>>, ApiError> {
    require_read(&auth)?;
    project::tags().map(Json).map_err(project_error)
}

/// Retourne les échantillons de tendance du KPI demandé.
pub async fn samples(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Query(period): Query<KpiPeriod>,
) -> Result<Json<TrendResult>, ApiError> {
    require_read(&auth)?;
    project::samples(historian.as_ref(), &id, period)
        .await
        .map(Json)
        .map_err(project_error)
}

/// Retourne la tendance calendaire du compteur actif demandé.
pub async fn meter_samples(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Query(period): Query<MeterPeriod>,
) -> Result<Json<TrendResult>, ApiError> {
    require_read(&auth)?;
    project::meter_samples(historian.as_ref(), &id, period)
        .await
        .map(Json)
        .map_err(project_error)
}
