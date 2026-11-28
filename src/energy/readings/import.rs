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
//! Préparation pure d'un import de relevés ponctuels, sans écriture en base.
//! Une date RFC3339 avec fuseau est obligatoire pour éviter les ambiguïtés horaires.
use super::{format, MAX_IMPORT_BYTES};
use crate::energy::csv::{table, Diagnostic};
use crate::historian::{DataValue, Quality};
use serde::Serialize;
use std::collections::HashSet;

#[derive(Debug, Serialize)]
pub struct Candidate {
    pub line: usize,
    pub timestamp_us: i64,
    pub value: DataValue,
    pub quality: Quality,
}
#[derive(Default, Serialize)]
pub struct Preview {
    pub rows: Vec<Candidate>,
    pub diagnostics: Vec<Diagnostic>,
    pub valid: bool,
}

/// Colonnes obligatoires : timestamp, value. Colonnes optionnelles : quality, value_type.
/// Le format complet est celui de l'export, quel que soit l'ordre des colonnes.
/// Les doublons sont comparés à la précision de stockage de QuestDB : la microseconde.
/// `valid` concerne le fichier uniquement, pas les collisions avec les données en base.
pub fn prepare(csv: &str) -> Preview {
    let mut result = Preview::default();
    if csv.len() > MAX_IMPORT_BYTES {
        result.diagnostics.push(Diagnostic::error(
            1,
            "",
            "FILE_SIZE",
            "Fichier limité à 32 Mio",
        ));
        return result;
    }
    let records = match table::parse(csv) {
        Ok(records) => records,
        Err(error) => {
            result.diagnostics.push(error);
            return result;
        }
    };
    let Some(header) = records.first() else {
        result
            .diagnostics
            .push(Diagnostic::error(1, "", "EMPTY", "Fichier vide"));
        return result;
    };
    let columns: Vec<_> = header.cells.iter().map(|cell| cell.trim()).collect();
    let unique: HashSet<_> = columns.iter().copied().collect();
    if !columns.contains(&"timestamp")
        || !columns.contains(&"value")
        || unique.len() != columns.len()
        || columns
            .iter()
            .any(|column| !format::COLUMNS.contains(column))
    {
        result.diagnostics.push(Diagnostic::error(
            header.line, "", "HEADER",
            "Colonnes requises : timestamp, value ; optionnelles : quality, value_type. Ni doublon ni colonne inconnue.",
        ));
        return result;
    }
    if records.len() < 2 {
        result.diagnostics.push(Diagnostic::error(
            1,
            "",
            "EMPTY",
            "Le fichier doit contenir au moins un relevé",
        ));
        return result;
    }
    let column = |name| columns.iter().position(|column| *column == name);
    let time_col = column("timestamp").unwrap();
    let value_col = column("value").unwrap();
    let quality_col = column("quality");
    let kind_col = column("value_type");
    let mut timestamps = HashSet::new();
    for record in records.iter().skip(1) {
        let error = |column, code, message| Diagnostic::error(record.line, column, code, message);
        if record.cells.len() != columns.len() {
            result.diagnostics.push(error(
                "",
                "CELLS",
                "Nombre de cellules différent de l’en-tête",
            ));
            continue;
        }
        let timestamp = match chrono::DateTime::parse_from_rfc3339(record.cells[time_col].trim()) {
            Ok(date)
                if date.timestamp_micros() >= 0 && date.timestamp_subsec_nanos() % 1000 == 0 =>
            {
                date.timestamp_micros()
            }
            _ => {
                result.diagnostics.push(error(
                    "timestamp",
                    "DATE",
                    "Date RFC3339 avec fuseau, après 1970, précision maximale microseconde",
                ));
                continue;
            }
        };
        let kind = kind_col
            .map(|index| record.cells[index].trim())
            .unwrap_or("float");
        let value = match format::parse_value(&record.cells[value_col], kind) {
            Ok(value) => value,
            Err(message) => {
                result.diagnostics.push(error("value", "VALUE", message));
                continue;
            }
        };
        let quality = match format::parse_quality(
            quality_col
                .map(|index| record.cells[index].as_str())
                .unwrap_or("Good"),
        ) {
            Ok(quality) => quality,
            Err(message) => {
                result
                    .diagnostics
                    .push(error("quality", "QUALITY", message));
                continue;
            }
        };
        if !timestamps.insert(timestamp) {
            result.diagnostics.push(error(
                "timestamp",
                "DUPLICATE",
                "Date présente plusieurs fois dans le fichier",
            ));
            continue;
        }
        result.rows.push(Candidate {
            line: record.line,
            timestamp_us: timestamp,
            value,
            quality,
        });
    }
    result.valid = result.diagnostics.is_empty();
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_reordered_export_columns_and_rejects_invalid_metadata() {
        let preview =
            prepare("value_type;value;timestamp;quality\nint;42;2026-11-01T00:00:00Z;Bad");
        assert!(preview.valid);
        assert!(matches!(preview.rows[0].value, DataValue::Int(42)));
        assert_eq!(preview.rows[0].quality, Quality::Bad);
        for csv in [
            "timestamp;value;quality\n2026-11-01T00:00:00Z;1;Unknown",
            "timestamp;value;value_type\n2026-11-01T00:00:00Z;1;unknown",
            "timestamp;value;value_type\n2026-11-01T00:00:00Z;1.5;int",
            "timestamp;value;value_type\n2026-11-01T00:00:00Z;1;bool",
            "timestamp;value;quality;quality\n2026-11-01T00:00:00Z;1;Good;Good",
        ] {
            assert!(!prepare(csv).valid, "{csv}");
        }
    }

    #[test]
    fn exported_files_are_not_limited_to_5000_rows() {
        let mut csv = String::from("timestamp;value;quality;value_type\n");
        for timestamp in 0..5001 {
            let date = chrono::DateTime::from_timestamp(timestamp, 0).unwrap();
            csv.push_str(&format!("{};1;Good;float\n", date.to_rfc3339()));
        }
        let preview = prepare(&csv);
        assert!(preview.valid);
        assert_eq!(preview.rows.len(), 5001);
    }

    #[test]
    fn accepts_semicolon_bom_and_explicit_offsets() {
        let preview = prepare("\u{feff}value;timestamp\r\n12.5;2026-11-01T01:00:00+01:00\r\n");
        assert!(preview.valid);
        assert!(matches!(preview.rows[0].value, DataValue::Float(value) if value == 12.5));
        assert_eq!(preview.rows[0].quality, Quality::Good);
    }
    #[test]
    fn detects_same_instant_with_different_offsets() {
        let preview =
            prepare("timestamp,value\n2026-11-01T01:00:00+01:00,1\n2026-11-01T00:00:00Z,2");
        assert!(!preview.valid);
        assert_eq!(preview.diagnostics[0].code, "DUPLICATE");
        assert_eq!(preview.diagnostics[0].line, 3);
    }
    #[test]
    fn rejects_invalid_files_without_panicking() {
        for csv in [
            "",
            "timestamp,value",
            "timestamp,timestamp\na,b",
            "timestamp,value\n2026-11-01T00:00:00,1",
            "timestamp,value\n2026-11-01T00:00:00Z,NaN",
            "timestamp,value\n2026-11-01T00:00:00.0000001Z,1",
            "timestamp,value\n\"unterminated",
        ] {
            assert!(!prepare(csv).valid, "{csv}");
        }
    }
}
