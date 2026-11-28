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
//! Modèle de données du module Energy Manager.

use serde::{Deserialize, Serialize};

/// Nœud d'une hiérarchie de localisation (Organisation > Site > Bâtiment > Zone, ou toute
/// autre arborescence choisie par le projet). `node_type` est un libellé libre (pas un enum),
/// pour que chaque déploiement nomme ses niveaux comme il veut. Plusieurs racines
/// (`parent_id` = `None`) sont possibles : un même projet peut gérer plusieurs sites ou
/// organisations indépendants.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocationNode {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub parent_id: Option<String>,
    pub node_type: String,
}

/// Catégorie d'usage énergétique (ex: Chauffage, ECS, Éclairage, Prises, Climatisation,
/// Auxiliaires/Ventilation, Autres), configurable par le projet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyUsage {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
}

/// Mode de mesure d'un `EnergyMeter`. En source Context, `context_path` pointe vers un chemin du
/// contexte (Modbus, OPC UA, impulsions TOR, peu importe) : le module Energy ne connaît
/// aucun protocole, exactement comme le reste de l'architecture.
/// En source Questdb, ce même champ désigne uniquement le chemin de la série Historian.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MeterKind {
    /// Quantité consommée sur une période civile, horodatée à son début local.
    /// Alimentée par import ou une série externe, sans collecte périodique.
    PeriodConsumption {
        context_path: String,
        period: crate::energy::kpi::CalculationPeriod,
        timezone: String,
    },
    /// Index croissant (compteur kWh/m³ natif, ou impulsions pondérées par `unit_per_count`).
    Cumulative {
        context_path: String,
        unit_per_count: f64,
    },
    /// Puissance ou débit : intégration trapézoïdale, convertie vers `EnergyMeter.unit`.
    Power {
        context_path: String,
        input_unit: String,
        /// Remplace le facteur proposé, par heure intégrée. None utilise le catalogue.
        integration_factor: Option<f64>,
    },
    /// Pas de mesure directe : estimation par formule (autorisé par RT2012 pour un usage
    /// sans compteur dédié). Représentable dans la configuration, mais non pris en charge
    /// par les calculateurs de sources KPI et de fenêtres d'alerte.
    Estimated { formula: String },
}

/// Grandeur surveillée par une règle d'alerte attachée à un compteur.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum EnergyAlertMetric {
    /// Consommation du compteur rapportée à une heure.
    ConsumptionRate,
    /// Consommation du compteur moins celle de ses sous-compteurs directs, rapportée à une heure.
    UnaccountedRate,
    Consumption,
    IndexDecrease,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertComparison {
    #[default]
    Above,
    Below,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertPeriod {
    #[default]
    Rolling,
    CalendarDay {
        timezone: String,
        check_after_ms: u64,
    },
}

/// Règle de déclenchement évaluée sur une période ou sur les index successifs.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyAlertRule {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub metric: EnergyAlertMetric,
    /// Seuil en unité du compteur, ou par heure pour une métrique de débit.
    pub threshold: f64,
    /// Durée de la fenêtre glissante, en millisecondes ; ignorée en journée civile.
    pub window_ms: u64,
    /// Condition continue requise avant déclenchement, en millisecondes.
    #[serde(default)]
    pub for_ms: u64,
    /// Délai minimal avant un nouveau déclenchement après réarmement.
    #[serde(default)]
    pub cooldown_ms: u64,
    #[serde(default = "default_alert_rule_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub comparison: AlertComparison,
    #[serde(default)]
    pub period: AlertPeriod,
    #[serde(default)]
    pub recovery_threshold: Option<f64>,
}

fn default_alert_rule_enabled() -> bool {
    true
}

/// Point de mesure d'énergie, rattaché à une catégorie d'usage et (optionnellement) à un
/// nœud de localisation. `parent_meter_id` permet un sous-comptage hiérarchique (la conso
/// d'un compteur parent peut être recoupée avec la somme de ses enfants).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnergyMeter {
    pub id: String,
    pub name: String,
    /// Description libre facultative.
    #[serde(default)]
    pub description: String,
    /// Unité du résultat (kWh, m³, Nm³, L, kg...), distincte de l'unité mesurée d'un débit.
    /// Texte libre pour couvrir tous les fluides
    /// (élec, gaz, eau, air comprimé, réseau de chaleur/froid...), pas seulement l'énergie.
    pub unit: String,
    #[serde(
        default,
        alias = "usage_id",
        deserialize_with = "deserialize_usage_ids"
    )]
    pub usage_ids: Vec<String>,
    #[serde(default)]
    pub location_id: Option<String>,
    #[serde(default)]
    pub parent_meter_id: Option<String>,
    pub kind: MeterKind,
    /// Context collecte localement ; Questdb lit une série alimentée ailleurs.
    /// Dans les deux cas, `kind.context_path` identifie la série au format Historian.
    /// Absent des anciennes configurations : conserve la collecte locale.
    #[serde(default)]
    pub source: MeterSource,
    #[serde(default = "default_meter_enabled")]
    pub enabled: bool,
    /// Cadence de collecte locale ou cadence attendue de la source externe (ms).
    /// Sert aux fenêtres d'alerte sans déclencher de collecte en mode Questdb.
    #[serde(default = "default_sampling_interval_ms")]
    pub sampling_interval_ms: u64,
    #[serde(default)]
    pub alert_rules: Vec<EnergyAlertRule>,
}

/// Origine des données, indépendante du mode de mesure (index ou puissance).
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MeterSource {
    #[default]
    Context,
    Questdb,
}

fn deserialize_usage_ids<'de, D>(deserializer: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum UsageIds {
        Many(Vec<String>),
        One(String),
    }

    Ok(match UsageIds::deserialize(deserializer)? {
        UsageIds::Many(ids) => ids,
        UsageIds::One(id) => vec![id],
    })
}

fn default_meter_enabled() -> bool {
    true
}

fn default_sampling_interval_ms() -> u64 {
    60_000
}

#[cfg(test)]
mod tests {
    use super::{AlertComparison, AlertPeriod, EnergyAlertRule, EnergyMeter};

    #[test]
    fn legacy_alert_rules_keep_their_original_semantics() {
        let rule: EnergyAlertRule = serde_json::from_str(
            r#"{"name":"Limit","metric":"consumption_rate","threshold":10,"window_ms":60000}"#,
        )
        .unwrap();
        assert_eq!(rule.comparison, AlertComparison::Above);
        assert_eq!(rule.period, AlertPeriod::Rolling);
        assert_eq!(rule.recovery_threshold, None);
    }

    #[test]
    fn meter_deserializes_legacy_and_multiple_usage_ids() {
        let legacy = r#"{"id":"m1","name":"Compteur","unit":"kWh","usage_id":"u1","kind":{"Estimated":{"formula":"0"}}}"#;
        let multiple = r#"{"id":"m1","name":"Compteur","unit":"kWh","usage_ids":["u1","u2"],"kind":{"Estimated":{"formula":"0"}}}"#;

        let legacy_meter = serde_json::from_str::<EnergyMeter>(legacy).unwrap();
        assert_eq!(legacy_meter.usage_ids, vec!["u1"]);
        assert!(legacy_meter.alert_rules.is_empty());
        assert_eq!(
            serde_json::from_str::<EnergyMeter>(multiple)
                .unwrap()
                .usage_ids,
            vec!["u1", "u2"]
        );
    }
}
