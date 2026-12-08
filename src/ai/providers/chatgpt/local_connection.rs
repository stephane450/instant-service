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

//! Rattache la connexion ChatGPT à une session InstantService locale.
//! Le même contrôle d’adresse et la même résolution du compte s’appliquent
//! aux opérations de connexion et aux propositions de l’assistant.

use crate::{
    ai::providers::chatgpt::{ChatGptClient, ChatGptSession, ConnectionStatus},
    context::Context,
    rights::auth::SessionStore,
};
use std::{net::IpAddr, sync::Arc};
use crate::lock::Mutex;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AccessError {
    Remote,
    ExpiredSession,
    #[cfg(windows)]
    UnavailableAccount,
}

pub(crate) struct LocalConnection<'a> {
    client: &'a ChatGptClient,
    session: Arc<ChatGptSession>,
}

impl<'a> LocalConnection<'a> {
    /// Vérifie l’adresse du pair avant de consulter la session InstantService,
    /// sans prolonger sa durée de vie.
    pub(crate) fn resolve(
        peer: IpAddr,
        sessions: &SessionStore,
        session_id: &str,
        ctx: &Mutex<Context>,
        client: &'a ChatGptClient,
    ) -> Result<Self, AccessError> {
        if !peer.is_loopback() {
            return Err(AccessError::Remote);
        }
        let session = sessions
            .lookup_session(session_id, false)
            .ok_or(AccessError::ExpiredSession)?;

        #[cfg(windows)]
        let session = {
            // Le coffre est lié au compte local actif et à son empreinte de mot de passe.
            let context = ctx.lock().unwrap();
            let user = context
                .users_config
                .user(&session.username)
                .filter(|user| user.active)
                .ok_or(AccessError::UnavailableAccount)?;
            client.connection(&user.username, &user.password_hash)
        };
        #[cfg(not(windows))]
        let session = {
            // Sur les autres plateformes, la connexion reste attachée à la session.
            let _ = ctx;
            session.chatgpt
        };
        Ok(Self { client, session })
    }

    /// Fournit au moteur de génération la connexion du compte résolu pour cette requête.
    pub(crate) fn session(&self) -> &ChatGptSession {
        &self.session
    }

    /// Démarre OAuth et renvoie l’URL d’autorisation à ouvrir dans le navigateur.
    /// Le choix d’un autre compte est transmis au fournisseur.
    pub(crate) async fn start(&self, new_account: bool) -> Result<reqwest::Url, String> {
        self.client
            .start(Arc::clone(&self.session), new_account)
            .await
    }

    /// Lit l’état de la connexion tel qu’il est présenté à l’interface.
    pub(crate) async fn status(&self) -> ConnectionStatus {
        self.session.status().await
    }

    /// Ferme la connexion et indique si la révocation a réussi côté fournisseur.
    pub(crate) async fn disconnect(&self) -> Result<bool, String> {
        self.client.disconnect(&self.session).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chatgpt_local_connection_rejects_remote_peers_before_session_lookup() {
        let client = ChatGptClient::new().unwrap();
        let ctx = Mutex::new(Context::new());
        let sessions = SessionStore::new(1, 1);
        for (peer, expected) in [
            ("192.0.2.1", AccessError::Remote),
            ("2001:db8::1", AccessError::Remote),
            ("127.0.0.1", AccessError::ExpiredSession),
            ("::1", AccessError::ExpiredSession),
        ] {
            let result =
                LocalConnection::resolve(peer.parse().unwrap(), &sessions, "absent", &ctx, &client);
            assert_eq!(result.err(), Some(expected), "{peer}");
        }
    }
}
