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
//! Modèles de requête et de réponse de l’explorateur, indépendants du transport HTTP.
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, Deserialize)]
pub struct BrowseQuery {
    /// Tableau JSON de segments ; les clés de map sont préfixées s: ou i: pour éviter les collisions.
    pub path: Option<String>,
    pub q: Option<String>,
    /// Regles de lecture des valeurs : [(chemin, selectionne)]. Absence : compatibilite API.
    pub value_selection: Option<String>,
    #[serde(default)]
    pub offset: usize,
}
#[derive(Serialize)]
/// Champ ou objet sérialisable, sans exposer de valeur runtime mutable.
pub struct Node {
    pub name: String,
    pub path: Vec<String>,
    pub field_type: String,
    pub value: Option<serde_json::Value>,
    /// Indication de présentation ; la valeur JSON brute conserve son type natif.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value_format: Option<&'static str>,
    pub expandable: bool,
    pub error: Option<String>,
}
#[derive(Serialize)]
/// Page de résultats et métadonnées de la lecture ponctuelle.
pub struct BrowseResponse {
    /// Chemin canonique de la branche, après résolution éventuelle d’un alias global.
    pub path: Vec<String>,
    /// Alias globaux vers leurs racines canoniques, transmis seulement à la racine.
    pub aliases: std::collections::HashMap<String, Vec<String>>,
    pub nodes: Vec<Node>,
    pub total: usize,
    pub limited: bool,
    pub read_at: String,
}
