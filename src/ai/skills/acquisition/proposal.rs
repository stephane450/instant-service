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

//! Orchestre les propositions Acquisition et leur confirmation dans la conversation.
use super::prompt as skill;
use crate::acquisition::{
    assistance_service,
    changes::{self, Baseline, EditRights, PreparedChanges},
    service::{ErrorKind, ServiceError},
    AcquisitionManager,
};
use crate::ai::agent::{conversation::Skill, engine::Engine, session::AssistantSession};
use serde_json::{json, Value};
use uuid::Uuid;

pub(crate) struct Pending {
    id: Uuid,
    changes: PreparedChanges,
    review: Value,
}

/// Prépare un aperçu de la configuration et de l’état des communications pour le modèle.
fn context(
    manager: &AcquisitionManager,
    rights: EditRights,
) -> Result<(Value, Baseline), ServiceError> {
    changes::with_snapshot(|(connections, mappings)| {
        let protocols: Vec<_> = manager
            .registry()
            .protocol_ids()
            .into_iter()
            .filter_map(|id| manager.registry().get(id))
            .map(|factory| {
                let mut schema = factory.connection_config_schema();
                if let Some(properties) = schema["properties"].as_object_mut() {
                    properties.retain(|_, property| property["format"] != "password");
                }
                let address = factory.address_help();
                json!({
                    "id": factory.protocol_id(),
                    "schema": schema,
                    "address_help": {
                        "description": address.description,
                        "example": address.example,
                        "placeholder": address.placeholder,
                    },
                })
            })
            .collect();
        let statuses: Vec<_> = manager
            .connection_status()
            .into_iter()
            .map(|status| {
                json!({
                    "connection_id": status.connection_id, "state": status.state,
                    "diagnostic_code": status.diagnostic_code, "diagnostic": status.diagnostic,
                    "last_success": status.last_success, "point_count": status.point_count,
                    "error_count": status.error_count
                })
            })
            .collect();
        let points: Vec<_> = manager.runtime_status().into_iter().map(|point| json!({
        "id": point.id, "connection_id": point.connection_id, "state": point.state,
        "error_sources": point.errors.keys().collect::<Vec<_>>(), "last_success": point.last_success,
        "diagnostic": point.diagnostic
    })).collect();
        (
            json!({
                "connections": connections.connections.iter().map(|c| changes::public_connection(c, manager)).collect::<Vec<_>>(),
                "mappings": mappings.mappings, "protocols": protocols,
                "connection_status": statuses, "mapping_status": points,
                "can_edit_connections": rights.connections,
                "can_edit_mappings": rights.mappings
            }),
            changes::baseline(&connections, &mappings),
        )
    })
}

pub(crate) enum ProposalError {
    Acquisition(ServiceError),
    Provider(String),
}

impl From<ServiceError> for ProposalError {
    fn from(error: ServiceError) -> Self {
        Self::Acquisition(error)
    }
}

/// Traite une demande ou une révision et conserve la proposition à confirmer.
pub(crate) async fn propose(
    session: &mut AssistantSession,
    engine: &Engine<'_>,
    manager: &AcquisitionManager,
    rights: EditRights,
    has_right: impl Fn(&str) -> bool,
    instruction: &str,
    revision: Option<&str>,
) -> Result<Value, ProposalError> {
    let (mut context, baseline) = context(manager, rights)?;
    if let Some(revision) = revision {
        let requested_id = serde_json::from_str::<Value>(revision)
            .ok()
            .and_then(|review| serde_json::from_value::<uuid::Uuid>(review["id"].clone()).ok());
        let pending = session.acquisition.as_ref().ok_or_else(|| {
            (
                ErrorKind::Conflict,
                "Proposition Acquisition expirée.".into(),
            )
        })?;
        if requested_id != Some(pending.id) {
            return Err((
                ErrorKind::Conflict,
                "Proposition Acquisition expirée.".into(),
            )
                .into());
        }
        pending.changes.check_baseline(&baseline)?;
        context["pending"] = pending.review.clone();
    }
    let reply = skill::propose(
        engine,
        instruction,
        &session.conversation.history(has_right),
        &context,
    )
    .await
    .map_err(|(provider, message)| {
        if provider {
            ProposalError::Provider(message)
        } else {
            (ErrorKind::Invalid, message).into()
        }
    })?;
    let response = if !reply.test.trim().is_empty() {
        let test: skill::CommunicationTest = serde_json::from_str(&reply.test)
            .map_err(|_| (ErrorKind::Invalid, "Format de test OPC UA invalide.".into()))?;
        if !rights.mappings {
            return Err((
                ErrorKind::Forbidden,
                "Droit manquant: 'acquisition.edit_mappings'".into(),
            )
                .into());
        }
        let answer = match assistance_service::test_opcua(
            manager,
            &test.connection_id,
            test.node.as_deref(),
        )
        .await
        {
            Ok(result) => communication_result(&test.connection_id, &result),
            Err((_, reason)) => format!("Test OPC UA sur « {} » : {reason}", test.connection_id),
        };
        json!({"answer": answer})
    } else if !reply.change.trim().is_empty() {
        let (changes, mut review) = changes::prepare(&reply.change, baseline, manager, rights)?;
        let id = Uuid::new_v4();
        review["id"] = json!(id);
        session.acquisition = Some(Pending {
            id,
            changes,
            review: review.clone(),
        });
        let summary = crate::ai::agent::conversation::proposal_summary(&reply.summary)
            .unwrap_or_else(|| "Modification de la configuration Acquisition.".into());
        json!({"code": review.to_string(), "review": review, "summary": summary})
    } else if !reply.clarification.trim().is_empty() {
        json!({"clarification": reply.clarification.trim().chars().take(2000).collect::<String>()})
    } else {
        json!({"answer": reply.answer.trim().chars().take(4000).collect::<String>()})
    };
    session
        .conversation
        .remember(Skill::Acquisition, instruction, response.clone());
    Ok(response)
}

/// Résume le résultat du test et son heure de lecture pour la conversation.
fn communication_result(
    id: &str,
    result: &crate::acquisition::assistance::AssistanceResult,
) -> String {
    let Some(read) = result.previews.first() else {
        return format!("Test OPC UA sur « {id} » : aucun résultat de lecture reçu.");
    };
    let detail = match &read.error {
        Some(error) => format!("échec de la lecture : {error}"),
        None => {
            let value = read
                .value
                .as_ref()
                .map(Value::to_string)
                .unwrap_or_default();
            format!(
                "lecture réussie, valeur : {}",
                value.chars().take(1200).collect::<String>()
            )
        }
    };
    format!(
        "Test OPC UA sur « {id} », nœud {} : {detail} ({})",
        read.address, read.read_at
    )
}

/// Applique la proposition de la session et la retire après enregistrement réussi.
pub(crate) fn apply(
    session: &mut AssistantSession,
    manager: &AcquisitionManager,
    rights: EditRights,
    id: Uuid,
) -> Result<(), ServiceError> {
    let pending = session
        .acquisition
        .as_ref()
        .filter(|pending| pending.id == id)
        .ok_or_else(|| {
            (
                ErrorKind::Conflict,
                "Proposition Acquisition expirée ou déjà appliquée.".into(),
            )
        })?;
    pending.changes.apply(manager, rights)?;
    session.acquisition = None;
    Ok(())
}
