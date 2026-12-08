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
//! Gestionnaire des subscriptions et du buffer d'événements

use super::protocol::{StoredEvent, VariableChangeEvent, VariableSnapshot};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use crate::lock::RwLock;

/// Gestionnaire des subscriptions clients
#[derive(Debug, Clone)]
pub struct SubscriptionManager {
    /// Registre: client_id -> ensemble de paths
    subscriptions: Arc<RwLock<HashMap<String, HashSet<String>>>>,

    /// Buffer circulaire des derniers événements (pour replay)
    event_buffer: Arc<RwLock<VecDeque<StoredEvent>>>,

    /// Taille maximale du buffer
    max_buffer_size: usize,

    /// Compteur global d'événements
    event_counter: Arc<RwLock<u64>>,

    /// Cache des dernières valeurs connues (pour snapshot)
    value_cache: Arc<RwLock<HashMap<String, Value>>>,
}

impl SubscriptionManager {
    pub fn new(max_buffer_size: usize) -> Self {
        Self {
            subscriptions: Arc::new(RwLock::new(HashMap::new())),
            event_buffer: Arc::new(RwLock::new(VecDeque::with_capacity(max_buffer_size))),
            max_buffer_size,
            event_counter: Arc::new(RwLock::new(0)),
            value_cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Enregistre un nouveau client
    pub fn register_client(&self, client_id: String) {
        if let Ok(mut subs) = self.subscriptions.write() {
            subs.entry(client_id).or_insert_with(HashSet::new);
        }
    }

    /// Supprime un client
    pub fn unregister_client(&self, client_id: &str) {
        if let Ok(mut subs) = self.subscriptions.write() {
            subs.remove(client_id);
        }
    }

    /// Ajoute des subscriptions pour un client
    pub fn subscribe(&self, client_id: &str, paths: Vec<String>) -> Result<(), String> {
        if let Ok(mut subs) = self.subscriptions.write() {
            let client_subs = subs
                .entry(client_id.to_string())
                .or_insert_with(HashSet::new);

            for path in paths {
                client_subs.insert(path);
            }
            Ok(())
        } else {
            Err("Impossible de verrouiller les subscriptions".to_string())
        }
    }

    /// Retire des subscriptions pour un client
    pub fn unsubscribe(&self, client_id: &str, paths: Vec<String>) {
        if let Ok(mut subs) = self.subscriptions.write() {
            if let Some(client_subs) = subs.get_mut(client_id) {
                for path in paths {
                    client_subs.remove(&path);
                }
            }
        }
    }

    /// Récupère les subscriptions d'un client
    pub fn get_subscriptions(&self, client_id: &str) -> Vec<String> {
        if let Ok(subs) = self.subscriptions.read() {
            subs.get(client_id)
                .map(|set| set.iter().cloned().collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        }
    }

    /// Réunit les chemins suivis par au moins un client, sans doublons.
    pub(super) fn subscribed_paths(&self, filter: impl Fn(&str) -> bool) -> HashSet<String> {
        self.subscriptions
            .read()
            .map(|subscriptions| {
                subscriptions
                    .values()
                    .flatten()
                    .filter(|path| filter(path))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Récupère tous les clients abonnés à un path spécifique
    pub fn get_subscribers(&self, path: &str) -> Vec<String> {
        if let Ok(subs) = self.subscriptions.read() {
            subs.iter()
                .filter(|(_, paths)| paths.contains(path))
                .map(|(client_id, _)| client_id.clone())
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Publie un changement de variable
    pub fn publish_change(&self, changes: Vec<VariableChangeEvent>) -> u64 {
        // Incrémenter le compteur d'événements
        let event_id = if let Ok(mut counter) = self.event_counter.write() {
            *counter += 1;
            *counter
        } else {
            return 0;
        };

        // Mettre à jour le cache des valeurs
        if let Ok(mut cache) = self.value_cache.write() {
            for change in &changes {
                cache.insert(change.path.clone(), change.value.clone());
            }
        }

        // Ajouter l'événement au buffer
        let stored_event = StoredEvent::new(event_id, changes);

        if let Ok(mut buffer) = self.event_buffer.write() {
            buffer.push_back(stored_event);

            // Limiter la taille du buffer (FIFO)
            while buffer.len() > self.max_buffer_size {
                buffer.pop_front();
            }
        }

        event_id
    }

    /// Récupère les événements pour replay
    pub fn get_events_since(&self, last_event_id: u64) -> Vec<StoredEvent> {
        if let Ok(buffer) = self.event_buffer.read() {
            buffer
                .iter()
                .filter(|event| event.event_id > last_event_id)
                .cloned()
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Génère un snapshot pour un client (toutes ses subscriptions)
    pub fn generate_snapshot(&self, client_id: &str) -> Vec<VariableSnapshot> {
        let subscriptions = self.get_subscriptions(client_id);

        if let Ok(cache) = self.value_cache.read() {
            subscriptions
                .iter()
                .filter_map(|path| {
                    cache.get(path).map(|value| VariableSnapshot {
                        path: path.clone(),
                        value: value.clone(),
                    })
                })
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Récupère la taille actuelle du buffer
    pub fn get_buffer_size(&self) -> usize {
        if let Ok(buffer) = self.event_buffer.read() {
            buffer.len()
        } else {
            0
        }
    }

    /// Récupère l'ID du dernier événement
    pub fn get_last_event_id(&self) -> u64 {
        if let Ok(counter) = self.event_counter.read() {
            *counter
        } else {
            0
        }
    }

    /// Force la resynchronisation de tous les clients (admin action)
    pub fn force_resync_all(&self) -> Vec<String> {
        if let Ok(subs) = self.subscriptions.read() {
            subs.keys().cloned().collect()
        } else {
            Vec::new()
        }
    }

    /// Nettoie le buffer d'événements (admin action)
    pub fn clear_buffer(&self) {
        if let Ok(mut buffer) = self.event_buffer.write() {
            buffer.clear();
        }
    }

    // ========== MÉTHODES POUR PERSISTENCE FUTURE ==========

    /// Prépare les événements pour persistence (non utilisé pour le moment)
    #[allow(dead_code)]
    pub fn get_events_to_persist(&self) -> Vec<StoredEvent> {
        if let Ok(buffer) = self.event_buffer.read() {
            buffer
                .iter()
                .filter(|event| !event.persisted)
                .cloned()
                .collect()
        } else {
            Vec::new()
        }
    }

    /// Marque les événements comme persistés (non utilisé pour le moment)
    #[allow(dead_code)]
    pub fn mark_as_persisted(&self, event_ids: Vec<u64>) {
        if let Ok(mut buffer) = self.event_buffer.write() {
            for event in buffer.iter_mut() {
                if event_ids.contains(&event.event_id) {
                    // Cette ligne sera utilisée quand on implémentera la persistence
                    // event.persisted = true;
                    let _ = event; // Pour éviter le warning unused
                }
            }
        }
    }

    /// Charge des événements depuis la persistence (non utilisé pour le moment)
    #[allow(dead_code)]
    pub fn load_from_persistence(&self, _events: Vec<StoredEvent>) {
        // TODO: Implémenter quand on ajoutera SQLite/Redis
        // Pour le moment, on ne fait rien
    }
}

impl Default for SubscriptionManager {
    fn default() -> Self {
        Self::new(1000) // Buffer par défaut de 1000 événements
    }
}
