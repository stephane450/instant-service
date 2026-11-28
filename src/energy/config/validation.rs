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
//! Partage les contraintes des compteurs entre les écritures directes et la validation CSV.

use super::{
    service::{Error, ErrorKind},
    EnergyLocations, EnergyMeters, EnergyUsages,
};
use crate::energy::{self, EnergyMeter, MeterKind};
use std::collections::{HashMap, HashSet};

/// Valide les références (usage, localisation, compteur parent) d'un `EnergyMeter` avant
/// sauvegarde. `self_id` est `None` à la création (pas encore de cycle possible avec
/// soi-même), `Some(id)` à la mise à jour.
pub(crate) fn validate_meter_refs(
    payload: &EnergyMeter,
    usages: &EnergyUsages,
    locations: &EnergyLocations,
    meters: &EnergyMeters,
    self_id: Option<&str>,
) -> Result<(), Error> {
    payload
        .integration_factor()
        .map_err(|error| (ErrorKind::Invalid, error))?;
    if payload.name.trim().is_empty() {
        return Err((
            ErrorKind::Invalid,
            "Le nom du compteur est requis".to_string(),
        ));
    }
    if payload.unit.trim().is_empty() {
        return Err((
            ErrorKind::Invalid,
            "L'unité du compteur est requise".to_string(),
        ));
    }
    if payload.sampling_interval_ms < 1000 {
        return Err((
            ErrorKind::Invalid,
            "La cadence d'échantillonnage doit être d'au moins 1 seconde".to_string(),
        ));
    }
    let mut alert_rule_ids = std::collections::HashSet::new();
    for rule in &payload.alert_rules {
        crate::energy::alerts::rules::validate(payload, rule)
            .map_err(|error| (ErrorKind::Invalid, format!("{}: {error}", rule.name)))?;
        if !rule.id.is_empty() && !alert_rule_ids.insert(rule.id.as_str()) {
            return Err((
                ErrorKind::Invalid,
                "Les identifiants des règles d'alerte doivent être uniques".to_string(),
            ));
        }
    }
    if payload.usage_ids.is_empty() {
        return Err((
            ErrorKind::Invalid,
            "Au moins un usage doit être sélectionné".to_string(),
        ));
    }
    let unique_usage_ids: std::collections::HashSet<&str> =
        payload.usage_ids.iter().map(String::as_str).collect();
    if unique_usage_ids.len() != payload.usage_ids.len() {
        return Err((
            ErrorKind::Invalid,
            "Un même usage ne peut pas être sélectionné plusieurs fois".to_string(),
        ));
    }
    let references = MeterReferences::new(usages, locations, &meters.meters);
    for usage_id in &payload.usage_ids {
        if !references.has_usage(usage_id) {
            return Err((
                ErrorKind::Invalid,
                format!("Usage '{}' introuvable", usage_id),
            ));
        }
    }
    if let Some(location_id) = &payload.location_id {
        if !references.has_location(location_id) {
            return Err((
                ErrorKind::Invalid,
                format!("Localisation '{}' introuvable", location_id),
            ));
        }
    }
    if let Some(parent_id) = &payload.parent_meter_id {
        if !references.meters.contains_key(parent_id.as_str()) {
            return Err((
                ErrorKind::Invalid,
                format!("Compteur parent '{}' introuvable", parent_id),
            ));
        }
        if let Some(id) = self_id {
            if references.reaches_parent(parent_id, id) {
                return Err((
                    ErrorKind::Invalid,
                    "Impossible de déplacer un compteur dans son propre sous-arbre".to_string(),
                ));
            }
        }
    }
    if let Some(issue) = period_issue(payload) {
        return Err((ErrorKind::Invalid, match issue {
            PeriodIssue::Timezone => "Fuseau horaire inconnu",
            PeriodIssue::Source => "Les consommations par période utilisent une série QuestDB alimentée par import ou un producteur externe",
        }.into()));
    }
    let context_path = match &payload.kind {
        MeterKind::Cumulative { context_path, .. } => Some(context_path),
        MeterKind::Power { context_path, .. }
        | MeterKind::PeriodConsumption { context_path, .. } => Some(context_path),
        MeterKind::Estimated { .. } => None,
    };
    if let Some(path) = context_path {
        if path.trim().is_empty() {
            return Err((
                ErrorKind::Invalid,
                "Le chemin du contexte ou de la série QuestDB est requis".to_string(),
            ));
        }
    }
    Ok(())
}

/// Indexe les références utilisées par une modification directe ou par un lot CSV.
pub(crate) struct MeterReferences<'a> {
    usages: HashSet<&'a str>,
    locations: HashSet<&'a str>,
    pub(crate) meters: HashMap<&'a str, &'a EnergyMeter>,
}

impl<'a> MeterReferences<'a> {
    /// Construit l’index du référentiel candidat.
    pub(crate) fn new(
        usages: &'a EnergyUsages,
        locations: &'a EnergyLocations,
        meters: &'a [EnergyMeter],
    ) -> Self {
        Self {
            usages: usages
                .usages
                .iter()
                .map(|usage| usage.id.as_str())
                .collect(),
            locations: locations
                .locations
                .iter()
                .map(|location| location.id.as_str())
                .collect(),
            meters: meters
                .iter()
                .map(|meter| (meter.id.as_str(), meter))
                .collect(),
        }
    }

    /// Retourne le parent déclaré, si le compteur est connu.
    pub(crate) fn parent(&self, id: &str) -> Option<&'a str> {
        self.meters
            .get(id)
            .and_then(|meter| meter.parent_meter_id.as_deref())
    }

    /// Détecte si le parent candidat ramène au compteur modifié.
    fn reaches_parent(&self, candidate: &str, meter: &str) -> bool {
        let mut seen = HashSet::new();
        let mut cursor = Some(candidate);
        while let Some(id) = cursor {
            if id == meter {
                return true;
            }
            if !seen.insert(id) {
                break;
            }
            cursor = self.parent(id);
        }
        false
    }

    /// Indique si l’usage figure dans le référentiel.
    pub(crate) fn has_usage(&self, id: &str) -> bool {
        self.usages.contains(id)
    }

    /// Indique si la localisation figure dans le référentiel.
    pub(crate) fn has_location(&self, id: &str) -> bool {
        self.locations.contains(id)
    }
}

pub(crate) enum PeriodIssue {
    Timezone,
    Source,
}

/// Vérifie les contraintes propres aux compteurs de consommation par période.
pub(crate) fn period_issue(meter: &EnergyMeter) -> Option<PeriodIssue> {
    if let MeterKind::PeriodConsumption { timezone, .. } = &meter.kind {
        if timezone.parse::<chrono_tz::Tz>().is_err() {
            return Some(PeriodIssue::Timezone);
        }
        if meter.source != energy::model::MeterSource::Questdb {
            return Some(PeriodIssue::Source);
        }
    }
    None
}
