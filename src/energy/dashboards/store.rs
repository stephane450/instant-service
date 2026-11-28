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
//! Persistance atomique des définitions personnelles, isolées par propriétaire.
//! Un verrou couvre lecture/contrôle de révision/écriture pour éviter les mises
//! à jour perdues. Un fichier corrompu provoque une erreur, jamais une remise à zéro.

use super::model::{Dashboard, Definition};
use serde::{Deserialize, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

static WRITE_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, PartialEq)]
pub enum Error {
    NotFound,
    Conflict,
    Limit,
    Invalid(String),
    Storage,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    dashboards: Vec<Owned>,
}

#[derive(Serialize, Deserialize)]
struct Owned {
    owner: String,
    dashboard: Dashboard,
}

pub fn path() -> PathBuf {
    crate::config_paths::adapt_relative_path_str("project/data/energy/dashboards.json").into()
}

fn load(path: &Path) -> Result<File, Error> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| Error::Storage),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(File::default()),
        Err(_) => Err(Error::Storage),
    }
}

fn save(path: &Path, file: &File) -> Result<(), Error> {
    use std::io::Write;
    let temporary = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let write = || -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut target = options.open(&temporary)?;
        target.write_all(&serde_json::to_vec_pretty(file)?)?;
        target.sync_all()?;
        drop(target);
        std::fs::rename(&temporary, path)
    };
    let result = write().map_err(|_| Error::Storage);
    if result.is_err() {
        let _ = std::fs::remove_file(temporary);
    }
    result
}

pub fn list(path: &Path, owner: &str) -> Result<Vec<Dashboard>, Error> {
    let _guard = WRITE_LOCK.lock().map_err(|_| Error::Storage)?;
    let mut dashboards: Vec<_> = load(path)?
        .dashboards
        .into_iter()
        .filter(|row| row.owner == owner)
        .map(|row| row.dashboard)
        .collect();
    dashboards.sort_by_key(|d| std::cmp::Reverse(d.updated_at));
    Ok(dashboards)
}

/// Compte toutes les références, y compris dans les tableaux privés.
pub fn usage_reference_count(path: &Path, id: &str) -> Result<usize, Error> {
    let _guard = WRITE_LOCK.lock().map_err(|_| Error::Storage)?;
    Ok(load(path)?
        .dashboards
        .iter()
        .filter(|row| {
            let definition = &row.dashboard.definition;
            definition
                .settings
                .usage_ids
                .iter()
                .any(|usage| usage == id)
                || definition.widgets.iter().any(|widget| {
                    widget
                        .overrides
                        .usage_ids
                        .as_ref()
                        .is_some_and(|ids| ids.iter().any(|usage| usage == id))
                })
        })
        .count())
}

/// L'identité et la révision viennent du serveur, jamais de la définition reçue.
pub fn put(
    path: &Path,
    owner: &str,
    id: Option<&str>,
    revision: u64,
    mut definition: Definition,
) -> Result<Dashboard, Error> {
    definition.name = definition.name.trim().to_string();
    definition.validate().map_err(Error::Invalid)?;
    let _guard = WRITE_LOCK.lock().map_err(|_| Error::Storage)?;
    let mut file = load(path)?;
    let now = chrono::Utc::now().timestamp_millis();
    let dashboard = if let Some(id) = id {
        let row = file
            .dashboards
            .iter_mut()
            .find(|row| row.owner == owner && row.dashboard.id == id)
            .ok_or(Error::NotFound)?;
        if row.dashboard.revision != revision {
            return Err(Error::Conflict);
        }
        row.dashboard = Dashboard {
            id: id.into(),
            revision: revision.checked_add(1).ok_or(Error::Conflict)?,
            updated_at: now,
            definition,
        };
        row.dashboard.clone()
    } else {
        if file
            .dashboards
            .iter()
            .filter(|row| row.owner == owner)
            .count()
            >= 20
        {
            return Err(Error::Limit);
        }
        let dashboard = Dashboard {
            id: uuid::Uuid::new_v4().to_string(),
            revision: 1,
            updated_at: now,
            definition,
        };
        file.dashboards.push(Owned {
            owner: owner.into(),
            dashboard: dashboard.clone(),
        });
        dashboard
    };
    save(path, &file)?;
    Ok(dashboard)
}

pub fn delete(path: &Path, owner: &str, id: &str, revision: u64) -> Result<(), Error> {
    let _guard = WRITE_LOCK.lock().map_err(|_| Error::Storage)?;
    let mut file = load(path)?;
    let index = file
        .dashboards
        .iter()
        .position(|row| row.owner == owner && row.dashboard.id == id)
        .ok_or(Error::NotFound)?;
    if file.dashboards[index].dashboard.revision != revision {
        return Err(Error::Conflict);
    }
    file.dashboards.remove(index);
    save(path, &file)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn definition() -> Definition {
        Definition {
            public: false,
            name: "Test".into(),
            description: String::new(),
            settings: Default::default(),
            widgets: vec![],
        }
    }
    #[test]
    fn usage_references_include_private_dashboards_and_widget_overrides() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("dashboards.json");
        assert_eq!(usage_reference_count(&path, "heat").unwrap(), 0);
        let mut d = definition();
        d.settings.usage_ids = vec!["heat".into()];
        put(&path, "alice", None, 0, d).unwrap();
        let mut d = definition();
        d.widgets.push(
            serde_json::from_value(serde_json::json!({
                "id":"w", "title":"Total", "kind":"card", "source":"meters",
                "grouping":"meter", "calculation_period":"daily", "decimals":2,
                "legend":true, "layout":{"x":0,"y":0,"w":6,"h":4},
                "overrides":{"usage_ids":["heat"]}
            }))
            .unwrap(),
        );
        put(&path, "bob", None, 0, d).unwrap();
        assert_eq!(usage_reference_count(&path, "heat").unwrap(), 2);
        assert_eq!(usage_reference_count(&path, "other").unwrap(), 0);
        std::fs::write(&path, "broken").unwrap();
        assert_eq!(usage_reference_count(&path, "heat"), Err(Error::Storage));
    }

    #[test]
    fn ownership_revision_and_restart() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("dashboards.json");
        let created = put(&path, "alice", None, 0, definition()).unwrap();
        assert!(list(&path, "bob").unwrap().is_empty());
        assert_eq!(delete(&path, "bob", &created.id, 1), Err(Error::NotFound));
        let updated = put(&path, "alice", Some(&created.id), 1, definition()).unwrap();
        assert_eq!(updated.revision, 2);
        assert!(matches!(
            put(&path, "alice", Some(&created.id), 1, definition()),
            Err(Error::Conflict)
        ));
        assert_eq!(list(&path, "alice").unwrap()[0].revision, 2);
        delete(&path, "alice", &created.id, 2).unwrap();
        assert!(list(&path, "alice").unwrap().is_empty());
    }

    #[test]
    fn publication_is_explicit_shared_and_revocable() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("dashboards.json");
        let private = put(&path, "alice", None, 0, definition()).unwrap();
        assert!(list_public(&path).unwrap().is_empty());
        let mut published = definition();
        published.public = true;
        let shared = put(&path, "bob", None, 0, published).unwrap();
        let visible = list_public(&path).unwrap();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].id, shared.id);
        assert_ne!(visible[0].id, private.id);
        assert_eq!(list(&path, "alice").unwrap().len(), 1);
        put(
            &path,
            "bob",
            Some(&shared.id),
            shared.revision,
            definition(),
        )
        .unwrap();
        assert!(list_public(&path).unwrap().is_empty());
    }
    #[test]
    fn corruption_is_not_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("dashboards.json");
        std::fs::write(&path, "broken").unwrap();
        assert!(matches!(
            put(&path, "alice", None, 0, definition()),
            Err(Error::Storage)
        ));
        assert_eq!(std::fs::read_to_string(path).unwrap(), "broken");
    }

    #[test]
    fn quota_is_per_owner_and_failed_delete_preserves_content() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("dashboards.json");
        for _ in 0..20 {
            put(&path, "alice", None, 0, definition()).unwrap();
        }
        assert!(matches!(
            put(&path, "alice", None, 0, definition()),
            Err(Error::Limit)
        ));
        let other = put(&path, "bob", None, 0, definition()).unwrap();
        assert_eq!(delete(&path, "bob", &other.id, 0), Err(Error::Conflict));
        assert_eq!(list(&path, "bob").unwrap().len(), 1);
        assert_eq!(list(&path, "alice").unwrap().len(), 20);
    }
}

/// Published dashboards are readable across owners, without exposing owner identities.
pub fn list_public(path: &Path) -> Result<Vec<Dashboard>, Error> {
    let _guard = WRITE_LOCK.lock().map_err(|_| Error::Storage)?;
    let mut dashboards: Vec<_> = load(path)?
        .dashboards
        .into_iter()
        .filter(|row| row.dashboard.definition.public)
        .map(|row| row.dashboard)
        .collect();
    dashboards.sort_by(|a, b| {
        a.definition
            .name
            .cmp(&b.definition.name)
            .then(a.id.cmp(&b.id))
    });
    Ok(dashboards)
}
