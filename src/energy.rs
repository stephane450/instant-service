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
//! Module Energy Manager : suivi des consommations par usage énergétique
//! et par localisation (site/bâtiment/zone, hiérarchie configurable par projet).
//!
//! `config` charge les fichiers du projet dans les types de `model`.
//! `csv` prépare, valide et exporte les configurations tabulaires de compteurs.
//! `historian_bridge` provisionne les mesures périodiques des compteurs ; les lecteurs
//! KPI et alertes récupèrent ensuite les séries dans Historian.
//! `calc` effectue les calculs de consommation sans entrées-sorties ; `kpi` construit
//! les indicateurs et leurs tendances, tandis que `alerts` gère les épisodes durables.
//! `alerting` orchestre leur évaluation périodique.
//!
//! Les échantillons Historian utilisent des microsecondes ; les bornes d'API et
//! les observations d'alerte utilisent des millisecondes. Les conversions se font
//! dans les couches qui préparent les séries pour les calculateurs.

pub mod alerting;
pub mod alerts;
pub mod calc;
pub mod config;
pub(crate) mod consumption;
pub mod csv;
pub mod dashboards;
pub mod historian_bridge;
pub mod kpi;
pub mod model;
pub mod readings;
pub mod units;
pub(crate) mod trend;

pub use model::{EnergyMeter, EnergyUsage, LocationNode, MeterKind};
