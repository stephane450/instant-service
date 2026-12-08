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
//! Endpoints d'authentification : login (+ défi MFA TOTP si activé), logout, session courante.
//! Le cookie de session est un identifiant opaque (UUID v4) résolu côté serveur dans
//! `rights::auth::SessionStore` ; aucune donnée sensible n'est stockée dans le cookie lui-même.

use axum::{
    extract::{ConnectInfo, State},
    http::StatusCode,
    Json,
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use crate::lock::Mutex;

use crate::context::Context;
use crate::rest::auth_guard::AuthUser;
use crate::rights::auth::{AuthenticatedLogin, LoginStep, SessionStore};
use crate::rights::users::hash_password;

const SESSION_COOKIE: &str = "is_session";

type AppState = (Arc<Mutex<Context>>, SessionStore);

fn lock_err() -> (StatusCode, String) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Impossible de verrouiller le contexte".to_string(),
    )
}

/// Message générique volontairement identique pour "utilisateur inconnu" et "mot de passe
/// invalide" (anti-enumération de comptes)
fn invalid_credentials() -> (StatusCode, String) {
    (
        StatusCode::UNAUTHORIZED,
        "Identifiants invalides".to_string(),
    )
}

pub(crate) fn session_cookie(value: String) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE, value))
        .http_only(true)
        .secure(true)
        .path("/")
        .same_site(SameSite::Lax)
        .build()
}

fn client_ip(connect_info: Option<ConnectInfo<SocketAddr>>) -> IpAddr {
    connect_info.map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |ConnectInfo(addr)| {
        addr.ip()
    })
}

/// Refuse (429) avant toute vérification si l'adresse est verrouillée après trop d'échecs.
fn check_rate_limit(sessions: &SessionStore, ip: IpAddr) -> Result<(), (StatusCode, String)> {
    sessions.login_limiter.check(ip).map_err(|remaining| {
        (
            StatusCode::TOO_MANY_REQUESTS,
            format!(
                "Trop de tentatives de connexion, réessayez dans {} s",
                remaining.as_secs().max(1)
            ),
        )
    })
}

#[derive(Debug, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub persistent_login: bool,
}

#[derive(Debug, Serialize)]
pub struct LoginResponse {
    pub persistent_login: bool,
    pub mfa_required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub challenge_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profiles: Option<Vec<String>>,
    #[serde(default)]
    pub must_change_password: bool,
}

pub async fn login_handler(
    State((ctx, sessions)): State<AppState>,
    connect_info: Result<ConnectInfo<SocketAddr>, axum::extract::rejection::ExtensionRejection>,
    jar: CookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(CookieJar, Json<LoginResponse>), (StatusCode, String)> {
    let ip = client_ip(connect_info.ok());
    check_rate_limit(&sessions, ip)?;

    let step = {
        let ctx = ctx.lock().map_err(|_| lock_err())?;
        ctx.users_config.user(&payload.username).and_then(|user| {
            sessions.authenticate_password(user, &payload.password, payload.persistent_login)
        })
    };
    let login = match step {
        Some(LoginStep::Authenticated(login)) => login,
        Some(LoginStep::MfaChallenge(challenge_id)) => {
            return Ok((
                jar,
                Json(LoginResponse {
                    persistent_login: false,
                    mfa_required: true,
                    challenge_id: Some(challenge_id),
                    username: None,
                    profiles: None,
                    must_change_password: false,
                }),
            ))
        }
        None => {
            sessions.login_limiter.record_failure(ip);
            sessions.record_login_failure(&payload.username);
            return Err(invalid_credentials());
        }
    };

    sessions.login_limiter.record_success(ip);
    finish_login(&ctx, &sessions, jar, login, payload.persistent_login).await
}

async fn finish_login(
    ctx: &Arc<Mutex<Context>>,
    sessions: &SessionStore,
    jar: CookieJar,
    login: AuthenticatedLogin,
    requested: bool,
) -> Result<(CookieJar, Json<LoginResponse>), (StatusCode, String)> {
    let username = login.username();
    let (user, permitted) = {
        let ctx = ctx.lock().map_err(|_| lock_err())?;
        let user = ctx
            .users_config
            .user(username)
            .filter(|u| u.active)
            .ok_or_else(invalid_credentials)?;
        (
            user.clone(),
            crate::rights::persistent::allowed(user, &ctx.rights_config),
        )
    };
    use crate::rest::persistent_login;
    persistent_login::revoke_cookie(sessions, &jar).await?;
    let jar = jar.remove(Cookie::build(persistent_login::COOKIE).path("/").build());
    let persistent = requested && permitted;
    let (session_id, jar) = if persistent {
        let store = sessions.persistent.as_ref().ok_or_else(|| {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Connexion persistante indisponible".to_string(),
            )
        })?;
        let (grant, raw) = store
            .create(&user)
            .await
            .map_err(persistent_login::storage_error)?;
        (
            sessions.create_persistent_session(&grant),
            jar.add(persistent_login::cookie(raw, grant.expires_at)),
        )
    } else {
        (sessions.create_session(login), jar)
    };
    if let Some(old) = jar.get(SESSION_COOKIE) {
        sessions.remove_session(old.value());
    }
    Ok((
        jar.add(session_cookie(session_id)),
        Json(LoginResponse {
            persistent_login: persistent,
            mfa_required: false,
            challenge_id: None,
            username: Some(user.username),
            profiles: Some(user.profiles),
            must_change_password: user.must_change_password,
        }),
    ))
}

#[derive(Debug, Deserialize)]
pub struct VerifyTotpRequest {
    pub challenge_id: String,
    pub code: String,
}

pub async fn verify_totp_handler(
    State((ctx, sessions)): State<AppState>,
    connect_info: Result<ConnectInfo<SocketAddr>, axum::extract::rejection::ExtensionRejection>,
    jar: CookieJar,
    Json(payload): Json<VerifyTotpRequest>,
) -> Result<(CookieJar, Json<LoginResponse>), (StatusCode, String)> {
    let ip = client_ip(connect_info.ok());
    check_rate_limit(&sessions, ip)?;

    let verified = {
        let ctx = ctx.lock().map_err(|_| lock_err())?;
        sessions.authenticate_totp(&payload.challenge_id, &payload.code, &ctx.users_config)
    };
    let Some((login, persistent_login)) = verified else {
        sessions.login_limiter.record_failure(ip);
        return Err(invalid_credentials());
    };
    sessions.login_limiter.record_success(ip);
    finish_login(&ctx, &sessions, jar, login, persistent_login).await
}

pub async fn logout_handler(
    State((_ctx, sessions)): State<AppState>,
    jar: CookieJar,
) -> Result<(CookieJar, Json<serde_json::Value>), (StatusCode, String)> {
    crate::rest::persistent_login::revoke_cookie(&sessions, &jar).await?;
    if let Some(cookie) = jar.get(SESSION_COOKIE) {
        if let Some(grant) = sessions
            .get_session(cookie.value())
            .and_then(|s| s.persistent_grant)
        {
            if let Some(store) = &sessions.persistent {
                store
                    .revoke(&grant)
                    .await
                    .map_err(crate::rest::persistent_login::storage_error)?;
            }
        }
        sessions.remove_session(cookie.value());
    }
    let jar = jar.remove(Cookie::build(SESSION_COOKIE).path("/").build());
    let jar = jar.remove(
        Cookie::build(crate::rest::persistent_login::COOKIE)
            .path("/")
            .build(),
    );
    Ok((jar, Json(serde_json::json!({"success": true}))))
}

#[derive(Debug, Deserialize)]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

/// Change le mot de passe de l'utilisateur de la session courante. N'exige aucun droit : il
/// faut pouvoir changer son mot de passe même avec `must_change_password = true` (qui bloque
/// justement tout le reste). Les autres sessions du compte sont fermées.
pub async fn change_password_handler(
    auth: AuthUser,
    State((ctx, sessions)): State<AppState>,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    if payload.new_password.len() < 8 {
        return Err((
            StatusCode::BAD_REQUEST,
            "Le nouveau mot de passe doit contenir au moins 8 caractères".to_string(),
        ));
    }

    {
        let mut ctx = ctx.lock().map_err(|_| lock_err())?;
        let user = ctx
            .users_config
            .users
            .iter_mut()
            .find(|u| u.username == auth.username)
            .ok_or_else(|| (StatusCode::NOT_FOUND, "Utilisateur introuvable".to_string()))?;
        if !user.verify_password(&payload.current_password) {
            return Err((
                StatusCode::UNAUTHORIZED,
                "Mot de passe actuel invalide".to_string(),
            ));
        }
        user.password_hash = hash_password(&payload.new_password).map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de hachage: {}", e),
            )
        })?;
        user.must_change_password = false;
        ctx.users_config.save().map_err(|e| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Erreur de sauvegarde: {}", e),
            )
        })?;
    }
    if let Some(store) = &sessions.persistent {
        store
            .revoke_user(&auth.username)
            .await
            .map_err(crate::rest::persistent_login::storage_error)?;
    }
    sessions.revoke_user_sessions(&auth.username, Some(&auth.session_id));
    Ok(Json(serde_json::json!({"success": true})))
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub username: String,
    pub profiles: Vec<String>,
    pub builtin_rights: Vec<String>,
    pub custom_rights: Vec<String>,
    pub must_change_password: bool,
}

pub async fn me_handler(auth: AuthUser) -> Json<MeResponse> {
    Json(MeResponse {
        username: auth.username,
        profiles: auth.profiles,
        builtin_rights: auth.builtin_rights.into_iter().collect(),
        custom_rights: auth.custom_rights.into_iter().collect(),
        must_change_password: auth.must_change_password,
    })
}
