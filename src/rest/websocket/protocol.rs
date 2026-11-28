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
//! Protocole de messages WebSocket pour le système pub/sub

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::SystemTime;

/// Messages envoyés par le client vers le serveur
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    /// Reçoit l’état initial des occurrences, puis leurs mises à jour.
    SubscribeAlarms,
    UnsubscribeAlarms,
    AcknowledgeAlarm {
        id: uuid::Uuid,
    },

    /// S'abonner à des variables spécifiques
    Subscribe {
        paths: Vec<String>,
        client_id: String,
    },

    /// Se désabonner de certaines variables
    Unsubscribe {
        paths: Vec<String>,
        client_id: String,
    },

    /// Heartbeat ping
    Ping {
        timestamp: u64,
        #[serde(default)]
        last_event_id: u64,
    },

    /// Demande de snapshot complet (resynchronisation)
    RequestSnapshot {
        client_id: String,
        #[serde(default)]
        paths: Option<Vec<String>>, // Si None, toutes les subscriptions
    },

    /// Demande de replay d'événements manqués
    ReplayRequest {
        client_id: String,
        last_event_id: u64,
    },

    /// Écriture d'une variable (affectation)
    WriteVariable {
        client_id: String,
        path: String,
        value: Value,
    },
}

/// Messages envoyés par le serveur vers le client
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage {
    AlarmSnapshot {
        alarms: Vec<crate::runtime::alarm::Occurrence>,
        can_acknowledge: bool,
    },
    AlarmChanges {
        upserts: Vec<crate::runtime::alarm::Occurrence>,
        removed: Vec<uuid::Uuid>,
    },
    AlarmAcknowledged {
        id: uuid::Uuid,
        error: Option<String>,
    },

    /// Événement de changement de variable
    VariableChange {
        event_id: u64,
        timestamp: u64,
        changes: Vec<VariableChangeEvent>,
    },

    /// Réponse heartbeat
    Pong { timestamp: u64, server_time: u64 },

    /// Snapshot complet (resynchronisation)
    Snapshot {
        event_id: u64,
        timestamp: u64,
        variables: Vec<VariableSnapshot>,
    },

    /// Replay d'événements manqués
    Replay {
        from_event_id: u64,
        to_event_id: u64,
        events: Vec<ReplayEvent>,
    },

    /// Confirmation de subscription
    SubscribeAck {
        client_id: String,
        paths: Vec<String>,
        success: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// Confirmation d'écriture de variable
    WriteAck {
        client_id: String,
        path: String,
        success: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<String>,
    },

    /// Erreur
    Error { code: String, message: String },
}

/// Détail d'un changement de variable
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariableChangeEvent {
    pub path: String,
    pub value: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_value: Option<Value>,
}

/// Snapshot d'une variable (pour resynchronisation)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariableSnapshot {
    pub path: String,
    pub value: Value,
}

/// Événement pour replay
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayEvent {
    pub event_id: u64,
    pub timestamp: u64,
    pub changes: Vec<VariableChangeEvent>,
}

/// Structure interne pour stocker les événements (avec préparation pour persistence)
#[derive(Debug, Clone)]
pub struct StoredEvent {
    pub event_id: u64,
    pub timestamp: SystemTime,
    pub changes: Vec<VariableChangeEvent>,

    // Champs pour persistence future (non utilisés pour le moment)
    #[allow(dead_code)]
    pub persisted: bool,
    #[allow(dead_code)]
    pub checksum: Option<String>,
}

impl StoredEvent {
    pub fn new(event_id: u64, changes: Vec<VariableChangeEvent>) -> Self {
        Self {
            event_id,
            timestamp: SystemTime::now(),
            changes,
            persisted: false,
            checksum: None,
        }
    }

    /// Prépare l'événement pour la persistence (à implémenter plus tard)
    #[allow(dead_code)]
    pub fn prepare_for_persistence(&mut self) {
        // TODO: Calculer checksum, marquer comme prêt pour persistence
        // Sera utilisé quand on ajoutera SQLite/Redis
    }
}

/// Conversion timestamp SystemTime vers u64 (millisecondes depuis epoch)
pub fn system_time_to_millis(time: SystemTime) -> u64 {
    time.duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// Conversion u64 vers SystemTime
pub fn millis_to_system_time(millis: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + std::time::Duration::from_millis(millis)
}
