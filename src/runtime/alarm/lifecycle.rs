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
//! Cycle de vie des alarmes. Le chemin identifie une source et l’UUID un déclenchement.
use super::{catalog::AlarmRow, store::AlarmStore, writer::AlarmWriter};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::Path};

pub const ACKNOWLEDGE_RIGHT: &str = "context.acknowledge_alarms";

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Occurrence {
    pub id: uuid::Uuid,
    #[serde(flatten)]
    pub alarm: AlarmRow,
    pub activated_at: i64,
    pub cleared_at: Option<i64>,
    pub acknowledged_at: Option<i64>,
    pub acknowledged_by: Option<String>,
}

#[derive(Default)]
pub(crate) struct AlarmLifecycle {
    // Le registre en mémoire contient uniquement les occurrences actives.
    occurrences: BTreeMap<uuid::Uuid, Occurrence>,
    active: BTreeMap<Vec<String>, uuid::Uuid>,
    writer: Option<AlarmWriter>,
    persistence_unavailable: bool,
}

impl AlarmLifecycle {
    pub async fn open(path: &Path) -> Result<Self, sqlx::Error> {
        let store = AlarmStore::open(path).await?;
        let occurrences: BTreeMap<_, _> = store
            .open_occurrences()
            .await?
            .into_iter()
            .map(|row| (row.id, row))
            .collect();
        let active = occurrences
            .values()
            .filter(|row| row.alarm.active)
            .map(|row| (row.alarm.path.clone(), row.id))
            .collect();
        Ok(Self {
            occurrences,
            active,
            writer: Some(AlarmWriter::start(store)),
            persistence_unavailable: false,
        })
    }

    pub fn mark_persistence_unavailable(&mut self) {
        self.persistence_unavailable = true;
    }

    pub fn snapshot(&self) -> Vec<Occurrence> {
        self.occurrences.values().cloned().collect()
    }

    /// Rapproche les occurrences de SQLite et les sources chargées après un redémarrage ou un déploiement.
    pub fn reconcile(&mut self, alarms: impl IntoIterator<Item = AlarmRow>) {
        let alarms: Vec<_> = alarms.into_iter().filter(|alarm| alarm.active).collect();
        let paths = alarms
            .iter()
            .map(|alarm| alarm.path.as_slice())
            .collect::<std::collections::HashSet<_>>();
        let missing = self
            .active
            .keys()
            .filter(|path| !paths.contains(path.as_slice()))
            .cloned()
            .collect();
        self.apply(alarms, missing);
    }

    pub fn apply(&mut self, alarms: Vec<AlarmRow>, removed: Vec<Vec<String>>) -> Vec<Occurrence> {
        let mut changes = Vec::new();
        for alarm in alarms {
            if !alarm.active {
                self.clear(&alarm.path, alarm.timestamp, &mut changes);
                continue;
            }
            if let Some(id) = self.active.get(&alarm.path) {
                let row = self.occurrences.get_mut(id).unwrap();
                let mut alarm = alarm;
                // Un rechargement de la source conserve l’occurrence active et son horodatage courant.
                alarm.timestamp = row.alarm.timestamp;
                if row.alarm != alarm {
                    row.alarm = alarm;
                    changes.push(row.clone());
                }
            } else {
                let id = uuid::Uuid::new_v4();
                let path = alarm.path.clone();
                let row = Occurrence {
                    id,
                    activated_at: alarm.timestamp,
                    alarm,
                    cleared_at: None,
                    acknowledged_at: None,
                    acknowledged_by: None,
                };
                self.active.insert(path, id);
                self.occurrences.insert(id, row.clone());
                changes.push(row);
            }
        }
        for path in removed {
            self.clear(&path, now(), &mut changes);
        }
        if let Some(writer) = &self.writer {
            writer.save(changes.clone());
        }
        changes
    }

    fn clear(&mut self, path: &[String], timestamp: i64, changes: &mut Vec<Occurrence>) {
        // Retire l’occurrence des deux index et transmet son dernier état pour l’archivage.
        if let Some(id) = self.active.remove(path) {
            let mut row = self.occurrences.remove(&id).unwrap();
            let timestamp = timestamp.max(row.alarm.timestamp);
            row.alarm.active = false;
            row.alarm.timestamp = timestamp;
            row.cleared_at = Some(timestamp);
            changes.push(row);
        }
    }

    pub fn writer(&self) -> Result<Option<AlarmWriter>, String> {
        if self.persistence_unavailable {
            return Err("Stockage SQLite des alarmes indisponible".into());
        }
        Ok(self.writer.clone())
    }

    pub fn contains_active(&self, id: uuid::Uuid) -> bool {
        self.occurrences.contains_key(&id)
    }

    pub fn confirm(&mut self, saved: Occurrence) -> Option<Occurrence> {
        let row = self.occurrences.get_mut(&saved.id)?;
        if row.acknowledged_at.is_some() {
            return None;
        }
        row.merge_acknowledgement(&saved);
        Some(row.clone())
    }
}

impl Occurrence {
    pub fn acknowledge(&mut self, operator: &str, timestamp: i64) {
        let timestamp = timestamp.max(self.alarm.timestamp);
        self.acknowledged_at = Some(timestamp);
        self.acknowledged_by = Some(operator.to_owned());
        self.alarm.timestamp = timestamp;
    }

    /// Conserve l’acquittement si une transition concurrente a été préparée avant sa confirmation.
    pub fn merge_acknowledgement(&mut self, saved: &Self) {
        if let Some(timestamp) = saved.acknowledged_at {
            self.acknowledged_at = Some(timestamp);
            self.acknowledged_by.clone_from(&saved.acknowledged_by);
            self.alarm.timestamp = self.alarm.timestamp.max(timestamp);
        }
    }
}

pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64
}
