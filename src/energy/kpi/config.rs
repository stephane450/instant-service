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
//! Lecture et sauvegarde de la configuration KPI dans les chemins du projet.
//! La configuration reste separee des mesures et des resultats d'evaluation.

use super::{
    model::{KpiConfig, KpiSource},
    project::{Error, ErrorKind},
};
use crate::energy::{config::EnergyMeters, EnergyMeter};

impl KpiConfig {
    /// Résout le fichier KPI du projet avec les règles communes de chemins.
    pub fn path() -> String {
        crate::config_paths::adapt_relative_path_str("project/config/kpis.json")
    }

    /// Un fichier absent donne une configuration vide ; un fichier illisible ou
    /// un JSON invalide reste une erreur. La validation métier est une étape séparée.
    pub fn load() -> Result<Self, String> {
        match std::fs::read_to_string(Self::path()) {
            Ok(content) => serde_json::from_str(&content).map_err(|err| err.to_string()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err.to_string()),
        }
    }

    /// Valide avant toute écriture, crée le répertoire parent si nécessaire puis
    /// remplace le fichier par le JSON formaté. Cette écriture n'est pas atomique.
    pub fn save(&self) -> Result<(), String> {
        self.validate()?;
        let path = Self::path();
        if let Some(parent) = std::path::Path::new(&path).parent() {
            std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        let content = serde_json::to_string_pretty(self).map_err(|err| err.to_string())?;
        std::fs::write(path, content).map_err(|err| err.to_string())
    }
}

/// Vérifie que chaque entrée de type compteur désigne un compteur connu.
fn validate_meters(config: &KpiConfig, meters: &[EnergyMeter]) -> Result<(), String> {
    for input in config.indicators.iter().flat_map(|kpi| &kpi.inputs) {
        if let KpiSource::Meter { meter_id } = &input.source {
            if !meters.iter().any(|meter| &meter.id == meter_id) {
                return Err(format!("Compteur inconnu : {meter_id}"));
            }
        }
    }
    Ok(())
}

/// Valide les références avant de sauvegarder la configuration KPI du projet.
pub(crate) fn save_project(config: &KpiConfig) -> Result<(), Error> {
    config
        .validate()
        .map_err(|error| (ErrorKind::Invalid, error))?;
    let meters = EnergyMeters::load_or_default(&EnergyMeters::path()).meters;
    validate_meters(&config, &meters).map_err(|error| (ErrorKind::Invalid, error))?;
    config
        .save()
        .map_err(|error| (ErrorKind::Internal, error))?;
    Ok(())
}
