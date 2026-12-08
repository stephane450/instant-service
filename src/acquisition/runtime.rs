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
//! Suivi des états en mémoire, propre à chaque exécution d’une connexion.
//! Lors d’un redémarrage, l’ancien suivi est détaché pour empêcher
//! ses résultats tardifs d’écraser l’état de la nouvelle exécution.
use super::model::MappingEntry;
use serde::Serialize;
use std::{collections::BTreeMap, sync::Arc};
use crate::lock::Mutex;

/// Information native produite par un driver, sans données de configuration.
#[derive(Clone, Debug, Serialize)]
pub struct DriverDiagnostic {
    pub stage: String,
    pub code: String,
    pub observed_at: String,
}

impl DriverDiagnostic {
    pub fn new(stage: &str, code: impl ToString) -> Self {
        Self {
            stage: stage.into(),
            code: code.to_string(),
            observed_at: chrono::Utc::now().to_rfc3339(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct MappingStatus {
    pub id: String,
    pub connection_id: String,
    pub state: String,
    pub errors: BTreeMap<String, String>,
    pub updated_at: String,
    pub diagnostic: Option<DriverDiagnostic>,
    pub last_success: Option<String>,
    #[serde(skip)]
    resolved: bool,
    #[serde(skip)]
    communicated: bool,
}

/// État du transport séparé de celui des points : une erreur de résolution IO
/// ne doit jamais faire apparaître une connexion établie comme interrompue.
#[derive(Clone, Default, Debug, Serialize)]
pub struct ConnectionStatus {
    pub connection_id: String,
    pub state: String,
    pub errors: BTreeMap<String, String>,
    pub diagnostic_code: Option<String>,
    pub diagnostic: Option<DriverDiagnostic>,
    pub last_success: Option<String>,
    pub point_count: usize,
    pub error_count: usize,
}

#[derive(Clone, Default, Debug)]
pub struct RuntimeReporter(
    Arc<Mutex<BTreeMap<String, MappingStatus>>>,
    Arc<Mutex<ConnectionStatus>>,
    Arc<Mutex<Option<Projection>>>,
);

/// Lie le suivi d’une exécution à son instance système et aux notifications WebSocket.
#[derive(Debug)]
struct Projection {
    instance: Arc<Mutex<crate::ast::TemplateInstance>>,
    path: String,
    observer: Option<crate::rest::websocket::observer::ContextObserver>,
}

impl RuntimeReporter {
    /// Rattache l’instance système au suivi courant et publie son état initial.
    pub fn attach_projection(
        &self,
        instance: Arc<Mutex<crate::ast::TemplateInstance>>,
        path: String,
        observer: Option<crate::rest::websocket::observer::ContextObserver>,
    ) {
        *self.2.lock().unwrap() = Some(Projection {
            instance,
            path,
            observer,
        });
        self.publish();
    }
    /// Empêche les résultats tardifs de cette exécution de modifier l’instance.
    pub fn detach_projection(&self) {
        self.2.lock().unwrap().take();
    }
    /// Actualise les champs communs et notifie les changements de valeur.
    /// Les verrous des états doivent être libérés avant cet appel,
    /// car la publication relit un instantané du suivi.
    fn publish(&self) {
        use crate::ast::Value;
        // Ce verrou reste acquis jusqu’à la fin de la publication :
        // le détachement attend donc la dernière mise à jour en cours.
        let projection = self.2.lock().unwrap();
        let Some(projection) = projection.as_ref() else {
            return;
        };
        let status = self.connection_snapshot();
        let fields = [
            ("state", Value::String(status.state)),
            (
                "errors",
                Value::String(
                    status
                        .errors
                        .values()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("; "),
                ),
            ),
            (
                "diagnostic_code",
                Value::String(status.diagnostic_code.unwrap_or_default()),
            ),
            (
                "last_success",
                Value::String(status.last_success.unwrap_or_default()),
            ),
            ("point_count", Value::Integer(status.point_count as i64)),
            ("error_count", Value::Integer(status.error_count as i64)),
        ];
        let json = |v: &Value| match v {
            Value::String(v) => serde_json::json!(v),
            Value::Integer(v) => serde_json::json!(v),
            _ => serde_json::Value::Null,
        };
        let mut instance = projection.instance.lock().unwrap();
        let mut changes = Vec::new();
        for (name, value) in fields {
            let old = instance.fields.insert(name.into(), value.clone());
            changes.push((name, json(&value), old.as_ref().map(json)));
        }
        drop(instance);
        if let Some(observer) = &projection.observer {
            for (name, value, old) in changes {
                observer.notify_change(format!("{}.{}", projection.path, name), value, old);
            }
        }
    }

    pub fn new(mappings: &[MappingEntry], enabled: bool) -> Self {
        Self::for_connection(
            mappings
                .first()
                .map(|m| m.connection_id.as_str())
                .unwrap_or(""),
            mappings,
            enabled,
        )
    }

    pub fn for_connection(id: &str, mappings: &[MappingEntry], enabled: bool) -> Self {
        let reporter = Self::default();
        *reporter.1.lock().unwrap() = ConnectionStatus {
            connection_id: id.into(),
            state: if !enabled {
                "stopped"
            } else if mappings.is_empty() {
                "idle"
            } else {
                "waiting"
            }
            .into(),
            point_count: mappings.len(),
            ..Default::default()
        };
        for mapping in mappings {
            reporter.0.lock().unwrap().insert(
                mapping.id.clone(),
                MappingStatus {
                    id: mapping.id.clone(),
                    connection_id: mapping.connection_id.clone(),
                    state: if enabled { "waiting" } else { "stopped" }.into(),
                    errors: BTreeMap::new(),
                    updated_at: chrono::Utc::now().to_rfc3339(),
                    last_success: None,
                    diagnostic: None,
                    resolved: false,
                    communicated: false,
                },
            );
        }
        reporter
    }

    pub fn record(&self, id: &str, source: &str, error: Option<String>) {
        if error.is_none() && matches!(source, "read" | "write" | "protocol") {
            self.connection_exchange();
        }
        let mut statuses = self.0.lock().unwrap();
        let Some(status) = statuses.get_mut(id) else {
            return;
        };
        if status.state == "stopped" {
            return;
        }
        if let Some(error) = error {
            status.errors.insert(source.into(), error);
        } else {
            status.errors.remove(source);
            if source == "resolution" {
                status.resolved = true;
            }
            if matches!(source, "read" | "write" | "protocol") {
                status.communicated = true;
            }
        }
        status.updated_at = chrono::Utc::now().to_rfc3339();
        status.state = if !status.errors.is_empty() {
            "error"
        } else if status.resolved && status.communicated {
            "ok"
        } else {
            "waiting"
        }
        .into();
        if status.state == "ok" && matches!(source, "resolution" | "read" | "write" | "protocol") {
            status.last_success = Some(status.updated_at.clone());
        }
        drop(statuses);
        self.publish();
    }

    /// Une connexion réussie ne compte pas comme échange de données réussi.
    pub fn connection(&self, source: &str, error: Option<String>) {
        let mut status = self.1.lock().unwrap();
        if status.state == "stopped" {
            return;
        }
        if let Some(error) = error {
            status.errors.insert(source.into(), error);
        } else {
            status.errors.remove(source);
        }
        status.state = if status.errors.is_empty() {
            "connected"
        } else {
            "error"
        }
        .into();
        drop(status);
        self.publish();
    }

    pub fn driver_diagnostic(&self, mapping_id: Option<&str>, diagnostic: Option<DriverDiagnostic>) {
        if let Some(id) = mapping_id {
            if let Some(point) = self.0.lock().unwrap().get_mut(id) {
                if point.state != "stopped" {
                    point.diagnostic = diagnostic;
                }
            }
        } else {
            let mut connection = self.1.lock().unwrap();
            if connection.state != "stopped" {
                connection.diagnostic = diagnostic;
            }
        }
    }

    pub fn diagnostic(&self, code: Option<&str>) {
        let mut status = self.1.lock().unwrap();
        if status.state != "stopped" {
            status.diagnostic_code = code.map(str::to_owned);
        }
        drop(status);
        self.publish();
    }

    fn connection_exchange(&self) {
        let mut status = self.1.lock().unwrap();
        if status.state == "stopped" {
            return;
        }
        status.last_success = Some(chrono::Utc::now().to_rfc3339());
        drop(status);
        self.publish();
    }

    pub fn connection_snapshot(&self) -> ConnectionStatus {
        let errors = self.0.lock().unwrap().values().filter(|p| p.state == "error").count();
        let mut status = self.1.lock().unwrap().clone();
        status.error_count = errors;
        status
    }

    pub fn all(&self, source: &str, error: Option<String>) {
        if source == "lecture" && error.is_none() {
            self.connection_exchange();
        }
        if matches!(source, "driver" | "connexion" | "lecture" | "connection") {
            self.connection(source, error.clone());
        }
        for status in self.snapshot() {
            self.record(&status.id, source, error.clone());
        }
    }

    pub fn stop(&self) {
        {
            let mut status = self.1.lock().unwrap();
            status.state = "stopped".into();
            status.errors.clear();
            status.diagnostic_code = None;
            status.diagnostic = None;
        }
        for status in self.0.lock().unwrap().values_mut() {
            status.state = "stopped".into();
            status.errors.clear();
            status.diagnostic = None;
            status.updated_at = chrono::Utc::now().to_rfc3339();
        }
        self.publish();
    }

    pub fn snapshot(&self) -> Vec<MappingStatus> {
        self.0.lock().unwrap().values().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn reporter() -> RuntimeReporter {
        let mapping = serde_json::from_value(serde_json::json!({
            "id": "temp", "connection_id": "plc", "address": "ns=2;s=temp",
            "context_path": "bt1.temperature.data", "direction": "read", "io_type": "float"
        }))
        .unwrap();
        RuntimeReporter::new(&[mapping], true)
    }

    #[test]
    fn health_requires_resolution_and_communication_and_preserves_other_errors() {
        let reporter = reporter();
        reporter.record("temp", "connection", None);
        assert_eq!(reporter.snapshot()[0].state, "waiting");
        reporter.record("temp", "resolution", Some("Chemin introuvable".into()));
        reporter.record("temp", "read", None);
        assert_eq!(reporter.snapshot()[0].state, "error");
        assert!(reporter.snapshot()[0].last_success.is_none());
        reporter.record("temp", "resolution", None);
        assert_eq!(reporter.snapshot()[0].state, "ok");
        let last_success = reporter.snapshot()[0].last_success.clone();
        reporter.record("temp", "connection", Some("Connexion perdue".into()));
        reporter.record("temp", "resolution", None);
        assert_eq!(reporter.snapshot()[0].state, "error");
        assert_eq!(reporter.snapshot()[0].last_success, last_success);
        reporter.record("temp", "connection", None);
        assert_eq!(reporter.snapshot()[0].state, "ok");
        let json = serde_json::to_value(reporter.snapshot()).unwrap();
        assert!(json[0].get("resolved").is_none());
        reporter.stop();
        reporter.record(
            "temp",
            "connection",
            Some("Late error from stopped task".into()),
        );
        assert_eq!(reporter.snapshot()[0].state, "stopped");
        assert!(reporter.snapshot()[0].errors.is_empty());
    }
    #[test]
    fn connection_health_is_independent_of_context_errors() {
        let reporter = reporter();
        reporter.connection("connection", None);
        reporter.record("temp", "resolution", Some("Chemin introuvable".into()));
        reporter.record("temp", "read", None);
        let connection = reporter.connection_snapshot();
        assert_eq!(connection.state, "connected");
        assert_eq!(connection.error_count, 1);
        assert!(connection.last_success.is_some());
        reporter.connection("connection", Some("Connexion perdue".into()));
        assert_eq!(reporter.connection_snapshot().state, "error");
        reporter.stop();
        reporter.connection("connection", None);
        reporter.record("temp", "read", None);
        assert_eq!(reporter.connection_snapshot().state, "stopped");
        assert_eq!(
            reporter.connection_snapshot().last_success,
            connection.last_success
        );
    }

    #[test]
    fn connections_without_points_remain_visible() {
        let reporter = RuntimeReporter::for_connection("empty", &[], true);
        assert_eq!(reporter.connection_snapshot().state, "idle");
        reporter.all("driver", Some("Configuration invalide".into()));
        assert_eq!(reporter.connection_snapshot().state, "error");
        assert_eq!(reporter.connection_snapshot().connection_id, "empty");
        assert_eq!(reporter.connection_snapshot().point_count, 0);
    }
}
