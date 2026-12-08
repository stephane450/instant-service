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
//! Garde d'autorisation : extracteur Axum qui résout la session courante (cookie
//! `is_session`) et les droits qui en découlent. À ajouter comme paramètre de handler
//! pour exiger une authentification, puis appeler `require_builtin`/`require_custom`
//! pour exiger un droit précis avant d'exécuter la route (rejette en 401/403 sinon).

use axum::extract::{FromRef, FromRequestParts};
use axum::http::{request::Parts, StatusCode};
use axum_extra::extract::cookie::CookieJar;
use std::collections::BTreeSet;
use std::sync::Arc;
use crate::lock::Mutex;

use crate::context::Context;
use crate::rights::auth::SessionStore;

const SESSION_COOKIE: &str = "is_session";

/// Utilisateur authentifié résolu depuis le cookie de session, avec l'union des droits
/// builtin/custom de tous les profils auxquels il appartient.
pub struct AuthUser {
    pub username: String,
    pub profiles: Vec<String>,
    pub builtin_rights: BTreeSet<String>,
    pub custom_rights: BTreeSet<String>,
    /// Si vrai, aucun droit n'est accordé tant que /api/auth/change_password n'a pas été
    /// appelé (cf. `require_builtin`/`require_custom`) : mot de passe par défaut/imposé.
    pub must_change_password: bool,
    /// Identifiant de la session courante (pour l'épargner lors d'une révocation)
    pub session_id: String,
}

impl AuthUser {
    /// À appeler explicitement avant toute combinaison de `has_builtin`/`has_custom` (ex.
    /// "l'un OU l'autre") pour que l'erreur de mot de passe reste distincte d'un 403 "droit
    /// manquant" générique. `require_builtin`/`require_custom` l'appellent déjà pour le cas
    /// simple à un seul droit.
    pub fn require_password_changed(&self) -> Result<(), (StatusCode, String)> {
        if self.must_change_password {
            Err((
                StatusCode::FORBIDDEN,
                "Changement de mot de passe requis avant de continuer".to_string(),
            ))
        } else {
            Ok(())
        }
    }

    /// Vérifie la présence d'un droit builtin sans lever l'erreur "mot de passe à changer"
    /// (utile pour composer plusieurs droits en OR : appeler `require_password_changed`
    /// une seule fois avant, puis `has_builtin`/`has_custom` pour la logique métier).
    pub fn has_builtin(&self, id: &str) -> bool {
        self.builtin_rights.contains(id)
    }

    pub fn has_custom(&self, name: &str) -> bool {
        self.custom_rights.contains(name)
    }

    /// Exige un droit builtin précis (identifiant "module.action"), sinon 403.
    pub fn require_builtin(&self, id: &str) -> Result<(), (StatusCode, String)> {
        self.require_password_changed()?;
        if self.has_builtin(id) {
            Ok(())
        } else {
            Err((StatusCode::FORBIDDEN, format!("Droit manquant: '{}'", id)))
        }
    }

    /// Exige un droit personnalisé précis, sinon 403.
    pub fn require_custom(&self, name: &str) -> Result<(), (StatusCode, String)> {
        self.require_password_changed()?;
        if self.has_custom(name) {
            Ok(())
        } else {
            Err((
                StatusCode::FORBIDDEN,
                format!("Droit personnalisé manquant: '{}'", name),
            ))
        }
    }
}

impl<S> FromRequestParts<S> for AuthUser
where
    SessionStore: FromRef<S>,
    Arc<Mutex<Context>>: FromRef<S>,
    S: Send + Sync,
{
    type Rejection = (StatusCode, String);

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let sessions = SessionStore::from_ref(state);
        let ctx = <Arc<Mutex<Context>> as FromRef<S>>::from_ref(state);

        // CookieJar::from_request_parts est infaillible (Rejection = Infallible)
        let jar = CookieJar::from_request_parts(parts, state).await.unwrap();
        let session_id = jar
            .get(SESSION_COOKIE)
            .map(|c| c.value().to_string())
            .ok_or_else(|| (StatusCode::UNAUTHORIZED, "Non authentifié".to_string()))?;
        Self::from_session(&ctx, &sessions, &session_id, true).await
    }
}

impl AuthUser {
    /// Résolution commune à HTTP et WebSocket. Les contrôles passifs ne prolongent
    /// pas l'inactivité ; seuls les échanges initiés par le client peuvent le faire.
    pub(crate) async fn from_session(
        ctx: &Arc<Mutex<Context>>,
        sessions: &SessionStore,
        session_id: &str,
        touch: bool,
    ) -> Result<Self, (StatusCode, String)> {
        let session = sessions.lookup_session(&session_id, touch).ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                "Session expirée ou invalide".to_string(),
            )
        })?;
        if let Some(id) = &session.persistent_grant {
            let grant = match &sessions.persistent {
                Some(store) => store
                    .validate_session(id, &session.username, &ctx)
                    .await
                    .map_err(super::persistent_login::storage_error)?,
                None => None,
            };
            if grant.is_none() {
                sessions.remove_session_with_reason(&session_id, "persistent_revoked");
                return Err((
                    StatusCode::UNAUTHORIZED,
                    "Connexion persistante expiree ou revoquee".into(),
                ));
            }
        }

        let auth = {
            let ctx_guard = ctx.lock().map_err(|_| {
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Impossible de verrouiller le contexte".to_string(),
                )
            })?;
            // Compte relu à chaque requête : suppression, désactivation ou changement de profils
            // s'appliquent immédiatement aux sessions déjà ouvertes.
            let Some(user) = ctx_guard
                .users_config
                .user(&session.username)
                .filter(|u| u.active)
            else {
                sessions.remove_session_with_reason(&session_id, "account_unavailable");
                return Err((
                    StatusCode::UNAUTHORIZED,
                    "Compte inexistant ou désactivé".to_string(),
                ));
            };
            let mut builtin_rights = BTreeSet::new();
            let mut custom_rights = BTreeSet::new();
            for profile_name in &user.profiles {
                if let Some(profile) = ctx_guard.rights_config.profile(profile_name) {
                    builtin_rights.extend(profile.builtin_rights.iter().cloned());
                    custom_rights.extend(profile.custom_rights.iter().cloned());
                }
            }

            AuthUser {
                username: user.username.clone(),
                profiles: user.profiles.clone(),
                builtin_rights,
                custom_rights,
                must_change_password: user.must_change_password,
                session_id: session_id.to_string(),
            }
        };
        Ok(auth)
    }
}
