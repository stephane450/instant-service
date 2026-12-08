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
//! OPC UA acquisition client. Blocking SDK calls run outside Tokio's executor.
use super::super::{driver::*, model::*};
use crate::{
    acquisition::manager::{apply_received_measurement, mark_bad_quality, pull_from_context, MappingRuntimeState},
    context::Context,
};
use opcua::client::prelude::*;
use std::{collections::HashMap, sync::Arc, time::{Duration, Instant}};
use crate::lock::Mutex;
use tokio::sync::watch;

mod config;
use config::Config;

#[path = "opcua_assistance.rs"]
mod assistance;
pub struct OpcuaDriverFactory;
struct Driver {
    config: Config,
    reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
    connection_name: Option<String>,
}
impl DriverFactory for OpcuaDriverFactory {
    fn assistance_capabilities(&self) -> Vec<crate::acquisition::assistance::AssistanceCapability> {
        assistance::capabilities()
    }
    fn build_assistance(
        &self,
        raw: serde_json::Value,
    ) -> Result<Box<dyn crate::acquisition::assistance::DriverAssistance>, ConfigError> {
        Ok(Box::new(assistance::Assistant(Config::parse(raw)?)))
    }

    fn protocol_id(&self) -> &'static str {
        "opcua"
    }
    fn connection_config_schema(&self) -> serde_json::Value {
        config::schema()
    }
    fn address_help(&self) -> AddressHelp {
        AddressHelp {
            placeholder: "ns=2;s=Temperature".into(),
            example: "ns=2;s=Temperature, ns=2;i=1001".into(),
            description:
                "NodeId OPC UA. Connexion anonyme ou identifiant/mot de passe, None ou Basic256Sha256 ; acquisition par polling."
                    .into(),
        }
    }
    fn build(&self, raw: serde_json::Value) -> Result<Box<dyn FieldDriver>, ConfigError> {
        let config = Config::parse(raw)?;
        Ok(Box::new(Driver {
            config,
            reporter: None,
            connection_name: None,
        }))
    }
}
fn node(text: &str) -> Result<NodeId, AddressError> {
    let id: NodeId = text
        .parse()
        .map_err(|_| AddressError(format!("NodeId invalide: {text}")))?;
    if id.is_null() {
        return Err(AddressError("NodeId nul interdit".into()));
    }
    Ok(id)
}
fn decode(v: &Variant) -> Option<FieldValue> {
    Some(match v {
        Variant::Boolean(v) => FieldValue::Boolean(*v),
        Variant::SByte(v) => FieldValue::Integer((*v).into()),
        Variant::Byte(v) => FieldValue::Integer((*v).into()),
        Variant::Int16(v) => FieldValue::Integer((*v).into()),
        Variant::UInt16(v) => FieldValue::Integer((*v).into()),
        Variant::Int32(v) => FieldValue::Integer((*v).into()),
        Variant::UInt32(v) => FieldValue::Integer((*v).into()),
        Variant::Int64(v) => FieldValue::Integer(*v),
        Variant::UInt64(v) => FieldValue::Integer((*v).try_into().ok()?),
        Variant::Float(v) if v.is_finite() => FieldValue::Float((*v).into()),
        Variant::Double(v) if v.is_finite() => FieldValue::Float(*v),
        Variant::String(v) => FieldValue::String(v.as_ref().to_owned()),
        _ => return None,
    })
}
// Preserve the server's scalar wire type; never silently truncate an integer.
fn encode(value: &FieldValue, remote: &Variant) -> Option<Variant> {
    Some(match (value, remote) {
        (FieldValue::Boolean(v), Variant::Boolean(_)) => Variant::Boolean(*v),
        (FieldValue::String(v), Variant::String(_)) => Variant::String(v.as_str().into()),
        (FieldValue::Integer(v), Variant::SByte(_)) => Variant::SByte((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::Byte(_)) => Variant::Byte((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::Int16(_)) => Variant::Int16((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::UInt16(_)) => Variant::UInt16((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::Int32(_)) => Variant::Int32((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::UInt32(_)) => Variant::UInt32((*v).try_into().ok()?),
        (FieldValue::Integer(v), Variant::Int64(_)) => Variant::Int64(*v),
        (FieldValue::Integer(v), Variant::UInt64(_)) => Variant::UInt64((*v).try_into().ok()?),
        (FieldValue::Float(v), Variant::Float(_)) if v.is_finite() && (*v as f32).is_finite() => {
            Variant::Float(*v as f32)
        }
        (FieldValue::Float(v), Variant::Double(_)) if v.is_finite() => Variant::Double(*v),
        _ => return None,
    })
}
fn stopping(rx: &watch::Receiver<bool>) -> bool {
    *rx.borrow() || rx.has_changed().is_err()
}
fn pause(rx: &watch::Receiver<bool>, ms: u64) {
    let start = Instant::now();
    while !stopping(rx) && start.elapsed() < Duration::from_millis(ms) {
        std::thread::sleep(Duration::from_millis(50));
    }
}
// Protocol failures are logged on transitions, like Context resolution failures.
struct HealthErrors {
    connection_id: String,
    errors: HashMap<String, String>,
    reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
}
impl HealthErrors {
    fn diagnostic(&self, mapping_id: Option<&str>, status: Option<(&str, StatusCode)>) {
        if let Some(reporter) = &self.reporter {
            reporter.driver_diagnostic(mapping_id, status.map(|(stage, code)| {
                crate::acquisition::runtime::DriverDiagnostic::new(stage, code)
            }));
        }
    }

    fn report(&mut self, id: &str, error: Option<String>) {
        if let Some(reporter) = &self.reporter {
            if matches!(id, "connexion" | "lecture") {
                if id == "connexion" {
                    // Les codes d'aide sont traduits par l'interface ; le statut brut
                    // reste visible pour diagnostiquer un serveur tiers.
                    let code = error.as_deref().map(|message| {
                        if message.contains("BadTcpEndpointUrlInvalid") {
                            "endpoint_security"
                        } else if message.contains("Certificate") {
                            "certificate"
                        } else if message.contains("Security") {
                            "security"
                        } else {
                            "connection"
                        }
                    });
                    reporter.diagnostic(code);
                }
                reporter.all(id, error.clone());
            } else {
                reporter.record(id, "protocol", error.clone());
            }
        }
        let errors = &mut self.errors;
        if let Some(error) = error {
            if errors.get(id) != Some(&error) {
                eprintln!("[{}] OPC UA {id}: {error}", self.connection_id);
                errors.insert(id.to_owned(), error);
            }
        } else if errors.remove(id).is_some() {
            println!("[{}] OPC UA {id}: communication rétablie", self.connection_id);
        }
    }
}
#[async_trait::async_trait]
impl FieldDriver for Driver {
    fn set_connection_name(&mut self, name: &str) {
        self.connection_name = Some(name.to_owned());
    }
    fn set_runtime_reporter(&mut self, reporter: crate::acquisition::runtime::RuntimeReporter) {
        self.reporter = Some(reporter);
    }
    fn validate_address(&self, text: &str) -> Result<(), AddressError> {
        node(text).map(|_| ())
    }
    async fn run(
        &mut self,
        mappings: Vec<MappingEntry>,
        context: Arc<Mutex<Context>>,
        shutdown: watch::Receiver<bool>,
    ) -> Result<(), DriverError> {
        let config = self.config.clone();
        let reporter = self.reporter.clone();
        let connection_name = self.connection_name.clone();
        match tokio::task::spawn_blocking(move || worker(config, mappings, context, shutdown, reporter, connection_name)).await {
            Ok(result) => result,
            // Une panique du worker est propagée pour que le superviseur relance la
            // connexion au lieu de l'arrêter en erreur.
            Err(error) if error.is_panic() => std::panic::resume_unwind(error.into_panic()),
            Err(error) => Err(DriverError(error.to_string())),
        }
    }
}
fn worker(
    config: Config,
    mappings: Vec<MappingEntry>,
    context: Arc<Mutex<Context>>,
    shutdown: watch::Receiver<bool>,
    reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
    connection_name: Option<String>,
) -> Result<(), DriverError> {
    let connection_id = connection_name.filter(|name| !name.trim().is_empty()).or_else(|| reporter.as_ref()
        .map(|reporter| reporter.connection_snapshot().connection_id)
    )
        .or_else(|| mappings.first().map(|mapping| mapping.connection_id.clone()))
        .unwrap_or_else(|| config.endpoint.clone());
    let mut points = Vec::new();
    for mapping in mappings {
        match node(&mapping.address) {
            Ok(id) => points.push((
                mapping,
                id,
                MappingRuntimeState::with_reporter(reporter.clone()),
                None::<FieldValue>,
            )),
            Err(e) => {
                if let Some(reporter) = &reporter {
                    reporter.record(&mapping.id, "address", Some(e.to_string()));
                }
                eprintln!("[{connection_id}] OPC UA mapping {}: {e}", mapping.id);
            }
        }
    }
    if points.is_empty() {
        return Err(DriverError("aucun mapping OPC UA valide".into()));
    }
    let mode = match config.security_mode.as_str() {
        "Sign" => MessageSecurityMode::Sign,
        "SignAndEncrypt" => MessageSecurityMode::SignAndEncrypt,
        _ => MessageSecurityMode::None,
    };
    let mut client = ClientBuilder::new()
        .application_name("InstantService acquisition")
        .application_uri("urn:instantservice:acquisition:opcua")
        .trust_server_certs(config.trust_server_certs)
        .create_sample_keypair(true)
        .pki_dir(config.pki_path())
        .session_retry_limit(0)
        .client()
        .ok_or_else(|| DriverError("configuration client OPC UA invalide".into()))?;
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
    let mut errors = HealthErrors {
        connection_id,
        errors: HashMap::new(),
        reporter,
    };
    while !stopping(&shutdown) {
        // Unlike connect_to_endpoint_id, this API returns an error when the
        // server has no matching security endpoint instead of unwrapping None.
        match client.connect_to_endpoint_detailed(endpoint.clone(), config.identity()) {
            Err((stage, status)) => {
                errors.diagnostic(None, Some((stage, status)));
                errors.report("connexion", Some(format!("{stage} : {status}")));
            }
            Ok(session) => {
                errors.diagnostic(None, None);
                errors.report("connexion", None);
                let runner = Session::run_async(session.clone());
                for (_, _, _, last) in &mut points {
                    *last = None;
                }
                while !stopping(&shutdown) {
                    let reads: Vec<ReadValueId> = points
                        .iter()
                        .map(|(_, id, _, _)| ReadValueId::from(id.clone()))
                        .collect();
                    let result = session.read().read(&reads, TimestampsToReturn::Both, 0.0);
                    let values = match result {
                        Ok(v) => v,
                        Err(e) => {
                            errors.diagnostic(None, Some(("read", e)));
                            errors.report("lecture", Some(e.to_string()));
                            break;
                        }
                    };
                    errors.diagnostic(None, None);
                    errors.report("lecture", None);
                    for ((mapping, id, state, last), data) in points.iter_mut().zip(values) {
                        if stopping(&shutdown) {
                            break;
                        }
                        if let Some(status) = data.status.filter(|status| !status.is_good()) {
                            errors.diagnostic(Some(&mapping.id), Some(("read", status)));
                            if mapping.direction != MappingDirection::Write {
                                mark_bad_quality(&context, mapping);
                            }
                            errors.report(
                                &mapping.id,
                                Some(format!("{}: {:?}", mapping.address, data.status)),
                            );
                            continue;
                        }
                        errors.diagnostic(Some(&mapping.id), None);
                        let Some(remote) = data.value else {
                            errors.report(&mapping.id, Some("valeur absente".into()));
                            continue;
                        };
                        // Write before read: a local command must not be overwritten by polling.
                        let mut pending_write = false;
                        if mapping.direction == MappingDirection::Write
                            || (mapping.direction == MappingDirection::Bidirectional
                                && last.is_some())
                        {
                            if let Some(local) = pull_from_context(&context, mapping, state) {
                                if exceeds_deadband(last.as_ref(), &local, mapping.deadband) {
                                    pending_write = true;
                                    let raw = if let Some(s) = &mapping.scaling {
                                        apply_scaling(
                                            local.clone(),
                                            &ScalingConfig {
                                                enabled: s.enabled,
                                                raw_min: s.eng_min,
                                                raw_max: s.eng_max,
                                                eng_min: s.raw_min,
                                                eng_max: s.raw_max,
                                                clamp: s.clamp,
                                            },
                                        )
                                    } else {
                                        local.clone()
                                    };
                                    if let Some(value) = encode(&raw, &remote) {
                                        let write = WriteValue {
                                            node_id: id.clone(),
                                            attribute_id: AttributeId::Value as u32,
                                            index_range: UAString::null(),
                                            value: DataValue::value_only(value),
                                        };
                                        match session.read().write(&[write]) {
                                            Ok(statuses)
                                                if statuses
                                                    .first()
                                                    .map(|s| s.is_good())
                                                    .unwrap_or(false) =>
                                            {
                                                *last = Some(local);
                                                errors.report(&mapping.id, None);
                                            }
                                            other => errors.report(
                                                &mapping.id,
                                                Some(format!(
                                                    "écriture {}: {:?}",
                                                    mapping.address, other
                                                )),
                                            ),
                                        }
                                    } else {
                                        errors.report(
                                            &mapping.id,
                                            Some(format!(
                                                "type incompatible pour {}",
                                                mapping.address
                                            )),
                                        );
                                    }
                                }
                            }
                        }
                        if mapping.direction != MappingDirection::Write {
                            if let Some(mut value) = decode(&remote) {
                                errors.report(&mapping.id, None);
                                if let Some(s) = &mapping.scaling {
                                    value = apply_scaling(value, s);
                                }
                                let update_data = !pending_write
                                    && (exceeds_deadband(last.as_ref(), &value, mapping.deadband)
                                        || state.needs_resolution());
                                if update_data {
                                    *last = Some(value.clone());
                                }
                                apply_received_measurement(&context, mapping, state, value, update_data);
                            } else {
                                errors.report(
                                    &mapping.id,
                                    Some("type OPC UA non pris en charge".into()),
                                );
                            }
                        }
                    }
                    pause(&shutdown, config.poll_ms);
                }
                drop(runner);
                session.read().disconnect();
            }
        }
        pause(&shutdown, config.reconnect_ms);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_config_and_node_ids() {
        let factory = OpcuaDriverFactory;
        assert!(factory
            .build(serde_json::json!({"endpoint":"opc.tcp://localhost:4840","poll_ms":0}))
            .is_err());
        assert!(factory
            .build(serde_json::json!({"endpoint":"https://localhost"}))
            .is_err());
        let driver = factory
            .build(serde_json::json!({"endpoint":"opc.tcp://localhost:4840"}))
            .unwrap();
        assert!(driver.validate_address("ns=2;s=Temperature").is_ok());
        assert!(driver.validate_address("ns=2;i=42").is_ok());
        assert!(driver.validate_address("invalid").is_err());
        assert!(driver.validate_address("i=0").is_err());
    }
    #[test]
    fn conversions_preserve_wire_type_and_reject_overflow() {
        assert!(
            matches!(encode(&FieldValue::Float(2.5), &Variant::Float(0.0)), Some(Variant::Float(v)) if v == 2.5)
        );
        assert!(encode(&FieldValue::Integer(256), &Variant::Byte(0)).is_none());
        assert!(encode(&FieldValue::Integer(-1), &Variant::UInt32(0)).is_none());
        assert!(decode(&Variant::UInt64(u64::MAX)).is_none());
        assert!(decode(&Variant::Double(f64::NAN)).is_none());
        for value in [
            Variant::Boolean(true),
            Variant::Int32(42),
            Variant::Double(1.5),
            Variant::String("test".into()),
        ] {
            assert_eq!(encode(&decode(&value).unwrap(), &value), Some(value));
        }
    }
}

#[cfg(test)]
mod authentication_tests {
    use super::*;
    #[test]
    fn validates_authentication_and_preserves_anonymous_default() {
        let factory = OpcuaDriverFactory;
        let absent =
            Config::parse(serde_json::json!({"endpoint":"opc.tcp://localhost:4840"})).unwrap();
        for path in ["", "   "] {
            let config = Config::parse(
                serde_json::json!({"endpoint":"opc.tcp://localhost:4840", "pki_dir":path}),
            )
            .unwrap();
            assert_eq!(config.pki_path(), absent.pki_path());
        }
        let explicit = Config::parse(
            serde_json::json!({"endpoint":"opc.tcp://localhost:4840", "pki_dir":"custom-pki"}),
        )
        .unwrap();
        assert_eq!(explicit.pki_path(), "custom-pki");
        assert!(factory
            .build(serde_json::json!({"endpoint":"opc.tcp://localhost:4840"}))
            .is_ok());
        for raw in [
            serde_json::json!({"authentication":"invalid"}),
            serde_json::json!({"authentication":"username","username":"user","password":"secret"}),
            serde_json::json!({"authentication":"username","username":"","password":"secret","security_mode":"SignAndEncrypt"}),
        ] {
            let mut raw = raw;
            raw["endpoint"] = "opc.tcp://localhost:4840".into();
            assert!(factory.build(raw).is_err());
        }
        let raw = serde_json::json!({"endpoint":"opc.tcp://localhost:4840","authentication":"username","username":"user","password":"secret","security_mode":"SignAndEncrypt"});
        assert!(factory.build(raw.clone()).is_ok());
        assert!(factory.build_assistance(raw).is_ok());
    }
}
