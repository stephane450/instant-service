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
//! Sélection pure des compteurs et résolution des branches sans double comptage.

use super::model::{Settings, Widget};
use crate::energy::{EnergyMeter, LocationNode, MeterKind};
use std::collections::{HashMap, HashSet};

/// Les valeurs scalaires de tous les widgets compteur sont lues par lots.
/// Le nombre de séries affichées est contrôlé après regroupement dans le service.
pub fn batched_totals(widget: &Widget) -> bool {
    widget.source == "meters"
}

/// Un compteur peut porter une étiquette générale et un usage métier. Seuls les
/// usages retenus par le filtre interviennent dans sa répartition courante.
pub fn effective_usages<'a>(meter: &'a EnergyMeter, settings: &Settings) -> Vec<&'a str> {
    meter
        .usage_ids
        .iter()
        .filter(|id| settings.usage_ids.is_empty() || settings.usage_ids.contains(id))
        .map(String::as_str)
        .collect()
}

pub fn unit(meter: &EnergyMeter) -> String {
    meter.unit.clone()
}

/// Résout une localisation au niveau demandé (0 = racine), avec protection des cycles.
pub fn location<'a>(
    id: Option<&str>,
    nodes: &'a [LocationNode],
    depth: u8,
) -> Option<&'a LocationNode> {
    let mut chain = Vec::new();
    let mut current = id;
    let mut seen = HashSet::new();
    while let Some(value) = current {
        if !seen.insert(value) {
            break;
        }
        let node = nodes.iter().find(|node| node.id == value)?;
        chain.push(node);
        current = node.parent_id.as_deref();
    }
    chain.reverse();
    chain
        .get((depth as usize).min(chain.len().saturating_sub(1)))
        .copied()
}

pub fn select<'a>(
    settings: &Settings,
    widget: &Widget,
    meters: &'a [EnergyMeter],
    locations: &[LocationNode],
) -> Result<Vec<&'a EnergyMeter>, String> {
    for id in &settings.meter_ids {
        if !meters.iter().any(|m| &m.id == id) {
            return Err("Un compteur sélectionné n'est plus disponible".into());
        }
    }
    for id in &settings.location_ids {
        if !locations.iter().any(|l| &l.id == id) {
            return Err("Une localisation sélectionnée n'est plus disponible".into());
        }
    }
    let mut permitted: HashSet<String> = settings.location_ids.iter().cloned().collect();
    if settings.descendants {
        loop {
            let count = permitted.len();
            for node in locations {
                if node
                    .parent_id
                    .as_ref()
                    .is_some_and(|id| permitted.contains(id))
                {
                    permitted.insert(node.id.clone());
                }
            }
            if permitted.len() == count {
                break;
            }
        }
    }
    let mut selected: Vec<_> = meters
        .iter()
        .filter(|m| {
            (m.enabled || settings.include_disabled)
                && (settings.meter_ids.is_empty() || settings.meter_ids.contains(&m.id))
                && (settings.location_ids.is_empty()
                    || m.location_id
                        .as_ref()
                        .is_some_and(|id| permitted.contains(id)))
                && (settings.usage_ids.is_empty()
                    || m.usage_ids.iter().any(|id| settings.usage_ids.contains(id)))
        })
        .collect();
    // Les tableaux et courbes par compteur comparent des lignes indépendantes.
    // Tous les regroupements agrégés doivent résoudre les ancêtres retenus.
    let aggregate = widget.kind != "table" && (widget.kind != "line" || widget.grouping != "meter");
    if aggregate {
        let by_id: HashMap<_, _> = meters.iter().map(|m| (m.id.as_str(), m)).collect();
        let chosen: HashSet<_> = selected.iter().map(|m| m.id.as_str()).collect();
        let mut descendants = HashSet::new();
        for meter in &selected {
            let mut parent = meter.parent_meter_id.as_deref();
            let mut seen = HashSet::new();
            while let Some(id) = parent {
                if !seen.insert(id) {
                    return Err("Cycle dans la filiation des compteurs".into());
                }
                if chosen.contains(id) {
                    descendants.insert(meter.id.as_str());
                }
                parent = by_id.get(id).and_then(|m| m.parent_meter_id.as_deref());
            }
        }
        if !settings.meter_ids.is_empty() && !descendants.is_empty() {
            return Err(
                "Double comptage : retirez le parent ou ses descendants de la sélection explicite"
                    .into(),
            );
        }
        selected.retain(|m| !descendants.contains(m.id.as_str()));
    }
    if selected
        .iter()
        .any(|m| matches!(m.kind, MeterKind::Estimated { .. }))
    {
        return Err("Un compteur estimé de la sélection n'est pas calculable".into());
    }
    if aggregate
        && selected
            .iter()
            .map(|m| unit(m))
            .collect::<HashSet<_>>()
            .len()
            > 1
    {
        return Err("Unités incompatibles : réduisez le périmètre ou utilisez un tableau".into());
    }
    if widget.grouping == "usage"
        && aggregate
        && selected
            .iter()
            .any(|m| effective_usages(m, settings).len() > 1)
    {
        return Err("Répartition ambiguë : un compteur sélectionné porte plusieurs usages".into());
    }
    selected.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::energy::dashboards::model::{Layout, Overrides};

    fn meter(id: &str, parent: Option<&str>, unit: &str, usages: &[&str]) -> EnergyMeter {
        serde_json::from_value(serde_json::json!({"id":id,"name":id,"unit":unit,
            "usage_ids":usages,"parent_meter_id":parent,"location_id":"floor","enabled":true,
            "kind":{"Cumulative":{"context_path":id,"unit_per_count":1.0}}}))
        .unwrap()
    }
    fn widget(kind: &str) -> Widget {
        Widget {
            id: "w".into(),
            title: "Total".into(),
            kind: kind.into(),
            source: "meters".into(),
            kpi_ids: vec![],
            grouping: "meter".into(),
            location_depth: 0,
            calculation_period: crate::energy::kpi::CalculationPeriod::Daily,
            decimals: 2,
            legend: true,
            autoscale: false,
            percentages: Default::default(),
            layout: Layout {
                x: 0,
                y: 0,
                w: 6,
                h: 4,
            },
            overrides: Overrides::default(),
        }
    }

    #[test]
    fn aggregates_resolve_ancestors_after_filtering_and_reject_explicit_overlap() {
        let meters = vec![
            meter("root", None, "kWh", &["total"]),
            meter("middle", Some("root"), "kWh", &["heat"]),
            meter("leaf", Some("middle"), "kWh", &["heat"]),
        ];
        let mut settings = Settings::default();
        let selected = select(&settings, &widget("card"), &meters, &[]).unwrap();
        assert_eq!(
            selected.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            vec!["root"]
        );
        settings.usage_ids = vec!["heat".into()];
        assert_eq!(
            select(&settings, &widget("card"), &meters, &[]).unwrap()[0].id,
            "middle"
        );
        settings.meter_ids = vec!["middle".into(), "leaf".into()];
        assert!(select(&settings, &widget("card"), &meters, &[]).is_err());
        assert_eq!(
            select(&settings, &widget("table"), &meters, &[])
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn mixed_units_and_multiple_usages_never_create_a_false_distribution() {
        let meters = vec![
            meter("electricity", None, "kWh", &["heat"]),
            meter("water", None, "m³", &["water"]),
        ];
        assert!(select(&Settings::default(), &widget("card"), &meters, &[]).is_err());
        assert_eq!(
            select(&Settings::default(), &widget("table"), &meters, &[])
                .unwrap()
                .len(),
            2
        );
        let meters = vec![meter("shared", None, "kWh", &["heat", "lighting"])];
        let mut w = widget("donut");
        w.grouping = "usage".into();
        assert!(select(&Settings::default(), &w, &meters, &[]).is_err());
        let single = Settings {
            usage_ids: vec!["heat".into()],
            ..Default::default()
        };
        assert_eq!(select(&single, &w, &meters, &[]).unwrap().len(), 1);
        assert_eq!(effective_usages(&meters[0], &single), vec!["heat"]);
    }

    #[test]
    fn location_descendants_disabled_and_missing_sources_are_explicit() {
        let locations = vec![
            LocationNode {
                id: "building".into(),
                name: "B".into(),
                node_type: "building".into(),
                parent_id: None,
            },
            LocationNode {
                id: "floor".into(),
                name: "F".into(),
                node_type: "floor".into(),
                parent_id: Some("building".into()),
            },
        ];
        let mut meters = vec![meter("a", None, "kWh", &[])];
        meters[0].enabled = false;
        let mut s = Settings {
            location_ids: vec!["building".into()],
            ..Default::default()
        };
        assert!(select(&s, &widget("card"), &meters, &locations)
            .unwrap()
            .is_empty());
        s.include_disabled = true;
        assert_eq!(
            select(&s, &widget("card"), &meters, &locations)
                .unwrap()
                .len(),
            1
        );
        s.descendants = false;
        assert!(select(&s, &widget("card"), &meters, &locations)
            .unwrap()
            .is_empty());
        s.meter_ids = vec!["deleted".into()];
        assert!(select(&s, &widget("card"), &meters, &locations).is_err());
    }

    #[test]
    fn all_meter_widgets_select_large_fleets_without_truncation() {
        let meters: Vec<_> = (0..600)
            .map(|i| meter(&format!("m{i}"), None, "kWh", &["lighting"]))
            .collect();
        for kind in ["card", "donut", "pie", "bar", "table", "line"] {
            let mut w = widget(kind);
            w.grouping = "usage".into();
            assert_eq!(
                select(&Settings::default(), &w, &meters, &[])
                    .unwrap()
                    .len(),
                600
            );
        }
        let mut w = widget("bar");
        w.grouping = "time".into();
        assert_eq!(
            select(&Settings::default(), &w, &meters, &[])
                .unwrap()
                .len(),
            600
        );
    }
}
