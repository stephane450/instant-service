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
//! Fusion d’une ligne partielle avec un compteur existant.
//! Une cellule vide, une colonne absente et un champ inapplicable sont distincts.
use super::{generated_id, Diagnostic};
use crate::energy::{
    model::{EnergyAlertRule, MeterSource},
    EnergyMeter, MeterKind,
};
use std::collections::{HashMap, HashSet};

type Values<'a> = HashMap<&'a str, &'a str>;

struct Row<'a, 'b> {
    values: &'a Values<'a>,
    line: usize,
    diagnostics: &'b mut Vec<Diagnostic>,
}
impl Row<'_, '_> {
    fn error(&mut self, column: &str, code: &'static str, message: impl Into<String>) {
        self.diagnostics
            .push(Diagnostic::error(self.line, column, code, message));
    }
    fn text(&mut self, key: &str, old: Option<&str>, default: &str, required: bool) -> String {
        let value = self
            .values
            .get(key)
            .copied()
            .unwrap_or(old.unwrap_or(default))
            .to_string();
        if required && value.is_empty() {
            self.error(key, "FIELD_REQUIRED", "Valeur obligatoire manquante");
        }
        value
    }
    fn optional(&self, key: &str, old: Option<&str>) -> Option<String> {
        self.values
            .get(key)
            .copied()
            .or(old)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }
    fn number(&mut self, old: Option<f64>) -> f64 {
        let raw = self.values.get("unit_per_count").copied();
        if raw.is_none() {
            return old.unwrap_or(1.0);
        }
        let raw = raw.unwrap();
        if raw.is_empty() && old.is_none() {
            return 1.0;
        }
        let normalized = raw.replace(',', ".");
        let valid = !normalized.is_empty()
            && normalized.chars().all(|c| c.is_ascii_digit() || c == '.')
            && normalized
                .parse::<f64>()
                .is_ok_and(|v| v.is_finite() && v > 0.0);
        if !valid {
            self.error(
                "unit_per_count",
                "VALUE_INVALID",
                "Nombre fini strictement positif attendu, sans exposant ni séparateur de milliers",
            );
            return 1.0;
        }
        normalized.parse().unwrap()
    }
}

pub(super) fn merge(
    values: &Values<'_>,
    id: &str,
    old: Option<&EnergyMeter>,
    usages: &crate::energy::config::EnergyUsages,
    locations: &crate::energy::config::EnergyLocations,
    line: usize,
    seed: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<EnergyMeter> {
    let start = diagnostics.len();
    let mut row = Row {
        values,
        line,
        diagnostics,
    };
    let name = row.text("name", old.map(|m| m.name.as_str()), "", true);
    let description = row.text(
        "description",
        old.map(|m| m.description.as_str()),
        "",
        false,
    );
    let unit = row.text("unit", old.map(|m| m.unit.as_str()), "", true);
    let parent_meter_id = row.optional(
        "parent_meter_id",
        old.and_then(|m| m.parent_meter_id.as_deref()),
    );
    let location_id = if let Some(name) = values.get("location_name") {
        if values.get("location_id").is_some_and(|id| !id.is_empty()) && !name.is_empty() {
            row.error(
                "location_name",
                "LOCATION_COLUMNS_CONFLICT",
                "Renseignez location_id OU location_name",
            );
        }
        if name.is_empty() {
            row.optional("location_id", None)
        } else {
            let matches: Vec<_> = locations
                .locations
                .iter()
                .filter(|l| l.name.trim() == *name)
                .collect();
            match matches.as_slice() {
                [found] => Some(found.id.clone()),
                [] => {
                    row.error(
                        "location_name",
                        "REFERENCE_UNKNOWN",
                        format!("Localisation inconnue : {name}"),
                    );
                    None
                }
                _ => {
                    row.error(
                        "location_name",
                        "LOCATION_NAME_AMBIGUOUS",
                        format!("Nom de localisation ambigu : {name}. Utilisez location_id."),
                    );
                    None
                }
            }
        }
    } else {
        row.optional("location_id", old.and_then(|m| m.location_id.as_deref()))
    };
    let ids = values.get("usage_ids").copied().filter(|s| !s.is_empty());
    let names = values.get("usage_names").copied().filter(|s| !s.is_empty());
    if ids.is_some() && names.is_some() {
        row.error(
            "usage_names",
            "USAGE_COLUMNS_CONFLICT",
            "Renseignez usage_ids OU usage_names, pas les deux",
        );
    }
    let column = if names.is_some() {
        "usage_names"
    } else {
        "usage_ids"
    };
    let usage_ids = if let Some(raw) = names.or(ids) {
        let mut seen = HashSet::new();
        let mut result = Vec::new();
        for usage in raw.split('|').map(str::trim) {
            let usage = if names.is_some() && !usage.is_empty() {
                let matches: Vec<_> = usages
                    .usages
                    .iter()
                    .filter(|u| u.name.trim() == usage)
                    .collect();
                match matches.as_slice() {
                    [found] => found.id.as_str(),
                    [] => {
                        row.error(
                            column,
                            "REFERENCE_UNKNOWN",
                            format!("Nom d'usage inconnu : {usage}"),
                        );
                        continue;
                    }
                    _ => {
                        row.error(
                            column,
                            "USAGE_NAME_AMBIGUOUS",
                            format!("Nom d'usage ambigu : {usage}. Utilisez usage_ids."),
                        );
                        continue;
                    }
                }
            } else {
                usage
            };
            if usage.is_empty() {
                row.error(column, "FIELD_REQUIRED", "Usage vide");
            } else if !seen.insert(usage) {
                row.diagnostics.push(Diagnostic::warning(
                    line,
                    column,
                    "USAGE_DUPLICATE",
                    format!("Usage répété retiré : {usage}"),
                ));
            } else {
                result.push(usage.to_string());
            }
        }
        result
    } else if values.contains_key("usage_ids") || values.contains_key("usage_names") {
        row.error(column, "FIELD_REQUIRED", "Au moins un usage est requis");
        Vec::new()
    } else {
        old.map(|m| m.usage_ids.clone()).unwrap_or_default()
    };
    if usage_ids.is_empty()
        && !values.contains_key("usage_ids")
        && !values.contains_key("usage_names")
    {
        row.error(
            "usage_ids",
            "FIELD_REQUIRED",
            "Au moins un usage est requis",
        );
    }
    let old_kind = old.map(|m| match m.kind {
        MeterKind::Cumulative { .. } => "cumulative",
        MeterKind::Power { .. } => "power",
        MeterKind::Estimated { .. } => "estimated",
        MeterKind::PeriodConsumption { .. } => "period_consumption",
    });
    let kind_name = row.text("kind", old_kind, "", true);
    let changed = old_kind.is_some_and(|k| k != kind_name);
    // Un changement de type exige ses paramètres, même si les deux types utilisent un chemin.
    let retained = if changed { None } else { old };
    let kind = match kind_name.as_str() {
        "cumulative" => {
            let path = retained.and_then(|m| match &m.kind {
                MeterKind::Cumulative { context_path, .. } => Some(context_path.as_str()),
                _ => None,
            });
            let factor = retained.and_then(|m| match m.kind {
                MeterKind::Cumulative { unit_per_count, .. } => Some(unit_per_count),
                _ => None,
            });
            MeterKind::Cumulative {
                context_path: row.text("context_path", path, "", true),
                unit_per_count: row.number(factor),
            }
        }
        "power" => {
            let path = retained.and_then(|m| match &m.kind {
                MeterKind::Power { context_path, .. } => Some(context_path.as_str()),
                _ => None,
            });
            MeterKind::Power {
                context_path: row.text("context_path", path, "", true),
                input_unit: row.text(
                    "input_unit",
                    retained.and_then(|m| match &m.kind {
                        MeterKind::Power { input_unit, .. } => Some(input_unit.as_str()),
                        _ => None,
                    }),
                    "",
                    true,
                ),
                integration_factor: match values.get("integration_factor").copied() {
                    None => retained.and_then(|m| match &m.kind {
                        MeterKind::Power {
                            integration_factor, ..
                        } => *integration_factor,
                        _ => None,
                    }),
                    Some("") => None,
                    Some(value) => match value.replace(',', ".").parse::<f64>() {
                        Ok(value) if value.is_finite() && value > 0.0 => Some(value),
                        _ => {
                            row.error(
                                "integration_factor",
                                "VALUE_INVALID",
                                "Facteur fini strictement positif attendu",
                            );
                            None
                        }
                    },
                },
            }
        }
        "period_consumption" => {
            let previous = retained.and_then(|m| match &m.kind {
                MeterKind::PeriodConsumption {
                    context_path,
                    period,
                    timezone,
                } => Some((context_path.as_str(), *period, timezone.as_str())),
                _ => None,
            });
            let old_period = previous.map(|p| match p.1 {
                crate::energy::kpi::CalculationPeriod::Daily => "daily",
                crate::energy::kpi::CalculationPeriod::Monthly => "monthly",
                crate::energy::kpi::CalculationPeriod::Yearly => "yearly",
            });
            let text = row.text("period", old_period, "monthly", false);
            let period = match text.as_str() {
                "daily" => crate::energy::kpi::CalculationPeriod::Daily,
                "monthly" => crate::energy::kpi::CalculationPeriod::Monthly,
                "yearly" => crate::energy::kpi::CalculationPeriod::Yearly,
                _ => {
                    row.error(
                        "period",
                        "VALUE_INVALID",
                        "Période attendue : daily, monthly, yearly",
                    );
                    crate::energy::kpi::CalculationPeriod::Monthly
                }
            };
            MeterKind::PeriodConsumption {
                context_path: row.text("context_path", previous.map(|p| p.0), "", true),
                period,
                timezone: row.text("timezone", previous.map(|p| p.2), "UTC", false),
            }
        }
        "estimated" => {
            let formula = retained.and_then(|m| match &m.kind {
                MeterKind::Estimated { formula } => Some(formula.as_str()),
                _ => None,
            });
            MeterKind::Estimated {
                formula: row.text("formula", formula, "", true),
            }
        }
        _ => {
            row.error(
                "kind",
                "VALUE_INVALID",
                "Type attendu : cumulative, power, period_consumption ou estimated",
            );
            MeterKind::Estimated {
                formula: String::new(),
            }
        }
    };
    for key in [
        "context_path",
        "unit_per_count",
        "formula",
        "input_unit",
        "integration_factor",
        "period",
        "timezone",
    ] {
        let applicable = match kind_name.as_str() {
            "cumulative" => matches!(key, "context_path" | "unit_per_count"),
            "power" => matches!(key, "context_path" | "input_unit" | "integration_factor"),
            "estimated" => key == "formula",
            "period_consumption" => matches!(key, "context_path" | "period" | "timezone"),
            _ => true,
        };
        if !applicable && values.get(key).is_some_and(|v| !v.is_empty()) {
            row.error(
                key,
                "FIELD_NOT_APPLICABLE",
                "Champ incompatible avec le type du compteur",
            );
        }
    }
    let source = match values.get("source").copied() {
        None => old.map(|m| m.source).unwrap_or_default(),
        Some("") if old.is_none() => MeterSource::Context,
        Some("context") => MeterSource::Context,
        Some("questdb") => MeterSource::Questdb,
        _ => {
            row.error(
                "source",
                "VALUE_INVALID",
                "Source attendue : context ou questdb",
            );
            MeterSource::Context
        }
    };
    let enabled = match values.get("enabled").map(|v| v.to_ascii_lowercase()) {
        None => old.map(|m| m.enabled).unwrap_or(true),
        Some(v) if v.is_empty() && old.is_none() => true,
        Some(v) if v == "true" || v == "1" => true,
        Some(v) if v == "false" || v == "0" => false,
        _ => {
            row.error(
                "enabled",
                "VALUE_INVALID",
                "Booléen attendu : true, false, 1 ou 0",
            );
            true
        }
    };
    let sampling_interval_ms = match values.get("sampling_interval_ms").copied() {
        None => old.map(|m| m.sampling_interval_ms).unwrap_or(60000),
        Some("") if old.is_none() => 60000,
        Some(v) if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) => match v.parse::<u64>()
        {
            Ok(n) if n >= 1000 => n,
            _ => {
                row.error(
                    "sampling_interval_ms",
                    "VALUE_INVALID",
                    "Entier ≥ 1000 dans la plage u64 attendu",
                );
                60000
            }
        },
        _ => {
            row.error(
                "sampling_interval_ms",
                "VALUE_INVALID",
                "Entier ≥ 1000 attendu",
            );
            60000
        }
    };
    let mut alert_rules = match values
        .get("alert_rules_json")
        .copied()
        .filter(|s| !s.is_empty())
    {
        None => old.map(|m| m.alert_rules.clone()).unwrap_or_default(),
        Some(raw) => match parse_alerts(raw) {
            Ok(rules) => rules,
            Err(message) => {
                row.error("alert_rules_json", "ALERT_JSON_INVALID", message);
                Vec::new()
            }
        },
    };
    for (i, rule) in alert_rules.iter_mut().enumerate() {
        if rule.id.trim().is_empty() {
            rule.id = generated_id(seed, &format!("{id}:rule:{i}"));
        }
    }
    if row.diagnostics[start..].iter().any(|d| d.level == "error") {
        return None;
    }
    Some(EnergyMeter {
        id: id.into(),
        name,
        description,
        unit,
        parent_meter_id,
        location_id,
        usage_ids,
        kind,
        source,
        enabled,
        sampling_interval_ms,
        alert_rules,
    })
}

fn parse_alerts(raw: &str) -> Result<Vec<EnergyAlertRule>, String> {
    let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| e.to_string())?;
    let rules = value.as_array().ok_or("Un tableau JSON est attendu")?;
    const KEYS: &[&str] = &[
        "id",
        "name",
        "metric",
        "threshold",
        "window_ms",
        "for_ms",
        "cooldown_ms",
        "enabled",
        "comparison",
        "period",
        "recovery_threshold",
    ];
    for rule in rules {
        let object = rule.as_object().ok_or("Chaque règle doit être un objet")?;
        if let Some(key) = object.keys().find(|key| !KEYS.contains(&key.as_str())) {
            return Err(format!("Champ de règle inconnu : {key}"));
        }
        if let Some(period) = object.get("period") {
            let period = period.as_object().ok_or("period doit être un objet")?;
            let allowed: &[&str] = match period.get("kind").and_then(|v| v.as_str()) {
                Some("rolling") => &["kind"],
                Some("calendar_day") => &["kind", "timezone", "check_after_ms"],
                _ => return Err("Type de période inconnu ou absent".into()),
            };
            if let Some(key) = period.keys().find(|key| !allowed.contains(&key.as_str())) {
                return Err(format!("Champ de période inconnu : {key}"));
            }
        }
    }
    serde_json::from_value(value).map_err(|e| e.to_string())
}
