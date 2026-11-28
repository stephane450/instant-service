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
//! Observer pour détecter les changements dans le contexte réactif

use super::protocol::VariableChangeEvent;
use crate::runtime::alarm::CatalogEvent;
use serde_json::Value;
use tokio::sync::broadcast;

/// Observer qui détecte les changements de variables dans le runtime
#[derive(Debug, Clone)]
pub struct ContextObserver {
    /// Canal de broadcast pour les changements
    tx: broadcast::Sender<Vec<VariableChangeEvent>>,
    /// Canal des occurrences d’alarme, indépendant des liaisons de variables.
    alarms: broadcast::Sender<CatalogEvent>,
}

impl ContextObserver {
    /// Crée un nouvel observer avec une capacité de buffer
    pub fn new(capacity: usize) -> Self {
        let (tx, _rx) = broadcast::channel(capacity);
        Self {
            tx,
            alarms: broadcast::channel(capacity).0,
        }
    }

    /// Notifie un changement de variable
    pub fn notify_change(&self, path: String, new_value: Value, old_value: Option<Value>) {
        // Ne notifier que si la valeur a réellement changé
        if old_value.as_ref() == Some(&new_value) {
            return;
        }

        let change = VariableChangeEvent {
            path,
            value: new_value,
            old_value,
        };

        // Envoyer l'événement (ignorer les erreurs si pas de receivers)
        let _ = self.tx.send(vec![change]);
    }

    pub(crate) fn notify_alarms(&self, event: CatalogEvent) {
        let _ = self.alarms.send(event);
    }

    pub(crate) fn subscribe_alarms(&self) -> broadcast::Receiver<CatalogEvent> {
        self.alarms.subscribe()
    }

    /// Notifie plusieurs changements en batch
    pub fn notify_changes(&self, changes: Vec<VariableChangeEvent>) {
        if changes.is_empty() {
            return;
        }

        // Envoyer le batch (ignorer les erreurs si pas de receivers)
        let _ = self.tx.send(changes);
    }

    /// Créé un receiver pour écouter les changements
    pub fn subscribe(&self) -> broadcast::Receiver<Vec<VariableChangeEvent>> {
        self.tx.subscribe()
    }

    /// Récupère le nombre de receivers actifs
    pub fn receiver_count(&self) -> usize {
        self.tx.receiver_count()
    }
}

impl Default for ContextObserver {
    fn default() -> Self {
        Self::new(1000)
    }
}

// ========== MÉTHODES D'INTÉGRATION AVEC LE RUNTIME ==========

/// Helper pour capturer les changements dans le contexte
/// Cette structure sera utilisée par l'évaluateur pour tracker les modifications
#[derive(Debug, Default)]
pub struct ChangeTracker {
    changes: Vec<VariableChangeEvent>,
}

impl ChangeTracker {
    pub fn new() -> Self {
        Self {
            changes: Vec::new(),
        }
    }

    /// Enregistre un changement
    pub fn track_change(&mut self, path: String, new_value: Value, old_value: Option<Value>) {
        // Ne tracker que si la valeur a changé
        if old_value.as_ref() != Some(&new_value) {
            self.changes.push(VariableChangeEvent {
                path,
                value: new_value,
                old_value,
            });
        }
    }

    /// Récupère tous les changements et reset le tracker
    pub fn take_changes(&mut self) -> Vec<VariableChangeEvent> {
        std::mem::take(&mut self.changes)
    }

    /// Vérifie si des changements ont été enregistrés
    pub fn has_changes(&self) -> bool {
        !self.changes.is_empty()
    }
}

// ========== HOOK POUR INTÉGRATION FUTURE ==========

/// Trait pour les objets qui peuvent être observés
/// Sera implémenté par Context plus tard
#[allow(dead_code)]
pub trait Observable {
    /// Attache un observer
    fn attach_observer(&mut self, observer: ContextObserver);

    /// Détache l'observer
    fn detach_observer(&mut self);

    /// Vérifie si un observer est attaché
    fn has_observer(&self) -> bool;
}

// NOTE: L'implémentation réelle de Observable pour Context sera faite
// dans un prochain fichier quand on intégrera avec le runtime
