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
//! Reconnexion transparente : ne modifie ni les droits ni les sessions ordinaires.

use axum::{
    extract::{Request, State},
    http::{header, HeaderValue, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use std::sync::Arc;
use crate::lock::Mutex;
use time::Duration;

use crate::{context::Context, rights::auth::SessionStore};

pub const COOKIE: &str = "is_persistent";
type ApiError = (StatusCode, String);

pub fn storage_error(error: sqlx::Error) -> ApiError {
    eprintln!("[Authentification] Stockage des connexions persistantes : {error}");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Impossible de gerer les connexions persistantes".into(),
    )
}

pub fn cookie(raw: String, expires_at: chrono::DateTime<chrono::Utc>) -> Cookie<'static> {
    Cookie::build((COOKIE, raw))
        .http_only(true)
        .secure(true)
        .same_site(SameSite::Lax)
        .path("/")
        .max_age(Duration::seconds(
            (expires_at - chrono::Utc::now()).num_seconds().max(0),
        ))
        .build()
}

pub async fn revoke_cookie(sessions: &SessionStore, jar: &CookieJar) -> Result<(), ApiError> {
    if let (Some(store), Some(raw)) = (&sessions.persistent, jar.get(COOKIE)) {
        store
            .revoke_token(raw.value())
            .await
            .map_err(storage_error)?;
    }
    Ok(())
}

pub async fn persistent_session_valid(
    ctx: &Arc<Mutex<Context>>,
    sessions: &SessionStore,
    session_id: &str,
) -> Result<bool, ApiError> {
    let Some(session) = sessions.get_session(session_id) else {
        return Ok(false);
    };
    let (Some(store), Some(id)) = (&sessions.persistent, session.persistent_grant) else {
        return Ok(false);
    };
    Ok(store
        .validate_session(&id, &session.username, ctx)
        .await
        .map_err(storage_error)?
        .is_some())
}

pub async fn renew(
    State((ctx, sessions)): State<(Arc<Mutex<Context>>, SessionStore)>,
    mut request: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let path = request.uri().path();
    if matches!(
        path,
        "/api/auth/login" | "/api/auth/verify_totp" | "/api/auth/logout"
    ) || !(path.starts_with("/api/") || path == "/ws")
    {
        return Ok(next.run(request).await);
    }
    let jar = CookieJar::from_headers(request.headers());
    if jar
        .get("is_session")
        .and_then(|c| sessions.get_session(c.value()))
        .is_some()
    {
        return Ok(next.run(request).await);
    }
    let (Some(store), Some(raw)) = (&sessions.persistent, jar.get(COOKIE)) else {
        return Ok(next.run(request).await);
    };
    let Some(grant) = store
        .validate_token(raw.value(), &ctx)
        .await
        .map_err(storage_error)?
    else {
        return Ok(next.run(request).await);
    };
    let rotated = store
        .rotate(&grant.id, raw.value())
        .await
        .map_err(storage_error)?;
    // Une revocation concurrente ou un jeton deja remplace ne doit pas creer de session.
    let Some(current) = store
        .validate_token(raw.value(), &ctx)
        .await
        .map_err(storage_error)?
    else {
        return Ok(next.run(request).await);
    };
    let session_id = sessions.create_persistent_session(&current);
    let mut jar = jar.add(super::handlers::auth::session_cookie(session_id));
    if let Some(raw) = rotated {
        jar = jar.add(cookie(raw, current.expires_at));
    }
    let cookies = jar
        .iter()
        .map(|c| format!("{}={}", c.name(), c.value()))
        .collect::<Vec<_>>()
        .join("; ");
    let value = HeaderValue::from_str(&cookies).map_err(|error| {
        eprintln!("[Authentification] Cookie de reconnexion invalide : {error}");
        (StatusCode::BAD_REQUEST, "Cookies invalides".into())
    })?;
    request.headers_mut().insert(header::COOKIE, value);
    Ok((jar, next.run(request).await).into_response())
}
