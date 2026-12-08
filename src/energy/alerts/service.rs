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
//! Facade du registre : reprise, evaluation preparee, publication et acquittement.
//! Le verrou asynchrone serialise les ecritures ; SQLite reste la source durable.

use std::path::Path;
use crate::lock::Mutex;

use super::engine::{AlertEngine, RuleRuntime};
use super::model::{
    AlertHealth, AlertHistoryFilter, AlertOccurrence, AlertTransition, UnavailableRule,
};
use super::periods::Observation;
use super::store::AlertStore;
use crate::energy::model::{EnergyAlertRule, EnergyMeter};

#[derive(Default)]
/// Coordonne le moteur en mémoire et le registre durable. Le verrou `gate`
/// couvre les opérations asynchrones ; les mutex internes protègent les instantanés.
pub struct EnergyAlertManager {
    pub(super) engine: Mutex<AlertEngine>,
    pub(super) store: Option<AlertStore>,
    health: Mutex<AlertHealth>,
    pub(crate) gate: tokio::sync::Mutex<()>,
}

impl EnergyAlertManager {
    /// Reconstruit l'etat et refuse un checkpoint incoherent avec son occurrence.
    pub async fn open(path: &Path) -> Result<Self, String> {
        let store = AlertStore::open(path).await?;
        let mut engine = AlertEngine::default();
        for checkpoint in store.checkpoints().await? {
            let state: RuleRuntime =
                serde_json::from_value(checkpoint.state).map_err(|error| error.to_string())?;
            let key = (checkpoint.meter_id, checkpoint.rule_id);
            if let Some(id) = &state.occurrence_id {
                let occurrence = store
                    .occurrence(id)
                    .await?
                    .ok_or_else(|| format!("Occurrence absente du registre: {id}"))?;
                if occurrence.active != state.active {
                    return Err(format!("Etat incoherent pour l'occurrence {id}"));
                }
                engine.latest.insert(key.clone(), occurrence);
            }
            engine.runtime.insert(key, state);
        }
        Ok(Self {
            engine: Mutex::new(engine),
            store: Some(store),
            ..Default::default()
        })
    }

    /// Marque l'évaluateur comme activé, sans garantir qu'un cycle ait déjà réussi.
    pub fn enable_evaluation(&self) {
        self.health.lock().unwrap().evaluation_enabled = true;
    }

    pub(crate) fn record_evaluation(&self, result: &Result<(), String>) {
        let mut health = self.health.lock().unwrap();
        health.last_evaluated_at_ms = Some(chrono::Utc::now().timestamp_millis());
        match result {
            Ok(()) => {
                health.last_success_at_ms = health.last_evaluated_at_ms;
                health.last_error = None;
            }
            Err(error) => health.last_error = Some(error.clone()),
        }
    }

    /// Combine le dernier état d'exécution et les règles actuellement sans données.
    pub fn health(&self) -> AlertHealth {
        let mut health = self.health.lock().unwrap().clone();
        health.unavailable_rules = self
            .engine
            .lock()
            .unwrap()
            .runtime
            .iter()
            .filter(|(_, runtime)| runtime.data_unavailable)
            .map(|((meter_id, rule_id), _)| UnavailableRule {
                meter_id: meter_id.clone(),
                rule_id: rule_id.clone(),
            })
            .collect();
        health
    }

    pub(crate) fn snapshot(&self) -> AlertEngine {
        self.engine.lock().unwrap().clone()
    }

    /// Copie de travail isolée, sans registre : préparer une évaluation ne publie rien.
    pub(crate) fn staged(&self) -> Self {
        Self {
            engine: Mutex::new(self.snapshot()),
            ..Default::default()
        }
    }

    /// Publie l'etat en memoire seulement apres la transaction SQLite reussie.
    pub(crate) async fn commit(&self, staged: &Self) -> Result<(), String> {
        let mut engine = staged.snapshot();
        if let Some(store) = &self.store {
            store
                .commit_evaluation(
                    &engine.checkpoints()?,
                    &engine.pending.values().cloned().collect::<Vec<_>>(),
                    &engine.transitions,
                )
                .await?;
        }
        engine.pending.clear();
        engine.transitions.clear();
        *self.engine.lock().unwrap() = engine;
        Ok(())
    }

    pub(crate) fn reconcile_rules(&self, meters: &[EnergyMeter]) {
        self.engine
            .lock()
            .unwrap()
            .reconcile(meters, chrono::Utc::now().timestamp_millis());
    }

    /// Dernier épisode connu par règle, trié par mise à jour décroissante.
    /// L'historique complet doit être demandé au registre via `history`.
    pub fn events(&self) -> Vec<AlertOccurrence> {
        let mut events: Vec<_> = self
            .engine
            .lock()
            .unwrap()
            .latest
            .values()
            .cloned()
            .collect();
        events.sort_by(|first, second| second.updated_at_ms.cmp(&first.updated_at_ms));
        events
    }

    #[cfg(test)]
    pub(crate) fn update_data_availability(
        &self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        available: bool,
    ) -> bool {
        self.engine
            .lock()
            .unwrap()
            .availability(meter, rule, available)
    }

    #[cfg(test)]
    pub(crate) fn observe(
        &self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        value: f64,
        timestamp_ms: i64,
    ) {
        self.engine.lock().unwrap().observe(
            meter,
            rule,
            value,
            timestamp_ms,
            chrono::Utc::now().timestamp_millis(),
        );
    }

    /// Lit l'historique durable filtré et paginé ; exige un registre disponible.
    pub async fn history(
        &self,
        filter: &AlertHistoryFilter,
    ) -> Result<Vec<AlertOccurrence>, String> {
        self.store
            .as_ref()
            .ok_or("Registre d'alertes indisponible")?
            .history(filter)
            .await
    }

    pub(crate) fn apply_observation(
        &self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        observation: Observation,
    ) {
        let mut engine = self.engine.lock().unwrap();
        let detected_at_ms = chrono::Utc::now().timestamp_millis();
        match observation {
            Observation::Value {
                timestamp_ms,
                value,
            } => {
                engine.availability(meter, rule, true);
                engine.observe(meter, rule, value, timestamp_ms, detected_at_ms);
            }
            Observation::Index {
                timestamp_ms,
                index,
            } => {
                engine.availability(meter, rule, true);
                engine.observe_index(meter, rule, index, timestamp_ms, detected_at_ms);
            }
            Observation::PeriodStart { timestamp_ms } => {
                engine.begin_period(&meter.id, &rule.id, timestamp_ms)
            }
            Observation::Unavailable => {
                engine.availability(meter, rule, false);
            }
        }
    }

    /// Renvoie `None` pour un épisode inconnu, sinon ses transitions persistées.
    pub async fn journal(&self, id: &str) -> Result<Option<Vec<AlertTransition>>, String> {
        let store = self
            .store
            .as_ref()
            .ok_or("Registre d'alertes indisponible")?;
        if store.occurrence(id).await?.is_none() {
            return Ok(None);
        }
        Ok(Some(store.journal(id).await?))
    }

    /// Compte les épisodes correspondant aux filtres, indépendamment de la pagination.
    pub async fn count(&self, filter: &AlertHistoryFilter) -> Result<i64, String> {
        self.store
            .as_ref()
            .ok_or("Registre d'alertes indisponible")?
            .count(filter)
            .await
    }

    /// Acquitte sans modifier l'etat actif ni la cause de cloture de l'occurrence.
    pub async fn acknowledge(
        &self,
        id: &str,
        actor: &str,
        comment: Option<String>,
    ) -> Result<Option<AlertOccurrence>, String> {
        let _guard = self.gate.lock().await;
        let occurrence = self
            .store
            .as_ref()
            .ok_or("Registre d'alertes indisponible")?
            .acknowledge(id, actor, chrono::Utc::now().timestamp_millis(), comment)
            .await?;
        if let Some(occurrence) = &occurrence {
            let key = (occurrence.meter_id.clone(), occurrence.rule_id.clone());
            let mut engine = self.engine.lock().unwrap();
            if engine
                .latest
                .get(&key)
                .is_some_and(|latest| latest.id == id)
            {
                engine.latest.insert(key, occurrence.clone());
            }
        }
        Ok(occurrence)
    }
}
