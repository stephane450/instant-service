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
//! Racines de l’explorateur : seules les sections globales et leurs instances sont exposées.
use super::BrowseError;
use crate::{
    ast::{FieldType, TemplateInstance, Value},
    context::Context,
};
use std::{collections::{BTreeMap, HashMap}, sync::Arc};
use crate::lock::Mutex;

/// Ensemble cohérent des racines visibles et des alias nécessaires à la navigation.
pub(super) struct RootSnapshot {
    pub values: BTreeMap<String, Value>,
    pub aliases: HashMap<String, Vec<String>>,
    pub types: HashMap<String, (Option<String>, HashMap<String, FieldType>)>,
}

/// Copie les références sous le verrou du contexte ; aucun parcours récursif n’y est effectué.
pub(super) fn snapshot(ctx: &Arc<Mutex<Context>>) -> Result<RootSnapshot, BrowseError> {
    let ctx = ctx.try_lock().map_err(|_| BrowseError::Busy)?;
    let sections = ctx
        .global_sections
        .try_lock()
        .map_err(|_| BrowseError::Busy)?;
    let mut roots = BTreeMap::new();
    let mut aliases = HashMap::new();
    let mut grouped: BTreeMap<String, HashMap<String, Value>> = BTreeMap::new();
    // Les sections vides déclarées restent visibles ; les variables de travail ne sont jamais des racines.
    for name in ctx.global_section_names.keys() {
        grouped.entry(name.clone()).or_default();
    }
    for (full_path, instance) in sections.iter() {
        let Some((section, name)) = full_path.split_once('.') else {
            continue;
        };
        grouped
            .entry(section.into())
            .or_default()
            .insert(name.into(), Value::Template(instance.clone()));
        // Accepter un chemin court uniquement s’il désigne réellement une instance de section.
        if matches!(ctx.vars.get(name), Some(Value::Template(alias)) if Arc::ptr_eq(alias, instance))
        {
            aliases.insert(name.into(), vec![section.into(), name.into()]);
        }
    }
    for (name, fields) in grouped {
        roots.insert(
            name,
            Value::Template(Arc::new(Mutex::new(TemplateInstance {
                template_name: "Section".into(),
                fields,
                builtin_data: None,
            }))),
        );
    }
    Ok(RootSnapshot {
        values: roots,
        aliases,
        types: ctx
            .templates
            .iter()
            .map(|(name, def)| {
                (
                    name.clone(),
                    (
                        def.parent.clone(),
                        def.fields
                            .iter()
                            .map(|field| (field.name.clone(), field.field_type.clone()))
                            .collect(),
                    ),
                )
            })
            .collect(),
    })
}

/// Resout le type declare sans lire les elements des collections, meme vides.
impl RootSnapshot {
    pub fn declared_type(&self, path: &[String]) -> Option<FieldType> {
        if path.len() < 2 {
            return None;
        }
        let section = self.values.get(&path[0])?;
        let Value::Template(instance) = super::runtime::child(section.clone(), &path[1]).ok()??
        else {
            return None;
        };
        let mut current = FieldType::Template(instance.try_lock().ok()?.template_name.clone());
        for segment in &path[2..] {
            current = match current {
                FieldType::List(element) | FieldType::Map(_, element) => *element,
                FieldType::Template(mut name) => {
                    let mut found = None;
                    for _ in 0..32 {
                        let (parent, fields) = self.types.get(&name)?;
                        if let Some(field) = fields.get(segment) {
                            found = Some(field.clone());
                            break;
                        }
                        name = parent.clone()?;
                    }
                    found?
                }
                _ => return None,
            };
        }
        Some(current)
    }
}

/// Les liens existants peuvent conserver leur chemin court ; la réponse indique le chemin canonique.
pub(super) fn canonical_path(
    mut path: Vec<String>,
    aliases: &HashMap<String, Vec<String>>,
) -> Vec<String> {
    if let Some(prefix) = path.first().and_then(|root| aliases.get(root)) {
        let mut canonical = prefix.clone();
        canonical.extend(path.drain(1..));
        canonical
    } else {
        path
    }
}
