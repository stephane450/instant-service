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
//! Export déterministe plaçant les parents avant leurs enfants.
//! Les valeurs proviennent de l’instantané complet du projet.
use super::{table, COLUMNS};
use crate::energy::{EnergyMeter, MeterKind};
use std::collections::{HashMap, HashSet};

/// Sérialise le périmètre demandé et compte ses parents extérieurs distincts.
/// `ids = None` sélectionne tout le projet ; une liste vide ne produit que l’en-tête.
pub fn stringify(
    meters: &[EnergyMeter],
    ids: Option<&[String]>,
    ancestors: bool,
    separator: char,
) -> Result<(String, usize), String> {
    let index: HashMap<_, _> = meters.iter().map(|m| (m.id.as_str(), m)).collect();
    let mut selected: HashSet<&str> = match ids {
        None => index.keys().copied().collect(),
        Some(ids) => {
            for id in ids {
                if !index.contains_key(id.as_str()) {
                    return Err(format!("Compteur inconnu : {id}"));
                }
            }
            ids.iter().map(String::as_str).collect()
        }
    };
    if ancestors {
        for id in selected.clone() {
            let mut cursor = index.get(id).and_then(|m| m.parent_meter_id.as_deref());
            let mut visited = HashSet::new();
            while let Some(parent) = cursor {
                if !visited.insert(parent) {
                    break;
                }
                let Some(meter) = index.get(parent) else {
                    break;
                };
                selected.insert(parent);
                cursor = meter.parent_meter_id.as_deref();
            }
        }
    }
    let external = selected
        .iter()
        .filter_map(|id| index.get(id).and_then(|m| m.parent_meter_id.as_deref()))
        .filter(|id| !selected.contains(id))
        .collect::<HashSet<_>>()
        .len();
    let mut ordered: Vec<_> = meters
        .iter()
        .filter(|m| selected.contains(m.id.as_str()))
        .collect();
    ordered.sort_by(|a, b| (&a.name, &a.id).cmp(&(&b.name, &b.id)));
    // Le parcours itératif des parents évite de saturer la pile sur un arbre profond.
    let mut done = HashSet::new();
    let mut rows = vec![COLUMNS.iter().map(|s| s.to_string()).collect()];
    for meter in ordered {
        let mut chain = Vec::new();
        let mut visiting = HashSet::new();
        let mut cursor = Some(meter);
        while let Some(meter) = cursor {
            if done.contains(meter.id.as_str()) {
                break;
            }
            if !visiting.insert(meter.id.as_str()) {
                return Err("Filiation circulaire dans le projet".into());
            }
            chain.push(meter);
            cursor = meter
                .parent_meter_id
                .as_deref()
                .filter(|id| selected.contains(id))
                .and_then(|id| index.get(id).copied());
        }
        for meter in chain.into_iter().rev() {
            if !done.insert(meter.id.as_str()) {
                continue;
            }
            if meter.usage_ids.iter().any(|id| id.contains('|')) {
                return Err(format!(
                    "Usage non représentable dans CSV v1 : {}",
                    meter.id
                ));
            }
            let (kind, path, factor, formula) = match &meter.kind {
                MeterKind::Cumulative {
                    context_path,
                    unit_per_count,
                } => (
                    "cumulative",
                    context_path.as_str(),
                    unit_per_count.to_string(),
                    "",
                ),
                MeterKind::Power { context_path, .. } => {
                    ("power", context_path.as_str(), String::new(), "")
                }
                MeterKind::PeriodConsumption { context_path, .. } => (
                    "period_consumption",
                    context_path.as_str(),
                    String::new(),
                    "",
                ),
                MeterKind::Estimated { formula } => {
                    ("estimated", "", String::new(), formula.as_str())
                }
            };
            rows.push(vec![
                meter.id.clone(),
                meter.name.clone(),
                meter.description.clone(),
                meter.parent_meter_id.clone().unwrap_or_default(),
                meter.usage_ids.join("|"),
                meter.location_id.clone().unwrap_or_default(),
                kind.into(),
                meter.unit.clone(),
                match &meter.kind {
                    MeterKind::Power { input_unit, .. } => input_unit.clone(),
                    _ => String::new(),
                },
                match &meter.kind {
                    MeterKind::Power {
                        integration_factor, ..
                    } => integration_factor
                        .map(|value| value.to_string())
                        .unwrap_or_default(),
                    _ => String::new(),
                },
                match meter.source {
                    crate::energy::model::MeterSource::Context => "context",
                    crate::energy::model::MeterSource::Questdb => "questdb",
                }
                .into(),
                path.into(),
                factor,
                formula.into(),
                meter.enabled.to_string(),
                meter.sampling_interval_ms.to_string(),
                serde_json::to_string(&meter.alert_rules).map_err(|e| e.to_string())?,
                match &meter.kind {
                    MeterKind::PeriodConsumption { period, .. } => serde_json::to_value(period)
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .into(),
                    _ => String::new(),
                },
                match &meter.kind {
                    MeterKind::PeriodConsumption { timezone, .. } => timezone.clone(),
                    _ => String::new(),
                },
            ]);
        }
    }
    Ok((table::stringify(&rows, separator), external))
}

/// Export avec noms exacts pour modification dans un tableur.
pub fn stringify_names(
    meters: &[EnergyMeter],
    ids: Option<&[String]>,
    ancestors: bool,
    separator: char,
    usages: &crate::energy::config::EnergyUsages,
    locations: &crate::energy::config::EnergyLocations,
) -> Result<(String, usize), String> {
    let (text, external) = stringify(meters, ids, ancestors, separator)?;
    let records = table::parse(&text).map_err(|e| e.message)?;
    let mut rows: Vec<Vec<String>> = records.into_iter().map(|r| r.cells).collect();
    rows[0][4] = "usage_names".into();
    rows[0][5] = "location_name".into();
    for row in rows.iter_mut().skip(1) {
        let mut names = Vec::new();
        for id in row[4].split('|') {
            let usage = usages
                .usages
                .iter()
                .find(|u| u.id == id)
                .ok_or_else(|| format!("Usage inconnu : {id}"))?;
            if usage.name.trim().is_empty()
                || usage.name.contains('|')
                || usages
                    .usages
                    .iter()
                    .filter(|u| u.name.trim() == usage.name.trim())
                    .count()
                    != 1
            {
                return Err(format!(
                    "Nom d'usage ambigu ou non représentable : {}",
                    usage.name
                ));
            }
            names.push(usage.name.trim());
        }
        row[4] = names.join("|");
        if !row[5].is_empty() {
            let location = locations
                .locations
                .iter()
                .find(|l| l.id == row[5])
                .ok_or_else(|| format!("Localisation inconnue : {}", row[5]))?;
            if location.name.trim().is_empty()
                || locations
                    .locations
                    .iter()
                    .filter(|l| l.name.trim() == location.name.trim())
                    .count()
                    != 1
            {
                return Err(format!("Nom de localisation ambigu : {}", location.name));
            }
            row[5] = location.name.trim().into();
        }
    }
    Ok((table::stringify(&rows, separator), external))
}
