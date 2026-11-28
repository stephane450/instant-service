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

//! Adapte les demandes d’assistance Acquisition au contrat HTTP.
use super::*;
use crate::acquisition::{
    assistance::{AssistanceRequest, AssistanceResult},
    assistance_service,
};

pub async fn prepare_assistance_handler(
    auth: AuthUser,
    State(manager): State<Arc<AcquisitionManager>>,
    Path(id): Path<String>,
    Json(payload): Json<AssistanceRequest>,
) -> Result<Json<AssistanceResult>, (StatusCode, String)> {
    auth.require_builtin("acquisition.edit_mappings")?;
    let connection = assistance_service::configured_connection(&id).map_err(service_error)?;
    assistance_service::run(&manager, connection, payload)
        .await
        .map(Json)
        .map_err(service_error)
}
