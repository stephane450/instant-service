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
//! Métriques et monitoring pour les connexions WebSocket

use serde::Serialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use crate::lock::RwLock;
use std::time::SystemTime;

/// Métriques globales des WebSockets
#[derive(Debug)]
pub struct WebSocketMetrics {
    /// Nombre de connexions actives
    pub active_connections: AtomicUsize,

    /// Total de connexions depuis le démarrage
    pub total_connections_lifetime: AtomicU64,

    /// Total d'événements envoyés
    pub total_events_sent: AtomicU64,

    /// Total de bytes envoyés
    pub total_bytes_sent: AtomicU64,

    /// Nombre de reconnexions dans la dernière heure
    pub reconnections_last_hour: AtomicU64,

    /// Taille actuelle du buffer d'événements
    pub event_buffer_size: AtomicUsize,

    /// Métriques par client
    clients: Arc<RwLock<HashMap<String, ClientMetrics>>>,

    /// Timestamp du dernier reset des stats horaires
    last_hourly_reset: Arc<RwLock<SystemTime>>,
}

/// Métriques individuelles par client
#[derive(Debug, Clone, Serialize)]
pub struct ClientMetrics {
    pub id: String,
    pub connected_at: SystemTime,
    pub subscriptions: Vec<String>,
    pub events_received: u64,
    pub bytes_sent: u64,
    pub last_ping: SystemTime,

    /// Latence moyenne en millisecondes
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_latency_ms: Option<f64>,

    /// Nombre de reconnexions pour ce client
    pub reconnection_count: u64,
}

/// Snapshot sérialisable des métriques (pour API admin)
#[derive(Debug, Clone, Serialize)]
pub struct MetricsSnapshot {
    pub active_connections: usize,
    pub total_connections_lifetime: u64,
    pub total_events_sent: u64,
    pub total_bytes_sent: u64,
    pub reconnections_last_hour: u64,
    pub event_buffer_size: usize,
    pub events_per_sec: f64,
    pub bandwidth_kbps: f64,
    pub avg_latency_ms: f64,
    pub timestamp: u64,
}

impl WebSocketMetrics {
    pub fn new() -> Self {
        Self {
            active_connections: AtomicUsize::new(0),
            total_connections_lifetime: AtomicU64::new(0),
            total_events_sent: AtomicU64::new(0),
            total_bytes_sent: AtomicU64::new(0),
            reconnections_last_hour: AtomicU64::new(0),
            event_buffer_size: AtomicUsize::new(0),
            clients: Arc::new(RwLock::new(HashMap::new())),
            last_hourly_reset: Arc::new(RwLock::new(SystemTime::now())),
        }
    }

    /// Enregistre une nouvelle connexion
    pub fn on_client_connected(&self, client_id: String) {
        self.active_connections.fetch_add(1, Ordering::Relaxed);
        self.total_connections_lifetime
            .fetch_add(1, Ordering::Relaxed);

        let metrics = ClientMetrics {
            id: client_id.clone(),
            connected_at: SystemTime::now(),
            subscriptions: Vec::new(),
            events_received: 0,
            bytes_sent: 0,
            last_ping: SystemTime::now(),
            avg_latency_ms: None,
            reconnection_count: 0,
        };

        if let Ok(mut clients) = self.clients.write() {
            clients.insert(client_id, metrics);
        }
    }

    /// Enregistre une déconnexion
    pub fn on_client_disconnected(&self, client_id: &str) {
        self.active_connections.fetch_sub(1, Ordering::Relaxed);

        if let Ok(mut clients) = self.clients.write() {
            clients.remove(client_id);
        }
    }

    /// Enregistre une reconnexion
    pub fn on_client_reconnected(&self, client_id: &str) {
        self.reconnections_last_hour.fetch_add(1, Ordering::Relaxed);

        if let Ok(mut clients) = self.clients.write() {
            if let Some(client) = clients.get_mut(client_id) {
                client.reconnection_count += 1;
            }
        }

        self.check_hourly_reset();
    }

    /// Met à jour les subscriptions d'un client
    pub fn update_subscriptions(&self, client_id: &str, subscriptions: Vec<String>) {
        if let Ok(mut clients) = self.clients.write() {
            if let Some(client) = clients.get_mut(client_id) {
                client.subscriptions = subscriptions;
            }
        }
    }

    /// Enregistre un événement envoyé
    pub fn on_event_sent(&self, client_id: &str, bytes: usize) {
        self.total_events_sent.fetch_add(1, Ordering::Relaxed);
        self.total_bytes_sent
            .fetch_add(bytes as u64, Ordering::Relaxed);

        if let Ok(mut clients) = self.clients.write() {
            if let Some(client) = clients.get_mut(client_id) {
                client.events_received += 1;
                client.bytes_sent += bytes as u64;
            }
        }
    }

    /// Met à jour la latence d'un client
    pub fn update_latency(&self, client_id: &str, latency_ms: f64) {
        if let Ok(mut clients) = self.clients.write() {
            if let Some(client) = clients.get_mut(client_id) {
                // Moyenne mobile simple
                client.avg_latency_ms = Some(match client.avg_latency_ms {
                    Some(avg) => (avg * 0.9) + (latency_ms * 0.1),
                    None => latency_ms,
                });
            }
        }
    }

    /// Met à jour le timestamp du dernier ping
    pub fn update_last_ping(&self, client_id: &str) {
        if let Ok(mut clients) = self.clients.write() {
            if let Some(client) = clients.get_mut(client_id) {
                client.last_ping = SystemTime::now();
            }
        }
    }

    /// Met à jour la taille du buffer
    pub fn update_buffer_size(&self, size: usize) {
        self.event_buffer_size.store(size, Ordering::Relaxed);
    }

    /// Récupère un snapshot sérialisable des métriques
    pub fn snapshot(&self) -> MetricsSnapshot {
        let now = SystemTime::now();

        // Calcul approximatif des événements/sec (basé sur les 60 dernières secondes)
        let events_per_sec = self.total_events_sent.load(Ordering::Relaxed) as f64 / 60.0;

        // Calcul de la bande passante en KB/s
        let bandwidth_kbps = (self.total_bytes_sent.load(Ordering::Relaxed) as f64 / 1024.0) / 60.0;

        // Calcul de la latence moyenne globale
        let avg_latency_ms = if let Ok(clients) = self.clients.read() {
            let latencies: Vec<f64> = clients.values().filter_map(|c| c.avg_latency_ms).collect();

            if !latencies.is_empty() {
                latencies.iter().sum::<f64>() / latencies.len() as f64
            } else {
                0.0
            }
        } else {
            0.0
        };

        MetricsSnapshot {
            active_connections: self.active_connections.load(Ordering::Relaxed),
            total_connections_lifetime: self.total_connections_lifetime.load(Ordering::Relaxed),
            total_events_sent: self.total_events_sent.load(Ordering::Relaxed),
            total_bytes_sent: self.total_bytes_sent.load(Ordering::Relaxed),
            reconnections_last_hour: self.reconnections_last_hour.load(Ordering::Relaxed),
            event_buffer_size: self.event_buffer_size.load(Ordering::Relaxed),
            events_per_sec,
            bandwidth_kbps,
            avg_latency_ms,
            timestamp: now
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis() as u64,
        }
    }

    /// Récupère la liste des clients connectés
    pub fn get_clients(&self) -> Vec<ClientMetrics> {
        if let Ok(clients) = self.clients.read() {
            clients.values().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Reset des statistiques horaires
    fn check_hourly_reset(&self) {
        if let Ok(mut last_reset) = self.last_hourly_reset.write() {
            if let Ok(elapsed) = SystemTime::now().duration_since(*last_reset) {
                if elapsed.as_secs() >= 3600 {
                    self.reconnections_last_hour.store(0, Ordering::Relaxed);
                    *last_reset = SystemTime::now();
                }
            }
        }
    }
}

impl Default for WebSocketMetrics {
    fn default() -> Self {
        Self::new()
    }
}
