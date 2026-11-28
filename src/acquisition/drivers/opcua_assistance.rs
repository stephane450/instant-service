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
//! Navigation OPC UA bornée et indépendante de la session d'acquisition. Une
//! session éphémère est toujours fermée, y compris sur erreur de Browse.
use super::*;
use crate::acquisition::assistance::*;

pub fn capabilities() -> Vec<AssistanceCapability> {
    vec![AssistanceCapability {
        id: "browse".into(),
        label: "Parcourir les nœuds".into(),
        network: true,
        parameters_schema: serde_json::json!({"type":"object","properties":{
            "parent":{"type":"string","default":"i=85","title":"Nœud parent (Objects par défaut)"}
        }}),
    }]
}
pub struct Assistant(pub(super) Config);
#[async_trait::async_trait]
impl DriverAssistance for Assistant {
    async fn prepare(
        &self,
        request: AssistanceRequest,
        cancel: watch::Receiver<bool>,
    ) -> Result<AssistanceResult, DriverError> {
        if request.capability == "preview" {
            let addresses = preview_addresses(&request)?;
            let config = self.0.clone();
            return tokio::task::spawn_blocking(move || {
                browse(config, "i=85", cancel, Some(addresses))
            })
            .await
            .map_err(|e| DriverError(e.to_string()))?;
        }
        if request.capability != "browse" {
            return Err(DriverError("Capacité inconnue".into()));
        }
        let parent = request.reference.unwrap_or_else(|| {
            request
                .parameters
                .get("parent")
                .and_then(|v| v.as_str())
                .unwrap_or("i=85")
                .to_owned()
        });
        let config = self.0.clone();
        tokio::task::spawn_blocking(move || browse(config, &parent, cancel, None))
            .await
            .map_err(|e| DriverError(e.to_string()))?
    }
}
fn browse(
    config: Config,
    parent: &str,
    cancel: watch::Receiver<bool>,
    preview: Option<Vec<String>>,
) -> Result<AssistanceResult, DriverError> {
    let parent = node(parent).map_err(|e| DriverError(e.to_string()))?;
    if *cancel.borrow() {
        return Err(DriverError("Opération annulée".into()));
    }
    let mode = match config.security_mode.as_str() {
        "Sign" => MessageSecurityMode::Sign,
        "SignAndEncrypt" => MessageSecurityMode::SignAndEncrypt,
        _ => MessageSecurityMode::None,
    };
    let mut client = ClientBuilder::new()
        .application_name("InstantService assistance")
        .application_uri("urn:instantservice:acquisition:opcua")
        .trust_server_certs(config.trust_server_certs)
        .create_sample_keypair(true)
        .pki_dir(config.pki_path())
        .session_retry_limit(0)
        .client()
        .ok_or_else(|| DriverError("Configuration client OPC UA invalide".into()))?;
    let endpoint: EndpointDescription = (
        config.endpoint.as_str(),
        if mode == MessageSecurityMode::None {
            "None"
        } else {
            "Basic256Sha256"
        },
        mode,
        config.token_policy(),
    )
        .into();
    let session = client
        .connect_to_endpoint_detailed(endpoint, config.identity())
        .map_err(|(stage, status)| DriverError(format!("OPC UA — {stage} : {status}")))?;
    let result = (|| {
        if let Some(addresses) = preview {
            let mut result = AssistanceResult::default();
            for address in addresses {
                if *cancel.borrow() {
                    return Err(DriverError("Opération annulée".into()));
                }
                let value = (|| {
                    let id = node(&address).map_err(|e| e.to_string())?;
                    let values = session
                        .read()
                        .read(&[ReadValueId::from(id)], TimestampsToReturn::Both, 0.0)
                        .map_err(|e| e.to_string())?;
                    let data = values.into_iter().next().ok_or("Valeur absente")?;
                    if let Some(status) = data.status {
                        if !status.is_good() {
                            return Err(status.to_string());
                        }
                    }
                    data.value
                        .as_ref()
                        .and_then(decode)
                        .ok_or_else(|| "Valeur absente ou type non pris en charge".to_string())
                })();
                result.previews.push(ValuePreview::new(address, value));
            }
            return Ok(result);
        }

        let mut batches = session
            .read()
            .browse(&[BrowseDescription {
                node_id: parent,
                browse_direction: BrowseDirection::Forward,
                reference_type_id: NodeId::new(0, 33u32),
                include_subtypes: true,
                node_class_mask: 0,
                result_mask: 63,
            }])
            .map_err(|e| DriverError(e.to_string()))?
            .unwrap_or_default();
        let mut result = AssistanceResult::default();
        let mut pages = 0;
        loop {
            pages += 1;
            let mut continuation = Vec::new();
            for batch in batches {
                if batch.status_code.is_bad() {
                    return Err(DriverError(batch.status_code.to_string()));
                }
                if !batch.continuation_point.is_null_or_empty() {
                    continuation.push(batch.continuation_point);
                }
                for reference in batch.references.unwrap_or_default() {
                    if reference.node_id.server_index != 0
                        || !reference.node_id.namespace_uri.is_null()
                    {
                        continue;
                    }
                    if result.candidates.len() == 1000 {
                        break;
                    }
                    let variable = reference.node_class == NodeClass::Variable;
                    let reference_id = reference.node_id.node_id.to_string();
                    result.candidates.push(Candidate {
                        reference: reference_id.clone(),
                        label: reference.display_name.text.to_string(),
                        address: if variable { Some(reference_id) } else { None },
                        io_type: None,
                        browsable: matches!(
                            reference.node_class,
                            NodeClass::Object | NodeClass::Variable | NodeClass::View
                        ),
                    });
                }
            }
            // Il s'agit des pages de réponse OPC UA (Browse/BrowseNext), pas
            // des pages de 100 lignes affichées dans l'interface. On borne les
            // enfants directs de ce nœud, sans parcourir récursivement le serveur.
            // L'annulation est constatée ici, après le retour de l'appel réseau.
            if *cancel.borrow() || result.candidates.len() >= 1000 || pages >= 32 {
                if !continuation.is_empty() {
                    let _ = session.read().browse_next(true, &continuation);
                }
                if *cancel.borrow() {
                    return Err(DriverError("Opération annulée".into()));
                }
                result.warnings.push(AssistanceWarning {
                    code: "results_limited".into(),
                    message: "Résultats limités : parcourir un nœud plus précis si nécessaire (1000 références ou 32 pages maximum).".into(),
                });
                break;
            }
            if continuation.is_empty() {
                break;
            }
            batches = session
                .read()
                .browse_next(false, &continuation)
                .map_err(|e| DriverError(e.to_string()))?
                .unwrap_or_default();
        }
        Ok(result)
    })();
    session.read().disconnect();
    result
}
