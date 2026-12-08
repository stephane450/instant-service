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
//! Registre des protocoles disponibles (une `DriverFactory` par protocole).
//! Ajouter un protocole = `registry.register(Box::new(MaFactory))` une seule fois,
//! sans toucher au reste du noyau.

use std::collections::HashMap;

use super::driver::DriverFactory;

#[derive(Default)]
pub struct DriverRegistry {
    factories: HashMap<String, Box<dyn DriverFactory>>,
}

impl DriverRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(&mut self, factory: Box<dyn DriverFactory>) {
        self.factories
            .insert(factory.protocol_id().to_string(), factory);
    }

    pub fn get(&self, protocol_id: &str) -> Option<&dyn DriverFactory> {
        self.factories.get(protocol_id).map(|f| f.as_ref())
    }

    pub fn protocol_ids(&self) -> Vec<&str> {
        self.factories.keys().map(|s| s.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acquisition::driver::{
        AddressError, AddressHelp, ConfigError, DriverError, FieldDriver,
    };
    use crate::context::Context;
    use std::sync::Arc;
    use crate::lock::Mutex;
    use tokio::sync::watch;

    struct DummyDriver;

    #[async_trait::async_trait]
    impl FieldDriver for DummyDriver {
        async fn run(
            &mut self,
            _mappings: Vec<crate::acquisition::model::MappingEntry>,
            _context: Arc<Mutex<Context>>,
            _shutdown: watch::Receiver<bool>,
        ) -> Result<(), DriverError> {
            Ok(())
        }

        fn validate_address(&self, _text: &str) -> Result<(), AddressError> {
            Ok(())
        }
    }

    struct DummyFactory;

    impl DriverFactory for DummyFactory {
        fn protocol_id(&self) -> &'static str {
            "dummy"
        }

        fn connection_config_schema(&self) -> serde_json::Value {
            serde_json::json!({})
        }

        fn address_help(&self) -> AddressHelp {
            AddressHelp {
                placeholder: "adresse".to_string(),
                example: "exemple".to_string(),
                description: "driver de test".to_string(),
            }
        }

        fn build(
            &self,
            _raw_config: serde_json::Value,
        ) -> Result<Box<dyn FieldDriver>, ConfigError> {
            Ok(Box::new(DummyDriver))
        }
    }

    #[test]
    fn register_then_resolve_by_protocol_id() {
        let mut registry = DriverRegistry::new();
        assert!(registry.get("dummy").is_none());

        registry.register(Box::new(DummyFactory));

        assert!(registry.get("dummy").is_some());
        assert!(registry.get("inconnu").is_none());
        assert_eq!(registry.protocol_ids(), vec!["dummy"]);
    }
}
