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
//! Contrats des dashboards V1 et validation structurelle sans entrée-sortie.

use super::period;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Period {
    pub mode: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    pub location_ids: Vec<String>,
    pub usage_ids: Vec<String>,
    pub meter_ids: Vec<String>,
    pub descendants: bool,
    pub include_disabled: bool,
    pub period: Period,
    pub timezone: String,
    pub comparison: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            location_ids: vec![],
            usage_ids: vec![],
            meter_ids: vec![],
            descendants: true,
            include_disabled: false,
            period: Period {
                mode: "month".into(),
                ..Default::default()
            },
            timezone: "UTC".into(),
            comparison: "none".into(),
        }
    }
}

/// `None` hérite du dashboard ; `Some([])` signifie tous les éléments autorisés.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Overrides {
    pub location_ids: Option<Vec<String>>,
    pub usage_ids: Option<Vec<String>>,
    pub meter_ids: Option<Vec<String>>,
    pub descendants: Option<bool>,
    pub include_disabled: Option<bool>,
    pub period: Option<Period>,
    pub timezone: Option<String>,
    pub comparison: Option<String>,
}

impl Settings {
    pub fn resolve(&self, local: &Overrides) -> Self {
        Self {
            location_ids: local
                .location_ids
                .clone()
                .unwrap_or_else(|| self.location_ids.clone()),
            usage_ids: local
                .usage_ids
                .clone()
                .unwrap_or_else(|| self.usage_ids.clone()),
            meter_ids: local
                .meter_ids
                .clone()
                .unwrap_or_else(|| self.meter_ids.clone()),
            descendants: local.descendants.unwrap_or(self.descendants),
            include_disabled: local.include_disabled.unwrap_or(self.include_disabled),
            period: local.period.clone().unwrap_or_else(|| self.period.clone()),
            timezone: local
                .timezone
                .clone()
                .unwrap_or_else(|| self.timezone.clone()),
            comparison: local
                .comparison
                .clone()
                .unwrap_or_else(|| self.comparison.clone()),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        for ids in [&self.location_ids, &self.usage_ids, &self.meter_ids] {
            if ids.len() > 500 || ids.iter().any(|id| id.is_empty() || id.len() > 200) {
                return Err("Sélection trop grande ou identifiant invalide".into());
            }
        }
        if !["none", "previous", "year"].contains(&self.comparison.as_str()) {
            return Err("Comparaison inconnue".into());
        }
        period::bounds(
            &self.period,
            &self.timezone,
            chrono::Utc::now().timestamp_millis(),
        )?;
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layout {
    pub x: u8,
    pub y: u16,
    pub w: u8,
    pub h: u8,
}

/// Présentation facultative des parts circulaires ; les anciennes définitions
/// conservent l'affichage sans pourcentages explicites.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PercentageDisplay {
    #[default]
    None,
    Legend,
    Chart,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Widget {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub source: String,
    #[serde(default)]
    pub kpi_ids: Vec<String>,
    pub grouping: String,
    #[serde(default)]
    pub location_depth: u8,
    pub calculation_period: super::super::kpi::CalculationPeriod,
    pub decimals: u8,
    pub legend: bool,
    #[serde(default = "default_autoscale")]
    pub autoscale: bool,
    #[serde(default)]
    pub percentages: PercentageDisplay,
    pub layout: Layout,
    #[serde(default)]
    pub overrides: Overrides,
}

fn default_autoscale() -> bool {
    true
}

impl Widget {
    pub fn validate(&self, defaults: &Settings) -> Result<(), String> {
        if self
            .kpi_ids
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len()
            != self.kpi_ids.len()
        {
            return Err("Sélection KPI dupliquée".into());
        }
        if self.id.is_empty()
            || self.id.len() > 100
            || self.title.trim().is_empty()
            || self.title.chars().count() > 80
            || self.decimals > 4
            || self.location_depth > 20
        {
            return Err("Identifiant, titre ou présentation du widget invalide".into());
        }
        if !["card", "line", "bar", "donut", "pie", "table", "usage_tree"]
            .contains(&self.kind.as_str())
            || !["meters", "kpi"].contains(&self.source.as_str())
            || !["meter", "location", "usage", "time"].contains(&self.grouping.as_str())
        {
            return Err("Type de widget, source ou regroupement inconnu".into());
        }
        if self.source == "kpi"
            && (!matches!(self.kind.as_str(), "card" | "line" | "table")
                || self.kpi_ids.is_empty()
                || self.kpi_ids.len() > 128
                || self
                    .kpi_ids
                    .iter()
                    .any(|id| id.is_empty() || id.len() > 200))
        {
            return Err("Sélection KPI incompatible avec la visualisation".into());
        }
        if self.source == "kpi" && self.kind == "card" && self.kpi_ids.len() != 1 {
            return Err("Une carte affiche un seul KPI".into());
        }
        let layout = &self.layout;
        if layout.w < 3
            || layout.h < 2
            || layout.h > 12
            || layout.w > 12
            || layout.x as u16 + layout.w as u16 > 12
            || layout.y > 1000
        {
            return Err("Disposition hors grille".into());
        }
        let settings = defaults.resolve(&self.overrides);
        if self.kind == "usage_tree"
            && (self.source != "meters"
                || settings.location_ids.len() > 1
                || settings.usage_ids.len() > 1
                || !settings.meter_ids.is_empty()
                || settings.include_disabled
                || !settings.descendants
                || settings.comparison != "none")
        {
            return Err("Consommations par usage : une localisation et un usage maximum, sans sélection de compteurs, avec descendants et sans comparaison".into());
        }
        settings.validate()?;
        if matches!(self.kind.as_str(), "donut" | "pie") && settings.comparison != "none" {
            return Err("La répartition circulaire ne propose pas de comparaison".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Definition {
    #[serde(default)]
    pub public: bool,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub settings: Settings,
    pub widgets: Vec<Widget>,
}

impl Definition {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty()
            || self.name.chars().count() > 80
            || self.description.chars().count() > 500
            || self.widgets.len() > 20
        {
            return Err("Nom, description ou nombre de widgets invalide (20 maximum)".into());
        }
        self.settings.validate()?;
        let mut ids = std::collections::HashSet::new();
        for (i, widget) in self.widgets.iter().enumerate() {
            widget.validate(&self.settings)?;
            if !ids.insert(&widget.id) {
                return Err("Identifiant de widget dupliqué".into());
            }
            for previous in &self.widgets[..i] {
                let (a, b) = (&widget.layout, &previous.layout);
                if a.x < b.x + b.w
                    && b.x < a.x + a.w
                    && a.y < b.y + b.h as u16
                    && b.y < a.y + a.h as u16
                {
                    return Err("Les widgets ne doivent pas se chevaucher".into());
                }
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Dashboard {
    pub id: String,
    pub revision: u64,
    pub updated_at: i64,
    #[serde(flatten)]
    pub definition: Definition,
}

#[cfg(test)]
mod tests {
    use super::*;
    fn widget() -> Widget {
        serde_json::from_value(
            serde_json::json!({"id":"w","title":"Total","kind":"card","source":"meters",
            "grouping":"meter","calculation_period":"daily","decimals":2,"legend":true,
            "layout":{"x":0,"y":0,"w":6,"h":4}}),
        )
        .unwrap()
    }

    #[test]
    fn autoscale_defaults_on_and_preserves_explicit_opt_out() {
        let mut w = widget();
        assert!(w.autoscale);
        w.autoscale = false;
        let json = serde_json::to_value(w).unwrap();
        assert!(!serde_json::from_value::<Widget>(json).unwrap().autoscale);
    }

    #[test]
    fn usage_tree_requires_supported_scope_without_double_counting_options() {
        let mut w = widget();
        w.kind = "usage_tree".into();
        let mut settings = Settings::default();
        assert!(w.validate(&settings).is_ok());
        settings.meter_ids.push("parent".into());
        assert!(w.validate(&settings).is_err());
        settings.meter_ids.clear();
        settings.location_ids = vec!["site".into(), "child".into()];
        assert!(w.validate(&settings).is_err());
        settings.location_ids.truncate(1);
        assert!(w.validate(&settings).is_ok());
        settings.comparison = "previous".into();
        assert!(w.validate(&settings).is_err());
        settings.comparison = "none".into();
        w.source = "kpi".into();
        assert!(w.validate(&settings).is_err());
    }

    #[test]
    fn percentage_settings_roundtrip_and_legacy_default() {
        let mut w = widget();
        assert_eq!(w.percentages, PercentageDisplay::None);
        for mode in [
            PercentageDisplay::None,
            PercentageDisplay::Legend,
            PercentageDisplay::Chart,
            PercentageDisplay::Both,
        ] {
            w.percentages = mode;
            let json = serde_json::to_value(&w).unwrap();
            assert_eq!(
                serde_json::from_value::<Widget>(json).unwrap().percentages,
                mode
            );
        }
        let mut json = serde_json::to_value(&w).unwrap();
        json["percentages"] = serde_json::json!("unknown");
        assert!(serde_json::from_value::<Widget>(json).is_err());
    }
    #[test]
    fn definition_rejects_overlap_duplicate_ids_and_out_of_bounds() {
        let mut d = Definition {
            public: false,
            name: "A".into(),
            description: String::new(),
            settings: Settings::default(),
            widgets: vec![widget()],
        };
        assert!(d.validate().is_ok());
        let mut second = widget();
        second.id = "second".into();
        d.widgets.push(second);
        assert!(d.validate().is_err());
        d.widgets[1].layout.x = 6;
        assert!(d.validate().is_ok());
        d.widgets[1].id = "w".into();
        assert!(d.validate().is_err());
        d.widgets.pop();
        d.widgets[0].layout.w = 13;
        assert!(d.validate().is_err());
    }
    #[test]
    fn override_is_replacement_and_invalid_kpi_representations_are_rejected() {
        let defaults = Settings {
            meter_ids: vec!["general".into()],
            usage_ids: vec!["heat".into()],
            ..Default::default()
        };
        let resolved = defaults.resolve(&Overrides {
            meter_ids: Some(vec![]),
            ..Default::default()
        });
        assert!(resolved.meter_ids.is_empty());
        assert_eq!(resolved.usage_ids, vec!["heat"]);
        let mut w = widget();
        w.source = "kpi".into();
        w.kpi_ids = vec!["a".into()];
        assert!(w.validate(&defaults).is_ok());
        w.kind = "donut".into();
        assert!(w.validate(&defaults).is_err());
        w.source = "meters".into();
        w.overrides.comparison = Some("previous".into());
        assert!(w.validate(&defaults).is_err());
    }
}
