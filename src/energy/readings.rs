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
//! Relevés Energy : validation et orchestration séparées du transport HTTP.
//! Les valeurs sont brutes (avant `unit_per_count`) et les dates en microsecondes UTC.
//!
//! `import` prépare un fichier sans effets de bord ; `repository` adapte la lecture
//! Historian. Le handler REST contrôle les droits et résout le compteur. L'interface
//! sépare le transport (`readings-api.js`) du contrôleur (`readings.js`).
//! Les accès SQL propres aux écritures sont isolés dans `historian::archive`
//! et dans le sous-module `energy_readings` du client Historian.
//!
//! `write` revalide, prépare les relevés absents par petits lots dans une table
//! jetable puis les ajoute en une requête atomique.
//! Les relevés identiques sont ignorés ; les conflits bloquent l'import complet.
//! La prévisualisation reste sans effets de bord. `add` et `delete` ajoutent la saisie et
//! l'archivage logique des relevés portant la provenance Energy. Les factures
//! sur une période ne font pas partie de ces relevés bruts.
pub mod add;
mod audit;
pub mod delete;
pub mod edit;
pub mod export;
pub mod format;
pub mod import;
pub mod repository;
pub mod write;

use crate::energy::{EnergyMeter, MeterKind};
use serde::{Deserialize, Serialize};

/// Taille bornée pour éviter une lecture historique complète involontaire.
pub const MAX_READ_ROWS: usize = 100_000;
/// Limite de taille indépendante du nombre de relevés et de la pagination de consultation.
pub const MAX_IMPORT_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Deserialize)]
pub struct Range {
    pub from: i64,
    pub to: i64,
    #[serde(default = "default_limit")]
    pub limit: usize,
}
fn default_limit() -> usize {
    5000
}
impl Range {
    /// Les bornes HTTP sont en millisecondes ; la conversion doit rester exacte.
    pub fn micros(&self) -> Result<(i64, i64), String> {
        if self.from < 0 || self.from > self.to || !(1..=MAX_READ_ROWS).contains(&self.limit) {
            return Err("Période invalide ou limite hors de 1 à 100000".into());
        }
        let from = self
            .from
            .checked_mul(1000)
            .ok_or("Date de début hors limites")?;
        let to = self
            .to
            .checked_mul(1000)
            .ok_or("Date de fin hors limites")?;
        if chrono::DateTime::from_timestamp_micros(to).is_none() {
            return Err("Date de fin hors limites".into());
        }
        Ok((from, to))
    }
}

/// Résout uniquement la série du compteur choisi ; aucun chemin SQL fourni par le client.
pub fn series(meter: &EnergyMeter) -> Result<&str, String> {
    match &meter.kind {
        MeterKind::Cumulative { context_path, .. }
        | MeterKind::Power { context_path, .. }
        | MeterKind::PeriodConsumption { context_path, .. } => Ok(context_path),
        MeterKind::Estimated { .. } => Err("Ce compteur estimé ne possède pas de relevés".into()),
    }
}

#[derive(Debug, Serialize)]
pub struct Reading {
    pub timestamp_us: i64,
    pub value: crate::historian::DataValue,
    pub quality: crate::historian::Quality,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_large_reads_and_rejects_values_above_the_ceiling() {
        for limit in [501, 5000, 50_000, MAX_READ_ROWS] {
            assert!(Range {
                from: 0,
                to: 1,
                limit
            }
            .micros()
            .is_ok());
        }
        assert!(Range {
            from: 0,
            to: 1,
            limit: MAX_READ_ROWS + 1
        }
        .micros()
        .is_err());
        let range: Range = serde_json::from_str(r#"{"from":0,"to":1}"#).unwrap();
        assert_eq!(range.limit, 5000);
    }

    #[test]
    fn range_rejects_overflow_reversed_dates_and_unbounded_reads() {
        for range in [
            Range {
                from: 2,
                to: 1,
                limit: 10,
            },
            Range {
                from: 0,
                to: i64::MAX,
                limit: 1,
            },
            Range {
                from: 0,
                to: 1,
                limit: 0,
            },
            Range {
                from: -1,
                to: 1,
                limit: 10,
            },
        ] {
            assert!(range.micros().is_err());
        }
        assert_eq!(
            Range {
                from: 1,
                to: 2,
                limit: 1
            }
            .micros()
            .unwrap(),
            (1000, 2000)
        );
    }
}
