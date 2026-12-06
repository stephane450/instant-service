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
//! Catalogue des événements : les appelants ne dépendent d'aucun stockage.

use super::model::{Level, LogEvent};

pub fn server_starting() -> LogEvent {
    LogEvent::new(Level::Info, "server.starting", "Démarrage du serveur")
        .field("version", env!("CARGO_PKG_VERSION"))
        .field("pid", std::process::id())
}

pub fn server_listening(address: impl ToString) -> LogEvent {
    LogEvent::new(Level::Info, "server.listening", "Serveur HTTPS en écoute")
        .field("address", address)
}

pub fn web_certificate_generated(path: impl ToString) -> LogEvent {
    LogEvent::new(
        Level::Info,
        "server.tls_certificate_generated",
        "Certificat HTTPS autosigné généré",
    )
    .field("certificate_path", path)
}

pub fn server_stopped() -> LogEvent {
    LogEvent::new(Level::Info, "server.stopped", "Arrêt du serveur")
}

pub fn server_failed(stage: &str, error: impl ToString) -> LogEvent {
    LogEvent::new(Level::Error, "server.failed", "Erreur du serveur")
        .field("stage", stage)
        .field("error", error)
}

/// Le mode décrit la session effectivement créée, y compris lors d'une reconnexion.
/// Aucun secret ni identifiant de session n'est inclus dans le journal.
pub fn user_logged_in(username: &str, persistent: bool) -> LogEvent {
    LogEvent::new(Level::Info, "auth.login", "Connexion utilisateur")
        .field("username", username)
        .field("persistent", persistent)
}

pub fn user_logged_out(username: &str, reason: &str) -> LogEvent {
    LogEvent::new(Level::Info, "auth.logout", "Fin de session utilisateur")
        .field("username", username)
        .field("reason", reason)
}

pub fn login_failed(username: &str) -> LogEvent {
    LogEvent::new(Level::Warning, "auth.login_failed", "Échec de connexion")
        .field("username", username)
}
