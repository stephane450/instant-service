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

//! Module Historian pour InstantService
//!
//! Ce module implémente un système d'historisation des données compatible avec QuestDB.
//! Il permet d'enregistrer l'évolution des valeurs d'attributs au fil du temps et de
//! les interroger pour générer des courbes et des rapports.
//!
//! # Architecture
//!
//! - `types`: Types de données (DataPoint, SubscriptionConfig, etc.)
//! - `writer`: Writer ILP (InfluxDB Line Protocol) pour écrire vers QuestDB
//! - `client`: Client PostgreSQL pour lire et modifier les données QuestDB
//! - `insert`, `update`: Construction des écritures et corrections conditionnelles
//! - `manager`: Gestionnaire principal (abonnements, détection changements)
//! - `config`: Configuration du module historian

pub mod archive;
pub mod client;
pub mod config;
pub mod insert;
pub mod manager;
pub mod types;
pub(crate) mod trend;
pub mod update;
pub mod writer;

pub use client::HistorianClient;
pub use config::HistorianConfig;
pub use manager::HistorianManager;
pub use types::*;
