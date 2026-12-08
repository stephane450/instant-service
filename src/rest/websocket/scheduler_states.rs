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
//! Publie les changements d'état des plannings provoqués par l'horloge.

use super::{protocol::VariableChangeEvent, WebSocketState};
use crate::{
    ast::{BuiltinData, Value},
    context::Context,
};
use serde_json::Value as JsonValue;
use std::collections::HashMap;
use std::time::Duration;

pub(in crate::rest) async fn observe(state: WebSocketState) {
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut previous = HashMap::new();

    loop {
        tick.tick().await;
        // Un relevé abandonné (verrou anormalement long) est rejoué au tick suivant.
        if let Some(changes) =
            crate::supervision::guarded("Observation des plannings", || sample(&state, &mut previous))
        {
            state.observer.notify_changes(changes);
        }
    }
}

fn sample(
    state: &WebSocketState,
    previous: &mut HashMap<String, JsonValue>,
) -> Vec<VariableChangeEvent> {
    let paths = state.subscription_manager.subscribed_paths(|path| {
        path.ends_with(".current_state") || path.ends_with(".current_state_name")
    });
    previous.retain(|path, _| paths.contains(path));
    if paths.is_empty() {
        return Vec::new();
    }

    let context = state.context.lock().unwrap();
    // L'inscription a déjà livré un instantané. Le premier relevé couvre aussi une
    // transition survenue entre l'inscription et le démarrage de l'observation.
    paths
        .into_iter()
        .filter_map(|path| {
            let value = read_state(&context, &path)?;
            if previous.get(&path) == Some(&value) {
                return None;
            }
            let old_value = previous.insert(path.clone(), value.clone());
            Some(VariableChangeEvent {
                path,
                value,
                old_value,
            })
        })
        .collect()
}

fn read_state(context: &Context, path: &str) -> Option<JsonValue> {
    let (parent, field) = path.rsplit_once('.')?;
    context.validate_external_path(path).ok()?;
    let Value::Template(instance) = context.get_value_by_path(parent)? else {
        return None;
    };
    let instance = instance.lock().unwrap();
    if !matches!(&instance.builtin_data, Some(BuiltinData::StateScheduler(_))) {
        return None;
    }
    let value = Context::published_native_value(&instance, field)?;
    Context::published_value_to_json(&context.templates, &value, 0).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use crate::lock::Mutex;

    #[test]
    fn websocket_scheduler_states_publish_changes_for_each_subscribed_alias() {
        let code = "global observation { planningObserve: StateScheduler; }";
        let mut context = Context::with_source(code.into());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut context, &ast).unwrap();
        let scheduler = context.statescheduler_registry.lock().unwrap()["planningObserve"].clone();
        scheduler
            .lock()
            .unwrap()
            .add_state(1, "Confort".into(), "#000000".into(), true)
            .unwrap();
        let state = WebSocketState::new(8, Arc::new(Mutex::new(context)));
        let name = "planningObserve.current_state_name";
        let alias = "observation.planningObserve.current_state_name";
        let code = "planningObserve.current_state";
        state
            .subscription_manager
            .subscribe("a", vec![name.into(), code.into()])
            .unwrap();
        state
            .subscription_manager
            .subscribe("b", vec![name.into(), alias.into()])
            .unwrap();

        let mut previous = HashMap::new();
        let first = sample(&state, &mut previous);
        assert_eq!(first.len(), 3);
        assert!(sample(&state, &mut previous).is_empty());

        scheduler
            .lock()
            .unwrap()
            .update_state(1, "Réduit".into(), "#000000".into(), true)
            .unwrap();
        let renamed = sample(&state, &mut previous);
        assert_eq!(renamed.len(), 2);
        for change in renamed {
            assert!(change.path == name || change.path == alias);
            assert_eq!(change.old_value, Some(serde_json::json!("Confort")));
            assert_eq!(change.value, serde_json::json!("Réduit"));
        }
        assert!(sample(&state, &mut previous).is_empty());

        state.subscription_manager.unregister_client("a");
        state.subscription_manager.unregister_client("b");
        assert!(sample(&state, &mut previous).is_empty());
        assert!(previous.is_empty());
    }
}
