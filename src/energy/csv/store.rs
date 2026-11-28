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
//! Instantanés stricts et sauvegardes atomiques avec contrôle de révision.
//! L’appelant garde CONFIG_WRITE_LOCK pendant la lecture, la préparation et
//! la sauvegarde pour sérialiser les modifications effectuées par le serveur.
use super::Plan;
use crate::energy::config::{EnergyLocations, EnergyMeters, EnergyUsages};
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

#[derive(Debug)]
pub struct StoreError {
    pub code: &'static str,
    pub message: String,
}
impl StoreError {
    fn new(code: &'static str, error: impl std::fmt::Display) -> Self {
        Self {
            code,
            message: error.to_string(),
        }
    }
}
fn atomic_write(path: &str, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let target = std::path::Path::new(path);
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = target.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        std::fs::rename(&temporary, target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}
pub struct Snapshot {
    pub meters: EnergyMeters,
    pub usages: EnergyUsages,
    pub locations: EnergyLocations,
    pub revision: String,
    paths: [String; 3],
}
fn read<T: DeserializeOwned + Default>(path: &str) -> Result<(T, Vec<u8>), StoreError> {
    match std::fs::read(path) {
        Ok(bytes) => Ok((
            serde_json::from_slice(&bytes).map_err(|e| StoreError::new("CONFIG_INVALID", e))?,
            bytes,
        )),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok((T::default(), Vec::new())),
        Err(e) => Err(StoreError::new("CONFIG_READ_FAILED", e)),
    }
}
impl Snapshot {
    pub fn load_project() -> Result<Self, StoreError> {
        Self::load([
            EnergyMeters::path(),
            EnergyUsages::path(),
            EnergyLocations::path(),
        ])
    }
    fn load(paths: [String; 3]) -> Result<Self, StoreError> {
        let (meters, m) = read(&paths[0])?;
        let (usages, u) = read(&paths[1])?;
        let (locations, l) = read(&paths[2])?;
        let mut hash = Sha256::new();
        for bytes in [m, u, l] {
            hash.update((bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        }
        Ok(Self {
            meters,
            usages,
            locations,
            revision: format!("{:x}", hash.finalize()),
            paths,
        })
    }
    pub fn check_revision(&self, expected: Option<&str>) -> Result<(), StoreError> {
        if expected != Some(self.revision.as_str()) {
            return Err(StoreError::new(
                "PREVIEW_STALE",
                "Configuration modifiée ou aperçu manquant. Recalculez l’aperçu.",
            ));
        }
        Ok(())
    }
    /// Refuse les plans invalides et relit les trois fichiers avant la sauvegarde.
    /// Les outils externes doivent se coordonner avec le serveur : le verrou
    /// applicatif ne protège pas des écritures effectuées par un autre processus.
    pub fn commit(&self, plan: &Plan) -> Result<(), StoreError> {
        if !plan.valid() {
            return Err(StoreError::new(
                "IMPORT_INVALID",
                "Le plan contient des erreurs",
            ));
        }
        Self::load(self.paths.clone())?.check_revision(Some(&self.revision))?;
        let previous_usages = std::fs::read(&self.paths[1]).ok();
        if !plan.new_usages.is_empty() {
            let mut usages = self.usages.clone();
            usages.usages.extend(plan.new_usages.clone());
            let bytes = serde_json::to_vec_pretty(&usages)
                .map_err(|e| StoreError::new("SAVE_FAILED", e))?;
            atomic_write(&self.paths[1], &bytes).map_err(|e| StoreError::new("SAVE_FAILED", e))?;
        }
        if plan.changes.iter().any(|c| c.action != "unchanged") {
            if let Err(error) = (EnergyMeters {
                meters: plan.meters.clone(),
            })
            .save(&self.paths[0])
            {
                if !plan.new_usages.is_empty() {
                    let restored = match previous_usages {
                        Some(bytes) => atomic_write(&self.paths[1], &bytes),
                        None => std::fs::remove_file(&self.paths[1]),
                    };
                    restored
                        .map_err(|e| StoreError::new("ROLLBACK_FAILED", format!("{error}; {e}")))?;
                }
                return Err(StoreError::new("SAVE_FAILED", error));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn paths(dir: &std::path::Path) -> [String; 3] {
        ["meters.json", "usages.json", "locations.json"]
            .map(|name| dir.join(name).to_str().unwrap().to_string())
    }
    #[test]
    fn configuration_corrompue_jamais_assimilee_a_une_configuration_vide() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        std::fs::write(&paths[0], "broken").unwrap();
        assert_eq!(Snapshot::load(paths).err().unwrap().code, "CONFIG_INVALID");
    }
    #[test]
    fn modification_externe_des_references_invalide_la_sauvegarde() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let snapshot = Snapshot::load(paths.clone()).unwrap();
        std::fs::write(&paths[1], "{\"usages\":[]}").unwrap();
        assert_eq!(
            snapshot.commit(&Plan::default()).unwrap_err().code,
            "PREVIEW_STALE"
        );
        assert!(!std::path::Path::new(&paths[0]).exists());
        assert_eq!(
            snapshot.check_revision(None).unwrap_err().code,
            "PREVIEW_STALE"
        );
    }
    #[test]
    fn plan_invalide_sans_ecriture() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let snapshot = Snapshot::load(paths.clone()).unwrap();
        let plan = super::super::prepare(
            "id;name\na;Nouveau",
            &snapshot.revision,
            &snapshot.meters,
            &snapshot.usages,
            &snapshot.locations,
        );
        assert!(!plan.valid());
        assert_eq!(snapshot.commit(&plan).unwrap_err().code, "IMPORT_INVALID");
        assert!(!std::path::Path::new(&paths[0]).exists());
    }
    #[test]
    fn echec_du_renommage_atomique_nettoie_le_fichier_temporaire() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("meters.json");
        std::fs::create_dir(&target).unwrap();
        assert!(EnergyMeters::default()
            .save(target.to_str().unwrap())
            .is_err());
        assert!(target.is_dir());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }
    #[test]
    fn sauvegarde_groupee_persistante_et_repetition_obsolete() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        std::fs::write(&paths[1], r#"{"usages":[{"id":"u","name":"Usage"}]}"#).unwrap();
        let snapshot = Snapshot::load(paths.clone()).unwrap();
        let text = "id;name;usage_ids;kind;unit;context_path;parent_meter_id\nc;Child;u;cumulative;kWh;c;p\np;Parent;u;cumulative;kWh;p;";
        let plan = super::super::prepare(
            text,
            &snapshot.revision,
            &snapshot.meters,
            &snapshot.usages,
            &snapshot.locations,
        );
        assert!(plan.valid(), "{:?}", plan.diagnostics);
        snapshot.commit(&plan).unwrap();
        let saved = Snapshot::load(paths.clone()).unwrap();
        assert_eq!(saved.meters.meters.len(), 2);
        assert_eq!(saved.meters.meters[0].parent_meter_id.as_deref(), Some("p"));
        assert_eq!(
            saved
                .check_revision(Some(&snapshot.revision))
                .unwrap_err()
                .code,
            "PREVIEW_STALE"
        );
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn new_usages_are_persisted_with_meters_and_revision_checked() {
        let dir = tempfile::tempdir().unwrap();
        let paths = paths(dir.path());
        let snapshot = Snapshot::load(paths.clone()).unwrap();
        let text = "id;name;usage_names;kind;unit;context_path\na;A;New;cumulative;kWh;a";
        let plan = super::super::prepare_with_usage_creation(
            text,
            &snapshot.revision,
            &snapshot.meters,
            &snapshot.usages,
            &snapshot.locations,
            true,
        );
        assert!(plan.valid());
        assert!(!std::path::Path::new(&paths[1]).exists());
        snapshot.commit(&plan).unwrap();
        let saved = Snapshot::load(paths.clone()).unwrap();
        assert_eq!(saved.usages.usages.len(), 1);
        assert_eq!(
            saved.meters.meters[0].usage_ids[0],
            saved.usages.usages[0].id
        );
        assert_eq!(snapshot.commit(&plan).unwrap_err().code, "PREVIEW_STALE");
    }
}
