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
//! Implémentations concrètes de protocoles. Ajouter un protocole = un nouveau
//! sous-module ici + un enregistrement dans le `DriverRegistry` (voir main.rs),
//! sans toucher au noyau générique (`crate::acquisition::{model,driver,manager}`).

pub mod bacnet;
pub mod modbus;
pub mod opcua;
