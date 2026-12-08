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
use crate::{
    context::Context,
    rest::{
        handlers::auth::*,
        persistent_login::{persistent_session_valid, renew, COOKIE},
    },
    rights::{
        auth::SessionStore,
        persistent::{Store, RIGHT},
        users::User,
        Profile,
    },
};
use axum::{
    extract::FromRef,
    routing::{get, post},
    Router,
};
use axum_extra::extract::cookie::{Cookie, SameSite};
use reqwest::{Client, Response as HttpResponse, StatusCode};
use serde_json::{json, Value};
use std::sync::Arc;
use crate::lock::Mutex;

#[derive(Clone)]
struct TestState {
    ctx: Arc<Mutex<Context>>,
    sessions: SessionStore,
}

impl FromRef<TestState> for SessionStore {
    fn from_ref(state: &TestState) -> Self {
        state.sessions.clone()
    }
}
impl FromRef<TestState> for Arc<Mutex<Context>> {
    fn from_ref(state: &TestState) -> Self {
        state.ctx.clone()
    }
}
impl FromRef<TestState> for (Arc<Mutex<Context>>, SessionStore) {
    fn from_ref(state: &TestState) -> Self {
        (state.ctx.clone(), state.sessions.clone())
    }
}

struct Server {
    state: TestState,
    url: String,
    task: tokio::task::JoinHandle<()>,
    _directory: tempfile::TempDir,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Server {
    async fn new(permitted: bool, mfa: bool) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let store = Store::open(&directory.path().join("sessions.sqlite"), 168)
            .await
            .unwrap();
        let mut ctx = Context::new();
        let mut user = User::new("operator", "test-password", vec!["planning".into()]).unwrap();
        if mfa {
            user.generate_totp_secret();
            user.totp_enabled = true;
        }
        ctx.users_config.users.push(user);
        ctx.rights_config.profiles.push(Profile {
            name: "planning".into(),
            description: String::new(),
            builtin_rights: if permitted {
                [RIGHT.to_string()].into_iter().collect()
            } else {
                Default::default()
            },
            custom_rights: Default::default(),
        });
        let state = TestState {
            ctx: Arc::new(Mutex::new(ctx)),
            sessions: SessionStore::new(8, 24).with_persistent(store),
        };
        let app = Router::new()
            .route("/api/auth/login", post(login_handler))
            .route("/api/auth/verify_totp", post(verify_totp_handler))
            .route("/api/auth/logout", post(logout_handler))
            .route("/api/auth/me", get(me_handler))
            .route(
                "/api/admin/users/{username}/revoke_persistent",
                post(crate::rest::handlers::rights::revoke_persistent_handler),
            )
            .with_state(state.clone())
            .layer(axum::middleware::from_fn_with_state(
                (state.ctx.clone(), state.sessions.clone()),
                renew,
            ));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let task = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        Self {
            state,
            url,
            task,
            _directory: directory,
        }
    }

    async fn login(&self, requested: bool) -> HttpResponse {
        Client::new().post(format!("{}/api/auth/login", self.url))
            .json(&json!({"username": "operator", "password": "test-password", "persistent_login": requested}))
            .send().await.unwrap()
    }

    async fn me(&self, cookies: &str) -> HttpResponse {
        Client::new()
            .get(format!("{}/api/auth/me", self.url))
            .header("Cookie", cookies)
            .send()
            .await
            .unwrap()
    }
}

fn issued(response: &HttpResponse, name: &str) -> Option<String> {
    response
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|header| Cookie::parse(header.to_str().unwrap()).ok())
        .find(|cookie| cookie.name() == name && !cookie.value().is_empty())
        .map(|cookie| cookie.value().to_string())
}

#[tokio::test]
async fn persistent_http_admin_revocation_requires_right_and_preserves_normal_sessions() {
    let server = Server::new(true, false).await;
    let response = server.login(true).await;
    let persistent_id = issued(&response, "is_session").unwrap();
    let response = server.login(false).await;
    let ordinary_id = issued(&response, "is_session").unwrap();
    let url = format!("{}/api/admin/users/operator/revoke_persistent", server.url);
    let response = Client::new()
        .post(&url)
        .header("Cookie", format!("is_session={ordinary_id}"))
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(server
        .me(&format!("is_session={persistent_id}"))
        .await
        .status()
        .is_success());
    server.state.ctx.lock().unwrap().rights_config.profiles[0]
        .builtin_rights
        .insert("admin.manage_profiles".into());
    let response = Client::new()
        .post(&url)
        .header("Cookie", format!("is_session={ordinary_id}"))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert_eq!(
        server
            .me(&format!("is_session={persistent_id}"))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(server
        .me(&format!("is_session={ordinary_id}"))
        .await
        .status()
        .is_success());
}

#[tokio::test]
async fn persistent_socket_validation_follows_revocation_and_account_changes() {
    let server = Server::new(true, false).await;
    let response = server.login(true).await;
    let session_id = issued(&response, "is_session").unwrap();
    assert!(
        persistent_session_valid(&server.state.ctx, &server.state.sessions, &session_id)
            .await
            .unwrap()
    );
    server.state.ctx.lock().unwrap().users_config.users[0].active = false;
    assert!(
        !persistent_session_valid(&server.state.ctx, &server.state.sessions, &session_id)
            .await
            .unwrap()
    );
    server.state.ctx.lock().unwrap().users_config.users[0].active = true;
    server
        .state
        .sessions
        .persistent
        .as_ref()
        .unwrap()
        .revoke_user("operator")
        .await
        .unwrap();
    assert!(
        !persistent_session_valid(&server.state.ctx, &server.state.sessions, &session_id)
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn persistent_validation_checks_owner_and_revokes_changed_credentials() {
    let server = Server::new(true, false).await;
    let response = server.login(true).await;
    let raw = issued(&response, COOKIE).unwrap();
    let store = server.state.sessions.persistent.as_ref().unwrap();
    let grant = store
        .validate_token(&raw, &server.state.ctx)
        .await
        .unwrap()
        .unwrap();

    // Une session ne peut pas emprunter l'autorisation d'un autre compte.
    assert!(store
        .validate_session(&grant.id, "other", &server.state.ctx)
        .await
        .unwrap()
        .is_none());
    assert!(store
        .validate_session(&grant.id, "operator", &server.state.ctx)
        .await
        .unwrap()
        .is_some());

    let original = {
        let mut ctx = server.state.ctx.lock().unwrap();
        let original = ctx.users_config.users[0].password_hash.clone();
        ctx.users_config.users[0].password_hash = "changed".into();
        original
    };
    assert!(store
        .validate_token(&raw, &server.state.ctx)
        .await
        .unwrap()
        .is_none());
    // Restaurer les identifiants ne doit pas restaurer l'autorisation révoquée.
    server.state.ctx.lock().unwrap().users_config.users[0].password_hash = original;
    assert!(store
        .validate_token(&raw, &server.state.ctx)
        .await
        .unwrap()
        .is_none());
    assert!(store
        .validate_session(&grant.id, "operator", &server.state.ctx)
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn persistent_http_login_reconnect_rotation_and_logout() {
    let server = Server::new(true, false).await;
    let response = server.login(true).await;
    assert!(response.status().is_success());
    let raw = issued(&response, COOKIE).unwrap();
    let session = issued(&response, "is_session").unwrap();
    for header in response.headers().get_all("set-cookie") {
        let cookie = Cookie::parse(header.to_str().unwrap()).unwrap();
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.secure(), Some(true));
        assert_eq!(cookie.same_site(), Some(SameSite::Lax));
        assert_eq!(cookie.path(), Some("/"));
        if cookie.name() == COOKIE {
            assert!((604_798..=604_800).contains(&cookie.max_age().unwrap().whole_seconds()));
        }
    }
    assert_eq!(
        response.json::<Value>().await.unwrap()["persistent_login"],
        true
    );
    assert!(server
        .me(&format!("is_session={session}"))
        .await
        .status()
        .is_success());
    // Sans cookie de session, comme apres fermeture puis reouverture du navigateur.
    let response = server.me(&format!("{COOKIE}={raw}")).await;
    assert!(response.status().is_success());
    let renewed = issued(&response, COOKIE).unwrap();
    assert_ne!(renewed, raw);
    let session = issued(&response, "is_session").unwrap();
    // Une requete parallele ne doit pas ecraser le cookie deja renouvele.
    let concurrent = server.me(&format!("{COOKIE}={raw}")).await;
    assert!(concurrent.status().is_success());
    assert!(issued(&concurrent, COOKIE).is_none());
    let cookies = format!("is_session={session}; {COOKIE}={renewed}");
    let response = Client::new()
        .post(format!("{}/api/auth/logout", server.url))
        .header("Cookie", &cookies)
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert_eq!(server.me(&cookies).await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        server.me(&format!("{COOKIE}={renewed}")).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn persistent_http_request_without_permission_preserves_ordinary_login() {
    let server = Server::new(false, false).await;
    let response = server.login(true).await;
    let session = issued(&response, "is_session").unwrap();
    assert!(issued(&response, COOKIE).is_none());
    assert_eq!(
        response.json::<Value>().await.unwrap()["persistent_login"],
        false
    );
    assert!(server
        .me(&format!("is_session={session}"))
        .await
        .status()
        .is_success());
    let server = Server::new(true, false).await;
    let response = server.login(false).await;
    assert!(issued(&response, COOKIE).is_none());
    assert_eq!(
        response.json::<Value>().await.unwrap()["persistent_login"],
        false
    );
    server.state.ctx.lock().unwrap().users_config.users[0].must_change_password = true;
    let response = server.login(true).await;
    assert!(issued(&response, COOKIE).is_none());
    assert_eq!(
        response.json::<Value>().await.unwrap()["must_change_password"],
        true
    );
}

#[tokio::test]
async fn persistent_http_revocation_rejects_already_open_sessions() {
    let server = Server::new(true, false).await;
    let response = server.login(true).await;
    let raw = issued(&response, COOKIE).unwrap();
    let session = issued(&response, "is_session").unwrap();
    let ordinary_response = server.login(false).await;
    let ordinary = issued(&ordinary_response, "is_session").unwrap();
    server
        .state
        .sessions
        .persistent
        .as_ref()
        .unwrap()
        .revoke_user("operator")
        .await
        .unwrap();
    assert_eq!(
        server.me(&format!("is_session={session}")).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        server.me(&format!("{COOKIE}={raw}")).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert!(server
        .me(&format!("is_session={ordinary}"))
        .await
        .status()
        .is_success());
    // La suppression du droit est aussi verifiee meme avant la purge durable.
    let response = server.login(true).await;
    let session = issued(&response, "is_session").unwrap();
    server.state.ctx.lock().unwrap().rights_config.profiles[0]
        .builtin_rights
        .clear();
    assert_eq!(
        server.me(&format!("is_session={session}")).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn persistent_http_mfa_is_required_and_choice_is_server_bound() {
    use totp_rs::{Algorithm, Secret, TOTP};
    let server = Server::new(true, true).await;
    let response = server.login(true).await;
    assert!(issued(&response, COOKIE).is_none());
    assert!(issued(&response, "is_session").is_none());
    let challenge = response.json::<Value>().await.unwrap()["challenge_id"].clone();
    let secret = server.state.ctx.lock().unwrap().users_config.users[0]
        .totp_secret
        .clone()
        .unwrap();
    let totp = TOTP::new(
        Algorithm::SHA1,
        6,
        1,
        30,
        Secret::Encoded(secret).to_bytes().unwrap(),
    )
    .unwrap();
    let response = Client::new()
        .post(format!("{}/api/auth/verify_totp", server.url))
        .json(&json!({"challenge_id": challenge, "code": totp.generate_current().unwrap()}))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    assert!(issued(&response, COOKIE).is_some());
    assert_eq!(
        response.json::<Value>().await.unwrap()["persistent_login"],
        true
    );
}
