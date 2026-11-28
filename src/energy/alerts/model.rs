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
//! Contrats du registre : episodes, transitions, checkpoints et projections publiques.
//! Les projections occupant excluent les identites, commentaires et parametres prives.

use serde::{Deserialize, Serialize};

use crate::energy::model::{EnergyAlertMetric, EnergyAlertRule};

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Episode conservant sa regle au declenchement et son acquittement independant.
pub struct AlertOccurrence {
    pub id: String,
    pub meter_id: String,
    pub meter_name: String,
    pub rule_id: String,
    pub rule_name: String,
    pub metric: EnergyAlertMetric,
    pub rule_snapshot: EnergyAlertRule,
    #[serde(alias = "current_rate")]
    pub current_value: f64,
    pub trigger_value: f64,
    pub threshold: f64,
    #[serde(alias = "unit_per_hour")]
    pub unit: String,
    pub active: bool,
    pub triggered_at_ms: i64,
    pub detected_at_ms: i64,
    pub updated_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
    pub resolution_reason: Option<String>,
    pub acknowledged_at_ms: Option<i64>,
    pub acknowledged_by: Option<String>,
    pub acknowledgement_comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// Entree du journal ; les timestamps sont des millisecondes UTC.
pub struct AlertTransition {
    pub occurrence_id: String,
    pub kind: String,
    pub timestamp_ms: i64,
    pub actor: Option<String>,
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
/// Projection sans identité ni commentaire d'acquittement. Les noms historiques
/// `current_rate` et `unit_per_hour` sont conservés même pour une métrique non horaire.
pub struct AlertSummary {
    pub id: String,
    pub meter_id: String,
    pub meter_name: String,
    pub rule_id: String,
    pub rule_name: String,
    pub metric: EnergyAlertMetric,
    pub current_rate: f64,
    pub trigger_value: f64,
    pub threshold: f64,
    pub unit_per_hour: String,
    pub active: bool,
    pub acknowledged: bool,
    pub triggered_at_ms: i64,
    pub updated_at_ms: i64,
    pub detected_at_ms: i64,
    pub resolved_at_ms: Option<i64>,
    pub resolution_reason: Option<String>,
}

impl From<AlertOccurrence> for AlertSummary {
    fn from(occurrence: AlertOccurrence) -> Self {
        Self {
            id: occurrence.id,
            meter_id: occurrence.meter_id,
            meter_name: occurrence.meter_name,
            rule_id: occurrence.rule_id,
            rule_name: occurrence.rule_name,
            metric: occurrence.metric,
            current_rate: occurrence.current_value,
            trigger_value: occurrence.trigger_value,
            threshold: occurrence.threshold,
            unit_per_hour: occurrence.unit,
            active: occurrence.active,
            acknowledged: occurrence.acknowledged_at_ms.is_some(),
            triggered_at_ms: occurrence.triggered_at_ms,
            updated_at_ms: occurrence.updated_at_ms,
            detected_at_ms: occurrence.detected_at_ms,
            resolved_at_ms: occurrence.resolved_at_ms,
            resolution_reason: occurrence.resolution_reason,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
/// État de reprise par compteur/règle ; le moteur désérialise le payload à l'ouverture.
pub struct EvaluationCheckpoint {
    pub meter_id: String,
    pub rule_id: String,
    pub state: serde_json::Value,
}

#[derive(Debug, Clone, Default, Deserialize)]
/// Critères cumulés ; bornes inclusives sur la date de déclenchement, en ms UTC.
/// `limit` et `offset` paginent la liste, sans modifier son comptage total.
pub struct AlertHistoryFilter {
    pub meter_id: Option<String>,
    pub active: Option<bool>,
    pub acknowledged: Option<bool>,
    pub from_ms: Option<i64>,
    pub to_ms: Option<i64>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
/// Diagnostic de l'évaluateur : activation, derniers cycles et règles sans données.
pub struct AlertHealth {
    pub evaluation_enabled: bool,
    pub last_evaluated_at_ms: Option<i64>,
    pub last_success_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub unavailable_rules: Vec<UnavailableRule>,
}

#[derive(Debug, Clone, Serialize)]
/// Identité d'une règle dont les données ne permettent pas l'évaluation.
pub struct UnavailableRule {
    pub meter_id: String,
    pub rule_id: String,
}

#[derive(Debug, Clone, Serialize)]
/// Diagnostic public sans détail d'erreur ni liste des identifiants de règles.
/// `available` reflète l'absence d'erreur du dernier cycle, pas celle de toute lacune.
pub struct PublicAlertHealth {
    pub evaluation_enabled: bool,
    pub available: bool,
    pub last_evaluated_at_ms: Option<i64>,
    pub unavailable_rule_count: usize,
}

impl From<AlertHealth> for PublicAlertHealth {
    fn from(health: AlertHealth) -> Self {
        Self {
            evaluation_enabled: health.evaluation_enabled,
            available: health.last_error.is_none(),
            last_evaluated_at_ms: health.last_evaluated_at_ms,
            unavailable_rule_count: health.unavailable_rules.len(),
        }
    }
}

#[derive(Debug, Serialize)]
/// Résumés d'épisodes et compteurs destinés à la consultation publique.
pub struct PublicAlertsResponse {
    pub events: Vec<AlertSummary>,
    pub health: PublicAlertHealth,
    pub total: i64,
    pub active_count: i64,
}
