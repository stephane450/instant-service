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
//! Endpoints admin pour la gestion des droits : utilisateurs, profils, droits custom,
//! et lecture du catalogue de droits builtin. Persistance via `RightsConfig`/`UsersConfig`
//! (project/security/*.json), rechargées en mémoire et sauvegardées à chaque mutation.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;
use crate::lock::Mutex;

use crate::context::Context;
use crate::rest::auth_guard::AuthUser;
use crate::rights::auth::SessionStore;
use crate::rights::users::{hash_password, User};
use crate::rights::{BuiltinRightsCatalog, CustomRight, Module, Profile};

type AppState = Arc<Mutex<Context>>;

fn lock_err() -> (StatusCode, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Impossible de verrouiller le contexte".to_string(),
    )
}

/// Lecture de la console droits/utilisateurs : "admin.view" suffit, "admin.manage_profiles" aussi
fn require_admin_read(auth: &AuthUser) -> Result<(), (StatusCode, String)> {
    auth.require_password_changed()?;
    if auth.has_builtin("admin.view") || auth.has_builtin("admin.manage_profiles") {
        Ok(())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            "Droit manquant: 'admin.view' ou 'admin.manage_profiles'".to_string(),
        ))
    }
}

/// Mutation de la console droits/utilisateurs (création/modification/suppression)
fn require_admin_manage(auth: &AuthUser) -> Result<(), (StatusCode, String)> {
    auth.require_builtin("admin.manage_profiles")
}

fn persistent_users(ctx: &Context) -> Vec<String> {
    ctx.users_config
        .users
        .iter()
        .filter(|user| crate::rights::persistent::allowed(user, &ctx.rights_config))
        .map(|user| user.username.clone())
        .collect()
}

async fn retain_persistent(
    sessions: &SessionStore,
    users: &[String],
) -> Result<(), (StatusCode, String)> {
    if let Some(store) = &sessions.persistent {
        store
            .retain_users(users)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    Ok(())
}

pub async fn revoke_persistent_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    {
        let ctx = ctx.lock().map_err(|_| lock_err())?;
        if ctx.users_config.user(&username).is_none() {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Utilisateur '{}' introuvable", username),
            ));
        }
    }
    if let Some(store) = &sessions.persistent {
        store
            .revoke_user(&username)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    sessions.revoke_persistent_sessions(&username);
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Utilisateurs ───────────────────────────────────────────────────────────────

/// Vue publique d'un utilisateur (jamais le hash du mot de passe ni le secret TOTP)
#[derive(Debug, Serialize)]
pub struct UserSummary {
    pub username: String,
    pub profiles: Vec<String>,
    pub active: bool,
    pub totp_enabled: bool,
    pub must_change_password: bool,
}

impl From<&User> for UserSummary {
    fn from(u: &User) -> Self {
        Self {
            username: u.username.clone(),
            profiles: u.profiles.clone(),
            active: u.active,
            totp_enabled: u.totp_enabled,
            must_change_password: u.must_change_password,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct CreateUserRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub profiles: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateUserRequest {
    pub profiles: Option<Vec<String>>,
    pub active: Option<bool>,
}

#[derive(Debug, Deserialize)]
pub struct ResetPasswordRequest {
    pub new_password: String,
}

pub async fn list_users_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
) -> Result<Json<Vec<UserSummary>>, (StatusCode, String)> {
    require_admin_read(&auth)?;
    let ctx = ctx.lock().map_err(|_| lock_err())?;
    Ok(Json(
        ctx.users_config
            .users
            .iter()
            .map(UserSummary::from)
            .collect(),
    ))
}

pub async fn create_user_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    Json(payload): Json<CreateUserRequest>,
) -> Result<Json<UserSummary>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    if payload.username.trim().is_empty() || payload.password.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Nom d'utilisateur et mot de passe requis".to_string(),
        ));
    }
    let mut ctx = ctx.lock().map_err(|_| lock_err())?;
    if ctx.users_config.user(&payload.username).is_some() {
        return Err((
            StatusCode::CONFLICT,
            format!("L'utilisateur '{}' existe déjà", payload.username),
        ));
    }
    let unknown_profiles: Vec<&String> = payload
        .profiles
        .iter()
        .filter(|p| ctx.rights_config.profile(p).is_none())
        .collect();
    if let Some(unknown) = unknown_profiles.first() {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Profil inconnu: '{}'", unknown),
        ));
    }
    let user = User::new(&payload.username, &payload.password, payload.profiles).map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de hachage: {}", e),
        )
    })?;
    let summary = UserSummary::from(&user);
    ctx.users_config.users.push(user);
    ctx.users_config.save().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de sauvegarde: {}", e),
        )
    })?;
    Ok(Json(summary))
}

pub async fn update_user_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(username): Path<String>,
    Json(payload): Json<UpdateUserRequest>,
) -> Result<Json<UserSummary>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    let (summary, permitted_users) = {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        if let Some(ref profiles) = payload.profiles {
            let unknown = profiles
                .iter()
                .find(|p| ctx.rights_config.profile(p).is_none());
            if let Some(unknown) = unknown {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("Profil inconnu: '{}'", unknown),
                ));
            }
        }
        let user = ctx
            .users_config
            .users
            .iter_mut()
            .find(|u| u.username == username)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    format!("Utilisateur '{}' introuvable", username),
                )
            })?;
        if let Some(profiles) = payload.profiles {
            user.profiles = profiles;
        }
        if let Some(active) = payload.active {
            user.active = active;
        }
        let summary = UserSummary::from(&*user);
        ctx.users_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
        if payload.active == Some(false) {
            sessions.revoke_user_sessions(&username, None);
        }
        (summary, persistent_users(&ctx))
    };
    retain_persistent(&sessions, &permitted_users).await?;
    Ok(Json(summary))
}

pub async fn reset_password_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(username): Path<String>,
    Json(payload): Json<ResetPasswordRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    if payload.new_password.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Le nouveau mot de passe ne peut pas être vide".to_string(),
        ));
    }
    {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        let new_hash = hash_password(&payload.new_password).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de hachage: {}", e),
            )
        })?;
        let user = ctx
            .users_config
            .users
            .iter_mut()
            .find(|u| u.username == username)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    format!("Utilisateur '{}' introuvable", username),
                )
            })?;
        user.password_hash = new_hash;
        ctx.users_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
        sessions.revoke_user_sessions(&username, None);
    }
    if let Some(store) = &sessions.persistent {
        store
            .revoke_user(&username)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    Ok(Json(serde_json::json!({"success": true})))
}

pub async fn delete_user_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(username): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        let before = ctx.users_config.users.len();
        ctx.users_config.users.retain(|u| u.username != username);
        if ctx.users_config.users.len() == before {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Utilisateur '{}' introuvable", username),
            ));
        }
        ctx.users_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
        sessions.revoke_user_sessions(&username, None);
    }
    if let Some(store) = &sessions.persistent {
        store
            .revoke_user(&username)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Profils ────────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateProfileRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub builtin_rights: BTreeSet<String>,
    #[serde(default)]
    pub custom_rights: BTreeSet<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateProfileRequest {
    pub description: Option<String>,
    pub builtin_rights: Option<BTreeSet<String>>,
    pub custom_rights: Option<BTreeSet<String>>,
}

pub async fn list_profiles_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
) -> Result<Json<Vec<Profile>>, (StatusCode, String)> {
    require_admin_read(&auth)?;
    let ctx = ctx.lock().map_err(|_| lock_err())?;
    Ok(Json(ctx.rights_config.profiles.clone()))
}

pub async fn create_profile_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    Json(payload): Json<CreateProfileRequest>,
) -> Result<Json<Profile>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    if payload.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Le nom du profil est requis".to_string(),
        ));
    }
    if let Some(unknown) = payload
        .builtin_rights
        .iter()
        .find(|id| !BuiltinRightsCatalog::exists(id))
    {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Droit builtin inconnu: '{}'", unknown),
        ));
    }
    let mut ctx = ctx.lock().map_err(|_| lock_err())?;
    if ctx.rights_config.profile(&payload.name).is_some() {
        return Err((
            StatusCode::CONFLICT,
            format!("Le profil '{}' existe déjà", payload.name),
        ));
    }
    let known_custom: HashSet<String> =
        ctx.rights_config.custom_right_names().into_iter().collect();
    if let Some(unknown) = payload
        .custom_rights
        .iter()
        .find(|n| !known_custom.contains(*n))
    {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Droit personnalisé inconnu: '{}'", unknown),
        ));
    }
    let profile = Profile {
        name: payload.name,
        description: payload.description,
        builtin_rights: payload.builtin_rights,
        custom_rights: payload.custom_rights,
    };
    ctx.rights_config.profiles.push(profile.clone());
    ctx.rights_config.save().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de sauvegarde: {}", e),
        )
    })?;
    Ok(Json(profile))
}

pub async fn update_profile_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(name): Path<String>,
    Json(payload): Json<UpdateProfileRequest>,
) -> Result<Json<Profile>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    if let Some(ref builtin_rights) = payload.builtin_rights {
        if let Some(unknown) = builtin_rights
            .iter()
            .find(|id| !BuiltinRightsCatalog::exists(id))
        {
            return Err((
                StatusCode::BAD_REQUEST,
                format!("Droit builtin inconnu: '{}'", unknown),
            ));
        }
    }
    let (result, permitted_users) = {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        if let Some(ref custom_rights) = payload.custom_rights {
            let known: HashSet<String> =
                ctx.rights_config.custom_right_names().into_iter().collect();
            if let Some(unknown) = custom_rights.iter().find(|n| !known.contains(*n)) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    format!("Droit personnalisé inconnu: '{}'", unknown),
                ));
            }
        }
        let profile = ctx
            .rights_config
            .profiles
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                (
                    StatusCode::NOT_FOUND,
                    format!("Profil '{}' introuvable", name),
                )
            })?;
        if let Some(description) = payload.description {
            profile.description = description;
        }
        if let Some(builtin_rights) = payload.builtin_rights {
            profile.builtin_rights = builtin_rights;
        }
        if let Some(custom_rights) = payload.custom_rights {
            profile.custom_rights = custom_rights;
        }
        let result = profile.clone();
        ctx.rights_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
        (result, persistent_users(&ctx))
    };
    retain_persistent(&sessions, &permitted_users).await?;
    Ok(Json(result))
}

pub async fn delete_profile_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    State(sessions): State<SessionStore>,
    Path(name): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    let permitted_users = {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        let before = ctx.rights_config.profiles.len();
        ctx.rights_config.profiles.retain(|p| p.name != name);
        if ctx.rights_config.profiles.len() == before {
            return Err((
                StatusCode::NOT_FOUND,
                format!("Profil '{}' introuvable", name),
            ));
        }
        ctx.rights_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
        persistent_users(&ctx)
    };
    retain_persistent(&sessions, &permitted_users).await?;
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Droits personnalisés ───────────────────────────────────────────────────────

#[derive(Debug, Deserialize)]
pub struct CreateCustomRightRequest {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct UpdateCustomRightRequest {
    pub description: String,
}

pub async fn list_custom_rights_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
) -> Result<Json<Vec<CustomRight>>, (StatusCode, String)> {
    require_admin_read(&auth)?;
    let ctx = ctx.lock().map_err(|_| lock_err())?;
    Ok(Json(ctx.rights_config.custom_rights.clone()))
}

pub async fn create_custom_right_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    Json(payload): Json<CreateCustomRightRequest>,
) -> Result<Json<CustomRight>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    if payload.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Le nom du droit est requis".to_string(),
        ));
    }
    let mut ctx = ctx.lock().map_err(|_| lock_err())?;
    if ctx
        .rights_config
        .custom_rights
        .iter()
        .any(|r| r.name == payload.name)
    {
        return Err((
            StatusCode::CONFLICT,
            format!("Le droit '{}' existe déjà", payload.name),
        ));
    }
    let right = CustomRight {
        name: payload.name,
        description: payload.description,
    };
    ctx.rights_config.custom_rights.push(right.clone());
    ctx.rights_config.save().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de sauvegarde: {}", e),
        )
    })?;
    Ok(Json(right))
}

pub async fn update_custom_right_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    Path(name): Path<String>,
    Json(payload): Json<UpdateCustomRightRequest>,
) -> Result<Json<CustomRight>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    let mut ctx = ctx.lock().map_err(|_| lock_err())?;
    let right = ctx
        .rights_config
        .custom_rights
        .iter_mut()
        .find(|r| r.name == name)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                format!("Droit '{}' introuvable", name),
            )
        })?;
    right.description = payload.description;
    let result = right.clone();
    ctx.rights_config.save().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de sauvegarde: {}", e),
        )
    })?;
    Ok(Json(result))
}

pub async fn delete_custom_right_handler(
    auth: AuthUser,
    State(ctx): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    require_admin_manage(&auth)?;
    let mut ctx = ctx.lock().map_err(|_| lock_err())?;
    let before = ctx.rights_config.custom_rights.len();
    ctx.rights_config.custom_rights.retain(|r| r.name != name);
    if ctx.rights_config.custom_rights.len() == before {
        return Err((
            StatusCode::NOT_FOUND,
            format!("Droit '{}' introuvable", name),
        ));
    }
    ctx.rights_config.save().map_err(|e| {
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("Erreur de sauvegarde: {}", e),
        )
    })?;
    Ok(Json(serde_json::json!({"success": true})))
}

// ─── Catalogue des droits builtin (lecture seule) ──────────────────────────────

#[derive(Debug, Serialize)]
pub struct BuiltinRightInfo {
    pub id: String,
    pub action: String,
    pub description: String,
}

#[derive(Debug, Serialize)]
pub struct BuiltinModuleRights {
    pub module: String,
    pub rights: Vec<BuiltinRightInfo>,
}

pub async fn list_builtin_rights_handler(
    auth: AuthUser,
) -> Result<Json<Vec<BuiltinModuleRights>>, (StatusCode, String)> {
    require_admin_read(&auth)?;
    let modules = [
        Module::Context,
        Module::Debug,
        Module::Runtime,
        Module::Editor,
        Module::Designer,
        Module::Schedulers,
        Module::Assistant,
        Module::Admin,
        Module::Acquisition,
        Module::Energy,
        Module::Opcua,
        Module::Security,
    ];
    let result = modules
        .iter()
        .map(|&module| {
            let rights: Vec<BuiltinRightInfo> = BuiltinRightsCatalog::for_module(module)
                .iter()
                .map(|r| {
                    let id = r.id();
                    BuiltinRightInfo {
                        id,
                        action: r.action.to_string(),
                        description: r.description.to_string(),
                    }
                })
                .collect();
            let module_name = rights
                .first()
                .map(|r| r.id.split('.').next().unwrap_or("").to_string())
                .unwrap_or_default();
            BuiltinModuleRights {
                module: module_name,
                rights,
            }
        })
        .collect();
    Ok(Json(result))
}
