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
//! Stockage durable des autorisations de reconnexion persistante, par appareil.
//!
//! # Place dans l'authentification
//!
//! Une autorisation persistante (`Grant`) n'est pas une session ordinaire : elle permet
//! d'en recréer une sans redemander les identifiants, jusqu'à une échéance absolue.
//! Le navigateur conserve un jeton secret ; la base ne conserve que son empreinte.
//! Les sessions ordinaires issues de cette autorisation référencent son `id`, stable
//! même lorsque le jeton change, pour rester soumises à sa révocation.
//!
//! Le flux HTTP reste responsable du mot de passe, du MFA, des cookies et de la création
//! des sessions. Ce module fournit le stockage et les vérifications, sans accorder de
//! droits métier supplémentaires.
//!
//! # Invariants de sécurité
//!
//! - Une création exige une authentification complète et un droit effectif contrôlés
//!   par l'appelant. La possession du droit seul ne prouve pas l'identité.
//! - Les lectures publiques valident le compte, les droits et les identifiants actuels.
//!   Les lectures brutes et la comparaison des identifiants restent privées : aucun
//!   appelant HTTP ou WebSocket ne doit assembler lui-même ces contrôles.
//! - Ni l'activité, ni la rotation, ni une augmentation de la durée configurée ne
//!   repoussent l'échéance d'une autorisation existante.
//! - Une révocation supprime la ligne durable : les jetons et les sessions qui s'y
//!   rattachent doivent être refusés lors de leur prochaine vérification.
//!
//! Les dates sont des horodatages UTC, persistés en secondes et comparés à l'horloge
//! du serveur SQLite. La base doit être protégée contre les modifications non autorisées ;
//! restaurer une ancienne copie peut restaurer des autorisations précédemment révoquées.

use chrono::{DateTime, Utc};
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};
use sqlx::{sqlite::SqliteConnectOptions, Row, SqlitePool};
use std::{
    path::Path,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use super::{users::User, RightsConfig};

/// Droit à rechercher dans l'union des profils du compte, jamais dans la requête cliente.
pub const RIGHT: &str = "security.persistent_login";
/// Sept jours pour les nouvelles autorisations lorsque le réglage serveur est absent.
pub const DEFAULT_MAX_HOURS: u64 = 168;
/// Plafond de configuration d'un an, qui borne aussi les conversions de durée.
pub const MAX_HOURS: u64 = 8760;

/// Évalue l'éligibilité actuelle du compte, indépendamment de toute preuve de connexion.
///
/// Un profil qui accorde encore le droit suffit : son retrait d'un autre profil ne doit
/// pas révoquer à tort le compte. Un compte inactif ou tenu de changer son mot de passe
/// ne peut jamais bénéficier de la persistance.
pub fn allowed(user: &User, rights: &RightsConfig) -> bool {
    user.active
        && !user.must_change_password
        && user.profiles.iter().any(|name| {
            rights
                .profile(name)
                .is_some_and(|profile| profile.builtin_rights.contains(RIGHT))
        })
}

/// Lie l'autorisation à l'état des identifiants lors de sa création.
///
/// Un changement du hash de mot de passe, du secret TOTP ou de son activation invalide
/// la comparaison, même si la ligne n'a pas encore été purgée. Les profils ne sont pas
/// figés ici : leurs droits effectifs sont relus séparément par `allowed`.
/// Les séparateurs NUL distinguent les frontières des trois champs concaténés.
fn fingerprint(user: &User) -> String {
    digest(&format!(
        "{}\0{}\0{}",
        user.password_hash,
        user.totp_enabled,
        user.totp_secret.as_deref().unwrap_or_default()
    ))
}

/// SHA-256 suffit pour indexer un jeton aléatoire de forte entropie sans le stocker en clair.
/// Ce mécanisme ne remplace pas le hachage Argon2 des mots de passe dans `users`.
fn digest(value: &str) -> String {
    format!("{:x}", Sha256::digest(value.as_bytes()))
}

/// Produit 256 bits d'aléa système, encodés pour un cookie sans caractères de séparation.
/// Le jeton est le secret d'authentification ; l'UUID du `Grant` n'en est pas un.
fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(Clone)]
/// Stockage partagé entre les handlers et conservé indépendamment du contexte rechargé.
///
/// Le pool possède une seule connexion : une transaction de création ne peut pas
/// s'intercaler dans celle qui raccourcit les échéances. Les clones partagent aussi
/// la limite mémoire utilisée pour calculer l'échéance des nouvelles autorisations.
pub struct Store {
    pool: SqlitePool,
    max_hours: Arc<AtomicU64>,
}

#[derive(Clone, Debug)]
/// Métadonnées d'une autorisation persistante, sans le jeton secret du navigateur.
///
/// La présence de cette structure en mémoire ne constitue pas un cache d'autorisation :
/// utiliser `validate_session` ou `validate_token` pour chaque nouveau contrôle.
pub struct Grant {
    /// Référence stable des sessions dérivées, conservée lors des rotations du jeton.
    pub id: String,
    pub username: String,
    /// Borne absolue ; aucune activité ni rotation ne doit la prolonger.
    pub expires_at: DateTime<Utc>,
    /// Empreinte de l'état du mot de passe et du MFA à la création.
    credentials: String,
}

impl Grant {
    /// Vérifie l'éligibilité et les identifiants actuels après une lecture du stockage.
    ///
    /// Étape privée de la validation centralisée, après relecture d'une ligne non
    /// expirée. Elle n'est pas exposée aux handlers pour éviter un contrôle partiel.
    fn matches(&self, user: &User, rights: &RightsConfig) -> bool {
        allowed(user, rights) && self.credentials == fingerprint(user)
    }
}

impl Store {
    /// Ouvre ou crée la base et réapplique la borne configurée aux lignes existantes.
    ///
    /// Cette réapplication au démarrage couvre une réduction effectuée lorsque le
    /// serveur était arrêté. Une hausse ne restaure aucune durée déjà raccourcie.
    /// Les erreurs de validation, de répertoire ou de base sont remontées à l'appelant :
    /// aucune base en mémoire ne remplace silencieusement le stockage durable.
    pub async fn open(path: &Path, max_hours: u64) -> Result<Self, sqlx::Error> {
        if !(1..=MAX_HOURS).contains(&max_hours) {
            return Err(sqlx::Error::Protocol(
                "Duree persistante attendue entre 1 et 8760 heures".into(),
            ));
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(
                SqliteConnectOptions::new()
                    .filename(path)
                    .create_if_missing(true),
            )
            .await?;
        sqlx::query(
            "CREATE TABLE IF NOT EXISTS persistent_logins (
            id TEXT PRIMARY KEY, username TEXT NOT NULL, credentials TEXT NOT NULL,
            token_hash TEXT NOT NULL UNIQUE, previous_hash TEXT, previous_until INTEGER,
            created_at INTEGER NOT NULL, expires_at INTEGER NOT NULL)",
        )
        .execute(&pool)
        .await?;
        let store = Self {
            pool,
            max_hours: Arc::new(AtomicU64::new(max_hours)),
        };
        store.set_max_hours(max_hours).await?;
        Ok(store)
    }

    /// Applique une nouvelle limite sans jamais prolonger les autorisations existantes.
    ///
    /// Le minimum est calculé depuis `created_at`, pas depuis l'heure du changement.
    /// Il conserve donc aussi toute réduction antérieure. La transaction et la connexion
    /// unique empêchent une création concurrente de lire l'ancienne limite puis d'insérer
    /// sa ligne après le raccourcissement. Une erreur doit être signalée par l'appelant.
    pub async fn set_max_hours(&self, hours: u64) -> Result<(), sqlx::Error> {
        if !(1..=MAX_HOURS).contains(&hours) {
            return Err(sqlx::Error::Protocol(
                "Duree persistante attendue entre 1 et 8760 heures".into(),
            ));
        }
        let mut transaction = self.pool.begin().await?;
        sqlx::query("UPDATE persistent_logins SET expires_at = MIN(expires_at, created_at + ?)")
            .bind((hours * 3600) as i64)
            .execute(&mut *transaction)
            .await?;
        self.max_hours.store(hours, Ordering::SeqCst);
        transaction.commit().await?;
        Ok(())
    }

    /// Crée une autorisation et retourne ses métadonnées et le jeton à remettre au navigateur.
    ///
    /// Précondition : l'appelant a vérifié le mot de passe, le MFA éventuel et `allowed`.
    /// Le jeton brut n'est jamais écrit en base et n'est retourné qu'après validation
    /// de la transaction. L'échéance part de cette création, pas des reconnexions futures.
    /// La purge des lignes expirées évite leur accumulation au fil des nouvelles connexions.
    pub async fn create(&self, user: &User) -> Result<(Grant, String), sqlx::Error> {
        let mut transaction = self.pool.begin().await?;
        let now = Utc::now();
        let grant = Grant {
            id: uuid::Uuid::new_v4().to_string(),
            username: user.username.clone(),
            credentials: fingerprint(user),
            expires_at: now + chrono::Duration::hours(self.max_hours.load(Ordering::SeqCst) as i64),
        };
        let raw = token();
        sqlx::query("DELETE FROM persistent_logins WHERE expires_at <= ?")
            .bind(now.timestamp())
            .execute(&mut *transaction)
            .await?;
        sqlx::query("INSERT INTO persistent_logins
            (id, username, credentials, token_hash, created_at, expires_at) VALUES (?, ?, ?, ?, ?, ?)")
            .bind(&grant.id).bind(&grant.username).bind(&grant.credentials).bind(digest(&raw))
            .bind(now.timestamp()).bind(grant.expires_at.timestamp()).execute(&mut *transaction).await?;
        transaction.commit().await?;
        Ok((grant, raw))
    }

    /// Relit l'autorisation d'une session dérivée pour contrôler révocation et expiration.
    /// Un identifiant seul ne permet pas une reconnexion : celle-ci exige `resolve`.
    async fn get(&self, id: &str) -> Result<Option<Grant>, sqlx::Error> {
        self.find(Some(id), None).await
    }

    /// Recherche le jeton présenté par le navigateur sans transmettre sa valeur brute à SQLite.
    ///
    /// Accepte le jeton courant, ou son prédécesseur pendant la courte tolérance de rotation.
    /// Lecture interne uniquement : `validate_token` ajoute les contrôles du compte.
    async fn resolve(&self, raw: &str) -> Result<Option<Grant>, sqlx::Error> {
        self.find(None, Some(&digest(raw))).await
    }

    /// Valide une session contre le stockage et le compte actuel. Le nom attendu
    /// empêche de rattacher une session à l'autorisation d'un autre utilisateur.
    pub async fn validate_session(
        &self,
        id: &str,
        username: &str,
        ctx: &crate::lock::Mutex<crate::context::Context>,
    ) -> Result<Option<Grant>, sqlx::Error> {
        self.validate(self.get(id).await?, Some(username), ctx)
            .await
    }

    /// Résout un secret et vérifie toutes les conditions de reconnexion.
    /// Les lectures brutes restent privées pour empêcher un contrôle incomplet.
    pub async fn validate_token(
        &self,
        raw: &str,
        ctx: &crate::lock::Mutex<crate::context::Context>,
    ) -> Result<Option<Grant>, sqlx::Error> {
        self.validate(self.resolve(raw).await?, None, ctx).await
    }

    /// Décision commune à HTTP et WebSocket, sans verrou conservé pendant un await.
    /// Toute erreur est remontée : aucun accès n'est accordé en cas d'échec.
    async fn validate(
        &self,
        grant: Option<Grant>,
        username: Option<&str>,
        ctx: &crate::lock::Mutex<crate::context::Context>,
    ) -> Result<Option<Grant>, sqlx::Error> {
        let Some(grant) = grant else { return Ok(None) };
        if username.is_some_and(|name| name != grant.username) {
            return Ok(None);
        }
        let permitted = {
            let ctx = ctx.lock().map_err(|_| {
                sqlx::Error::Protocol(
                    "Impossible de verrouiller le contexte d'authentification".into(),
                )
            })?;
            ctx.users_config
                .user(&grant.username)
                .is_some_and(|user| grant.matches(user, &ctx.rights_config))
        };
        if !permitted {
            self.revoke(&grant.id).await?;
            return Ok(None);
        }
        Ok(Some(grant))
    }

    /// Révoque un secret sans exposer une autorisation non validée à l'appelant.
    /// La déconnexion reste possible pour un compte devenu inéligible.
    pub async fn revoke_token(&self, raw: &str) -> Result<(), sqlx::Error> {
        if let Some(grant) = self.resolve(raw).await? {
            self.revoke(&grant.id).await?;
        }
        Ok(())
    }

    async fn find(
        &self,
        id: Option<&str>,
        hash: Option<&str>,
    ) -> Result<Option<Grant>, sqlx::Error> {
        // Un seul sélecteur est renseigné par les méthodes publiques. Les comparaisons
        // avec NULL désactivent l'autre branche sans construire de SQL à partir du jeton.
        sqlx::query(
            "SELECT id, username, credentials, expires_at FROM persistent_logins
            WHERE expires_at > unixepoch()
            AND (id = ? OR token_hash = ? OR (previous_hash = ? AND previous_until > unixepoch()))",
        )
        .bind(id)
        .bind(hash)
        .bind(hash)
        .fetch_optional(&self.pool)
        .await?
        .map(|row| {
            let expiry: i64 = row.try_get("expires_at")?;
            Ok(Grant {
                id: row.try_get("id")?,
                username: row.try_get("username")?,
                credentials: row.try_get("credentials")?,
                expires_at: DateTime::from_timestamp(expiry, 0).ok_or_else(|| {
                    sqlx::Error::Protocol("Expiration persistante invalide".into())
                })?,
            })
        })
        .transpose()
    }

    /// Remplace atomiquement le jeton courant sans changer l'identifiant ni l'échéance.
    ///
    /// Le `WHERE token_hash = ...` fait gagner une seule requête si plusieurs présentent
    /// le même jeton. L'ancien reste accepté pendant 30 secondes afin de laisser finir
    /// les requêtes déjà parties du même navigateur ; cette tolérance n'est pas prolongée
    /// par une requête perdante et ne dépasse jamais l'expiration absolue.
    ///
    /// `Some` contient le seul nouveau jeton que l'appelant doit poser en cookie.
    /// `None` peut signifier une rotation déjà effectuée, une révocation, une expiration
    /// ou un jeton incorrect : ce n'est pas une preuve d'autorisation. L'appelant doit
    /// refaire `validate_token` et ne pas réémettre l'ancien cookie pour une requête perdante.
    pub async fn rotate(&self, id: &str, raw: &str) -> Result<Option<String>, sqlx::Error> {
        let next = token();
        let result = sqlx::query(
            "UPDATE persistent_logins
            SET previous_hash = token_hash, previous_until = unixepoch() + 30, token_hash = ?
            WHERE id = ? AND token_hash = ? AND expires_at > unixepoch()",
        )
        .bind(digest(&next))
        .bind(id)
        .bind(digest(raw))
        .execute(&self.pool)
        .await?;
        Ok((result.rows_affected() == 1).then_some(next))
    }

    /// Révoque un appareil et toutes les sessions dérivées qui reliront cette autorisation.
    /// Idempotent : une ligne déjà supprimée est déjà révoquée.
    pub async fn revoke(&self, id: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM persistent_logins WHERE id = ?")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Révoque tous les appareils d'un compte, sans lui retirer le droit de se reconnecter.
    ///
    /// La suppression concerne uniquement les autorisations persistantes. L'invalidation
    /// des sessions ordinaires, si nécessaire, appartient au gestionnaire de sessions.
    pub async fn revoke_user(&self, username: &str) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM persistent_logins WHERE username = ?")
            .bind(username)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Supprime les autorisations des comptes absents de la liste d'éligibilité effective.
    ///
    /// L'appelant calcule cette liste depuis les comptes et l'union de leurs profils,
    /// au démarrage et après modification des accès. Une liste vide révoque tout.
    /// La suppression durable évite qu'un rétablissement ultérieur du droit réactive
    /// les anciens jetons ; une nouvelle authentification sera nécessaire.
    pub async fn retain_users(&self, users: &[String]) -> Result<(), sqlx::Error> {
        let mut query =
            sqlx::QueryBuilder::new("DELETE FROM persistent_logins WHERE username NOT IN (");
        let mut list = query.separated(", ");
        for username in users {
            list.push_bind(username);
        }
        list.push_unseparated(")");
        query.build().execute(&self.pool).await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::Profile;

    fn user() -> User {
        User {
            username: "operator".into(),
            password_hash: "test-hash".into(),
            profiles: vec!["planning".into()],
            active: true,
            must_change_password: false,
            totp_enabled: false,
            totp_secret: None,
        }
    }

    fn rights() -> RightsConfig {
        RightsConfig {
            profiles: vec![Profile {
                name: "planning".into(),
                description: String::new(),
                builtin_rights: [RIGHT.to_string()].into_iter().collect(),
                custom_rights: Default::default(),
            }],
            ..Default::default()
        }
    }

    #[test]
    fn persistent_permission_uses_effective_profiles_and_account_status() {
        let mut user = user();
        let mut rights = rights();
        assert!(allowed(&user, &rights));
        rights.profiles.push(Profile {
            name: "other".into(),
            ..rights.profiles[0].clone()
        });
        user.profiles.push("other".into());
        rights.profiles[0].builtin_rights.clear();
        assert!(allowed(&user, &rights));
        rights.profiles[1].builtin_rights.clear();
        assert!(!allowed(&user, &rights));
        rights.profiles[0].builtin_rights.insert(RIGHT.into());
        user.active = false;
        assert!(!allowed(&user, &rights));
        user.active = true;
        user.must_change_password = true;
        assert!(!allowed(&user, &rights));
    }

    #[tokio::test]
    async fn persistent_tokens_are_hashed_rotated_and_survive_restart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.sqlite");
        let store = Store::open(&path, 168).await.unwrap();
        let (grant, raw) = store.create(&user()).await.unwrap();
        let hash: String = sqlx::query_scalar("SELECT token_hash FROM persistent_logins")
            .fetch_one(&store.pool)
            .await
            .unwrap();
        assert_eq!(hash, digest(&raw));
        assert_ne!(hash, raw);
        let next = store.rotate(&grant.id, &raw).await.unwrap().unwrap();
        assert!(store.rotate(&grant.id, &raw).await.unwrap().is_none());
        assert!(store.resolve(&raw).await.unwrap().is_some());
        sqlx::query("UPDATE persistent_logins SET previous_until = unixepoch() - 1")
            .execute(&store.pool)
            .await
            .unwrap();
        assert!(store.resolve(&raw).await.unwrap().is_none());
        assert!(store.resolve(&next).await.unwrap().is_some());
        store.pool.close().await;
        let reopened = Store::open(&path, 168).await.unwrap();
        assert_eq!(reopened.resolve(&next).await.unwrap().unwrap().id, grant.id);
        reopened.revoke(&grant.id).await.unwrap();
        assert!(reopened.resolve(&next).await.unwrap().is_none());
        assert!(reopened.get(&grant.id).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn persistent_absolute_limit_can_only_shorten_existing_grants() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("sessions.sqlite"), 168)
            .await
            .unwrap();
        let (first, raw) = store.create(&user()).await.unwrap();
        store.set_max_hours(24).await.unwrap();
        let shorter = store.get(&first.id).await.unwrap().unwrap();
        assert!(shorter.expires_at <= first.expires_at - chrono::Duration::hours(143));
        store.set_max_hours(336).await.unwrap();
        assert_eq!(
            store.get(&first.id).await.unwrap().unwrap().expires_at,
            shorter.expires_at
        );
        store.rotate(&first.id, &raw).await.unwrap();
        assert_eq!(
            store.get(&first.id).await.unwrap().unwrap().expires_at,
            shorter.expires_at
        );
        sqlx::query("UPDATE persistent_logins SET expires_at = unixepoch()")
            .execute(&store.pool)
            .await
            .unwrap();
        assert!(store.get(&first.id).await.unwrap().is_none());
        assert!(store.resolve(&raw).await.unwrap().is_none());
        assert!(store.rotate(&first.id, &raw).await.unwrap().is_none());
        assert!(store.set_max_hours(0).await.is_err());
        assert!(store.set_max_hours(MAX_HOURS + 1).await.is_err());
    }

    #[tokio::test]
    async fn persistent_revocation_is_durable_and_credentials_are_rechecked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sessions.sqlite");
        let store = Store::open(&path, 168).await.unwrap();
        let user = user();
        let (grant, _) = store.create(&user).await.unwrap();
        assert!(grant.matches(&user, &rights()));
        let mut changed = user.clone();
        changed.password_hash = "new-hash".into();
        assert!(!grant.matches(&changed, &rights()));
        changed = user.clone();
        changed.totp_enabled = true;
        assert!(!grant.matches(&changed, &rights()));
        let ordinary = super::super::auth::SessionStore::new(8, 24);
        let normal_id = ordinary.create_test_session(&user.username);
        let persistent_id = ordinary.create_persistent_session(&grant);
        ordinary.revoke_persistent_sessions(&user.username);
        assert!(ordinary.get_session(&normal_id).is_some());
        assert!(ordinary.get_session(&persistent_id).is_none());
        store.retain_users(&[]).await.unwrap();
        store
            .retain_users(std::slice::from_ref(&user.username))
            .await
            .unwrap();
        assert!(store.get(&grant.id).await.unwrap().is_none());
        let (next, _) = store.create(&user).await.unwrap();
        store.revoke_user(&user.username).await.unwrap();
        store.pool.close().await;
        let reopened = Store::open(&path, 168).await.unwrap();
        assert!(reopened.get(&next.id).await.unwrap().is_none());
    }
}
