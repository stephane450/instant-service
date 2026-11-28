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
//! Transport CSV : aperçu authentifié, contrôle de révision et sauvegarde atomique.
//! Le serveur recalcule le plan à l’application au lieu de faire confiance
//! aux objets de compteurs transmis par le navigateur.
use crate::{
    energy::{
        config::csv as configuration_csv,
        csv::{
            self,
            store::{Snapshot, StoreError},
        },
    },
    historian::HistorianManager,
    rest::auth_guard::AuthUser,
};
use axum::{extract::State, http::StatusCode, Json};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

type ApiError = (StatusCode, String);
fn store_error(error: StoreError) -> ApiError {
    let status = if error.code == "PREVIEW_STALE" {
        StatusCode::CONFLICT
    } else {
        StatusCode::INTERNAL_SERVER_ERROR
    };
    (status, format!("{}: {}", error.code, error.message))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImportRequest {
    csv: String,
    expected_revision: Option<String>,
    #[serde(default)]
    create_missing_usages: bool,
}
#[derive(Serialize)]
pub struct Preview {
    revision: String,
    valid: bool,
    #[serde(flatten)]
    plan: csv::Plan,
}

/// Contrôle les droits et retourne le plan CSV sans sauvegarde.
pub async fn preview_handler(
    auth: AuthUser,
    Json(request): Json<ImportRequest>,
) -> Result<Json<Preview>, ApiError> {
    auth.require_builtin("energy.edit_meters")?;
    if request.create_missing_usages {
        auth.require_builtin("energy.edit_usages")?;
    }
    let (revision, plan) = configuration_csv::preview(&request.csv, request.create_missing_usages)
        .map_err(store_error)?;
    Ok(Json(Preview {
        revision,
        valid: plan.valid(),
        plan,
    }))
}

/// Applique le lot CSV recalculé pour la révision soumise.
pub async fn apply_handler(
    auth: AuthUser,
    State(historian): State<Option<Arc<HistorianManager>>>,
    Json(request): Json<ImportRequest>,
) -> Result<Json<Preview>, ApiError> {
    auth.require_builtin("energy.edit_meters")?;
    if request.create_missing_usages {
        auth.require_builtin("energy.edit_usages")?;
    }
    let (revision, plan) = configuration_csv::apply(
        &request.csv,
        request.expected_revision.as_deref(),
        request.create_missing_usages,
        historian.as_deref(),
    )
    .map_err(store_error)?;
    Ok(Json(Preview {
        revision,
        valid: plan.valid(),
        plan,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportRequest {
    ids: Option<Vec<String>>,
    #[serde(default)]
    include_ancestors: bool,
    #[serde(default)]
    clipboard: bool,
}
#[derive(Serialize)]
pub struct Export {
    csv: String,
    external_parents: usize,
}
/// Exporte les compteurs choisis depuis un instantané cohérent.
pub async fn export_handler(
    auth: AuthUser,
    Json(request): Json<ExportRequest>,
) -> Result<Json<Export>, ApiError> {
    auth.require_builtin("energy.view")?;
    let _guard = configuration_csv::lock().map_err(store_error)?;
    let snapshot = Snapshot::load_project().map_err(store_error)?;
    let (csv, external_parents) = csv::export::stringify_names(
        &snapshot.meters.meters,
        request.ids.as_deref(),
        request.include_ancestors,
        if request.clipboard { '\t' } else { ';' },
        &snapshot.usages,
        &snapshot.locations,
    )
    .map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    Ok(Json(Export {
        csv,
        external_parents,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn operator(right: &str, password: bool) -> AuthUser {
        AuthUser {
            username: "operator".into(),
            profiles: vec![],
            builtin_rights: [right.to_string()].into_iter().collect(),
            custom_rights: Default::default(),
            must_change_password: password,
            session_id: "csv-test".into(),
        }
    }
    #[tokio::test]
    async fn creating_usages_requires_usage_edit_permission() {
        let result = preview_handler(
            operator("energy.edit_meters", false),
            Json(ImportRequest {
                csv: String::new(),
                expected_revision: None,
                create_missing_usages: true,
            }),
        )
        .await;
        assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        let result = apply_handler(
            operator("energy.edit_meters", false),
            State(None),
            Json(ImportRequest {
                csv: String::new(),
                expected_revision: None,
                create_missing_usages: true,
            }),
        )
        .await;
        assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn routes_csv_exigent_les_droits_et_le_changement_du_mot_de_passe() {
        // Les refus doivent intervenir avant tout accès aux fichiers du projet.
        for (right, password) in [
            ("energy.view_public", false),
            ("energy.view", false),
            ("energy.edit_meters", true),
        ] {
            let result = preview_handler(
                operator(right, password),
                Json(ImportRequest {
                    csv: String::new(),
                    expected_revision: None,
                    create_missing_usages: false,
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
            let result = apply_handler(
                operator(right, password),
                State(None),
                Json(ImportRequest {
                    csv: String::new(),
                    expected_revision: None,
                    create_missing_usages: false,
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
        for (right, password) in [("energy.view_public", false), ("energy.view", true)] {
            let result = export_handler(
                operator(right, password),
                Json(ExportRequest {
                    ids: None,
                    include_ancestors: false,
                    clipboard: false,
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
    }
}
