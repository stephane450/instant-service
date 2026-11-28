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

//! Prépare les instances et les variables accessibles au modèle du Designer.
//! Conserve jusqu’à 100 chemins du dernier déploiement qui a ajouté des
//! instances. Le modèle reçoit au plus 500 instances et 500 variables liables.

use crate::context::{BindableVariable, Context};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Default)]
pub(crate) struct DesignerContext {
    deployed: Vec<String>,
}

impl DesignerContext {
    /// Mémorise les nouveaux chemins du dernier déploiement ayant ajouté des instances.
    pub(crate) fn record_deployment(&mut self, before: &BTreeSet<String>, context: &Context) {
        let created: Vec<_> = instance_paths(context)
            .difference(before)
            .cloned()
            .take(100)
            .collect();
        if !created.is_empty() {
            self.deployed = created;
        }
    }

    /// Fournit au Designer les instances et les chemins de liaison consultables selon les droits.
    pub(super) fn model_context(
        &self,
        has_right: impl Fn(&str) -> bool,
        context: &Context,
    ) -> Value {
        let mut instances = if has_right("editor.view") || has_right("context.read_variables") {
            context.snapshot().global_instances
        } else {
            Vec::new()
        };
        instances.sort_unstable_by(|left, right| left.name.cmp(&right.name));
        let deployed: Vec<_> = instances
            .iter()
            .filter(|instance| self.deployed.contains(&instance.name))
            .collect();
        let variables: Vec<BindableVariable> = if has_right("context.read_variables") {
            context
                .bindable_variables()
                .into_iter()
                .filter(|var| {
                    deployed.iter().any(|instance| {
                        let short = instance.name.rsplit('.').next().unwrap_or(&instance.name);
                        var.instance == instance.name
                            || (var.instance == short
                                && instances
                                    .iter()
                                    .filter(|item| item.name.rsplit('.').next() == Some(short))
                                    .count()
                                    == 1)
                    })
                })
                .take(500)
                .collect()
        } else {
            Vec::new()
        };
        json!({"instances": instances.iter().take(500).collect::<Vec<_>>(), "recently_deployed_instances": deployed, "bindable_variables": variables})
    }
}

/// Capture les chemins des instances globales pour les comparer après un déploiement.
pub(crate) fn instance_paths(context: &Context) -> BTreeSet<String> {
    context
        .global_sections
        .lock()
        .unwrap()
        .keys()
        .cloned()
        .collect()
}
