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
use super::lifecycle::{AlarmLifecycle, Occurrence};
use crate::ast::{MapKey, TemplateInstance, Value};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex, Weak,
    },
};

pub type AlarmRows = BTreeMap<Vec<String>, AlarmRow>;
type Roots = HashMap<String, Arc<Mutex<TemplateInstance>>>;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct AlarmRow {
    pub path: Vec<String>,
    pub label: String,
    pub display_label: String,
    pub severity: String,
    pub priority: i64,
    pub active: bool,
    pub timestamp: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogVersion {
    pub generation: u64,
    pub revision: u64,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct AlarmDelta {
    pub upserts: Vec<AlarmRow>,
    pub removed: Vec<Vec<String>>,
}

#[derive(Clone, Debug)]
pub(crate) enum CatalogEvent {
    Changed(CatalogVersion, Vec<Occurrence>),
    Replaced,
}

/// Index des racines globales et des références inverses utilisées pour les mises à jour locales.
pub(crate) struct AlarmCatalog {
    pub version: CatalogVersion,
    lifecycle: AlarmLifecycle,
    roots: HashMap<String, IndexedRoot>,
    parents: HashMap<usize, HashSet<String>>,
}

#[derive(Default)]
struct IndexedRoot {
    instance: Weak<Mutex<TemplateInstance>>,
    objects: HashSet<usize>,
    edges: HashMap<usize, HashMap<String, usize>>,
    alarms: HashMap<usize, Vec<Vec<String>>>,
    rows: AlarmRows,
}

impl Default for AlarmCatalog {
    fn default() -> Self {
        static GENERATION: AtomicU64 = AtomicU64::new(0);
        Self {
            version: CatalogVersion {
                generation: GENERATION.fetch_add(1, Ordering::Relaxed),
                revision: 0,
            },
            lifecycle: AlarmLifecycle::default(),
            roots: Default::default(),
            parents: Default::default(),
        }
    }
}

impl AlarmCatalog {
    /// Convertit les changements des sources en transitions d’occurrences avant publication.
    pub fn event(&mut self, delta: AlarmDelta) -> Option<CatalogEvent> {
        let updates = self.lifecycle.apply(delta.upserts, delta.removed);
        self.publish(updates)
    }

    fn publish(&mut self, updates: Vec<Occurrence>) -> Option<CatalogEvent> {
        if updates.is_empty() {
            return None;
        }
        self.version.revision += 1;
        Some(CatalogEvent::Changed(self.version, updates))
    }

    pub fn install_lifecycle(
        &mut self,
        lifecycle: Result<AlarmLifecycle, sqlx::Error>,
        reconcile: bool,
    ) {
        match lifecycle {
            Ok(mut lifecycle) => {
                if reconcile {
                    lifecycle.reconcile(self.snapshot().into_values());
                }
                self.lifecycle = lifecycle;
            }
            Err(error) => {
                eprintln!("Impossible d’ouvrir le stockage SQLite des alarmes : {error}");
                self.lifecycle.mark_persistence_unavailable();
            }
        }
    }

    pub fn writer(&self) -> Result<Option<super::writer::AlarmWriter>, String> {
        self.lifecycle.writer()
    }

    pub fn has_active_occurrence(&self, id: uuid::Uuid) -> bool {
        self.lifecycle.contains_active(id)
    }

    pub fn confirm_acknowledgement(&mut self, row: Occurrence) -> Option<CatalogEvent> {
        let updates = self.lifecycle.confirm(row).into_iter().collect();
        self.publish(updates)
    }

    /// Transfère le cycle de vie et l’écrivain SQLite lors d’un déploiement.
    pub fn inherit_lifecycle(&mut self, previous: &mut Self) {
        let mut lifecycle = std::mem::take(&mut previous.lifecycle);
        lifecycle.reconcile(self.snapshot().into_values());
        self.lifecycle = lifecycle;
    }

    pub fn occurrences(&self) -> Vec<Occurrence> {
        self.lifecycle.snapshot()
    }

    pub fn paths_for(&self, value: &Value) -> impl Iterator<Item = &[String]> {
        identity(value)
            .into_iter()
            .flat_map(|id| {
                self.parents
                    .get(&id)
                    .into_iter()
                    .flatten()
                    .map(move |key| (key, id))
            })
            .filter_map(|(key, id)| self.roots[key].alarms.get(&id))
            .flatten()
            .map(Vec::as_slice)
    }

    pub fn snapshot(&self) -> AlarmRows {
        self.roots
            .values()
            .flat_map(|root| root.rows.clone())
            .collect()
    }

    pub fn sync(&mut self, globals: &Roots, declared: impl Fn(&str) -> bool) -> AlarmDelta {
        let mut delta = AlarmDelta::default();
        let removed: Vec<_> = self
            .roots
            .keys()
            .filter(|key| !globals.contains_key(*key) || !declared(key))
            .cloned()
            .collect();
        for key in removed {
            delta
                .removed
                .extend(self.remove_root(&key).rows.into_keys());
        }
        let keys = globals
            .iter()
            .filter(|(key, instance)| {
                declared(key)
                    && self
                        .roots
                        .get(*key)
                        .is_none_or(|root| !root.instance.ptr_eq(&Arc::downgrade(instance)))
            })
            .map(|(key, _)| key.clone())
            .collect();
        let mut updated = self.reindex(globals, keys);
        updated.removed.extend(delta.removed);
        updated
    }

    pub fn refresh_field(
        &mut self,
        globals: &Roots,
        target: &Arc<Mutex<TemplateInstance>>,
        field: &str,
    ) -> AlarmDelta {
        let id = Arc::as_ptr(target) as usize;
        let Some(parents) = self.parents.get(&id) else {
            return AlarmDelta::default();
        };
        let current = target.lock().unwrap().fields.get(field).and_then(identity);
        let keys = parents
            .iter()
            .filter(|key| {
                self.roots[*key]
                    .edges
                    .get(&id)
                    .and_then(|edges| edges.get(field))
                    .copied()
                    != current
            })
            .cloned()
            .collect();
        self.reindex(globals, keys)
    }

    pub fn refresh(&mut self, globals: &Roots, value: &Value) -> AlarmDelta {
        let Some(id) = identity(value) else {
            return AlarmDelta::default();
        };
        let Some(keys) = self.parents.get(&id) else {
            return AlarmDelta::default();
        };
        if let Value::Template(instance) = value {
            let instance = instance.lock().unwrap();
            if instance.template_name == super::TYPE {
                let mut delta = AlarmDelta::default();
                for key in keys {
                    let root = self.roots.get_mut(key).unwrap();
                    for path in &root.alarms[&id] {
                        let next = row(path, &instance.fields);
                        let current = root.rows.get_mut(path).unwrap();
                        if *current != next {
                            delta.upserts.push(next.clone());
                            *current = next;
                        }
                    }
                }
                return delta;
            }
        }
        self.reindex(globals, keys.clone())
    }

    fn remove_root(&mut self, key: &str) -> IndexedRoot {
        let old = self.roots.remove(key).unwrap_or_default();
        for id in &old.objects {
            if let Some(parents) = self.parents.get_mut(id) {
                parents.remove(key);
                if parents.is_empty() {
                    self.parents.remove(id);
                }
            }
        }
        old
    }

    fn reindex(&mut self, globals: &Roots, keys: HashSet<String>) -> AlarmDelta {
        let mut delta = AlarmDelta::default();
        for key in keys {
            let old = self.remove_root(&key);
            let mut current = IndexedRoot::default();
            if let Some(instance) = globals.get(&key) {
                current.instance = Arc::downgrade(instance);
                let path = key.splitn(2, '.').map(str::to_owned).collect();
                index(Value::Template(instance.clone()), path, &mut current);
                for id in &current.objects {
                    self.parents.entry(*id).or_default().insert(key.clone());
                }
            }
            for (path, row) in &current.rows {
                if old.rows.get(path) != Some(row) {
                    delta.upserts.push(row.clone());
                }
            }
            delta.removed.extend(
                old.rows
                    .into_keys()
                    .filter(|path| !current.rows.contains_key(path)),
            );
            if globals.contains_key(&key) {
                self.roots.insert(key, current);
            }
        }
        delta
    }
}

fn identity(value: &Value) -> Option<usize> {
    match value {
        Value::Template(value) => Some(Arc::as_ptr(value) as usize),
        Value::List(value) => Some(Arc::as_ptr(value) as usize),
        Value::Map(value) => Some(Arc::as_ptr(value) as usize),
        _ => None,
    }
}

fn index(value: Value, mut path: Vec<String>, root: &mut IndexedRoot) {
    enum Visit {
        Enter(Option<String>, Value),
        Leave(usize, bool),
    }

    let mut stack = vec![Visit::Enter(None, value)];
    // Seuls les ancêtres sont exclus, afin qu’un alias reste indexé sous chacun de ses chemins.
    let mut ancestors = HashSet::new();
    while let Some(visit) = stack.pop() {
        let (segment, value) = match visit {
            Visit::Enter(segment, value) => (segment, value),
            Visit::Leave(id, pop_segment) => {
                ancestors.remove(&id);
                if pop_segment {
                    path.pop();
                }
                continue;
            }
        };
        let Some(id) = identity(&value) else { continue };
        if !ancestors.insert(id) {
            continue;
        }
        root.objects.insert(id);
        stack.push(Visit::Leave(id, segment.is_some()));
        if let Some(segment) = segment {
            path.push(segment);
        }
        let children: Vec<(String, Value)> = match value {
            Value::Template(value) => {
                let value = value.lock().unwrap();
                if value.template_name == super::TYPE {
                    root.rows.insert(path.clone(), row(&path, &value.fields));
                    root.alarms.entry(id).or_default().push(path.clone());
                    Vec::new()
                } else {
                    root.edges.entry(id).or_insert_with(|| {
                        value
                            .fields
                            .iter()
                            .filter_map(|(name, value)| Some((name.clone(), identity(value)?)))
                            .collect()
                    });
                    value
                        .fields
                        .iter()
                        .map(|(name, value)| (name.clone(), value.clone()))
                        .collect()
                }
            }
            Value::List(value) => value
                .lock()
                .unwrap()
                .iter()
                .cloned()
                .enumerate()
                .map(|(i, value)| (i.to_string(), value))
                .collect(),
            Value::Map(value) => value
                .lock()
                .unwrap()
                .iter()
                .map(|(key, value)| {
                    let key = match key {
                        MapKey::String(key) => format!("s:{key}"),
                        MapKey::Integer(key) => format!("i:{key}"),
                    };
                    (key, value.clone())
                })
                .collect(),
            _ => unreachable!(),
        };
        stack.extend(
            children
                .into_iter()
                .map(|(segment, value)| Visit::Enter(Some(segment), value)),
        );
    }
}

fn row(path: &[String], fields: &HashMap<String, Value>) -> AlarmRow {
    let text = |key| match fields.get(key) {
        Some(Value::String(value)) => value.clone(),
        _ => String::new(),
    };
    let integer = |key| match fields.get(key) {
        Some(Value::Integer(value)) => *value,
        _ => 0,
    };
    AlarmRow {
        path: path.to_vec(),
        label: text("label"),
        display_label: text("display_label"),
        severity: text("severity"),
        priority: integer("priority"),
        active: matches!(fields.get("active"), Some(Value::Boolean(true))),
        timestamp: integer("timestamp"),
    }
}
