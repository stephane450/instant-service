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
//! Alertes Energy : calculs purs, cycle de vie et registre SQLite durable.
//! L'evaluateur produit des observations ; le service publie leur effet apres commit.

pub mod engine;
pub mod evaluation;
pub mod index;
pub mod model;
pub mod periods;
pub mod rules;
pub mod service;
pub mod store;
pub mod windows;

#[cfg(test)]
mod tests;
