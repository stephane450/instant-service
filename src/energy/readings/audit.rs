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
//! En-tête commun des événements d'écriture Energy.
//! L'identité provient exclusivement de l'utilisateur résolu par le garde HTTP.
use crate::journal::model::{Level, LogEvent};

/// Le nom figure dans le libellé lisible et dans le champ standard `username`.
/// `author` reste présent pour conserver la compatibilité avec les anciens journaux.
pub fn event(code: &str, message: &str, username: &str) -> LogEvent {
    LogEvent::new(
        Level::Info,
        code,
        &format!("{message} — utilisateur : {username}"),
    )
    .field("operation_id", uuid::Uuid::new_v4())
    .field("username", username)
    .field("author", username)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::journal::{file::FileLogStorage, storage::LogStorage};

    #[test]
    fn persisted_edit_and_import_logs_identify_the_authenticated_user() {
        let directory = tempfile::tempdir().unwrap();
        let storage = FileLogStorage::open(directory.path().join("audit.log")).unwrap();
        for (code, message) in [
            ("energy.reading.edit", "Correction manuelle d’un relevé"),
            ("energy.readings.import", "Import CSV de relevés"),
        ] {
            let requested = event(code, message, "alice");
            assert_eq!(requested.fields["username"], "alice");
            assert_eq!(requested.fields["author"], "alice");
            storage
                .append(&requested.clone().field("state", "requested"))
                .unwrap();
            storage
                .append(&requested.field("state", "committed"))
                .unwrap();
        }
        let file = std::fs::read_dir(directory.path())
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let content = std::fs::read_to_string(file).unwrap();
        assert_eq!(content.lines().count(), 4);
        for line in content.lines() {
            assert!(line.contains("utilisateur : alice"));
            assert!(line.contains("\"username\"=\"alice\""));
            assert!(line.contains("\"author\"=\"alice\""));
        }
    }
}
