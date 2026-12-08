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

//! Autorise un compte ChatGPT depuis l’hôte local et vérifie son identité OpenID.
//!
//! Le flux valide l’état retourné par le rappel local et échange le code avec
//! le vérificateur PKCE. L’identité est vérifiée avec les clés publiques du
//! fournisseur. Le verrou de session sérialise les renouvellements.
//!
//! # Limites
//!
//! Le rappel accepte une seule autorisation et attend au plus 180 secondes.
//! La durée mémorisée d’un jeton est plafonnée à 24 heures. Le renouvellement
//! commence lorsqu’il reste au plus 60 secondes de validité. Les valeurs
//! aléatoires de protection sont générées à partir de 32 octets.

use super::*;
use axum::{extract::Query, http::StatusCode as CallbackStatus, routing::get, Router};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use rand::{rngs::OsRng, RngCore};
use sha2::{Digest, Sha256};
use std::{fs, time::Instant};
use tokio::{net::TcpListener, sync::oneshot};
use uuid::Uuid;

const CALLBACK: &str = "/auth/callback";
const SCOPES: &str =
    "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct";

#[derive(Deserialize)]
struct Callback {
    state: String,
    code: Option<String>,
    client_id: Option<String>,
    error: Option<String>,
}

impl ChatGptClient {
    /// Lance un rappel HTTP limité à la boucle locale et à une seule autorisation.
    pub(crate) async fn start(
        &self,
        session: Arc<ChatGptSession>,
        new_account: bool,
    ) -> Result<Url, String> {
        let host = self.host_id()?;
        let mut data = session.data.lock().await;
        if data.pending.is_some() || data.account.is_some() {
            return Err("Une connexion ChatGPT existe déjà ou est en cours.".into());
        }

        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| "Le rappel local ChatGPT n'a pas pu démarrer.".to_string())?;
        let port = listener
            .local_addr()
            .map_err(|_| "Port de rappel indisponible.".to_string())?
            .port();
        let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
        let state = random_value();
        let verifier = random_value();
        let nonce = random_value();
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        let previous = if new_account {
            None
        } else {
            data.registration.clone()
        };
        let mut url = Url::parse(&format!("{ISSUER}/api/accounts/authorize")).unwrap();
        let mut query = url.query_pairs_mut();
        query
            .append_pair(
                "client_id",
                previous
                    .as_ref()
                    .map_or("dynamic_agent_client", |account| &account.client_id),
            )
            .append_pair("ext_agent_host_id", &host)
            .append_pair("redirect_uri", &redirect)
            .append_pair("response_type", "code")
            .append_pair("scope", SCOPES)
            .append_pair("resource", RESOURCE)
            .append_pair("state", &state)
            .append_pair("nonce", &nonce)
            .append_pair("code_challenge_method", "S256")
            .append_pair("code_challenge", &challenge);
        if previous.is_none() {
            query.append_pair("agent_name_hint", "InstantService");
        }
        drop(query);

        let (received, callback) = oneshot::channel();
        let received = Arc::new(crate::lock::Mutex::new(Some(received)));
        let expected = state.clone();
        let route = get(move |Query(result): Query<Callback>| {
            let received = received.clone();
            let expected = expected.clone();
            async move {
                if result.state != expected {
                    return (CallbackStatus::BAD_REQUEST, "Rappel ChatGPT invalide.");
                }
                let sender = received.lock().unwrap().take();
                if sender.is_some_and(|sender| sender.send(result).is_ok()) {
                    return (
                        CallbackStatus::OK,
                        "Tu peux fermer cet onglet et revenir à InstantService.",
                    );
                }
                (
                    CallbackStatus::GONE,
                    "Cette demande de connexion est terminée.",
                )
            }
        });
        let (stop, shutdown) = oneshot::channel();
        tokio::spawn(async move {
            let _ = axum::serve(listener, Router::new().route(CALLBACK, route))
                .with_graceful_shutdown(async {
                    let _ = shutdown.await;
                })
                .await;
        });

        data.pending = Some(state.clone());
        data.error = None;
        drop(data);
        let client = self.clone();
        // La transaction ne prolonge pas la durée de vie de la session InstantService.
        let session = Arc::downgrade(&session);
        tokio::spawn(async move {
            let outcome = match tokio::time::timeout(Duration::from_secs(180), callback).await {
                Ok(Ok(callback)) => {
                    client
                        .exchange(callback, previous, &verifier, &nonce, &redirect)
                        .await
                }
                _ => Err("La connexion ChatGPT a expiré. Réessaie depuis le panneau.".into()),
            };
            let _ = stop.send(());
            if let Some(session) = session.upgrade() {
                let mut data = session.data.lock().await;
                if data.pending.as_deref() == Some(&state) {
                    data.pending = None;
                    match outcome {
                        Ok((registration, account)) => {
                            data.registration = Some(registration);
                            data.account = Some(account);
                            session.persist(&mut data);
                        }
                        Err(error) => data.error = Some(error),
                    }
                }
            }
        });
        Ok(url)
    }

    /// Retrouve ou crée l’identifiant stable de l’installation locale.
    fn host_id(&self) -> Result<String, String> {
        let mut cache = self.host.lock().unwrap();
        if let Some(host) = cache.as_ref() {
            return Ok(host.clone());
        }
        let path = crate::config_paths::adapt_relative_path("data/ai/chatgpt-host-id");
        let unavailable = |_| "L'identifiant local ChatGPT n'a pas pu être enregistré.".to_string();
        fs::create_dir_all(path.parent().unwrap()).map_err(unavailable)?;
        // L'identifiant d'hôte est stable et ne contient aucune donnée de compte.
        let host = match fs::read_to_string(&path) {
            Ok(value) => value,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let value = format!("urn:uuid:{}", Uuid::new_v4());
                fs::write(path, &value).map_err(unavailable)?;
                value
            }
            Err(error) => return Err(unavailable(error)),
        };
        if host
            .strip_prefix("urn:uuid:")
            .and_then(|id| Uuid::parse_str(id).ok())
            .is_none()
        {
            return Err("L'identifiant local ChatGPT est invalide.".into());
        }
        *cache = Some(host.clone());
        Ok(host)
    }

    /// Échange le code d’autorisation, vérifie l’identité et constitue la connexion.
    async fn exchange(
        &self,
        callback: Callback,
        previous: Option<Registration>,
        verifier: &str,
        nonce: &str,
        redirect: &str,
    ) -> Result<(Registration, Account), String> {
        if callback.error.is_some() {
            return Err("La connexion ChatGPT a été refusée ou annulée.".into());
        }
        let client_id = match (previous.as_ref(), callback.client_id) {
            (Some(account), Some(id)) if account.client_id == id => id,
            (Some(account), None) => account.client_id.clone(),
            (None, Some(id)) if id.starts_with("oaiapp_") => id,
            _ => return Err("Identifiant d'inscription ChatGPT invalide.".into()),
        };
        let code = callback
            .code
            .ok_or_else(|| "Code d'autorisation ChatGPT manquant.".to_string())?;
        let response = self
            .http
            .post(TOKEN_ENDPOINT)
            .form(&[
                ("grant_type", "authorization_code"),
                ("client_id", &client_id),
                ("code", &code),
                ("code_verifier", verifier),
                ("redirect_uri", redirect),
                ("resource", RESOURCE),
            ])
            .send()
            .await
            .map_err(|_| "Impossible de joindre le service de connexion ChatGPT.".to_string())?;
        if !response.status().is_success() {
            return Err("ChatGPT a refusé l'échange du code. Relance la connexion.".into());
        }
        let tokens: Tokens = response
            .json()
            .await
            .map_err(|_| "Réponse de connexion ChatGPT invalide.".to_string())?;
        let expires_at = Instant::now() + Duration::from_secs(tokens.expires_in.min(24 * 3600));
        let claims = self
            .verify_identity(&tokens.id_token, &client_id, nonce)
            .await?;
        if previous
            .as_ref()
            .is_some_and(|account| account.subject != claims.sub)
        {
            return Err("Le compte ChatGPT ne correspond pas à l'inscription sélectionnée.".into());
        }
        if !tokens.permits_plan() {
            return Err("Ce compte n'a pas autorisé l'utilisation de son forfait ChatGPT.".into());
        }
        let response = self
            .http
            .get(format!("{RESOURCE}/models"))
            .bearer_auth(&tokens.access_token)
            .send()
            .await
            .map_err(|_| "Le catalogue de modèles ChatGPT est indisponible.".to_string())?;
        if !response.status().is_success() {
            return Err(api_error(response.status()));
        }
        #[derive(Deserialize)]
        struct Catalogue {
            models: Vec<VisibleModel>,
        }
        #[derive(Deserialize)]
        struct VisibleModel {
            #[serde(flatten)]
            model: Model,
            visibility: String,
        }
        let catalogue: Catalogue = response
            .json()
            .await
            .map_err(|_| "Catalogue ChatGPT illisible.".to_string())?;
        let models: Vec<_> = catalogue
            .models
            .into_iter()
            .filter(|model| model.visibility == "list")
            .map(|model| model.model)
            .collect();
        if models.is_empty() {
            return Err("Aucun modèle ChatGPT n'est disponible pour ton compte.".into());
        }
        let registration = Registration {
            client_id,
            subject: claims.sub,
            email: claims.email,
        };
        Ok((
            registration,
            Account {
                tokens,
                expires_at,
                models,
            },
        ))
    }

    /// Renouvelle sous verrou pour ne jamais utiliser deux fois un jeton rotatif.
    pub(super) async fn access_token(
        &self,
        session: &ChatGptSession,
        model: &str,
    ) -> Result<String, String> {
        let mut data = session.data.lock().await;
        let client_id = data
            .registration
            .as_ref()
            .ok_or_else(reconnect)?
            .client_id
            .clone();
        let account = data.account.as_mut().ok_or_else(reconnect)?;
        if !account
            .models
            .iter()
            .any(|candidate| candidate.slug == model)
        {
            return Err("Choisis un modèle disponible sur ton compte ChatGPT.".into());
        }
        if account.expires_at <= Instant::now() + Duration::from_secs(60) {
            let response = self
                .http
                .post(TOKEN_ENDPOINT)
                .form(&[
                    ("grant_type", "refresh_token"),
                    ("client_id", &client_id),
                    ("refresh_token", &account.tokens.refresh_token),
                    ("resource", RESOURCE),
                ])
                .send()
                .await
                .map_err(|_| {
                    "Le renouvellement ChatGPT est momentanément indisponible.".to_string()
                })?;
            if !response.status().is_success() {
                let status = response.status();
                let body: serde_json::Value = response.json().await.unwrap_or_default();
                if status == StatusCode::UNAUTHORIZED
                    || matches!(
                        body["error"].as_str(),
                        Some(
                            "invalid_grant"
                                | "invalid_refresh_token"
                                | "token_expired"
                                | "refresh_token_expired"
                                | "refresh_token_invalidated"
                                | "refresh_token_reused"
                        )
                    )
                {
                    data.account = None;
                    data.error = session.forget().err();
                    return Err(reconnect());
                }
                return Err(api_error(status));
            }
            let tokens: Tokens = response
                .json()
                .await
                .map_err(|_| "Renouvellement ChatGPT illisible.".to_string())?;
            if !tokens.permits_plan() {
                data.account = None;
                data.error = session.forget().err();
                return Err(reconnect());
            }
            account.expires_at =
                Instant::now() + Duration::from_secs(tokens.expires_in.min(24 * 3600));
            account.tokens = tokens;
            session.persist(&mut data);
        } else if data.error.is_some() {
            session.persist(&mut data);
        }
        Ok(data
            .account
            .as_ref()
            .ok_or_else(reconnect)?
            .tokens
            .access_token
            .clone())
    }

    /// Efface la connexion locale, puis tente de révoquer le jeton auprès du fournisseur.
    pub(crate) async fn disconnect(&self, session: &ChatGptSession) -> Result<bool, String> {
        let mut data = session.data.lock().await;
        session.forget()?;
        data.pending = None;
        data.error = None;
        let Some(account) = data.account.take() else {
            return Ok(true);
        };
        let Some(registration) = data.registration.as_ref() else {
            return Ok(false);
        };
        let Ok(discovery) = self
            .http
            .get(format!("{ISSUER}/.well-known/openid-configuration"))
            .send()
            .await
        else {
            return Ok(false);
        };
        let Ok(discovery) = discovery.json::<serde_json::Value>().await else {
            return Ok(false);
        };
        let Some(endpoint) = discovery["revocation_endpoint"]
            .as_str()
            .and_then(|value| Url::parse(value).ok())
        else {
            return Ok(false);
        };
        if endpoint.origin() != Url::parse(ISSUER).unwrap().origin() {
            return Ok(false);
        }
        Ok(self
            .http
            .post(endpoint)
            .form(&[
                ("token", account.tokens.refresh_token.as_str()),
                ("token_type_hint", "refresh_token"),
                ("client_id", registration.client_id.as_str()),
            ])
            .send()
            .await
            .is_ok_and(|response| response.status() == StatusCode::OK))
    }

    /// Charge les clés publiques OpenID utilisées pour valider le jeton d’identité.
    async fn verify_identity(
        &self,
        token: &str,
        audience: &str,
        nonce: &str,
    ) -> Result<Claims, String> {
        let response = self
            .http
            .get(format!("{ISSUER}/.well-known/jwks.json"))
            .send()
            .await
            .map_err(|_| "Les clés publiques de ChatGPT sont indisponibles.".to_string())?;
        let jwks: Keys = response
            .error_for_status()
            .map_err(|_| "Clés publiques ChatGPT indisponibles.".to_string())?
            .json()
            .await
            .map_err(|_| "Clés publiques ChatGPT illisibles.".to_string())?;
        verify_token(token, audience, nonce, &jwks)
            .ok_or_else(|| "L'identité ChatGPT n'a pas pu être vérifiée.".into())
    }
}

/// Construit le message commun lorsque le compte doit être reconnecté.
fn reconnect() -> String {
    "Connecte ou reconnecte ton compte ChatGPT.".into()
}

/// Produit une valeur aléatoire compatible avec les paramètres OAuth dans une URL.
fn random_value() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(Deserialize)]
struct Header {
    alg: String,
    kid: String,
}
#[derive(Deserialize)]
struct Keys {
    keys: Vec<RsaKey>,
}
#[derive(Deserialize)]
struct RsaKey {
    kid: String,
    kty: String,
    #[serde(default)]
    n: String,
    #[serde(default)]
    e: String,
}
#[derive(Deserialize)]
struct Claims {
    iss: String,
    aud: serde_json::Value,
    azp: Option<String>,
    exp: i64,
    nonce: String,
    sub: String,
    email: Option<String>,
}

/// Vérifie la signature et les revendications OpenID attendues pour ce rappel.
fn verify_token(token: &str, audience: &str, nonce: &str, jwks: &Keys) -> Option<Claims> {
    let (signed, signature) = token.rsplit_once('.')?;
    let (header, body) = signed.split_once('.')?;
    let header: Header = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(header).ok()?).ok()?;
    if header.alg != "RS256" {
        return None;
    }
    let key = jwks
        .keys
        .iter()
        .find(|key| key.kty == "RSA" && key.kid == header.kid)?;
    let key = ring::signature::RsaPublicKeyComponents {
        n: URL_SAFE_NO_PAD.decode(&key.n).ok()?,
        e: URL_SAFE_NO_PAD.decode(&key.e).ok()?,
    };
    key.verify(
        &ring::signature::RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &URL_SAFE_NO_PAD.decode(signature).ok()?,
    )
    .ok()?;
    let claims: Claims = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(body).ok()?).ok()?;
    let audience_matches = claims.aud.as_str() == Some(audience)
        || claims.aud.as_array().is_some_and(|entries| {
            entries.iter().any(|entry| entry.as_str() == Some(audience))
                && (entries.len() == 1 || claims.azp.as_deref() == Some(audience))
        });
    (claims.iss == ISSUER
        && audience_matches
        && claims.nonce == nonce
        && claims.exp > chrono::Utc::now().timestamp()
        && !claims.sub.is_empty())
    .then_some(claims)
}
