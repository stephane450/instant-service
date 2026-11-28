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
//! Section système intégrée, alimentée automatiquement par les connexions d’acquisition.
//! Les chemins de liaison commencent par `communications`, sans préfixe de section,
//! comme les chemins des instances utilisateur. Les champs sont en lecture seule.
mod connections;
mod schema;
#[cfg(test)]
mod tests;

pub use connections::{load_configured, path_key, preserve, remove, upsert};
pub use schema::{
    install, is_managed_type, is_reserved_name, COMMUNICATION_TYPE, READ_ONLY, ROOT_TYPE,
};
