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

//! Gère les connexions ChatGPT des utilisateurs InstantService.
//!
//! OAuth établit et renouvelle la connexion. Le transport Responses utilise
//! ensuite un modèle autorisé par le compte. Sous Windows, le compte
//! InstantService et son empreinte de mot de passe déterminent le coffre.
//!
//! # Limites
//!
//! Le client HTTP refuse les redirections et applique un délai de 15 secondes,
//! sauf lorsque la requête fixe son propre délai.

pub(crate) mod local_connection;
mod oauth;
mod responses;
#[cfg(windows)]
mod vault;

pub(crate) use responses::StructuredRequest;

use std::{fmt, sync::Arc, time::Duration};

use reqwest::{Client, StatusCode, Url};
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const TOKEN_ENDPOINT: &str = "https://auth.openai.com/api/accounts/oauth/token";
const PLAN_SCOPE: &str = "chatgpt.tokens.use.direct";

#[derive(Clone)]
pub(crate) struct ChatGptClient {
    http: Client,
    host: Arc<crate::lock::Mutex<Option<String>>>,
    #[cfg(windows)]
    connections: Arc<crate::lock::Mutex<std::collections::HashMap<String, Arc<ChatGptSession>>>>,
}

impl ChatGptClient {
    /// Construit le client HTTP et initialise les caches locaux de connexion.
    pub(crate) fn new() -> Result<Self, reqwest::Error> {
        Ok(Self {
            http: Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(15))
                .build()?,
            host: Arc::default(),
            #[cfg(windows)]
            connections: Arc::default(),
        })
    }
    #[cfg(windows)]
    /// Retrouve ou restaure la connexion du compte InstantService sur Windows.
    pub(crate) fn connection(&self, username: &str, password_hash: &str) -> Arc<ChatGptSession> {
        use sha2::{Digest, Sha256};
        let mut digest = Sha256::new();
        digest.update((username.len() as u64).to_le_bytes());
        digest.update(username.as_bytes());
        digest.update(password_hash.as_bytes());
        let owner = format!("{:x}", digest.finalize());
        let mut connections = self
            .connections
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        connections
            .entry(owner.clone())
            .or_insert_with(|| {
                let vault = vault::Vault::new(
                    crate::config_paths::adapt_relative_path("data/ai/chatgpt-credentials"),
                    owner,
                );
                let data = vault.load().unwrap_or_else(|_| SessionData {
                    error: Some(
                        "La connexion ChatGPT enregistree n'a pas pu etre restauree.".into(),
                    ),
                    ..SessionData::default()
                });
                Arc::new(ChatGptSession {
                    data: Mutex::new(data),
                    vault: Some(vault),
                })
            })
            .clone()
    }
}

/// Traduit les statuts HTTP utiles en messages destinés à l’interface.
fn api_error(status: StatusCode) -> String {
    match status {
        StatusCode::UNAUTHORIZED => "La connexion ChatGPT a expiré. Reconnecte ton compte.".into(),
        StatusCode::FORBIDDEN => {
            "Cette opération n'est pas autorisée par ton compte ou forfait ChatGPT.".into()
        }
        StatusCode::TOO_MANY_REQUESTS => "La limite d'utilisation de ChatGPT est atteinte.".into(),
        _ => format!("ChatGPT a refusé la requête (HTTP {}).", status.as_u16()),
    }
}

/// État en mémoire de la connexion ChatGPT.
/// Sous Windows, le coffre DPAPI permet de restaurer la connexion par utilisateur InstantService.
#[derive(Default)]
pub(crate) struct ChatGptSession {
    data: Mutex<SessionData>,
    #[cfg(windows)]
    vault: Option<vault::Vault>,
}

impl fmt::Debug for ChatGptSession {
    /// Décrit la session pour le débogage en masquant son contenu.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChatGptSession")
            .finish_non_exhaustive()
    }
}

#[derive(Default)]
struct SessionData {
    registration: Option<Registration>,
    account: Option<Account>,
    pending: Option<String>,
    error: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Registration {
    client_id: String,
    subject: String,
    email: Option<String>,
}

struct Account {
    tokens: Tokens,
    expires_at: std::time::Instant,
    models: Vec<Model>,
}

#[derive(Deserialize)]
struct Tokens {
    access_token: String,
    refresh_token: String,
    expires_in: u64,
    scope: String,
    #[serde(default)]
    id_token: String,
}

impl Tokens {
    /// Vérifie que la portée accordée permet d’utiliser le forfait ChatGPT.
    fn permits_plan(&self) -> bool {
        self.scope
            .split_whitespace()
            .any(|scope| scope == PLAN_SCOPE)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Model {
    slug: String,
    #[serde(default)]
    display_name: String,
}

#[derive(Serialize)]
pub(crate) struct ConnectionStatus {
    pending: bool,
    connected: bool,
    registered: bool,
    email: Option<String>,
    models: Vec<Model>,
    error: Option<String>,
}

impl ChatGptSession {
    /// Sauvegarde l’état sous Windows et conserve un message si le coffre échoue.
    fn persist(&self, data: &mut SessionData) {
        #[cfg(windows)]
        if let Some(vault) = &self.vault {
            data.error = vault.save(data).err().map(|_| {
                "La connexion ChatGPT fonctionne mais n'a pas pu etre sauvegardee.".into()
            });
        }
        #[cfg(not(windows))]
        let _ = data;
    }

    /// Supprime la connexion persistante lorsqu’un coffre Windows est utilisé.
    fn forget(&self) -> Result<(), String> {
        #[cfg(windows)]
        if let Some(vault) = &self.vault {
            vault.clear().map_err(|_| {
                "La connexion ChatGPT enregistree n'a pas pu etre effacee.".to_string()
            })?;
        }
        Ok(())
    }

    /// Expose l’état de connexion et les modèles disponibles pour le panneau.
    pub(crate) async fn status(&self) -> ConnectionStatus {
        let data = self.data.lock().await;
        ConnectionStatus {
            pending: data.pending.is_some(),
            connected: data.account.is_some(),
            registered: data.registration.is_some(),
            email: data
                .account
                .as_ref()
                .and_then(|_| data.registration.as_ref()?.email.clone()),
            models: data
                .account
                .as_ref()
                .map(|account| account.models.clone())
                .unwrap_or_default(),
            error: data.error.clone(),
        }
    }
}
