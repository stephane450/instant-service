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
//! Adapte le client rustbac au cycle de vie d'une connexion BACnet/IP d'acquisition.
//! La crate gère le transport et les échanges ReadProperty.

use rustbac_client::{BacnetClient, ClientDataValue, ClientError};
use rustbac_core::{
    apdu::{
        AbortPdu, ApduType, BacnetError, ConfirmedRequestHeader, RejectPdu, SimpleAck,
        UnconfirmedRequestHeader,
    },
    encoding::{
        primitives::{
            encode_closing_tag, encode_ctx_object_id, encode_ctx_unsigned, encode_opening_tag,
        },
        reader::Reader,
        writer::Writer,
    },
    npdu::Npdu,
    services::{
        i_am::{IAmRequest, SERVICE_I_AM},
        value_codec::encode_application_data_value,
        who_is::WhoIsRequest,
        write_property::SERVICE_WRITE_PROPERTY,
    },
    types::{DataValue, ObjectId, ObjectType, PropertyId},
};
use rustbac_datalink::{bip::transport::BacnetIpTransport, DataLink, DataLinkAddress};
use std::{net::SocketAddrV4, time::Duration};
use crate::lock::Mutex;

fn client_error_message(error: &ClientError) -> String {
    match error {
        ClientError::RemoteServiceError {
            service_choice,
            error_class_raw,
            error_code_raw,
            error_class,
            error_code,
        } => format!(
            "BACnet Error (service={service_choice}, class={error_class_raw:?} {error_class:?}, code={error_code_raw:?} {error_code:?})"
        ),
        _ => error.to_string(),
    }
}

pub(super) struct Client {
    inner: BacnetClient<BacnetIpTransport>,
    peer: DataLinkAddress,
    poll_reachability: Option<Mutex<Option<Result<(), String>>>>,
}

impl Client {
    pub(super) async fn connect(endpoint: SocketAddrV4) -> Result<Self, String> {
        let transport = bind().await?;
        let inner =
            BacnetClient::with_datalink(transport).with_response_timeout(Duration::from_secs(2));
        Ok(Self {
            inner,
            peer: DataLinkAddress::Ip(endpoint.into()),
            poll_reachability: None,
        })
    }

    pub(super) fn track_polls(mut self) -> Self {
        self.poll_reachability = Some(Mutex::new(None));
        self
    }

    /// Une réponse sur n'importe quel objet suffit à établir la joignabilité
    /// de l'équipement. Une propriété refusée reste une erreur de mapping.
    pub(super) fn take_poll_reachability(&self) -> Option<Result<(), String>> {
        self.poll_reachability.as_ref()?.lock().unwrap().take()
    }

    /// Le Who-Is du client haut niveau est broadcast. Utiliser les codecs rustbac
    /// ici permet de cibler uniquement l'adresse IP et le port de la connexion.
    pub(super) async fn discover_device(&self) -> Result<ObjectId, String> {
        let transport = bind().await?;
        let mut bytes = [0; 32];
        let mut packet = Writer::new(&mut bytes);
        Npdu::new(0)
            .encode(&mut packet)
            .map_err(|error| error.to_string())?;
        WhoIsRequest::global()
            .encode(&mut packet)
            .map_err(|error| error.to_string())?;
        transport
            .send(self.peer, packet.as_written())
            .await
            .map_err(|error| error.to_string())?;

        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 1500];
            loop {
                let (length, sender) = transport
                    .recv(&mut bytes)
                    .await
                    .map_err(|error| error.to_string())?;
                if sender != self.peer {
                    continue;
                }
                let mut packet = Reader::new(&bytes[..length]);
                if Npdu::decode(&mut packet).is_err() {
                    continue;
                }
                let Ok(header) = UnconfirmedRequestHeader::decode(&mut packet) else {
                    continue;
                };
                if header.service_choice != SERVICE_I_AM {
                    continue;
                }
                if let Ok(reply) = IAmRequest::decode_after_header(&mut packet) {
                    if reply.device_id.object_type() == ObjectType::Device {
                        return Ok(reply.device_id);
                    }
                }
            }
        })
        .await
        .map_err(|_| {
            "Aucune réponse I-Am. Renseigner l'instance Device si elle est connue.".to_string()
        })?
    }

    /// Le codeur WriteProperty haut niveau encapsule une valeur unique.
    /// Weekly_Schedule contient sept séquences dans le même tag propertyValue.
    pub(super) async fn write_week(
        &self,
        object: ObjectId,
        days: &[DataValue<'_>],
    ) -> Result<(), String> {
        let request = Self::prepare_write(object, PropertyId::WeeklySchedule, days)?;
        self.send_write(&request).await
    }

    /// Prépare la requête entière avant toute mutation distante.
    pub(super) fn prepare_write(
        object: ObjectId,
        property: PropertyId,
        values: &[DataValue<'_>],
    ) -> Result<Vec<u8>, String> {
        let mut bytes = [0; 1476];
        let mut packet = Writer::new(&mut bytes);
        let encode = |packet: &mut Writer<'_>| {
            Npdu::new(4).encode(packet)?;
            ConfirmedRequestHeader {
                segmented: false,
                more_follows: false,
                segmented_response_accepted: false,
                max_segments: 0,
                max_apdu: 5,
                invoke_id: 1,
                sequence_number: None,
                proposed_window_size: None,
                service_choice: SERVICE_WRITE_PROPERTY,
            }
            .encode(packet)?;
            encode_ctx_object_id(packet, 0, object.raw())?;
            encode_ctx_unsigned(packet, 1, property.to_u32())?;
            encode_opening_tag(packet, 3)?;
            for value in values {
                encode_application_data_value(packet, value)?;
            }
            encode_closing_tag(packet, 3)
        };
        encode(&mut packet).map_err(|error| {
            format!(
                "Encodage de {} impossible : {error}",
                super::address::property_name(property)
            )
        })?;
        Ok(packet.as_written().to_vec())
    }

    pub(super) async fn send_write(&self, packet: &[u8]) -> Result<(), String> {
        // La socket dédiée permet de corréler l'acquittement à cette requête.
        let transport = bind().await?;
        let invoke_id = 1;
        transport
            .send(self.peer, packet)
            .await
            .map_err(|error| format!("Envoi BACnet : {error}"))?;

        tokio::time::timeout(Duration::from_secs(2), async {
            let mut bytes = [0; 1500];
            loop {
                let (length, sender) = transport.recv(&mut bytes).await.map_err(|error| error.to_string())?;
                if sender != self.peer { continue; }
                let mut packet = Reader::new(&bytes[..length]);
                let Ok(npdu) = Npdu::decode(&mut packet) else { continue; };
                if npdu.control & 0x80 != 0 { continue; }
                let Ok(first) = packet.peek_u8() else { continue; };
                match ApduType::from_u8(first >> 4) {
                    Some(ApduType::SimpleAck) => {
                        if matches!(SimpleAck::decode(&mut packet), Ok(ack)
                            if ack.invoke_id == invoke_id && ack.service_choice == SERVICE_WRITE_PROPERTY)
                        {
                            return Ok(());
                        }
                    }
                    Some(ApduType::Error) => {
                        if let Ok(error) = BacnetError::decode(&mut packet) {
                            if error.invoke_id == invoke_id && error.service_choice == SERVICE_WRITE_PROPERTY {
                                return Err(format!("Écriture BACnet refusée (classe {:?}, code {:?}).", error.error_class, error.error_code));
                            }
                        }
                    }
                    Some(ApduType::Reject) => {
                        if let Ok(reject) = RejectPdu::decode(&mut packet) {
                            if reject.invoke_id == invoke_id {
                                return Err(format!("Écriture BACnet rejetée (motif {}).", reject.reason));
                            }
                        }
                    }
                    Some(ApduType::Abort) => {
                        if let Ok(abort) = AbortPdu::decode(&mut packet) {
                            if abort.invoke_id == invoke_id {
                                return Err(format!("Écriture BACnet interrompue (motif {}).", abort.reason));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }).await.map_err(|_| "Acquittement BACnet absent : l'état de l'écriture est indéterminé.".to_string())?
    }

    /// Distingue l'absence d'une propriété optionnelle d'un défaut de communication.
    pub(super) async fn read_optional(
        &self,
        object: ObjectId,
        property: PropertyId,
    ) -> Result<Option<ClientDataValue>, String> {
        match self.read_result(object, property).await {
            Ok(value) => Ok(Some(value)),
            Err(ClientError::RemoteServiceError {
                error_class_raw: Some(2),
                error_code_raw: Some(32),
                ..
            }) => Ok(None),
            Err(error) => Err(format!(
                "ReadProperty {} : {}",
                super::address::PropertyPoint { object, property }.address(),
                client_error_message(&error)
            )),
        }
    }

    pub(super) async fn read(
        &self,
        object: ObjectId,
        property: PropertyId,
    ) -> Result<ClientDataValue, String> {
        let result = self.read_result(object, property).await;
        result.map_err(|error| {
            let address = super::address::PropertyPoint { object, property }.address();
            format!("ReadProperty {address} : {}", client_error_message(&error))
        })
    }

    async fn read_result(
        &self,
        object: ObjectId,
        property: PropertyId,
    ) -> Result<ClientDataValue, ClientError> {
        let result = self.inner.read_property(self.peer, object, property).await;
        if let Some(reachability) = &self.poll_reachability {
            let mut observed = reachability.lock().unwrap();
            match &result {
                Ok(_)
                | Err(
                    ClientError::RemoteServiceError { .. }
                    | ClientError::RemoteReject { .. }
                    | ClientError::RemoteAbort { .. }
                    | ClientError::Decode(_)
                    | ClientError::UnsupportedResponse
                    | ClientError::ResponseTooLarge { .. }
                    | ClientError::SegmentNegativeAck { .. },
                ) => {
                    *observed = Some(Ok(()));
                }
                Err(error @ (ClientError::Timeout | ClientError::DataLink(_)))
                    if observed.is_none() =>
                {
                    *observed = Some(Err(client_error_message(error)));
                }
                _ => {}
            }
        }
        result
    }
}

async fn bind() -> Result<BacnetIpTransport, String> {
    BacnetIpTransport::bind((std::net::Ipv4Addr::UNSPECIFIED, 0).into())
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rustbac_core::types::{ErrorClass, ErrorCode};

    #[test]
    fn acquisition_bacnet_reports_remote_service_error_details() {
        let error = ClientError::RemoteServiceError {
            service_choice: 12,
            error_class_raw: Some(2),
            error_code_raw: Some(32),
            error_class: Some(ErrorClass::Property),
            error_code: Some(ErrorCode::UnknownProperty),
        };
        let message = client_error_message(&error);
        assert!(message.contains("service=12"));
        assert!(message.contains("class=Some(2) Some(Property)"));
        assert!(message.contains("code=Some(32) Some(UnknownProperty)"));
    }
}
