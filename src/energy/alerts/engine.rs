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
//! Machine d'etat des episodes d'alerte, independante des entrees-sorties.
//! Occurrences et transitions en attente sont publiees ensemble par le service.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use super::model::{AlertOccurrence, AlertTransition, EvaluationCheckpoint};
use crate::energy::model::{EnergyAlertMetric, EnergyAlertRule, EnergyMeter};

/// Identite stable d'une regle : compteur puis identifiant de regle.
pub type RuleKey = (String, String);

#[derive(Clone, Default, Serialize, Deserialize)]
/// Checkpoint durable : maintien, cooldown, periode et dernier index traite.
pub struct RuleRuntime {
    pub above_since_ms: Option<i64>,
    pub last_triggered_at_ms: Option<i64>,
    pub last_observed_at_ms: Option<i64>,
    pub active: bool,
    pub data_unavailable: bool,
    pub rule_snapshot: Option<EnergyAlertRule>,
    pub occurrence_id: Option<String>,
    #[serde(default)]
    pub meter_signature: Option<serde_json::Value>,
    #[serde(default)]
    pub period_start_ms: Option<i64>,
    #[serde(default)]
    pub last_index: Option<(i64, f64)>,
}

#[derive(Clone, Default)]
/// Etat courant et modifications preparees pour une transaction d'evaluation.
pub struct AlertEngine {
    pub runtime: HashMap<RuleKey, RuleRuntime>,
    pub latest: HashMap<RuleKey, AlertOccurrence>,
    pub pending: HashMap<String, AlertOccurrence>,
    pub transitions: Vec<AlertTransition>,
}

impl AlertEngine {
    pub fn checkpoints(&self) -> Result<Vec<EvaluationCheckpoint>, String> {
        self.runtime
            .iter()
            .map(|((meter_id, rule_id), state)| {
                Ok(EvaluationCheckpoint {
                    meter_id: meter_id.clone(),
                    rule_id: rule_id.clone(),
                    state: serde_json::to_value(state).map_err(|error| error.to_string())?,
                })
            })
            .collect()
    }

    /// Clot les anciens episodes si la regle ou l'une de ses sources a change.
    pub fn reconcile(&mut self, meters: &[EnergyMeter], now_ms: i64) {
        let configured: HashMap<RuleKey, (&EnergyAlertRule, serde_json::Value)> = meters.iter().filter(|meter| meter.enabled)
            .flat_map(|meter| meter.alert_rules.iter().filter(|rule| rule.enabled)
                .map(move |rule| {
                    let mut participants = vec![meter];
                    if rule.metric == crate::energy::model::EnergyAlertMetric::UnaccountedRate {
                        participants.extend(meters.iter().filter(|child| child.enabled && child.parent_meter_id.as_deref() == Some(meter.id.as_str())));
                    }
                    participants.sort_by(|first, second| first.id.cmp(&second.id));
                    let signature = serde_json::json!(participants.iter().map(|participant| serde_json::json!({
                        "id": participant.id, "kind": participant.kind, "unit": participant.unit, "cadence": participant.sampling_interval_ms
                    })).collect::<Vec<_>>());
                    ((meter.id.clone(), rule.id.clone()), (rule, signature))
                })).collect();
        let keys: HashSet<_> = self.runtime.keys().cloned().collect();
        for key in keys {
            let reason = match configured.get(&key) {
                None => Some("rule_disabled_or_removed"),
                Some((rule, _))
                    if self.runtime[&key]
                        .rule_snapshot
                        .as_ref()
                        .is_some_and(|old| {
                            serde_json::to_value(old).ok() != serde_json::to_value(*rule).ok()
                        }) =>
                {
                    Some("rule_changed")
                }
                Some((_, signature))
                    if self.runtime[&key]
                        .meter_signature
                        .as_ref()
                        .is_some_and(|old| old != signature) =>
                {
                    Some("meter_changed")
                }
                _ => None,
            };
            if let Some(reason) = reason {
                self.resolve(&key, now_ms, reason, None);
                let previous = self.runtime.remove(&key).unwrap();
                self.latest.remove(&key);
                if let Some((rule, signature)) = configured.get(&key) {
                    self.runtime.insert(
                        key,
                        RuleRuntime {
                            last_observed_at_ms: previous.last_observed_at_ms,
                            rule_snapshot: Some((*rule).clone()),
                            meter_signature: Some(signature.clone()),
                            ..Default::default()
                        },
                    );
                }
            }
        }
        for (key, (rule, signature)) in configured {
            let state = self.runtime.entry(key).or_default();
            state.rule_snapshot.get_or_insert_with(|| rule.clone());
            state.meter_signature = Some(signature);
        }
    }

    /// Signale un changement de disponibilité et retourne si cet état a changé.
    /// Une perte de données interrompt le maintien du dépassement ; elle ne vaut
    /// ni mesure nulle ni retour à la normale de l'épisode actif.
    pub fn availability(
        &mut self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        available: bool,
    ) -> bool {
        let state = self
            .runtime
            .entry((meter.id.clone(), rule.id.clone()))
            .or_default();
        state.rule_snapshot.get_or_insert_with(|| rule.clone());
        if !available {
            state.above_since_ms = None;
        }
        let unavailable = !available;
        let changed = state.data_unavailable != unavailable;
        state.data_unavailable = unavailable;
        changed
    }

    /// Applique une mesure nouvelle ; rejouer le meme timestamp ne change pas l'etat.
    /// `timestamp_ms` date la mesure, `detected_at_ms` date son traitement : un rejeu
    /// historique conserve ainsi la date réelle du dépassement.
    /// Les mesures anciennes ou non finies sont ignorées. Les changements restent
    /// en attente de persistance et de publication par le service.
    pub fn observe(
        &mut self,
        meter: &EnergyMeter,
        rule: &EnergyAlertRule,
        value: f64,
        timestamp_ms: i64,
        detected_at_ms: i64,
    ) {
        if !value.is_finite() {
            return;
        }
        let key = (meter.id.clone(), rule.id.clone());
        let state = self.runtime.entry(key.clone()).or_default();
        state.rule_snapshot.get_or_insert_with(|| rule.clone());
        if state
            .period_start_ms
            .is_some_and(|start| timestamp_ms < start)
        {
            return;
        }
        if state
            .last_observed_at_ms
            .is_some_and(|last| timestamp_ms <= last)
        {
            return;
        }
        state.last_observed_at_ms = Some(timestamp_ms);
        if rule.metric != EnergyAlertMetric::IndexDecrease && super::rules::recovered(rule, value) {
            state.above_since_ms = None;
            self.resolve(&key, timestamp_ms, "returned_to_normal", Some(value));
            return;
        }
        if state.active {
            if let Some(occurrence) = self.latest.get_mut(&key) {
                occurrence.current_value = value;
                occurrence.updated_at_ms = timestamp_ms;
                self.pending
                    .insert(occurrence.id.clone(), occurrence.clone());
            }
            return;
        }
        if !super::rules::breached(rule, value) {
            state.above_since_ms = None;
            return;
        }
        let above_since = *state.above_since_ms.get_or_insert(timestamp_ms);
        let sustained = timestamp_ms.saturating_sub(above_since) as u64 >= rule.for_ms;
        let cooldown = state
            .last_triggered_at_ms
            .is_none_or(|last| timestamp_ms.saturating_sub(last) as u64 >= rule.cooldown_ms);
        if state.active || !sustained || !cooldown {
            return;
        }
        let id = uuid::Uuid::new_v4().to_string();
        state.active = true;
        state.last_triggered_at_ms = Some(timestamp_ms);
        state.occurrence_id = Some(id.clone());
        let occurrence = AlertOccurrence {
            id: id.clone(),
            meter_id: meter.id.clone(),
            meter_name: meter.name.clone(),
            rule_id: rule.id.clone(),
            rule_name: rule.name.clone(),
            metric: rule.metric,
            rule_snapshot: rule.clone(),
            current_value: value,
            trigger_value: value,
            threshold: rule.threshold,
            unit: super::rules::unit(meter, rule),
            active: true,
            triggered_at_ms: timestamp_ms,
            detected_at_ms,
            updated_at_ms: timestamp_ms,
            resolved_at_ms: None,
            resolution_reason: None,
            acknowledged_at_ms: None,
            acknowledged_by: None,
            acknowledgement_comment: None,
        };
        self.pending.insert(id.clone(), occurrence.clone());
        self.latest.insert(key, occurrence);
        self.transitions.push(AlertTransition {
            occurrence_id: id,
            kind: "triggered".into(),
            timestamp_ms,
            actor: None,
            comment: None,
        });
    }

    pub(crate) fn resolve(
        &mut self,
        key: &RuleKey,
        timestamp_ms: i64,
        reason: &str,
        value: Option<f64>,
    ) {
        let Some(state) = self.runtime.get_mut(key) else {
            return;
        };
        if !state.active {
            return;
        }
        state.active = false;
        let Some(occurrence) = self.latest.get_mut(key) else {
            return;
        };
        occurrence.active = false;
        occurrence.updated_at_ms = timestamp_ms;
        occurrence.resolved_at_ms = Some(timestamp_ms);
        occurrence.resolution_reason = Some(reason.into());
        if let Some(value) = value {
            occurrence.current_value = value;
        }
        self.pending
            .insert(occurrence.id.clone(), occurrence.clone());
        self.transitions.push(AlertTransition {
            occurrence_id: occurrence.id.clone(),
            kind: reason.into(),
            timestamp_ms,
            actor: None,
            comment: None,
        });
    }
}
