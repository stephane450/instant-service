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
//! Sessions d'authentification (login/logout) et défis MFA TOTP en attente.
//!
//! Stockage en mémoire, volontairement séparé du `Context` (recréé à chaque hot reload
//! de projet) : une session ne doit pas expirer juste parce que le code du projet a été
//! rechargé. Le serveur REST (`src/rest.rs`) porte l'unique `SessionStore` de l'instance.

use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;
use std::sync::Arc;
use crate::lock::Mutex;
use uuid::Uuid;

use super::rate_limit::{LoginRateLimitConfig, LoginRateLimiter};

/// Session pleinement authentifiée (après mot de passe, et TOTP si activé). Ne porte que
/// l'identité : profils, statut actif et `must_change_password` sont relus à chaque requête
/// depuis `UsersConfig` (cf. `AuthUser`), pour qu'une modification du compte prenne effet
/// immédiatement sur les sessions ouvertes.
#[derive(Debug, Clone)]
pub struct AuthSession {
    pub username: String,
    pub persistent_grant: Option<String>,
    pub(crate) assistant: Arc<tokio::sync::Mutex<crate::ai::agent::session::AssistantSession>>,
    #[cfg(not(windows))]
    pub(crate) chatgpt: Arc<crate::ai::providers::chatgpt::ChatGptSession>,
    expires_at: DateTime<Utc>,
    /// Borne absolue, non prolongée par l'activité (contrairement à `expires_at`)
    max_expires_at: DateTime<Utc>,
}

impl AuthSession {
    fn is_expired(&self, now: DateTime<Utc>) -> bool {
        self.expires_at < now || self.max_expires_at < now
    }
}

/// Défi MFA en attente, entre la vérification du mot de passe et celle du code TOTP
#[derive(Debug, Clone)]
struct PendingMfaChallenge {
    username: String,
    persistent_login: bool,
    expires_at: DateTime<Utc>,
}

/// Preuve opaque produite uniquement après vérification des facteurs requis.
/// Les champs privés interdisent sa fabrication par les handlers.
pub struct AuthenticatedLogin {
    username: String,
}

impl AuthenticatedLogin {
    pub fn username(&self) -> &str {
        &self.username
    }
}

/// Un défi MFA ne constitue pas une preuve permettant de créer une session.
pub enum LoginStep {
    Authenticated(AuthenticatedLogin),
    MfaChallenge(String),
}

#[derive(Clone)]
pub struct SessionStore {
    pub persistent: Option<super::persistent::Store>,
    sessions: Arc<Mutex<HashMap<String, AuthSession>>>,
    challenges: Arc<Mutex<HashMap<String, PendingMfaChallenge>>>,
    session_duration: Duration,
    session_max_duration: Duration,
    pub login_limiter: LoginRateLimiter,
    journal: Option<Arc<crate::journal::Journal>>,
}

impl SessionStore {
    /// `session_duration_hours` : inactivité tolérée (fenêtre glissante) ;
    /// `session_max_duration_hours` : durée de vie maximale, quelle que soit l'activité.
    pub fn new(session_duration_hours: u64, session_max_duration_hours: u64) -> Self {
        Self {
            persistent: None,
            sessions: Arc::new(Mutex::new(HashMap::new())),
            challenges: Arc::new(Mutex::new(HashMap::new())),
            session_duration: Duration::hours(session_duration_hours as i64),
            session_max_duration: Duration::hours(
                session_max_duration_hours.max(session_duration_hours) as i64,
            ),
            login_limiter: LoginRateLimiter::new(LoginRateLimitConfig::default()),
            journal: None,
        }
    }

    pub fn with_login_rate_limit(mut self, config: LoginRateLimitConfig) -> Self {
        self.login_limiter = LoginRateLimiter::new(config);
        self
    }

    pub fn with_persistent(mut self, store: super::persistent::Store) -> Self {
        self.persistent = Some(store);
        self
    }

    pub fn with_journal(mut self, journal: Arc<crate::journal::Journal>) -> Self {
        self.journal = Some(journal);
        self
    }

    fn record(&self, event: crate::journal::model::LogEvent) {
        if let Some(journal) = &self.journal {
            journal.record(event);
        }
    }

    pub fn record_login_failure(&self, username: &str) {
        self.record(crate::journal::events::login_failed(username));
    }

    fn sessions(&self) -> crate::lock::MutexGuard<'_, HashMap<String, AuthSession>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn challenges(&self) -> crate::lock::MutexGuard<'_, HashMap<String, PendingMfaChallenge>> {
        self.challenges.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Crée une session pleinement authentifiée et retourne son identifiant (à poser en cookie).
    /// Purge au passage les sessions et défis MFA expirés (borne mémoire).
    /// Le mode est fixé avant insertion et journalisation pour éviter un événement
    /// classique suivi d'une conversion en session persistante.
    fn insert_session(&self, username: &str, grant: Option<&super::persistent::Grant>) -> String {
        let now = Utc::now();
        let id = Uuid::new_v4().to_string();
        let session = AuthSession {
            username: username.to_string(),
            persistent_grant: grant.map(|grant| grant.id.clone()),
            assistant: Arc::default(),
            #[cfg(not(windows))]
            chatgpt: Arc::default(),
            expires_at: grant.map_or(now + self.session_duration, |grant| {
                (now + self.session_duration).min(grant.expires_at)
            }),
            max_expires_at: grant.map_or(now + self.session_max_duration, |grant| {
                (now + self.session_max_duration).min(grant.expires_at)
            }),
        };
        let mut sessions = self.sessions();
        let mut expired = Vec::new();
        sessions.retain(|_, session| {
            if session.is_expired(now) {
                expired.push(session.username.clone());
                false
            } else {
                true
            }
        });
        sessions.insert(id.clone(), session);
        drop(sessions);
        self.challenges().retain(|_, c| c.expires_at >= now);
        for username in expired {
            self.record(crate::journal::events::user_logged_out(
                &username, "expired",
            ));
        }
        self.record(crate::journal::events::user_logged_in(
            username,
            grant.is_some(),
        ));
        id
    }

    /// Récupère une session valide et prolonge son expiration glissante (jamais au-delà de la
    /// durée maximale). Retire et journalise la session si elle a expiré.
    pub fn get_session(&self, id: &str) -> Option<AuthSession> {
        self.lookup_session(id, true)
    }

    /// Lecture sans renouvellement pour les contrôles périodiques des flux ouverts.
    pub(crate) fn lookup_session(&self, id: &str, touch: bool) -> Option<AuthSession> {
        let now = Utc::now();
        let mut sessions = self.sessions();
        if sessions.get(id)?.is_expired(now) {
            let session = sessions.remove(id).unwrap();
            drop(sessions);
            self.record(crate::journal::events::user_logged_out(
                &session.username,
                "expired",
            ));
            return None;
        }
        let session = sessions.get_mut(id)?;
        if touch {
            session.expires_at = (now + self.session_duration).min(session.max_expires_at);
        }
        Some(session.clone())
    }

    pub fn remove_session(&self, id: &str) {
        self.remove_session_with_reason(id, "logout");
    }

    pub fn create_persistent_session(&self, grant: &super::persistent::Grant) -> String {
        self.insert_session(&grant.username, Some(grant))
    }

    pub fn revoke_persistent_sessions(&self, username: &str) {
        self.sessions().retain(|_, session| {
            session.username != username || session.persistent_grant.is_none()
        });
        self.record(crate::journal::events::user_logged_out(
            username,
            "persistent_revoked",
        ));
    }

    pub fn remove_session_with_reason(&self, id: &str, reason: &str) {
        let session = self.sessions().remove(id);
        if let Some(session) = session {
            self.record(crate::journal::events::user_logged_out(
                &session.username,
                reason,
            ));
        }
    }

    /// Ferme toutes les sessions d'un utilisateur, sauf éventuellement `except` (la session
    /// courante, après un changement de mot de passe par l'utilisateur lui-même).
    pub fn revoke_user_sessions(&self, username: &str, except: Option<&str>) {
        self.challenges()
            .retain(|_, challenge| challenge.username != username);
        let mut revoked = 0;
        {
            self.sessions().retain(|id, s| {
                let keep = s.username != username || Some(id.as_str()) == except;
                if !keep {
                    revoked += 1;
                }
                keep
            });
        }
        for _ in 0..revoked {
            self.record(crate::journal::events::user_logged_out(username, "revoked"));
        }
    }

    /// Crée un défi MFA temporaire (5 minutes) en attendant la saisie du code TOTP.
    #[cfg(test)]
    pub fn create_challenge(&self, username: &str) -> String {
        self.create_login_challenge(username, false)
    }

    fn create_login_challenge(&self, username: &str, persistent_login: bool) -> String {
        let id = Uuid::new_v4().to_string();
        let challenge = PendingMfaChallenge {
            username: username.to_string(),
            persistent_login,
            expires_at: Utc::now() + Duration::minutes(5),
        };
        self.challenges().insert(id.clone(), challenge);
        id
    }

    /// Consomme (à usage unique) un défi MFA s'il existe et n'a pas expiré.
    #[cfg(test)]
    pub fn take_challenge(&self, id: &str) -> Option<String> {
        self.take_login_challenge(id).map(|(username, _)| username)
    }

    fn take_login_challenge(&self, id: &str) -> Option<(String, bool)> {
        let challenge = self.challenges().remove(id)?;
        if challenge.expires_at < Utc::now() {
            return None;
        }
        Some((challenge.username, challenge.persistent_login))
    }
}

/// Vérifie un code TOTP à 6 chiffres (SHA1, période 30s, tolérance ±1 pas) contre un secret base32.
pub fn verify_totp_code(secret_base32: &str, code: &str) -> bool {
    use totp_rs::{Algorithm, Secret, TOTP};
    let Ok(bytes) = Secret::Encoded(secret_base32.to_string()).to_bytes() else {
        return false;
    };
    let Ok(totp) = TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes) else {
        return false;
    };
    totp.check_current(code).unwrap_or(false)
}

impl SessionStore {
    /// Vérifie le mot de passe et exige le second facteur lorsqu'il est activé.
    /// Le demandeur ne peut obtenir une preuve complète en sautant l'étape MFA.
    pub fn authenticate_password(
        &self,
        user: &super::users::User,
        password: &str,
        persistent: bool,
    ) -> Option<LoginStep> {
        if !user.active || !user.verify_password(password) {
            return None;
        }
        Some(if user.totp_enabled {
            LoginStep::MfaChallenge(self.create_login_challenge(&user.username, persistent))
        } else {
            LoginStep::Authenticated(AuthenticatedLogin {
                username: user.username.clone(),
            })
        })
    }

    /// Consomme le défi avant de vérifier le TOTP ; tout échec le rend inutilisable.
    pub fn authenticate_totp(
        &self,
        id: &str,
        code: &str,
        users: &super::users::UsersConfig,
    ) -> Option<(AuthenticatedLogin, bool)> {
        let (username, persistent) = self.take_login_challenge(id)?;
        let user = users
            .user(&username)
            .filter(|user| user.active && user.totp_enabled)?;
        if !verify_totp_code(user.totp_secret.as_deref()?, code) {
            self.record_login_failure(&username);
            return None;
        }
        Some((AuthenticatedLogin { username }, persistent))
    }

    /// Consomme une preuve complète, impossible à construire hors de ce module.
    pub fn create_session(&self, login: AuthenticatedLogin) -> String {
        self.insert_session(&login.username, None)
    }

    /// Fabrication réservée aux tests du stockage, sans chemin en production.
    #[cfg(test)]
    pub(crate) fn create_test_session(&self, username: &str) -> String {
        self.insert_session(username, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_creation_requires_all_factors() {
        let store = SessionStore::new(8, 24);
        let mut user = super::super::users::User::new("alice", "password", vec![]).unwrap();
        assert!(store.authenticate_password(&user, "wrong", false).is_none());
        let Some(LoginStep::Authenticated(login)) =
            store.authenticate_password(&user, "password", false)
        else {
            panic!()
        };
        assert!(store.get_session(&store.create_session(login)).is_some());
        user.generate_totp_secret();
        user.totp_enabled = true;
        let Some(LoginStep::MfaChallenge(challenge)) =
            store.authenticate_password(&user, "password", false)
        else {
            panic!()
        };
        let mut users = super::super::users::UsersConfig::default();
        users.users.push(user.clone());
        assert!(store
            .authenticate_totp(&challenge, "invalid", &users)
            .is_none());
        use totp_rs::{Algorithm, Secret, TOTP};
        let bytes = Secret::Encoded(user.totp_secret.clone().unwrap())
            .to_bytes()
            .unwrap();
        let code = TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes)
            .unwrap()
            .generate_current()
            .unwrap();
        assert!(store.authenticate_totp(&challenge, &code, &users).is_none());
        let Some(LoginStep::MfaChallenge(challenge)) =
            store.authenticate_password(&user, "password", false)
        else {
            panic!()
        };
        let (login, _) = store.authenticate_totp(&challenge, &code, &users).unwrap();
        assert!(store.get_session(&store.create_session(login)).is_some());
    }

    #[test]
    fn passive_checks_do_not_extend_session_expiry() {
        let store = SessionStore::new(8, 24);
        let id = store.create_test_session("alice");
        let expiry = Utc::now() + Duration::seconds(10);
        store.sessions().get_mut(&id).unwrap().expires_at = expiry;
        assert_eq!(store.lookup_session(&id, false).unwrap().expires_at, expiry);
        store.sessions().get_mut(&id).unwrap().expires_at = Utc::now() - Duration::seconds(1);
        assert!(store.lookup_session(&id, false).is_none());
    }

    #[test]
    fn journal_records_expiration_and_revocation_once_without_session_ids() {
        let storage = crate::journal::tests::RecordingStorage::default();
        let store = SessionStore::new(8, 24)
            .with_journal(Arc::new(crate::journal::Journal::new(storage.clone())));
        let expired = store.create_test_session("alice");
        store.sessions().get_mut(&expired).unwrap().expires_at = Utc::now() - Duration::seconds(1);
        assert!(store.get_session(&expired).is_none());
        assert!(store.get_session(&expired).is_none());
        let current = store.create_test_session("alice");
        store.create_test_session("alice");
        store.revoke_user_sessions("alice", Some(&current));
        store.revoke_user_sessions("alice", Some(&current));
        let events = storage.0.lock().unwrap();
        let closures: Vec<_> = events
            .iter()
            .filter(|event| event.code == "auth.logout")
            .collect();
        assert_eq!(closures.len(), 2);
        assert_eq!(closures[0].fields["reason"], "expired");
        assert_eq!(closures[1].fields["reason"], "revoked");
        assert!(store.get_session(&current).is_some());
    }

    #[test]
    fn session_roundtrip() {
        let store = SessionStore::new(8, 24);
        let id = store.create_test_session("alice");
        let session = store.get_session(&id).expect("session attendue");
        assert_eq!(session.username, "alice");
    }

    #[test]
    fn revoke_user_sessions_keeps_only_except() {
        let store = SessionStore::new(8, 24);
        let current = store.create_test_session("alice");
        let other = store.create_test_session("alice");
        let bob = store.create_test_session("bob");
        let challenge = store.create_login_challenge("alice", true);
        let bob_challenge = store.create_login_challenge("bob", true);
        store.revoke_user_sessions("alice", Some(&current));
        assert!(store.take_login_challenge(&challenge).is_none());
        assert!(store.take_login_challenge(&bob_challenge).is_some());
        assert!(store.get_session(&current).is_some());
        assert!(store.get_session(&other).is_none());
        assert!(store.get_session(&bob).is_some());

        store.revoke_user_sessions("alice", None);
        assert!(store.get_session(&current).is_none());
    }

    #[test]
    fn absolute_max_duration_is_not_extended_by_activity() {
        let store = SessionStore::new(8, 24);
        let id = store.create_test_session("alice");
        store.sessions().get_mut(&id).unwrap().max_expires_at = Utc::now() - Duration::seconds(1);
        assert!(store.get_session(&id).is_none());
    }

    #[test]
    fn session_removed_after_logout() {
        let store = SessionStore::new(8, 24);
        let id = store.create_test_session("alice");
        store.remove_session(&id);
        assert!(store.get_session(&id).is_none());
    }

    #[test]
    fn unknown_session_returns_none() {
        let store = SessionStore::new(8, 24);
        assert!(store.get_session("inconnue").is_none());
    }

    #[test]
    fn mfa_challenge_is_single_use() {
        let store = SessionStore::new(8, 24);
        let challenge_id = store.create_challenge("bob");
        assert_eq!(store.take_challenge(&challenge_id), Some("bob".to_string()));
        // Une deuxième consommation échoue (le défi a été retiré)
        assert_eq!(store.take_challenge(&challenge_id), None);
    }

    #[test]
    fn persistent_mfa_request_is_bound_to_single_use_challenge() {
        let store = SessionStore::new(8, 24);
        let id = store.create_login_challenge("alice", true);
        assert_eq!(
            store.take_login_challenge(&id),
            Some(("alice".into(), true))
        );
        assert!(store.take_login_challenge(&id).is_none());
        let id = store.create_login_challenge("alice", false);
        assert_eq!(
            store.take_login_challenge(&id),
            Some(("alice".into(), false))
        );
    }

    #[test]
    fn totp_generated_code_is_accepted() {
        use totp_rs::{Algorithm, Secret, TOTP};
        let secret = Secret::generate_secret().to_encoded().to_string();
        let bytes = Secret::Encoded(secret.clone()).to_bytes().unwrap();
        let totp = TOTP::new(Algorithm::SHA1, 6, 1, 30, bytes).unwrap();
        let code = totp.generate_current().unwrap();
        assert!(verify_totp_code(&secret, &code));
        assert!(!verify_totp_code(&secret, "000000"));
    }
}
