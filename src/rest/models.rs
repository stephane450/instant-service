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
//! Structures de données pour les requêtes et réponses REST

use serde::{Deserialize, Serialize};

// ============================================================================
// Requêtes et réponses pour les appels de fonctions
// ============================================================================

#[derive(Deserialize)]
pub struct FunctionCallRequest {
    pub function: String,
    pub args: Vec<serde_json::Value>,
}

#[derive(Serialize)]
pub struct FunctionCallResponse {
    pub success: bool,
    pub result: Option<String>,
    pub error: Option<String>,
}

// ============================================================================
// Requêtes et réponses pour l'exécution de code
// ============================================================================

#[derive(Deserialize)]
pub struct ExecuteCodeRequest {
    pub code: String,
    #[serde(default)]
    pub allow_redefinitions: bool,
    /// Nom (kind, name) de l'élément actuellement chargé dans l'éditeur avant modification,
    /// transmis tel quel par le front-end (aucune analyse côté client) — voir
    /// docs/internals/hot-reload-impact.md. Permet de détecter les renommages/suppressions.
    #[serde(default)]
    pub original_kind: Option<String>,
    #[serde(default)]
    pub original_name: Option<String>,
}

#[derive(Serialize)]
pub struct ExecuteCodeResponse {
    pub success: bool,
    pub output: Option<String>,
    pub error: Option<String>,
    pub execution_time_ms: Option<f64>,
    pub redefinitions: Option<RedefinitionInfo>,
}

#[derive(Serialize)]
pub struct PreviewResponse {
    pub success: bool,
    pub redefinitions: Option<RedefinitionInfo>,
    /// Symboles modifiés référencés ailleurs dans le projet (à valider avant rechargement)
    pub impact: Option<Vec<crate::xref::ImpactEntry>>,
    pub error: Option<String>,
}

#[derive(Serialize)]
pub struct RedefinitionInfo {
    pub functions: Vec<RedefinitionItem>,
    pub templates: Vec<RedefinitionItem>,
    pub global_sections: Vec<RedefinitionItem>,
}

#[derive(Serialize)]
pub struct RedefinitionItem {
    pub name: String,
    pub exists: bool,
}

// ============================================================================
// Requêtes et réponses pour le code source
// ============================================================================

#[derive(Deserialize)]
pub struct SourceCodeRequest {
    pub kind: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct SourceCodeResponse {
    pub success: bool,
    pub code: Option<String>,
    pub error: Option<String>,
}

// ============================================================================
// Requêtes et réponses pour l'historique des versions
// ============================================================================

#[derive(Deserialize)]
pub struct HistoryRequest {
    pub kind: String,
    pub name: String,
}

#[derive(Serialize)]
pub struct HistoryVersionItem {
    pub version: u64,
    pub timestamp: String,
    pub comment: Option<String>,
}

#[derive(Serialize)]
pub struct HistoryResponse {
    pub versions: Vec<HistoryVersionItem>,
}

#[derive(Deserialize)]
pub struct HistorySourceRequest {
    pub kind: String,
    pub name: String,
    pub version: u64,
}

/// Création explicite d'une nouvelle version archivée (commit volontaire, voir
/// docs/internals/versioning.md) : capture l'état actuellement chargé dans le contexte,
/// jamais déclenchée automatiquement par un hot reload.
#[derive(Deserialize)]
pub struct CommitVersionRequest {
    pub kind: String, // "template" | "function" | "global"
    pub name: String,
    #[serde(default)]
    pub comment: Option<String>,
}

#[derive(Serialize)]
pub struct CommitVersionResponse {
    pub success: bool,
    pub version: Option<HistoryVersionItem>,
    pub error: Option<String>,
}

// ============================================================================
// Requêtes et réponses pour la recherche de références (voir docs/internals/find-references.md)
// ============================================================================

#[derive(Deserialize)]
pub struct ReferencesRequest {
    pub kind: String, // "template" | "function" | "instance"
    pub name: String,
    #[serde(default)]
    pub section: Option<String>, // requis si kind = "instance"
}

#[derive(Serialize)]
pub struct ReferencesResponse {
    pub success: bool,
    pub references: Vec<crate::xref::Reference>,
    pub error: Option<String>,
}

// ============================================================================
// Structures pour les schedulers
// ============================================================================

#[derive(Serialize)]
pub struct SchedulerInfo {
    pub name: String,
    pub description: Option<String>,
    pub bacnet_linked: bool,
    pub bacnet_schedule_mismatch: Option<bool>,
}

#[derive(Deserialize)]
pub struct SchedulerMethodRequest {
    pub args: Vec<serde_json::Value>,
    #[serde(default)]
    pub persist: bool,
}

#[derive(Serialize)]
pub struct SchedulerMethodResponse {
    pub success: bool,
    pub result: Option<String>,
    pub error: Option<String>,
}

// ============================================================================
// Structures pour les holidays
// ============================================================================

#[derive(Serialize)]
pub struct HolidaysResponse {
    pub success: bool,
    pub has_holidays: bool,
    pub entries: Option<Vec<crate::statescheduler::holidays::HolidayEntry>>,
    pub error: Option<String>,
}

#[derive(Deserialize)]
pub struct HolidaysSaveRequest {
    pub entries: Vec<crate::statescheduler::holidays::HolidayEntry>,
}
