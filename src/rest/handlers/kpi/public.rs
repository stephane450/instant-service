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
//! Expose les résultats KPI destinés à la vue occupant.

use axum::extract::{Query, State};
#[cfg(test)]
use axum::http::StatusCode;
use axum::Json;

use super::{project_error, ApiError, KpiPeriod};
use crate::energy::kpi::public::{self as kpi_public, PublicEvaluation};
#[cfg(test)]
use crate::energy::kpi::KpiConfig;
use crate::historian::HistorianConfig;
use crate::rest::auth_guard::AuthUser;

/// Contrôle le droit de lecture des résultats publics.
pub(super) fn require_read(auth: &AuthUser) -> Result<(), ApiError> {
    if auth.has_builtin("energy.view") || auth.has_builtin("energy.view_public") {
        Ok(())
    } else {
        auth.require_builtin("energy.view_public")
    }
}

/// Retourne la projection publique des KPI pour la période demandée.
pub async fn public_kpis_handler(
    auth: AuthUser,
    State(historian): State<Option<HistorianConfig>>,
    Query(period): Query<KpiPeriod>,
) -> Result<Json<PublicEvaluation>, ApiError> {
    require_read(&auth)?;
    kpi_public::evaluate(historian.as_ref(), period)
        .await
        .map(Json)
        .map_err(project_error)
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
    fn occupant_read_does_not_grant_configuration_access() {
        assert!(require_read(&user(&["energy.view_public"])).is_ok());
        assert!(require_read(&user(&["energy.view"])).is_ok());
        assert_eq!(
            require_read(&user(&[])).unwrap_err().0,
            StatusCode::FORBIDDEN
        );
        assert!(
            super::super::require_read(&user(&["energy.view_public"]), &KpiConfig::default())
                .is_err()
        );
    }
}
