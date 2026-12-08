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
//! Format texte, rotation quotidienne UTC et sérialisation des écritures concurrentes.

use super::{model::LogEvent, storage::LogStorage};
use chrono::{NaiveDate, SecondsFormat, Utc};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use crate::lock::Mutex;

pub struct FileLogStorage {
    path: PathBuf,
    file: Mutex<DailyFile>,
}

struct DailyFile {
    date: NaiveDate,
    file: File,
}

fn open_daily_file(path: &Path, date: NaiveDate) -> io::Result<DailyFile> {
    let mut name = path
        .file_stem()
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "Nom de fichier journal manquant",
            )
        })?
        .to_os_string();
    name.push(format!("-{}", date));
    if let Some(extension) = path.extension() {
        name.push(".");
        name.push(extension);
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path.with_file_name(name))?;
    Ok(DailyFile { date, file })
}

impl FileLogStorage {
    /// Le chemin fournit le nom de base ; la date UTC est insérée avant l'extension.
    /// Exemple : `log/server.log` devient `log/server-2026-10-23.log`.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        let file = open_daily_file(path, Utc::now().date_naive())?;
        Ok(Self {
            path: path.to_path_buf(),
            file: Mutex::new(file),
        })
    }
}

fn quoted(value: &str) -> String {
    // Échapper aussi les clés/codes empêche l'injection de fausses lignes.
    serde_json::to_string(value).expect("La sérialisation d'une chaîne est infaillible")
}

pub fn format_event(event: &LogEvent) -> String {
    let mut line = format!(
        "{} [{}] event={} message={}",
        event.timestamp.to_rfc3339_opts(SecondsFormat::Millis, true),
        event.level.label(),
        quoted(&event.code),
        quoted(&event.message),
    );
    for (key, value) in &event.fields {
        line.push_str(&format!(" {}={}", quoted(key), quoted(value)));
    }
    line.push('\n');
    line
}

impl LogStorage for FileLogStorage {
    fn append(&self, event: &LogEvent) -> io::Result<()> {
        let line = format_event(event);
        let mut file = self
            .file
            .lock()
            .map_err(|_| io::Error::other("Verrou du journal empoisonné"))?;
        let date = event.timestamp.date_naive();
        if file.date != date {
            // Remplacer seulement après ouverture réussie ; un échec pourra être réessayé.
            *file = open_daily_file(&self.path, date)?;
        }
        file.file.write_all(line.as_bytes())?;
        file.file.flush()
    }
}
