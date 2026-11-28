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
//! Explorateur du contexte en lecture seule, réutilisable indépendamment de REST.
mod browser;
mod models;
mod native;
mod roots;
mod runtime;

/// Budget commun de lecture d’une branche ou de recherche dans un graphe cyclique.
const MAX_SCAN: usize = 10_000;

pub use browser::{browse, read_path};
pub use models::{BrowseQuery, BrowseResponse, Node};

/// Erreurs métier traduites en statut HTTP uniquement par l’adaptateur REST.
#[derive(Debug)]
pub enum BrowseError {
    InvalidPath,
    QueryTooLong,
    Busy,
    NotFound,
}
