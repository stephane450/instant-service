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
//! Génération locale : parser et validation du driver restent la source de vérité.
use super::*;
use crate::acquisition::assistance::*;
use crate::acquisition::model::IoType;
use serde::Deserialize;

pub fn capabilities() -> Vec<AssistanceCapability> {
    vec![AssistanceCapability {
        id: "range".into(),
        label: "Générer une plage".into(),
        network: false,
        parameters_schema: serde_json::json!({"type":"object","required":["start","count","step"],"properties":{
            "prefix":{"type":"string","enum":["HR","IR","CO","DI"],"default":"HR","title":"Zone"},
            "start":{"type":"integer","minimum":0,"maximum":65535,"default":0,"title":"Adresse de départ"},
            "count":{"type":"integer","minimum":1,"maximum":1000,"default":10,"title":"Nombre de points"},
            "step":{"type":"integer","minimum":1,"maximum":65535,"default":1,"title":"Pas d’adressage"},
            "format":{"type":"string","enum":["INT16","UINT16","INT32","UINT32","FLOAT32","FLOAT64"],"default":"INT16","title":"Format"},
            "order":{"type":"string","enum":["BE","LE","BE_SWAP","LE_SWAP"],"default":"BE","title":"Ordre des octets"},
            "frame":{"type":"string","title":"Identifiant de trame (optionnel)"}
        }}),
    }]
}
pub struct Assistant(pub ModbusConnectionConfig);
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Parameters {
    prefix: String,
    start: u16,
    count: u16,
    step: u16,
    format: String,
    order: String,
    #[serde(default)]
    frame: String,
}
#[async_trait::async_trait]
impl DriverAssistance for Assistant {
    async fn prepare(
        &self,
        request: AssistanceRequest,
        cancel: watch::Receiver<bool>,
    ) -> Result<AssistanceResult, DriverError> {
        if request.capability == "preview" {
            return self.preview(preview_addresses(&request)?, cancel).await;
        }
        if request.capability != "range" {
            return Err(DriverError("Capacité inconnue".into()));
        }
        let p: Parameters =
            serde_json::from_value(request.parameters).map_err(|e| DriverError(e.to_string()))?;
        if !(1..=1000).contains(&p.count)
            || p.step == 0
            || !["HR", "IR", "CO", "DI"].contains(&p.prefix.as_str())
        {
            return Err(DriverError(
                "Plage invalide (1 à 1000 points, pas positif)".into(),
            ));
        }
        let mut result = AssistanceResult::default();
        for index in 0..p.count {
            if *cancel.borrow() {
                return Err(DriverError("Opération annulée".into()));
            }
            let start = u32::from(p.start) + u32::from(index) * u32::from(p.step);
            if start > u16::MAX as u32 {
                return Err(DriverError("La plage dépasse l’adresse 65535".into()));
            }
            let suffix = if p.frame.is_empty() {
                String::new()
            } else {
                format!("@{}", p.frame)
            };
            let base = format!("{}{start}", p.prefix);
            let address = if p.prefix == "CO" || p.prefix == "DI" {
                format!("{base}{suffix}")
            } else {
                format!("{base}:{}:{}{suffix}", p.format, p.order)
            };
            let (parsed, frame) = address::parse_tag_address(&address).map_err(DriverError)?;
            if parsed.format.register_count() > p.step && p.count > 1 {
                return Err(DriverError(
                    "Le pas est inférieur à la taille du format".into(),
                ));
            }
            config::resolve_frame(&self.0.read_frames, &parsed, frame.as_deref())
                .map_err(DriverError)?;
            let io_type = match parsed.format {
                address::DataFormat::Bit => IoType::Bool,
                address::DataFormat::Float32 | address::DataFormat::Float64 => IoType::Float,
                address::DataFormat::StringN(_) => IoType::String,
                _ => IoType::Int,
            };
            result.candidates.push(Candidate {
                reference: address.clone(),
                label: format!("point_{start}"),
                address: Some(address),
                io_type: Some(io_type),
                browsable: false,
            });
        }
        Ok(result)
    }
}

impl Assistant {
    async fn preview(
        &self,
        addresses: Vec<String>,
        cancel: watch::Receiver<bool>,
    ) -> Result<AssistanceResult, DriverError> {
        let mut result = AssistanceResult::default();
        let mut ctx = None;
        let mut buffers = HashMap::new();
        for text in addresses {
            if *cancel.borrow() {
                return Err(DriverError("Opération annulée".into()));
            }
            let value = tokio::time::timeout(Duration::from_secs(3), async {
                let (address, frame_id) = parse_tag_address(&text)?;
                let index = resolve_frame(&self.0.read_frames, &address, frame_id.as_deref())?;
                let frame = &self.0.read_frames[index];
                if !buffers.contains_key(&index) {
                    ensure_connected(&mut ctx, &self.0.host, self.0.port, self.0.unit_id).await?;
                    let buffer = read_frame_buffer(ctx.as_mut().unwrap(), frame)
                        .await
                        .map_err(|e| e.to_string())?;
                    buffers.insert(index, buffer);
                }
                extract_value(&buffers[&index], frame.start, &address)
                    .ok_or_else(|| "Valeur absente".to_string())
            })
            .await
            .unwrap_or_else(|_| Err("Délai de lecture dépassé".into()));
            if value.is_err() {
                ctx = None;
            }
            result.previews.push(ValuePreview::new(text, value));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn assistant() -> Assistant {
        Assistant(serde_json::from_value(serde_json::json!({"host":"localhost","unit_id":1,
            "read_frames":[{"function":"holding_registers","start":0,"quantity":10,"poll_ms":500}]})).unwrap())
    }
    fn request(format: &str, step: u16, count: u16) -> AssistanceRequest {
        AssistanceRequest {
            capability: "range".into(),
            reference: None,
            parameters: serde_json::json!({
            "prefix":"HR","start":0,"count":count,"step":step,"format":format,"order":"BE"}),
        }
    }
    #[tokio::test]
    async fn previews_decode_shared_frame_and_report_bad_addresses() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 12];
            socket.read_exact(&mut request).await.unwrap();
            assert_eq!(request[7], 3); // Read only: holding registers.
            let response = [
                request[0], request[1], 0, 0, 0, 7, 1, 3, 4, 0x12, 0x34, 0, 42,
            ];
            socket.write_all(&response).await.unwrap();
        });
        let assistant = Assistant(serde_json::from_value(serde_json::json!({
            "host":"127.0.0.1", "port":port, "unit_id":1,
            "read_frames":[{"function":"holding_registers", "start":0, "quantity":2, "poll_ms":500}]
        })).unwrap());
        let (_tx, cancel) = watch::channel(false);
        let result = assistant.prepare(AssistanceRequest {
            capability: "preview".into(), reference: None,
            parameters: serde_json::json!({"addresses":["HR0:UINT16:BE", "HR0:UINT16:BE_SWAP", "HR1:INT16:BE", "bad"]}),
        }, cancel).await.unwrap();
        server.await.unwrap();
        assert_eq!(result.previews[0].value, Some(serde_json::json!(0x1234)));
        assert_eq!(result.previews[1].value, Some(serde_json::json!(0x3412)));
        assert_eq!(result.previews[2].value, Some(serde_json::json!(42)));
        assert!(result.previews[3].error.is_some());
        assert!(!result.previews[0].read_at.is_empty());
    }

    #[tokio::test]
    async fn generates_typed_addresses_and_respects_frame_boundaries() {
        let (_tx, cancel) = watch::channel(false);
        let result = assistant()
            .prepare(request("FLOAT32", 2, 5), cancel.clone())
            .await
            .unwrap();
        assert_eq!(result.candidates.len(), 5);
        assert_eq!(
            result.candidates[4].address.as_deref(),
            Some("HR8:FLOAT32:BE")
        );
        assert_eq!(result.candidates[0].io_type, Some(IoType::Float));
        assert!(assistant()
            .prepare(request("FLOAT32", 2, 6), cancel.clone())
            .await
            .is_err());
        assert!(assistant()
            .prepare(request("FLOAT32", 1, 2), cancel.clone())
            .await
            .is_err());
        let result = assistant()
            .prepare(request("INT16", 1, 2), cancel)
            .await
            .unwrap();
        assert_eq!(
            result.candidates[1].address.as_deref(),
            Some("HR1:INT16:BE")
        );
    }
    #[tokio::test]
    async fn preserves_byte_order_for_every_register_format() {
        let (_tx, cancel) = watch::channel(false);
        for format in ["INT16", "UINT16", "INT32", "UINT32", "FLOAT32", "FLOAT64"] {
            for order in ["BE", "LE", "BE_SWAP", "LE_SWAP"] {
                let mut req = request(format, 4, 1);
                req.parameters["order"] = serde_json::json!(order);
                let result = assistant().prepare(req, cancel.clone()).await.unwrap();
                assert_eq!(
                    result.candidates[0].address.as_deref(),
                    Some(format!("HR0:{format}:{order}").as_str())
                );
            }
        }
    }

    #[tokio::test]
    async fn rejects_excessive_ranges_overflow_and_cancelled_requests() {
        let (tx, cancel) = watch::channel(false);
        assert!(assistant()
            .prepare(request("INT16", 1, 1001), cancel.clone())
            .await
            .is_err());
        let mut overflow = request("INT16", 65535, 3);
        overflow.parameters["start"] = serde_json::json!(65535);
        assert!(assistant().prepare(overflow, cancel.clone()).await.is_err());
        tx.send(true).unwrap();
        assert!(assistant()
            .prepare(request("INT16", 1, 1), cancel)
            .await
            .is_err());
    }
}
