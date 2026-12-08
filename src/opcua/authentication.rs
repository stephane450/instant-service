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
//! Adaptation des comptes et profils du projet aux sessions OPC UA.
//!
//! Ce module annonce les modes de connexion, installe la vérification des mots
//! de passe et autorise les écritures. Le serveur garde la responsabilité du
//! transport et de l'espace d'adressage ; le SDK garde le décodage des jetons.

use super::server_config::SecurityConfig;
use crate::context::Context;
use crate::rights::{users::User, RightsConfig};
use opcua::server::{
    config::{ServerUserToken, ANONYMOUS_USER_TOKEN_ID},
    prelude::{Server, ServerBuilder},
};
use std::sync::Arc;
use crate::lock::Mutex;

const PLATFORM_USERS_TOKEN_ID: &str = "platform_users";
const CONNECT_RIGHT: &str = "opcua.connect";
const WRITE_RIGHT: &str = "context.write_variables";

/// Un mot de passe n'est proposé que sur un endpoint chiffré reconnu.
fn supports_passwords(security: &SecurityConfig) -> bool {
    security.mode == "SignAndEncrypt"
        && matches!(
            security.policy.as_str(),
            "Basic128Rsa15" | "Basic256" | "Basic256Sha256"
        )
}

/// Refuse une configuration qui ne permettrait aucune connexion.
pub(super) fn user_token_ids(security: &SecurityConfig) -> Result<Vec<String>, &'static str> {
    let mut ids = Vec::new();
    if security.allow_anonymous {
        ids.push(ANONYMOUS_USER_TOKEN_ID.into());
    }
    if supports_passwords(security) {
        ids.push(PLATFORM_USERS_TOKEN_ID.into());
    }
    if ids.is_empty() {
        return Err("Authentification utilisateur OPC UA : SignAndEncrypt et une politique reconnue sont requis");
    }
    Ok(ids)
}

/// Déclare au SDK le type de jeton accepté, sans y copier les comptes du projet.
/// La valeur technique n'est jamais utilisée comme identifiant : le validateur
/// installé avant le démarrage remplace entièrement la comparaison du SDK.
pub(super) fn configure_builder(
    builder: ServerBuilder,
    security: &SecurityConfig,
) -> ServerBuilder {
    if supports_passwords(security) {
        builder.user_token(
            PLATFORM_USERS_TOKEN_ID,
            ServerUserToken::user_pass(PLATFORM_USERS_TOKEN_ID, "unused"),
        )
    } else {
        builder
    }
}

/// Résout un droit à travers les profils du compte ; aucun profil implicite.
fn has_right(user: &User, rights: &RightsConfig, right: &str) -> bool {
    user.profiles.iter().any(|name| {
        rights
            .profile(name)
            .is_some_and(|p| p.builtin_rights.contains(right))
    })
}

/// Vérifie le compte et son droit de connexion contre les profils courants.
fn validate_credentials(
    user: Option<&crate::rights::users::User>,
    rights: &crate::rights::RightsConfig,
    password: &str,
) -> bool {
    user.is_some_and(|user| {
        user.active
            && !user.must_change_password
            && has_right(user, rights, CONNECT_RIGHT)
            && user.verify_password(password)
    })
}

/// Les validateurs s'exécutent dans le serveur OPC UA : ils n'attendent jamais
/// le contexte plus de deux secondes et refusent au-delà.
fn auth_deadline() -> std::time::Instant {
    std::time::Instant::now() + std::time::Duration::from_secs(2)
}

pub(super) fn configure_authentication(
    server: &Server,
    context: &Arc<Mutex<Context>>,
    anonymous_write: bool,
) {
    let state = server.server_state();
    let mut state = state.write();
    // Prendre un instantané court : Argon2 ne doit pas bloquer le contexte métier.
    let auth_context = context.clone();
    state.password_validator = Some(Arc::new(move |name, password| {
        let (user, rights) = {
            let Ok(ctx) = crate::lock::lock_until(&auth_context, auth_deadline()) else {
                eprintln!("[OPC UA] Contexte verrouillé : authentification refusée");
                return false;
            };
            (
                ctx.users_config.user(name).cloned(),
                ctx.rights_config.clone(),
            )
        };
        validate_credentials(user.as_ref(), &rights, password)
    }));
    // Relire les droits à chaque Write pour appliquer immédiatement leur révocation.
    let write_context = context.clone();

    state.write_validator = Some(Arc::new(move |name| {
        if name.is_empty() {
            return anonymous_write;
        }
        let Ok(ctx) = crate::lock::lock_until(&write_context, auth_deadline()) else {
            eprintln!("[OPC UA] Contexte verrouillé : écriture refusée");
            return false;
        };
        ctx.users_config.user(name).is_some_and(|user| {
            user.active
                && !user.must_change_password
                && [CONNECT_RIGHT, WRITE_RIGHT]
                    .iter()
                    .all(|right| has_right(user, &ctx.rights_config, right))
        })
    }));
}

#[cfg(test)]
mod authentication_tests {
    use super::*;
    #[test]
    fn requires_valid_password_active_account_and_explicit_right() {
        use crate::rights::{users::User, Profile, RightsConfig};
        let mut rights = RightsConfig::default();
        let mut user = User::new("operator", "secret", vec!["opc".into()]).unwrap();
        assert!(!validate_credentials(Some(&user), &rights, "secret"));
        rights.profiles.push(Profile {
            name: "opc".into(),
            description: String::new(),
            builtin_rights: ["opcua.connect".into()].into(),
            custom_rights: Default::default(),
        });
        assert!(validate_credentials(Some(&user), &rights, "secret"));
        assert!(!validate_credentials(Some(&user), &rights, "wrong"));
        assert!(!validate_credentials(None, &rights, "secret"));
        user.active = false;
        assert!(!validate_credentials(Some(&user), &rights, "secret"));
        user.active = true;
        user.must_change_password = true;
        assert!(!validate_credentials(Some(&user), &rights, "secret"));
    }
}
