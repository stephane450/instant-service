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
//! Pilote BACnet/IP en lecture. Il planifie les lectures et remet les mesures au noyau
//! d'acquisition. Le client rustbac et l'import des Schedule ont leurs propres modules.

mod address;
mod assistance;
mod calendar;
pub(crate) mod exception_transfer;
mod schedule;
pub(crate) mod schedule_diagnostic;
pub(crate) mod schedule_link;
mod wire;

use super::super::{
    driver::{AddressError, AddressHelp, ConfigError, DriverError, DriverFactory, FieldDriver},
    manager::{mark_bad_quality, push_to_context, MappingRuntimeState},
    model::{apply_scaling, MappingDirection, MappingEntry},
    runtime::{DriverDiagnostic, RuntimeReporter},
};
use crate::context::Context;
use address::Address;
use serde::Deserialize;
use std::net::SocketAddrV4;
use std::sync::{atomic::{AtomicU64, Ordering}, Arc};
use crate::lock::Mutex;
use tokio::{
    sync::watch,
    time::{self, Duration, MissedTickBehavior},
};

const MAX_INSTANCE: u32 = 4_194_302;
static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

#[derive(Deserialize)]
struct Config {
    endpoint: SocketAddrV4,
    #[serde(default = "poll_default")]
    poll_ms: u64,
}

fn poll_default() -> u64 {
    5000
}

struct BacnetDriver {
    config: Config,
    reporter: Option<RuntimeReporter>,
    connection_name: Option<String>,
}

pub struct BacnetDriverFactory;

impl DriverFactory for BacnetDriverFactory {
    fn protocol_id(&self) -> &'static str {
        "bacnet_ip"
    }

    fn connection_config_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "required": ["endpoint"],
            "propertyOrder": ["endpoint", "poll_ms"],
            "properties": {
                "endpoint": {"type": "string", "title": "Adresse IPv4 et port", "default": "127.0.0.1:47808"},
                "poll_ms": {"type": "integer", "title": "Période de lecture (ms)", "minimum": 100, "default": 5000}
            }
        })
    }

    fn address_help(&self) -> AddressHelp {
        AddressHelp {
            placeholder: "analog-input:1/present-value".into(),
            example: "analog-input:1/units".into(),
            description: "type:instance/propriété. Indiquez un nom de propriété ou son numéro. Pour lier un StateScheduler, utilisez schedule:instance.".into(),
        }
    }

    fn assistance_capabilities(&self) -> Vec<super::super::assistance::AssistanceCapability> {
        assistance::capabilities()
    }

    fn build_assistance(
        &self,
        raw: serde_json::Value,
    ) -> Result<Box<dyn super::super::assistance::DriverAssistance>, ConfigError> {
        Ok(Box::new(assistance::Assistant(parse_config(raw)?.endpoint)))
    }

    fn build(&self, raw: serde_json::Value) -> Result<Box<dyn FieldDriver>, ConfigError> {
        Ok(Box::new(BacnetDriver {
            config: parse_config(raw)?,
            reporter: None,
            connection_name: None,
        }))
    }
}

fn parse_config(raw: serde_json::Value) -> Result<Config, ConfigError> {
    let config: Config = serde_json::from_value(raw).map_err(|e| ConfigError(e.to_string()))?;
    if config.endpoint.port() == 0 || config.poll_ms < 100 {
        return Err(ConfigError(
            "Adresse IPv4:port et période de lecture d'au moins 100 ms requises".into(),
        ));
    }
    Ok(config)
}

#[async_trait::async_trait]
impl FieldDriver for BacnetDriver {
    fn set_runtime_reporter(&mut self, reporter: RuntimeReporter) {
        self.reporter = Some(reporter);
    }

    fn set_connection_name(&mut self, name: &str) {
        self.connection_name = Some(name.to_owned());
    }

    fn uses_measurement(&self, mapping: &MappingEntry) -> bool {
        !matches!(Address::parse(&mapping.address), Ok(Address::Schedule(_)))
    }

    fn validate_address(&self, address: &str) -> Result<(), AddressError> {
        Address::parse(address).map(|_| ())
    }

    fn validate_mapping(&self, mapping: &MappingEntry) -> Result<(), AddressError> {
        if mapping.direction != MappingDirection::Read {
            return Err(AddressError(
                "Le pilote BACnet/IP fonctionne en lecture seule".into(),
            ));
        }
        if matches!(Address::parse(&mapping.address)?, Address::Schedule(_))
            && (mapping.io_type.is_some() || mapping.scaling.is_some() || mapping.deadband != 0.0)
        {
            return Err(AddressError(
                "Un mapping Schedule ne prend pas de type IO, de mise à l'échelle ou de deadband."
                    .into(),
            ));
        }
        Ok(())
    }

    async fn run(
        &mut self,
        mappings: Vec<MappingEntry>,
        context: Arc<Mutex<Context>>,
        mut shutdown: watch::Receiver<bool>,
    ) -> Result<(), DriverError> {
        let mut points = Vec::new();
        let mut schedules = Vec::new();
        for mapping in mappings {
            let address = self
                .validate_mapping(&mapping)
                .and_then(|_| Address::parse(&mapping.address));
            match address {
                Ok(Address::Schedule(object)) => schedules.push((mapping, object)),
                Ok(Address::Property(address)) => points.push((
                    mapping,
                    address,
                    MappingRuntimeState::with_reporter(self.reporter.clone()),
                )),
                Err(error) => {
                    mark_bad_quality(&context, &mapping);
                    if let Some(reporter) = &self.reporter {
                        reporter.record(&mapping.id, "address", Some(error.to_string()));
                    }
                }
            }
        }
        let client = wire::Client::connect(self.config.endpoint)
            .await
            .map_err(|error| {
                if let Some(reporter) = &self.reporter {
                    reporter.driver_diagnostic(None, Some(DriverDiagnostic::new("bind", &error)));
                }
                DriverError(error)
            })?;
        let client = client.track_polls();
        let label = match self.connection_name.as_deref() {
            Some(name) => format!("'{name}' ({})", self.config.endpoint),
            None => self.config.endpoint.to_string(),
        };
        let mut reachable = None;
        let owner = NEXT_OWNER.fetch_add(1, Ordering::Relaxed);
        let mut timer = time::interval(Duration::from_millis(self.config.poll_ms));
        timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let polling = async {
            loop {
                timer.tick().await;
                for (mapping, point, state) in &mut points {
                    let result = client
                        .read(point.object, point.property)
                        .await
                        .and_then(|value| point.decode(value));
                    if let Some(reporter) = &self.reporter {
                        reporter.driver_diagnostic(
                            Some(&mapping.id),
                            result
                                .as_ref()
                                .err()
                                .map(|error| DriverDiagnostic::new("read_property", error)),
                        );
                        reporter.record(&mapping.id, "protocol", result.as_ref().err().cloned());
                    }
                    match result {
                        Ok(mut value) => {
                            if let Some(scaling) = &mapping.scaling {
                                value = apply_scaling(value, scaling);
                            }
                            push_to_context(&context, mapping, state, value);
                        }
                        Err(_) => mark_bad_quality(&context, mapping),
                    }
                }
                for (mapping, object) in &schedules {
                    let target = &mapping.context_path;
                    let result = schedule::read(&client, *object, owner).await;
                    if let Some(reporter) = &self.reporter {
                        reporter.driver_diagnostic(
                            Some(&mapping.id),
                            result
                                .as_ref()
                                .err()
                                .map(|error| DriverDiagnostic::new("read_schedule", error)),
                        );
                        reporter.record(&mapping.id, "protocol", result.as_ref().err().cloned());
                    }
                    let resolution = schedule::publish(&context, target, owner, result.ok());
                    if let Some(reporter) = &self.reporter {
                        reporter.record(&mapping.id, "resolution", resolution.err());
                    }
                }
                if let Some(result) = client.take_poll_reachability() {
                    let online = result.is_ok();
                    match (&result, reachable) {
                        (Err(error), Some(true)) => {
                            eprintln!("[ERREUR] BACnet/IP : connexion {label} perdue ({error})")
                        }
                        (Err(error), None) => eprintln!(
                            "[ERREUR] BACnet/IP : connexion {label} indisponible ({error})"
                        ),
                        (Ok(()), Some(false)) => {
                            println!("[OK] BACnet/IP : connexion {label} rétablie")
                        }
                        _ => {}
                    }
                    if let Some(reporter) = &self.reporter {
                        reporter.driver_diagnostic(
                            None,
                            result
                                .as_ref()
                                .err()
                                .map(|error| DriverDiagnostic::new("transport", error)),
                        );
                        reporter.connection("connection", result.err());
                    }
                    reachable = Some(online);
                }
            }
        };
        if !*shutdown.borrow() {
            tokio::select! {
                biased;
                _ = shutdown.changed() => {},
                _ = polling => {},
            }
        }
        for (mapping, _) in &schedules {
            let _ = schedule::publish(&context, &mapping.context_path, owner, None);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
