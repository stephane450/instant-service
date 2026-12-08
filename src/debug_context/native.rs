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
//! Projection en lecture seule des proprietes natives pour le debug.
//! Le parcours generique et le rendu des noeuds restent dans runtime.
use super::BrowseError;
use crate::ast::{BuiltinData, TemplateInstance, Value};
use std::sync::Arc;
use crate::lock::Mutex;

/// Detecte les proprietes sans verrouiller les donnees natives.
pub(super) fn has_fields(instance: &TemplateInstance) -> bool {
    matches!(&instance.builtin_data, Some(BuiltinData::StateScheduler(_)))
}
/// Snapshot des champs natifs sans appeler les getters bloquants du runtime.
pub(super) fn template_fields(
    instance: &TemplateInstance,
) -> Result<std::collections::HashMap<String, Value>, BrowseError> {
    let mut fields = instance.fields.clone();
    if let Some(BuiltinData::StateScheduler(scheduler)) = &instance.builtin_data {
        let scheduler = scheduler.try_lock().map_err(|_| BrowseError::Busy)?;
        // get_current_state verrouille Holidays. Une copie privee permet de reutiliser
        // le calcul metier sans attendre sur un verrou partage dans le debug.
        let holidays_snapshot = scheduler
            .get_holidays()
            .map(|holidays| {
                holidays
                    .try_lock()
                    .map(|h| Arc::new(Mutex::new(h.clone())))
                    .map_err(|_| BrowseError::Busy)
            })
            .transpose()?;
        let snapshot = crate::statescheduler::statescheduler::StateScheduler {
            intervals: scheduler.intervals.clone(),
            holidays_interval: scheduler.holidays_interval.clone(),
            states: scheduler.states.clone(),
            exceptions: scheduler.exceptions.clone(),
            effective_period: scheduler.effective_period,
            holidays_ref: holidays_snapshot,
            ..Default::default()
        };
        // Memes valeurs de repli qu'OPC UA ; un seul calcul pour garder le nom coherent.
        let current_state = snapshot.get_current_state().unwrap_or(-1);
        let current_state_name = snapshot
            .get_state_def(current_state)
            .map(|state| state.name.clone())
            .unwrap_or_default();
        fields.insert("current_state".into(), Value::Integer(current_state as i64));
        fields.insert(
            "current_state_name".into(),
            Value::String(current_state_name),
        );
        fields.insert(
            "description".into(),
            Value::String(scheduler.get_description().unwrap_or("").into()),
        );
        let holidays = scheduler
            .get_holidays()
            .map(|holidays| {
                Value::Template(Arc::new(Mutex::new(TemplateInstance {
                    template_name: "Holidays".into(),
                    fields: Default::default(),
                    builtin_data: Some(BuiltinData::Holidays(holidays)),
                })))
            })
            .unwrap_or(Value::Void);
        fields.insert("holidays".into(), holidays);
    }
    Ok(fields)
}
