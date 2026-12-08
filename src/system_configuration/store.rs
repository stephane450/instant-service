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
//! Persistance des configurations, indépendante de l’authentification HTTP.
//!
//! Aucun rechargement à chaud : ce module ne modifie que les fichiers sur disque.

use super::validation::validate;
use super::{io_error, Configuration, ConfigurationKind, ConfigurationUpdate, Error};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::Write, path::Path as FilePath};
use crate::lock::Mutex;

// Sérialise le contrôle de révision, la sauvegarde et le remplacement entre requêtes.
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Empreinte des octets lus, avant ajout des valeurs par défaut ou reformatage.
fn revision(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// Fusionne uniquement les clés absentes, récursivement dans les objets.
///
/// Les tableaux et valeurs explicites (y compris `null`) restent intacts. Cette
/// même règle complète les anciens fichiers à la lecture et préserve les champs
/// non connus d’un client lors de l’enregistrement.
fn merge_missing_fields(value: &mut Value, defaults: Value) {
    if let (Some(object), Value::Object(defaults)) = (value.as_object_mut(), defaults) {
        for (key, default) in defaults {
            if let Some(existing) = object.get_mut(&key) {
                merge_missing_fields(existing, default);
            } else {
                object.insert(key, default);
            }
        }
    }
}

/// Les fichiers des modules absents peuvent partir des valeurs par défaut.
/// La configuration web reste obligatoire car elle a déjà servi au démarrage. Un fichier présent mais vide ou illisible est une erreur.
/// Le vecteur vide représente donc exclusivement cette absence.
fn read_bytes(path: &FilePath, kind: ConfigurationKind) -> Result<Vec<u8>, Error> {
    match std::fs::read(path) {
        Ok(bytes) if bytes.is_empty() => Err(io_error("fichier JSON vide")),
        Ok(bytes) => Ok(bytes),
        Err(error)
            if kind != ConfigurationKind::Server
                && error.kind() == std::io::ErrorKind::NotFound =>
        {
            Ok(Vec::new())
        }
        Err(error) => Err(io_error(error)),
    }
}
/// Charge une copie éditable sans modifier le fichier ni le serveur en cours.
pub(super) fn read_at(path: &FilePath, kind: ConfigurationKind) -> Result<Configuration, Error> {
    let bytes = read_bytes(path, kind)?;
    let mut config: Value = if bytes.is_empty() {
        serde_json::json!({})
    } else {
        serde_json::from_slice(&bytes).map_err(io_error)?
    };
    let defaults = kind.defaults().map_err(io_error)?;
    merge_missing_fields(&mut config, defaults);
    Ok(Configuration {
        config: kind.editable_config(config),
        revision: revision(&bytes),
        restart_required: true,
        backup_created: false,
    })
}

/// Écrit dans un temporaire voisin, synchronise ses octets puis le renomme.
///
/// Le même dossier garantit le même système de fichiers pour le renommage.
/// En cas d’échec, le temporaire est supprimé et la cible n’est pas tronquée.
/// Ce remplacement est atomique pour un fichier ; la sauvegarde et la cible
/// ne constituent pas une transaction commune.
fn atomic_write(path: &FilePath, bytes: &[u8]) -> Result<(), Error> {
    let temp = path.with_extension(format!("{}.tmp", uuid::Uuid::new_v4()));
    let result = (|| {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp).map_err(io_error)?;
        file.write_all(bytes).map_err(io_error)?;
        file.sync_all().map_err(io_error)?;
        std::fs::rename(&temp, path).map_err(io_error)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}
/// Vérifie la révision puis valide avant toute écriture ; sauvegarde l’ancienne
/// version avant de remplacer la cible. Un échec de sauvegarde interrompt l’opération.
///
/// Le verrou couvre les écrivains de ce processus. La révision détecte les éditions
/// externes déjà présentes à la lecture, sans verrouiller les éditeurs externes.
pub(super) fn save_at(
    path: &FilePath,
    kind: ConfigurationKind,
    request: ConfigurationUpdate,
) -> Result<Configuration, Error> {
    let _lock = WRITE_LOCK.lock().map_err(io_error)?;
    let current = read_bytes(path, kind)?;
    if revision(&current) != request.revision {
        return Err(Error::Conflict);
    }
    // La requête contient la configuration complète ; conserve également les extensions
    // absentes de la requête (client plus ancien).
    let mut config = request.config;
    // Les politiques d'historisation sont déclarées dans les templates.
    if kind == ConfigurationKind::Historian && config.get("subscriptions").is_some() {
        return Err(super::bad(
            "subscriptions : modification exclue de la configuration système",
        ));
    }
    if !current.is_empty() {
        merge_missing_fields(
            &mut config,
            serde_json::from_slice(&current).map_err(io_error)?,
        );
    } else {
        merge_missing_fields(&mut config, kind.defaults().map_err(io_error)?);
    }
    // Élimine la clé héritée du JSON actif. La sauvegarde conserve le fichier original.
    config = kind.editable_config(config);
    validate(kind, &config)?;
    let mut bytes = serde_json::to_vec_pretty(&config).map_err(io_error)?;
    bytes.push(b'\n');
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io_error)?;
    }
    if !current.is_empty() {
        atomic_write(&path.with_extension("json.bak"), &current)?;
    }
    atomic_write(path, &bytes)?;
    Ok(Configuration {
        config: kind.editable_config(config),
        revision: revision(&bytes),
        restart_required: true,
        backup_created: !current.is_empty(),
    })
}
