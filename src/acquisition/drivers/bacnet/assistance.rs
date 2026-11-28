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
//! Explore l'équipement BACnet configuré dans l'assistant d'acquisition.
//! Les candidats alimentent le brouillon. Une session indépendante fournit
//! la liste des objets, leurs noms et l'aperçu des points sélectionnés.

use super::{
    address::{object_name, parse_object, property_name, Address, PropertyPoint, PROPERTY_LIST},
    wire::Client,
    MAX_INSTANCE,
};
use crate::acquisition::{
    assistance::{
        preview_addresses, AssistanceCapability, AssistanceRequest, AssistanceResult,
        AssistanceWarning, Candidate, DriverAssistance, ValuePreview,
    },
    driver::DriverError,
};
use rustbac_client::ClientDataValue;
use rustbac_core::types::{ObjectId, ObjectType, PropertyId};
use std::net::SocketAddrV4;
use tokio::{
    sync::watch,
    time::{self, Duration, Instant},
};

const MAX_CANDIDATES: usize = 1000;

pub(super) fn capabilities() -> Vec<AssistanceCapability> {
    vec![AssistanceCapability {
        id: "browse".into(),
        label: "Parcourir les objets BACnet".into(),
        network: true,
        parameters_schema: serde_json::json!({
            "type": "object",
            "properties": {
                "device_instance": {
                    "type": "string",
                    "title": "Instance Device (vide pour découvrir)",
                    "pattern": "^[0-9]*$"
                }
            }
        }),
    }]
}

pub(super) struct Assistant(pub SocketAddrV4);

#[async_trait::async_trait]
impl DriverAssistance for Assistant {
    async fn prepare(
        &self,
        request: AssistanceRequest,
        mut cancel: watch::Receiver<bool>,
    ) -> Result<AssistanceResult, DriverError> {
        if *cancel.borrow() {
            return Err(DriverError("Opération annulée".into()));
        }
        tokio::select! {
            biased;
            _ = cancel.changed() => Err(DriverError("Opération annulée".into())),
            result = time::timeout(Duration::from_secs(15), run(self.0, request)) => {
                result.map_err(|_| DriverError("Délai d'assistance BACnet dépassé".into()))?
            }
        }
    }
}

async fn run(
    endpoint: SocketAddrV4,
    request: AssistanceRequest,
) -> Result<AssistanceResult, DriverError> {
    let client = Client::connect(endpoint).await.map_err(DriverError)?;
    match request.capability.as_str() {
        "browse" => match request.reference.as_deref() {
            Some(reference) => {
                browse_properties(
                    &client,
                    parse_object(reference).map_err(|error| DriverError(error.to_string()))?,
                )
                .await
            }
            None => browse(&client, device_instance(&request.parameters)?).await,
        },
        "preview" => {
            let mut result = AssistanceResult::default();
            let deadline = Instant::now() + Duration::from_secs(12);
            for address in preview_addresses(&request)? {
                let value = match Address::parse(&address) {
                    Ok(Address::Property(point)) => {
                        match time::timeout_at(deadline, client.read(point.object, point.property))
                            .await
                        {
                            Ok(value) => value.and_then(|value| point.decode(value)),
                            Err(_) => Err("Délai d'aperçu BACnet dépassé".into()),
                        }
                    }
                    Ok(Address::Schedule(_)) => {
                        Err("Sélectionnez une propriété scalaire du Schedule.".into())
                    }
                    Err(error) => Err(error.to_string()),
                };
                result.previews.push(ValuePreview::new(address, value));
            }
            Ok(result)
        }
        _ => Err(DriverError("Capacité BACnet inconnue".into())),
    }
}

fn device_instance(parameters: &serde_json::Value) -> Result<Option<u32>, DriverError> {
    let invalid = || DriverError("Instance Device BACnet invalide".into());
    let Some(value) = parameters.get("device_instance") else {
        return Ok(None);
    };
    let number = match value {
        serde_json::Value::Null => return Ok(None),
        serde_json::Value::String(value) if value.trim().is_empty() => return Ok(None),
        serde_json::Value::String(value) => value.trim().parse::<u64>().map_err(|_| invalid())?,
        value => value.as_u64().ok_or_else(invalid)?,
    };
    if number > u64::from(MAX_INSTANCE) {
        return Err(invalid());
    }
    Ok(Some(number as u32))
}

async fn browse(client: &Client, instance: Option<u32>) -> Result<AssistanceResult, DriverError> {
    let device = match instance {
        Some(instance) => ObjectId::new(ObjectType::Device, instance),
        None => client.discover_device().await.map_err(DriverError)?,
    };
    let values = match client
        .read(device, PropertyId::ObjectList)
        .await
        .map_err(DriverError)?
    {
        value @ ClientDataValue::ObjectId(_) => vec![value],
        ClientDataValue::Constructed { values, .. } => values,
        _ => return Err(DriverError("Object_List BACnet invalide".into())),
    };

    let mut objects: Vec<_> = values
        .into_iter()
        .filter_map(|value| {
            let ClientDataValue::ObjectId(object) = value else {
                return None;
            };
            (object.instance() <= MAX_INSTANCE).then_some(object)
        })
        .collect();
    objects.sort_by_key(|object| (object.object_type() != ObjectType::Schedule, object.raw()));
    objects.dedup();

    let mut result = AssistanceResult::default();
    if objects.len() > MAX_CANDIDATES {
        objects.truncate(MAX_CANDIDATES);
        result.warnings.push(AssistanceWarning {
            code: "bacnet_browse_limit".into(),
            message: format!("Seuls les {MAX_CANDIDATES} premiers objets sont affichés."),
        });
    }

    // Conserver les adresses disponibles si certains noms sont lents à lire.
    let deadline = Instant::now() + Duration::from_secs(7);
    let mut missing_name = false;
    for object in objects {
        let reference = object_name(object);
        let label =
            match time::timeout_at(deadline, client.read(object, PropertyId::ObjectName)).await {
                Ok(Ok(ClientDataValue::CharacterString(name))) if !name.trim().is_empty() => name,
                _ => {
                    missing_name = true;
                    reference.clone()
                }
            };
        result.candidates.push(Candidate {
            address: None,
            reference,
            label,
            io_type: None,
            browsable: true,
        });
    }
    if missing_name {
        result.warnings.push(AssistanceWarning {
            code: "bacnet_object_names_unavailable".into(),
            message:
                "La référence BACnet est affichée pour les objets dont le nom est indisponible."
                    .into(),
        });
    }
    Ok(result)
}

async fn browse_properties(
    client: &Client,
    object: ObjectId,
) -> Result<AssistanceResult, DriverError> {
    use PropertyId::*;
    let mut result = AssistanceResult::default();
    let mut properties = vec![ObjectName, ObjectType, ObjectIdentifier];
    match client.read(object, PROPERTY_LIST).await {
        Ok(value) => {
            let entries = match value {
                ClientDataValue::Constructed { values, .. } => values,
                atom @ ClientDataValue::Enumerated(_) => vec![atom],
                ClientDataValue::Null => Vec::new(),
                _ => return Err(DriverError("Property_List BACnet invalide".into())),
            };
            for entry in entries {
                let ClientDataValue::Enumerated(id) = entry else {
                    return Err(DriverError("Property_List BACnet invalide".into()));
                };
                properties.push(PropertyId::from_u32(id));
            }
        }
        Err(error) => {
            // Les équipements plus anciens peuvent ne pas exposer Property_List.
            properties.extend([
                PresentValue,
                Description,
                OutOfService,
                StatusFlags,
                Reliability,
                Units,
                ActiveText,
                InactiveText,
                HighLimit,
                LowLimit,
                RelinquishDefault,
                EventState,
                PropertyId::from_u32(74),
                VendorName,
                ModelName,
                FirmwareRevision,
                ApplicationSoftwareVersion,
                ProtocolRevision,
                PropertyId::from_u32(56),  // Local_Date
                PropertyId::from_u32(57),  // Local_Time
                PropertyId::from_u32(58),  // Location
                PropertyId::from_u32(120), // Vendor_Identifier
            ]);
            result.warnings.push(AssistanceWarning {
                code: "bacnet_property_list_unavailable".into(),
                message: format!(
                    "Property_List indisponible ({error}). Recherche des propriétés courantes."
                ),
            });
        }
    }
    properties.retain(|property| {
        !matches!(
            property,
            ObjectList
                | PriorityArray
                | WeeklySchedule
                | ExceptionSchedule
                | LogBuffer
                | DateList
                | EventTimeStamps
                | RecipientList
                | ListOfObjectPropertyReferences
        ) && !matches!(property.to_u32(), 54 | 371)
    });
    properties.sort_unstable_by_key(|property| (*property != PresentValue, property.to_u32()));
    properties.dedup();

    let object_label = match client.read(object, ObjectName).await {
        Ok(ClientDataValue::CharacterString(name)) if !name.trim().is_empty() => name,
        _ => object_name(object),
    };
    let deadline = Instant::now() + Duration::from_secs(8);
    for property in properties {
        let point = PropertyPoint { object, property };
        let value = match time::timeout_at(deadline, client.read(object, property)).await {
            Ok(Ok(value)) => value,
            Ok(Err(_)) => continue,
            Err(_) => {
                result.warnings.push(AssistanceWarning {
                    code: "bacnet_property_browse_timeout".into(),
                    message:
                        "Temps de lecture atteint : seules les propriétés déjà lues sont affichées."
                            .into(),
                });
                break;
            }
        };
        let Ok(value) = point.decode(value) else {
            continue;
        };
        let address = point.address();
        result.candidates.push(Candidate {
            reference: address.clone(),
            label: format!("{object_label} · {}", property_name(property)),
            address: Some(address),
            io_type: Some(value.io_type()),
            browsable: false,
        });
    }
    Ok(result)
}
