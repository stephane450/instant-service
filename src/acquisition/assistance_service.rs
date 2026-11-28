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

//! Exécute les demandes d’assistance avec concurrence bornée et annulation.
use super::assistance::{AssistanceRequest, AssistanceResult};
use super::config::AcquisitionConnections;
use super::service::{ErrorKind, ServiceError};
use super::{AcquisitionManager, ConnectionConfig};
use tokio::sync::{watch, Semaphore};

// Limite les préparations encore réellement actives, pas seulement les requêtes
// HTTP en attente : une bibliothèque de protocole peut encore attendre une
// réponse réseau après expiration du délai HTTP.
static SLOTS: Semaphore = Semaphore::const_new(2);
// Signale l'arrêt lorsque le handler est abandonné ou retourne (dont le timeout).
// Le driver lit ce signal à ses points de contrôle ; aucun thread n'est tué.
struct CancelOnDrop(watch::Sender<bool>);
impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        let _ = self.0.send(true);
    }
}

pub(crate) fn configured_connection(id: &str) -> Result<ConnectionConfig, ServiceError> {
    let connections = AcquisitionConnections::load_or_default(&AcquisitionConnections::path());
    connections
        .connections
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| (ErrorKind::NotFound, "Connexion introuvable".into()))
}

pub(crate) async fn test_opcua(
    manager: &AcquisitionManager,
    id: &str,
    node: Option<&str>,
) -> Result<AssistanceResult, ServiceError> {
    if id.trim().is_empty() || id.len() > 200 {
        return Err((
            ErrorKind::BadRequest,
            "Identifiant de connexion invalide.".into(),
        ));
    }
    let connection = configured_connection(id)?;
    if connection.protocol != "opcua" {
        return Err((
            ErrorKind::BadRequest,
            "Sélectionnez une connexion OPC UA.".into(),
        ));
    }
    let status_node = format!(
        "i={}",
        opcua::types::VariableId::Server_ServerStatus_State as u32
    );
    let node = node.unwrap_or(&status_node);
    if node.len() > 2048 || node.trim().is_empty() {
        return Err((ErrorKind::BadRequest, "NodeId OPC UA invalide.".into()));
    }
    let factory = manager
        .registry()
        .get("opcua")
        .ok_or_else(|| (ErrorKind::BadRequest, "Driver OPC UA indisponible.".into()))?;
    let driver = factory.build(connection.config.clone()).map_err(|_| {
        (
            ErrorKind::BadRequest,
            "Configuration OPC UA invalide.".into(),
        )
    })?;
    driver
        .validate_address(node)
        .map_err(|_| (ErrorKind::BadRequest, "NodeId OPC UA invalide.".into()))?;
    run(
        manager,
        connection,
        AssistanceRequest {
            capability: "preview".into(),
            reference: None,
            parameters: serde_json::json!({"addresses": [node]}),
        },
    )
    .await
}

pub(crate) async fn run(
    manager: &AcquisitionManager,
    connection: ConnectionConfig,
    payload: AssistanceRequest,
) -> Result<AssistanceResult, ServiceError> {
    let factory = manager
        .registry()
        .get(&connection.protocol)
        .ok_or_else(|| (ErrorKind::BadRequest, "Protocole inconnu".into()))?;
    if payload.capability == "preview" {
        crate::acquisition::assistance::preview_addresses(&payload)
            .map_err(|e| (ErrorKind::BadRequest, e.to_string()))?;
    }
    if !(payload.capability == "preview" && !factory.assistance_capabilities().is_empty())
        && !factory
            .assistance_capabilities()
            .iter()
            .any(|c| c.id == payload.capability)
    {
        return Err((ErrorKind::BadRequest, "Assistance indisponible".into()));
    }
    let assistant = factory
        .build_assistance(connection.config)
        .map_err(|e| (ErrorKind::BadRequest, e.to_string()))?;
    let permit = SLOTS
        .try_acquire()
        .map_err(|_| (ErrorKind::Busy, "Deux assistants sont déjà en cours".into()))?;
    let (tx, rx) = watch::channel(false);
    let _cancel = CancelOnDrop(tx);
    // La tâche conserve le permis jusqu'au retour de la bibliothèque du protocole, même
    // si le client ferme la requête ou si le délai de réponse est dépassé.
    let task = tokio::spawn(async move {
        let _permit = permit;
        assistant.prepare(payload, rx).await
    });
    // Ces 20 secondes bornent l'attente HTTP, pas la durée de l'appel à la
    // bibliothèque du protocole (ici OPC UA pour la navigation).
    // Abandonner le JoinHandle détache la tâche ; elle garde son permis jusqu'à
    // son retour effectif, puis libère sa session. L'acquisition active utilise
    // une autre instance et n'est pas interrompue par l'annulation de l'assistant.
    match tokio::time::timeout(std::time::Duration::from_secs(20), task).await {
        Ok(Ok(Ok(result))) => Ok(result),
        Ok(Ok(Err(error))) => Err((ErrorKind::BadRequest, error.to_string())),
        Ok(Err(error)) => Err((ErrorKind::Internal, error.to_string())),
        Err(_) => Err((ErrorKind::Timeout, "Délai d'assistance dépassé".into())),
    }
}
