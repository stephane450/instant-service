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
//! Detection des baisses d'index cumulatifs et validation explicite d'un nouvel index.
//! Une reprise de croissance ou un acquittement ne cloture pas cet incident.

use super::engine::AlertEngine;
use super::model::AlertOccurrence;
use super::service::EnergyAlertManager;
use crate::energy::model::{EnergyAlertMetric, EnergyAlertRule, EnergyMeter, MeterKind};

#[derive(Debug)]
pub enum IndexValidationError {
    NotIndex,
    NotCurrent,
    Storage(String),
}

impl EnergyAlertManager {
    /// Journalise la cloture sous le verrou partage avec evaluation et acquittement.
    /// La relecture durable rend les repetitions inoffensives apres un nouvel episode.
    pub async fn validate_index(
        &self,
        id: &str,
        actor: &str,
        comment: Option<String>,
    ) -> Result<Option<AlertOccurrence>, IndexValidationError> {
        let _guard = self.gate.lock().await;
        let store = self.store.as_ref().ok_or_else(|| {
            IndexValidationError::Storage("Registre d'alertes indisponible".into())
        })?;
        let Some(occurrence) = store
            .occurrence(id)
            .await
            .map_err(IndexValidationError::Storage)?
        else {
            return Ok(None);
        };
        if occurrence.metric != EnergyAlertMetric::IndexDecrease {
            return Err(IndexValidationError::NotIndex);
        }
        if !occurrence.active {
            return Ok(Some(occurrence));
        }
        let staged = self.staged();
        let occurrence = {
            let mut engine = staged.engine.lock().unwrap();
            let key = (occurrence.meter_id.clone(), occurrence.rule_id.clone());
            if !engine
                .latest
                .get(&key)
                .is_some_and(|latest| latest.id == id && latest.active)
            {
                return Err(IndexValidationError::NotCurrent);
            }
            engine.resolve(
                &key,
                chrono::Utc::now().timestamp_millis(),
                "index_validated",
                None,
            );
            if let Some(transition) = engine.transitions.last_mut() {
                transition.actor = Some(actor.to_owned());
                transition.comment = comment;
            }
            engine.latest[&key].clone()
        };
        self.commit(&staged)
            .await
            .map_err(IndexValidationError::Storage)?;
        Ok(Some(occurrence))
    }
}

impl AlertEngine {
    /// Compare les index successifs et pondere la baisse avec l'unite du compteur.
    pub fn observe_index(
        &mut self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        index: f64,
        timestamp_ms: i64,
        detected_at_ms: i64,
    ) {
        let MeterKind::Cumulative { unit_per_count, .. } = meter.kind else {
            return;
        };
        if !index.is_finite() {
            return;
        }
        let key = (meter.id.clone(), rule.id.clone());
        let state = self.runtime.entry(key).or_default();
        if state
            .last_index
            .is_some_and(|(last, _)| timestamp_ms <= last)
        {
            return;
        }
        let previous = state.last_index.replace((timestamp_ms, index));
        if let Some((_, previous)) = previous {
            let decrease = (previous - index) * unit_per_count;
            if decrease > rule.threshold {
                self.observe(meter, rule, decrease, timestamp_ms, detected_at_ms);
            }
        }
    }
}
