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
//! Transport HTTP des relevés : autorisation, résolution du compteur et erreurs publiques.
use crate::{
    energy::{config::EnergyMeters, readings},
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

fn meter(id: &str) -> Result<crate::energy::EnergyMeter, ApiError> {
    EnergyMeters::load_or_default(&EnergyMeters::path())
        .meters
        .into_iter()
        .find(|meter| meter.id == id)
        .ok_or((StatusCode::NOT_FOUND, "Compteur introuvable".into()))
}

pub async fn list(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Query(range): Query<readings::Range>,
) -> Result<Json<readings::repository::Page>, ApiError> {
    auth.require_builtin("energy.view")?;
    range
        .micros()
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let meter = meter(&id)?;
    let path = readings::series(&meter).map_err(|error| (StatusCode::CONFLICT, error))?;
    let config = config.filter(|config| config.enabled).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Historian désactivé".into(),
    ))?;
    readings::repository::read(&config, path, &range)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("[Energy] Lecture des relevés : {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Lecture des relevés indisponible".into(),
            )
        })
}

/// Les bornes de l'export sont celles de la période ; aucune limite d'écran n'est acceptée.
#[derive(Deserialize)]
pub struct ExportRange {
    pub from: i64,
    pub to: i64,
}

pub async fn export(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Query(period): Query<ExportRange>,
) -> Result<axum::response::Response, ApiError> {
    use axum::{body::Body, http::header, response::IntoResponse};
    auth.require_builtin("energy.view")?;
    let range = readings::Range {
        from: period.from,
        to: period.to,
        limit: 1,
    };
    range
        .micros()
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let meter = meter(&id)?;
    let path = readings::series(&meter).map_err(|error| (StatusCode::CONFLICT, error))?;
    let config = config.filter(|config| config.enabled).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Historian désactivé".into(),
    ))?;
    let stream = readings::repository::export(&config, path, &range)
        .await
        .map_err(|error| {
            eprintln!("[Energy] Export CSV : {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Export CSV indisponible".into(),
            )
        })?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"energy-releves-{}-{}.csv\"",
                    period.from, period.to
                ),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        Body::from_stream(stream),
    )
        .into_response())
}

#[derive(Deserialize)]
pub struct ImportRequest {
    pub csv: String,
}

/// Prévisualisation uniquement : aucune modification des relevés ni de leur configuration.
pub async fn preview(
    auth: AuthUser,
    Path(id): Path<String>,
    Json(request): Json<ImportRequest>,
) -> Result<Json<readings::import::Preview>, ApiError> {
    auth.require_builtin("energy.view")?;
    auth.require_builtin("energy.import_readings")?;
    let meter = meter(&id)?;
    readings::series(&meter).map_err(|error| (StatusCode::CONFLICT, error))?;
    Ok(Json(readings::import::prepare(&request.csv)))
}

/// Revalider le CSV côté serveur : aucun plan d'import fourni par le navigateur n'est fiable.
pub async fn apply(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Json(request): Json<ImportRequest>,
) -> Result<Json<readings::write::Outcome>, ApiError> {
    auth.require_builtin("energy.view")?;
    auth.require_builtin("energy.import_readings")?;
    let meter = meter(&id)?;
    let path = readings::series(&meter).map_err(|error| (StatusCode::CONFLICT, error))?;
    let config = config.filter(|config| config.enabled).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Historian désactivé".into(),
    ))?;
    readings::write::apply(&config, path, &request.csv, &auth.username)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("[Energy] Import des relevés : {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Préparation de l’écriture indisponible. Aucun relevé n’a été ajouté à la série cible.".into(),
            )
        })
}

/// Capacités explicites utilisées par l'interface ; les mutations refont le contrôle.
#[derive(serde::Serialize)]
pub struct Permissions {
    pub can_import: bool,
    pub can_edit: bool,
}
pub async fn permissions(auth: AuthUser) -> Result<Json<Permissions>, ApiError> {
    auth.require_builtin("energy.view")?;
    Ok(Json(Permissions {
        can_import: auth.has_builtin("energy.import_readings"),
        can_edit: auth.has_builtin("energy.edit_readings"),
    }))
}

/// Adapter la saisie unitaire au pipeline d'import après contrôle des droits.
/// La validation métier est partagée ; aucun SQL n'est construit dans le handler.
pub async fn add(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Json(request): Json<readings::add::Request>,
) -> Result<Json<readings::write::Outcome>, ApiError> {
    auth.require_builtin("energy.view")?;
    auth.require_builtin("energy.import_readings")?;
    let csv = request.csv().map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    apply(auth, State(config), Path(id), Json(ImportRequest { csv })).await
}

/// Résoudre la série et les droits côté serveur pour l'aperçu et la confirmation.
/// Le service métier vérifie l'empreinte et orchestre l'archivage logique.
pub async fn delete_period(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Json(request): Json<readings::delete::Request>,
) -> Result<Json<readings::delete::Outcome>, ApiError> {
    auth.require_builtin("energy.view")?;
    auth.require_builtin("energy.edit_readings")?;
    request.bounds().map_err(|e| (StatusCode::BAD_REQUEST, e))?;
    let meter = meter(&id)?;
    let path = readings::series(&meter).map_err(|e| (StatusCode::CONFLICT, e))?;
    let config = config.filter(|c| c.enabled).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Historian désactivé".into(),
    ))?;
    readings::delete::apply(&config, path, &request, &auth.username)
        .await
        .map(Json)
        .map_err(|e| {
            eprintln!("[Energy] Suppression : {e}");
            (StatusCode::SERVICE_UNAVAILABLE, e)
        })
}

pub async fn edit(
    auth: AuthUser,
    State(config): State<Option<HistorianConfig>>,
    Path(id): Path<String>,
    Json(request): Json<readings::edit::Request>,
) -> Result<Json<readings::edit::Outcome>, ApiError> {
    auth.require_builtin("energy.view")?;
    auth.require_builtin("energy.edit_readings")?;
    request
        .validate()
        .map_err(|error| (StatusCode::BAD_REQUEST, error))?;
    let meter = meter(&id)?;
    let path = readings::series(&meter).map_err(|error| (StatusCode::CONFLICT, error))?;
    let config = config.filter(|config| config.enabled).ok_or((
        StatusCode::SERVICE_UNAVAILABLE,
        "Historian désactivé".into(),
    ))?;
    readings::edit::apply(&config, path, &request, &auth.username)
        .await
        .map(Json)
        .map_err(|error| {
            eprintln!("[Energy] Correction de relevé : {error}");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Préparation de la correction indisponible. Aucune correction envoyée.".into(),
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn operator(right: &str, must_change_password: bool) -> AuthUser {
        AuthUser {
            username: "readings-test".into(),
            profiles: vec![],
            builtin_rights: BTreeSet::from([right.into()]),
            custom_rights: BTreeSet::new(),
            must_change_password,
            session_id: "readings-test".into(),
        }
    }

    #[tokio::test]
    async fn authorization_precedes_configuration_and_database_access() {
        for (right, password) in [("energy.view_public", false), ("energy.view", true)] {
            let result = list(
                operator(right, password),
                State(None),
                Path("missing".into()),
                Query(readings::Range {
                    from: 0,
                    to: 1,
                    limit: 1,
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
            let result = export(
                operator(right, password),
                State(None),
                Path("missing".into()),
                Query(ExportRange { from: 0, to: 1 }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
        for (right, password) in [
            ("energy.view", false),
            ("energy.view_public", false),
            ("energy.edit_meters", true),
        ] {
            let result = apply(
                operator(right, password),
                State(None),
                Path("missing".into()),
                Json(ImportRequest { csv: String::new() }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
            let result = preview(
                operator(right, password),
                Path("missing".into()),
                Json(ImportRequest { csv: String::new() }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
    }
    fn user(rights: &[&str], password: bool) -> AuthUser {
        let mut auth = operator("", password);
        auth.builtin_rights = rights.iter().map(|right| right.to_string()).collect();
        auth
    }
    fn edit_request() -> readings::edit::Request {
        readings::edit::Request {
            timestamp_us: 1,
            expected: crate::historian::DataValue::Float(1.),
            quality: crate::historian::Quality::Good,
            value: "2".into(),
            reason: "Correction".into(),
        }
    }
    #[tokio::test]
    async fn add_and_delete_require_their_respective_rights_before_project_access() {
        for rights in [
            vec!["energy.view"],
            vec!["energy.view", "energy.edit_readings"],
            vec!["energy.import_readings"],
        ] {
            let result = add(
                user(&rights, false),
                State(None),
                Path("missing".into()),
                Json(readings::add::Request {
                    timestamp: String::new(),
                    value: String::new(),
                    quality: String::new(),
                    value_type: String::new(),
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
        for (rights, password) in [
            (vec!["energy.view"], false),
            (vec!["energy.view", "energy.import_readings"], false),
            (vec!["energy.edit_readings"], false),
            (vec!["energy.view", "energy.edit_readings"], true),
        ] {
            let result = delete_period(
                user(&rights, password),
                State(None),
                Path("missing".into()),
                Json(readings::delete::Request {
                    from: 0,
                    to: 1,
                    reason: "test".into(),
                    token: None,
                }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
    }
    #[tokio::test]
    async fn write_permissions_are_independent_and_checked_before_accessing_the_project() {
        for rights in [
            vec!["energy.view"],
            vec!["energy.view", "energy.edit_meters"],
            vec!["energy.view", "energy.edit_readings"],
            vec!["energy.import_readings"],
        ] {
            let result = apply(
                user(&rights, false),
                State(None),
                Path("missing".into()),
                Json(ImportRequest { csv: String::new() }),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
        for (rights, password) in [
            (vec!["energy.view"], false),
            (vec!["energy.view", "energy.edit_meters"], false),
            (vec!["energy.view", "energy.import_readings"], false),
            (vec!["energy.edit_readings"], false),
            (vec!["energy.view", "energy.edit_readings"], true),
        ] {
            let result = edit(
                user(&rights, password),
                State(None),
                Path("missing".into()),
                Json(edit_request()),
            )
            .await;
            assert_eq!(result.err().unwrap().0, StatusCode::FORBIDDEN);
        }
        let Json(read) = permissions(user(&["energy.view", "energy.edit_meters"], false))
            .await
            .unwrap();
        assert!(!read.can_import && !read.can_edit);
        let Json(importer) = permissions(user(&["energy.view", "energy.import_readings"], false))
            .await
            .unwrap();
        assert!(importer.can_import && !importer.can_edit);
        let Json(editor) = permissions(user(&["energy.view", "energy.edit_readings"], false))
            .await
            .unwrap();
        assert!(!editor.can_import && editor.can_edit);
    }
}
