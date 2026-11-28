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
//! Modèle utilisateur : identifiants + mot de passe haché (Argon2id) + profils assignés.
//! Le flux de connexion (sessions, vérification TOTP) sera ajouté dans un chantier suivant ;
//! ce module ne fait que porter les données et le hachage/vérification du mot de passe.

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use serde::{Deserialize, Serialize};
use std::path::Path;

fn default_active() -> bool {
    true
}

/// Mot de passe par défaut du compte admin amorcé au premier démarrage. Volontairement
/// prévisible (comme sur la plupart des équipements/consoles d'admin) : la contrepartie est
/// que `must_change_password` bloque tout accès aux droits tant qu'il n'a pas été changé
/// (voir `AuthUser::require_builtin`/`require_custom` dans src/rest/auth_guard.rs).
pub const DEFAULT_ADMIN_PASSWORD: &str = "admin";

/// Utilisateur d'un projet, rattaché à un ou plusieurs profils (`RightsConfig::profiles`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct User {
    pub username: String,
    pub password_hash: String,
    #[serde(default)]
    pub profiles: Vec<String>,
    /// Secret TOTP (base32), présent uniquement une fois l'enrôlement MFA démarré
    #[serde(default)]
    pub totp_secret: Option<String>,
    #[serde(default)]
    pub totp_enabled: bool,
    #[serde(default = "default_active")]
    pub active: bool,
    /// Si vrai, l'utilisateur doit changer son mot de passe avant de pouvoir exercer le
    /// moindre droit (cf. AuthUser::require_builtin/require_custom)
    #[serde(default)]
    pub must_change_password: bool,
}

impl User {
    pub fn new(
        username: &str,
        password: &str,
        profiles: Vec<String>,
    ) -> Result<Self, argon2::password_hash::Error> {
        Ok(Self {
            username: username.to_string(),
            password_hash: hash_password(password)?,
            profiles,
            totp_secret: None,
            totp_enabled: false,
            active: true,
            must_change_password: false,
        })
    }

    pub fn verify_password(&self, password: &str) -> bool {
        verify_password(password, &self.password_hash)
    }

    /// Génère et associe un nouveau secret TOTP (base32), sans encore activer le MFA
    /// (l'activation se fera après vérification d'un premier code, chantier suivant).
    pub fn generate_totp_secret(&mut self) -> String {
        let secret = totp_rs::Secret::generate_secret().to_encoded().to_string();
        self.totp_secret = Some(secret.clone());
        secret
    }
}

pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default().hash_password(password.as_bytes(), &salt)?;
    Ok(hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> bool {
    match PasswordHash::new(hash) {
        Ok(parsed) => Argon2::default()
            .verify_password(password.as_bytes(), &parsed)
            .is_ok(),
        Err(_) => false,
    }
}

/// Utilisateurs d'un projet, persistés dans `project/security/users.json`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsersConfig {
    #[serde(default)]
    pub users: Vec<User>,
}

impl UsersConfig {
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/security/users.json")
    }

    /// Charge la configuration depuis le projet. Si le fichier n'existe pas encore, amorce
    /// un compte "admin" avec le mot de passe par défaut, à changer obligatoirement à la
    /// première connexion (must_change_password bloque tout droit jusque-là).
    pub fn load_or_create() -> Self {
        Self::load_or_create_at(Path::new(&Self::path()))
    }

    pub fn save(&self) -> std::io::Result<()> {
        self.save_to(Path::new(&Self::path()))
    }

    fn load_or_create_at(path: &Path) -> Self {
        match std::fs::read_to_string(path) {
            Ok(content) => match serde_json::from_str::<UsersConfig>(&content) {
                Ok(cfg) => cfg,
                Err(e) => {
                    eprintln!(
                        "Avertissement: {} invalide ({}), utilisation des valeurs par défaut",
                        path.display(),
                        e
                    );
                    UsersConfig::default()
                }
            },
            Err(_) => {
                let mut admin = User::new("admin", DEFAULT_ADMIN_PASSWORD, Vec::new())
                    .expect("Le hachage du mot de passe admin ne devrait jamais échouer");
                admin.must_change_password = true;
                let cfg = UsersConfig { users: vec![admin] };
                let _ = cfg.save_to(path);
                println!("Compte 'admin' créé avec le mot de passe par défaut '{}' (changement obligatoire à la 1ère connexion).", DEFAULT_ADMIN_PASSWORD);
                cfg
            }
        }
    }

    fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        std::fs::write(path, json)
    }

    pub fn user(&self, username: &str) -> Option<&User> {
        self.users.iter().find(|u| u.username == username)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn hash_and_verify_roundtrip() {
        let hash = hash_password("s3cret!").unwrap();
        assert!(verify_password("s3cret!", &hash));
        assert!(!verify_password("wrong", &hash));
    }

    #[test]
    fn user_new_verifies_password() {
        let user = User::new("alice", "hunter2", vec!["operateur".to_string()]).unwrap();
        assert!(user.verify_password("hunter2"));
        assert!(!user.verify_password("autre"));
    }

    #[test]
    fn generate_totp_secret_sets_field() {
        let mut user = User::new("alice", "hunter2", vec![]).unwrap();
        assert!(user.totp_secret.is_none());
        let secret = user.generate_totp_secret();
        assert!(!secret.is_empty());
        assert_eq!(user.totp_secret, Some(secret));
    }

    #[test]
    fn load_or_create_bootstraps_admin_when_missing() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("users.json");

        let cfg = UsersConfig::load_or_create_at(&path);
        assert!(path.exists());
        let admin = cfg.user("admin").expect("compte admin attendu");
        assert!(admin.active);
        assert!(admin.profiles.is_empty());
        assert!(admin.must_change_password);
        assert!(admin.verify_password(DEFAULT_ADMIN_PASSWORD));
    }

    #[test]
    fn load_or_create_reloads_existing_file() {
        let dir = TempDir::new().unwrap();
        let path = dir.path().join("users.json");

        let first = UsersConfig::load_or_create_at(&path);
        let admin_hash = first.user("admin").unwrap().password_hash.clone();

        let second = UsersConfig::load_or_create_at(&path);
        assert_eq!(second.user("admin").unwrap().password_hash, admin_hash);
    }
}
