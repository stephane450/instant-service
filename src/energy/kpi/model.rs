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
//! Contrats JSON des definitions KPI, sources, agregations et resultats.
//! Les erreurs et la couverture des sources accompagnent les valeurs calculees.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
/// Définitions persistées du projet ; les listes absentes sont vides par défaut.
pub struct KpiConfig {
    #[serde(default)]
    pub categories: Vec<KpiCategory>,
    #[serde(default)]
    pub indicators: Vec<KpiDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Regroupement d'affichage, sans effet sur le calcul des indicateurs.
pub struct KpiCategory {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Formule et entrées nommées d'un indicateur, avec son calendrier et son objectif.
/// L'unité est déclarative : le moteur n'effectue pas d'analyse dimensionnelle.
pub struct KpiDefinition {
    pub id: String,
    pub name: String,
    pub unit: String,
    #[serde(default)]
    pub category_id: Option<String>,
    #[serde(default)]
    pub calculation_period: CalculationPeriod,
    #[serde(default = "default_timezone")]
    pub timezone: String,
    pub formula: String,
    pub inputs: Vec<KpiInput>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objective: Option<KpiObjective>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
/// Cible fixe ou évolution de la valeur calculée sur la période civile N-1.
pub enum KpiObjective {
    Fixed {
        #[serde(deserialize_with = "deserialize_number")]
        value: f64,
        direction: ObjectiveDirection,
    },
    PreviousYear {
        #[serde(deserialize_with = "deserialize_number")]
        change_percent: f64,
        direction: ObjectiveDirection,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Sens de réussite ; l'égalité à la cible satisfait les deux directions.
pub enum ObjectiveDirection {
    AtMost,
    AtLeast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
/// Verdict de comparaison, distinct de la disponibilité de la mesure seule.
pub enum ObjectiveStatus {
    Met,
    Missed,
    Partial,
    Unavailable,
    IncompatiblePeriod,
}

#[derive(Debug, Clone, Serialize)]
/// Cible, référence et écarts ; une valeur absente n'est jamais assimilée à zéro.
pub struct ObjectiveComparison {
    pub target: Option<f64>,
    pub reference: Option<f64>,
    pub deviation: Option<f64>,
    pub deviation_percent: Option<f64>,
    pub status: ObjectiveStatus,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Granularité civile des tendances dans le fuseau de la définition (UTC par défaut).
pub enum CalculationPeriod {
    #[default]
    Daily,
    Monthly,
    Yearly,
}

fn default_timezone() -> String {
    "UTC".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Variable de formule ; les champs de source sont aplatis dans le même objet JSON.
pub struct KpiInput {
    pub name: String,
    #[serde(flatten)]
    pub source: KpiSource,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
/// Origine d'une entrée : constante, historique brut, consommation de compteur
/// ou résultat d'un autre KPI calculé sur la même fenêtre.
pub enum KpiSource {
    Constant {
        #[serde(deserialize_with = "deserialize_number")]
        value: f64,
    },
    Context {
        path: String,
        aggregation: Aggregation,
        #[serde(default)]
        sample_formula: Option<String>,
        #[serde(default = "default_factor", deserialize_with = "deserialize_number")]
        factor: f64,
    },
    Meter {
        meter_id: String,
    },
    Kpi {
        kpi_id: String,
    },
}

fn default_factor() -> f64 {
    1.0
}

fn deserialize_number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f64, D::Error> {
    serde_json::Number::deserialize(deserializer)?
        .as_f64()
        .filter(|value| value.is_finite())
        .ok_or_else(|| serde::de::Error::custom("Nombre non fini ou hors plage"))
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
/// Opération sur les relevés, après transformation de chaque valeur.
/// `Mean` pondère par le temps, `Sum` additionne sans pondération et `IntegralHours`
/// intègre en heures. `Delta` est dernier moins premier, sans correction de baisse.
pub enum Aggregation {
    Last,
    Delta,
    Sum,
    Mean,
    Min,
    Max,
    IntegralHours,
}

#[derive(Debug, Serialize)]
/// Résultat individuel ; une erreur laisse `value` absent sans bloquer les autres KPI.
pub struct KpiResult {
    pub id: String,
    pub value: Option<f64>,
    pub error: Option<String>,
    pub warnings: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub objective: Option<ObjectiveComparison>,
}

/// Entrées préagrégées indexées par (identifiant KPI, nom de variable), erreurs incluses.
pub type ResolvedInputs = HashMap<(String, String), Result<f64, String>>;

#[derive(Debug, Serialize)]
/// Nombre de relevés lus et dates extrêmes en millisecondes UTC, ou erreur de lecture.
/// Cette couverture ne garantit pas l'absence de lacunes entre les relevés.
pub struct SourceCoverage {
    pub path: String,
    pub samples: usize,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
/// Réponse globale : plage demandée en millisecondes UTC, résultats et couverture.
pub struct KpiEvaluation {
    pub from: i64,
    pub to: i64,
    pub results: Vec<KpiResult>,
    pub coverage: Vec<SourceCoverage>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_definitions_default_to_daily_utc() {
        let definition: KpiDefinition = serde_json::from_str(
            r#"{"id":"legacy","name":"Legacy","unit":"kWh","formula":"1","inputs":[]}"#,
        )
        .unwrap();
        assert_eq!(definition.calculation_period, CalculationPeriod::Daily);
        assert_eq!(definition.timezone, "UTC");
        let mut config = KpiConfig {
            categories: vec![],
            indicators: vec![definition],
        };
        assert!(config.validate().is_ok());
        config.indicators[0].timezone = "invalid".into();
        assert!(config.validate().is_err());
    }

    #[test]
    fn flattened_sources_accept_decimal_constants_and_factors() {
        let constant: KpiInput =
            serde_json::from_str(r#"{"name":"tarif","type":"constant","value":0.3}"#).unwrap();
        assert!(matches!(constant.source, KpiSource::Constant { value } if value == 0.3));
        let context: KpiInput = serde_json::from_str(r#"{"name":"dju","type":"context","path":"temperature","aggregation":"integral_hours","factor":0.041666666666666664}"#).unwrap();
        assert!(
            matches!(context.source, KpiSource::Context { factor, .. } if factor == 1.0 / 24.0)
        );
        let serialized = serde_json::to_string(&context).unwrap();
        let roundtrip: KpiInput = serde_json::from_str(&serialized).unwrap();
        assert!(
            matches!(roundtrip.source, KpiSource::Context { factor, .. } if factor == 1.0 / 24.0)
        );
    }
}
