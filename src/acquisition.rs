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
//! Noyau générique d'acquisition terrain multi-protocole (Modbus, BACnet, ...).
//! le seul couplage entre ce noyau et un protocole est l'adresse textuelle d'un
//! [`model::MappingEntry`] (grammaire propre à chaque driver). Tout le reste (trames,
//! codes fonction, COV, cadence de poll...) est interne à chaque implémentation de
//! [`driver::FieldDriver`], jamais modélisé ici.

pub mod assistance;
pub(crate) mod assistance_service;
pub(crate) mod changes;
pub(crate) mod service;
pub(crate) mod validation;
pub mod config;
pub mod driver;
pub mod drivers;
pub mod manager;
pub mod model;
pub mod registry;
pub mod runtime;

pub use manager::AcquisitionManager;
pub use model::{ConnectionConfig, IoType, MappingEntry};
pub use registry::DriverRegistry;
