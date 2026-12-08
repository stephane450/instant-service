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

//! Prépare et applique une modification Acquisition après validation explicite.
use super::service::{ErrorKind, ServiceError};
use crate::acquisition::{self, validation, AcquisitionManager, ConnectionConfig, MappingEntry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

// Verrou partagé avec les routes d’écriture directe et d’application d’un lot.
static CONFIG_WRITE: crate::lock::Mutex<()> = crate::lock::Mutex::new(());

pub(crate) fn configuration_write() -> Result<crate::lock::MutexGuard<'static, ()>, ServiceError> {
    CONFIG_WRITE
        .lock()
        .map_err(|_| (ErrorKind::Internal, "Configuration verrouillée".into()))
}

/// Redémarre la connexion `connection_id` avec la liste de mappings à jour (no-op si
/// la connexion n'existe pas/plus — un mapping orphelin reste persisté mais inactif).
pub(crate) fn restart_connection_if_known(
    manager: &AcquisitionManager,
    connections: &acquisition::config::AcquisitionConnections,
    mappings: &[MappingEntry],
    connection_id: &str,
) {
    if let Some(connection) = connections
        .connections
        .iter()
        .find(|c| c.id == connection_id)
        .cloned()
    {
        let for_connection = mappings
            .iter()
            .filter(|m| m.connection_id == connection_id)
            .cloned()
            .collect();
        manager.start_connection(connection, for_connection);
    }
}

fn save_err(e: std::io::Error) -> ServiceError {
    (ErrorKind::Internal, format!("Erreur de sauvegarde: {}", e))
}

fn connections_path() -> String {
    acquisition::config::AcquisitionConnections::path()
}

fn mappings_path() -> String {
    acquisition::config::AcquisitionMappings::path()
}

#[derive(Clone, Copy)]
pub(crate) struct EditRights {
    pub connections: bool,
    pub mappings: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum Action {
    CreateConnection,
    UpdateConnection,
    DeleteConnection,
    CreateMapping,
    UpdateMapping,
    DeleteMapping,
}

impl Action {
    fn connection(self) -> bool {
        matches!(
            self,
            Self::CreateConnection | Self::UpdateConnection | Self::DeleteConnection
        )
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    action: Action,
    #[serde(default)]
    id: String,
    fields: Option<serde_json::Map<String, Value>>,
    source_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RequestedChanges {
    One(Change),
    Many(Vec<Change>),
}

pub(crate) struct PreparedChanges {
    changes: Vec<Change>,
    baseline: Baseline,
}

struct Plan {
    connections: acquisition::config::AcquisitionConnections,
    mappings: acquisition::config::AcquisitionMappings,
    before: Option<Value>,
    after: Option<Value>,
    affected: Vec<String>,
}

fn invalid(message: impl Into<String>) -> ServiceError {
    (ErrorKind::Invalid, message.into())
}

pub(crate) fn public_connection(
    connection: &ConnectionConfig,
    manager: &AcquisitionManager,
) -> Value {
    let mut result = json!(connection);
    let schema = manager
        .registry()
        .get(&connection.protocol)
        .map(|factory| factory.connection_config_schema());
    let mut visible = serde_json::Map::new();
    if let Some(config) = connection.config.as_object() {
        for (key, value) in config {
            let property = schema
                .as_ref()
                .and_then(|entry| entry["properties"].get(key));
            let format = property.and_then(|entry| entry["format"].as_str());
            // Seuls les paramètres scalaires déclarés et sans format secret sont exposés.
            if property.is_some()
                && format != Some("password")
                && ![
                    "password",
                    "secret",
                    "token",
                    "credential",
                    "key",
                    "username",
                ]
                .iter()
                .any(|term| key.to_ascii_lowercase().contains(term))
                && (value.is_number()
                    || value.is_boolean()
                    || value.as_str().is_some_and(|s| !s.contains('@')))
            {
                visible.insert(key.clone(), value.clone());
            }
        }
    }
    result["config"] = Value::Object(visible);
    result
}

pub(crate) type Configuration = (
    acquisition::config::AcquisitionConnections,
    acquisition::config::AcquisitionMappings,
);

fn configuration() -> Result<Configuration, ServiceError> {
    fn load<T: Default>(
        path: &str,
        read: impl FnOnce(&str) -> Result<T, Box<dyn std::error::Error>>,
    ) -> Result<T, ServiceError> {
        match read(path) {
            Ok(value) => Ok(value),
            Err(error)
                if error
                    .downcast_ref::<std::io::Error>()
                    .is_some_and(|error| error.kind() == std::io::ErrorKind::NotFound) =>
            {
                Ok(T::default())
            }
            Err(_) => Err((
                ErrorKind::Internal,
                "Impossible de lire la configuration Acquisition.".into(),
            )),
        }
    }
    let connections = load(&connections_path(), acquisition::config::AcquisitionConnections::load)?;
    let mut mappings = load(&mappings_path(), acquisition::config::AcquisitionMappings::load)?;
    mappings.import_legacy_links(&connections);
    Ok((connections, mappings))
}

#[derive(PartialEq, Eq)]
pub(crate) struct Baseline(Value);

pub(crate) fn baseline(
    connections: &acquisition::config::AcquisitionConnections,
    mappings: &acquisition::config::AcquisitionMappings,
) -> Baseline {
    Baseline(json!([connections.connections, mappings.mappings]))
}

pub(crate) fn with_snapshot<T>(read: impl FnOnce(Configuration) -> T) -> Result<T, ServiceError> {
    let _write = configuration_write()?;
    Ok(read(configuration()?))
}

fn fields(
    change: &Change,
    allowed: &[&str],
) -> Result<serde_json::Map<String, Value>, ServiceError> {
    let fields = change
        .fields
        .clone()
        .ok_or_else(|| invalid("Les champs de la modification sont requis."))?;
    if fields.is_empty() || fields.keys().any(|key| !allowed.contains(&key.as_str())) {
        return Err(invalid(
            "La proposition contient des champs inconnus ou protégés.",
        ));
    }
    Ok(fields)
}

fn plan(
    change: &Change,
    manager: &AcquisitionManager,
    rights: EditRights,
    configuration: Configuration,
) -> Result<Plan, ServiceError> {
    let (mut connections, mut mappings) = configuration;
    let (allowed, right) = if change.action.connection() {
        (rights.connections, "acquisition.edit_connections")
    } else {
        (rights.mappings, "acquisition.edit_mappings")
    };
    if !allowed {
        return Err((ErrorKind::Forbidden, format!("Droit manquant: '{}'", right)));
    }
    if change.id.trim().is_empty() || change.id.len() > 200 {
        return Err(invalid("Identifiant Acquisition invalide."));
    }
    if change.source_id.is_some() && !matches!(change.action, Action::CreateConnection) {
        return Err(invalid(
            "La copie est réservée à la création d’une connexion.",
        ));
    }
    let mut affected = Vec::new();
    let (before, after) = if change.action.connection() {
        let index = connections
            .connections
            .iter()
            .position(|entry| entry.id == change.id);
        let old = index.map(|index| &connections.connections[index]);
        let before = old.map(|entry| public_connection(entry, manager));
        match change.action {
            Action::DeleteConnection => {
                let index = index.ok_or_else(|| invalid("Connexion introuvable."))?;
                let dependencies = mappings
                    .mappings
                    .iter()
                    .filter(|point| point.connection_id == change.id)
                    .count();
                if dependencies != 0 {
                    return Err(invalid(format!(
                        "La connexion « {} » est encore utilisée par {dependencies} mapping(s). Déplacez ou supprimez ces mappings avant de supprimer la connexion.",
                        change.id
                    )));
                }
                connections.connections.remove(index);
                (before, None)
            }
            Action::CreateConnection | Action::UpdateConnection => {
                acquisition::model::validate_connection_id(&change.id).map_err(invalid)?;
                if matches!(change.action, Action::CreateConnection) == index.is_some() {
                    return Err(invalid(
                        "La connexion existe déjà ou la cible à modifier est introuvable.",
                    ));
                }
                let source = change
                    .source_id
                    .as_deref()
                    .map(|id| {
                        connections
                            .connections
                            .iter()
                            .find(|entry| entry.id == id)
                            .ok_or_else(|| invalid("Connexion source introuvable."))
                    })
                    .transpose()?;
                let mut patch = if source.is_some() {
                    if change.fields.is_some() {
                        fields(change, &["name", "enabled", "config"])?
                    } else {
                        Default::default()
                    }
                } else {
                    fields(change, &["name", "protocol", "enabled", "config"])?
                };
                let mut value = old.map_or_else(
                    || json!({"id": change.id, "config": {}}),
                    |entry| json!(entry),
                );
                if let Some(source) = source {
                    value = json!(source);
                    value["id"] = json!(change.id);
                    value["name"] = json!(change.id);
                }
                if let Some(config) = patch.remove("config") {
                    let updates = config
                        .as_object()
                        .ok_or_else(|| invalid("Configuration de protocole invalide."))?;
                    let protocol_changes = patch
                        .get("protocol")
                        .is_some_and(|protocol| protocol != &value["protocol"]);
                    if protocol_changes || !value["config"].is_object() {
                        value["config"] = json!({});
                    }
                    value["config"]
                        .as_object_mut()
                        .unwrap()
                        .extend(updates.clone());
                }
                value.as_object_mut().unwrap().extend(patch);
                let entry: ConnectionConfig = serde_json::from_value(value)
                    .map_err(|_| invalid("Configuration de connexion incomplète."))?;
                let factory = manager
                    .registry()
                    .get(&entry.protocol)
                    .ok_or_else(|| invalid("Protocole inconnu."))?;
                let schema = factory.connection_config_schema();
                if let Some(patch) = change
                    .fields
                    .as_ref()
                    .and_then(|fields| fields.get("config"))
                    .and_then(Value::as_object)
                {
                    let public = public_connection(&entry, manager);
                    if patch.keys().any(|key| {
                        schema["properties"]
                            .get(key)
                            .is_none_or(|property| property["format"] == "password")
                            || public["config"].get(key).is_none()
                    }) {
                        return Err(invalid("Certains paramètres doivent être renseignés dans le formulaire de connexion."));
                    }
                }
                factory
                    .build(entry.config.clone())
                    .map_err(|_| invalid("Le driver a refusé la configuration de connexion."))?;
                let after = public_connection(&entry, manager);
                if let Some(index) = index {
                    connections.connections[index] = entry;
                } else {
                    connections.connections.push(entry);
                }
                let points: Vec<_> = mappings
                    .mappings
                    .iter()
                    .filter(|point| point.connection_id == change.id)
                    .cloned()
                    .collect();
                validate_mappings(&points, &connections, manager)?;
                affected.push(change.id.clone());
                (before, Some(after))
            }
            _ => unreachable!(),
        }
    } else {
        let index = mappings
            .mappings
            .iter()
            .position(|entry| entry.id == change.id);
        let old = index.map(|index| &mappings.mappings[index]);
        let before = old.map(|entry| json!(entry));
        if let Some(old) = old {
            affected.push(old.connection_id.clone());
        }
        match change.action {
            Action::DeleteMapping => {
                mappings
                    .mappings
                    .remove(index.ok_or_else(|| invalid("Mapping introuvable."))?);
                (before, None)
            }
            Action::CreateMapping | Action::UpdateMapping => {
                if matches!(change.action, Action::CreateMapping) == index.is_some() {
                    return Err(invalid(
                        "Le mapping existe déjà ou la cible à modifier est introuvable.",
                    ));
                }
                let patch = fields(
                    change,
                    &[
                        "connection_id",
                        "address",
                        "context_path",
                        "direction",
                        "io_type",
                        "scaling",
                        "deadband",
                        "description",
                    ],
                )?;
                let mut value = before.clone().unwrap_or_else(|| json!({"id": change.id}));
                value.as_object_mut().unwrap().extend(patch);
                let entry: MappingEntry = serde_json::from_value(value)
                    .map_err(|_| invalid("Configuration de mapping incomplète."))?;
                validate_mappings(std::slice::from_ref(&entry), &connections, manager)?;
                if !affected.contains(&entry.connection_id) {
                    affected.push(entry.connection_id.clone());
                }
                let after = json!(entry);
                if let Some(index) = index {
                    mappings.mappings[index] = entry;
                } else {
                    mappings.mappings.push(entry);
                }
                (before, Some(after))
            }
            _ => unreachable!(),
        }
    };
    Ok(Plan {
        connections,
        mappings,
        before,
        after,
        affected,
    })
}

fn validate_mappings(
    points: &[MappingEntry],
    connections: &acquisition::config::AcquisitionConnections,
    manager: &AcquisitionManager,
) -> Result<(), ServiceError> {
    let issues = validation::inspect(points, connections, manager.registry());
    if let Some(issue) = issues.first() {
        return Err(invalid(format!("Mapping {} : {}", issue.id, issue.message)));
    }
    Ok(())
}

/// Valide toutes les opérations en mémoire avant de toucher aux fichiers Acquisition.
fn plan_changes(
    changes: &[Change],
    manager: &AcquisitionManager,
    rights: EditRights,
    mut configuration: Configuration,
) -> Result<(Configuration, Vec<Value>, Vec<String>), ServiceError> {
    if changes.is_empty() {
        return Err(invalid("La proposition ne contient aucune modification."));
    }
    if changes.len() > 1 {
        let connections = changes[0].action.connection();
        if changes.iter().any(|change| change.action.connection() != connections) {
            return Err(invalid(
                "Un lot doit regrouper des opérations sur des connexions ou des opérations sur des mappings.",
            ));
        }
        let target = if connections { "La connexion" } else { "Le mapping" };
        let mut ids = std::collections::HashSet::with_capacity(changes.len());
        for change in changes {
            if !ids.insert(&change.id) {
                return Err(invalid(format!(
                    "{target} « {} » figure plusieurs fois dans le lot.",
                    change.id
                )));
            }
        }
    }
    let mut reviews = Vec::with_capacity(changes.len());
    let mut affected = Vec::new();
    // Une connexion source reste disponible pour les copies jusqu’à la fin du lot.
    let (retained, deletions): (Vec<_>, Vec<_>) = changes
        .iter()
        .partition(|change| !matches!(change.action, Action::DeleteConnection));
    for change in retained.into_iter().chain(deletions) {
        let planned =
            plan(change, manager, rights, configuration).map_err(|(status, reason)| {
                if changes.len() > 1 {
                    let target = if change.action.connection() { "Connexion" } else { "Mapping" };
                    (status, format!("{target} « {} » : {reason}", change.id))
                } else {
                    (status, reason)
                }
            })?;
        configuration = (planned.connections, planned.mappings);
        affected.extend(planned.affected);
        reviews.push(json!({
            "action": change.action,
            "before": planned.before,
            "after": planned.after,
            "source_id": change.source_id
        }));
    }
    if changes.len() > 1
        && changes.iter().any(|change| matches!(change.action, Action::CreateMapping | Action::UpdateMapping))
    {
        validate_mappings(&configuration.1.mappings, &configuration.0, manager)?;
    }
    let mut restarted = std::collections::HashSet::new();
    affected.retain(|id| restarted.insert(id.clone()));
    Ok((configuration, reviews, affected))
}

pub(crate) fn prepare(
    raw: &str,
    expected: Baseline,
    manager: &AcquisitionManager,
    rights: EditRights,
) -> Result<(PreparedChanges, Value), ServiceError> {
    let request =
        serde_json::from_str(raw).map_err(|_| invalid("Format de modification invalide."))?;
    let mut changes = match request {
        RequestedChanges::One(change) => vec![change],
        RequestedChanges::Many(changes) => changes,
    };
    for change in &mut changes {
        if matches!(change.action, Action::CreateMapping) {
            change.id = Uuid::new_v4().to_string();
        }
    }
    let _write = configuration_write()?;
    let configuration = check_baseline(&expected)?;
    let (_, mut reviews, _) = plan_changes(&changes, manager, rights, configuration)?;
    let review = if reviews.len() == 1 {
        reviews.pop().unwrap()
    } else {
        let first = changes[0].action;
        let action = if changes.iter().any(|change| change.action != first) {
            if first.connection() { "connection_changes" } else { "mapping_changes" }
        } else {
            match first {
                Action::CreateConnection => "create_connections",
                Action::UpdateConnection => "update_connections",
                Action::DeleteConnection => "delete_connections",
                Action::CreateMapping => "create_mappings",
                Action::UpdateMapping => "update_mappings",
                Action::DeleteMapping => "delete_mappings",
            }
        };
        json!({"action": action, "items": reviews})
    };
    Ok((
        PreparedChanges {
            changes,
            baseline: expected,
        },
        review,
    ))
}

fn check_baseline(expected: &Baseline) -> Result<Configuration, ServiceError> {
    let configuration = configuration()?;
    check_unchanged(&baseline(&configuration.0, &configuration.1), expected)?;
    Ok(configuration)
}

fn check_unchanged(current: &Baseline, expected: &Baseline) -> Result<(), ServiceError> {
    if current != expected {
        return Err((
            ErrorKind::Conflict,
            "La configuration Acquisition a changé. Demandez une nouvelle proposition.".into(),
        ));
    }
    Ok(())
}

impl PreparedChanges {
    pub(crate) fn check_baseline(&self, current: &Baseline) -> Result<(), ServiceError> {
        check_unchanged(current, &self.baseline)
    }

    pub(crate) fn apply(
        &self,
        manager: &AcquisitionManager,
        rights: EditRights,
    ) -> Result<(), ServiceError> {
        let _write = configuration_write()?;
        let configuration = check_baseline(&self.baseline)?;
        let ((connections, mappings), _, affected) =
            plan_changes(&self.changes, manager, rights, configuration)?;
        let first = &self.changes[0];
        if first.action.connection() {
            connections.save(&connections_path()).map_err(save_err)?;
            for change in &self.changes {
                if matches!(change.action, Action::DeleteConnection) {
                    manager.remove_connection(&change.id);
                }
            }
        } else {
            mappings.save(&mappings_path()).map_err(save_err)?;
        }
        for id in affected {
            restart_connection_if_known(manager, &connections, &mappings.mappings, &id);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acquisition::{drivers::opcua::OpcuaDriverFactory, registry::DriverRegistry};
    use std::sync::Arc;

    #[test]
    fn acquisition_review_validates_crud_and_preserves_driver_secrets() {
        let mut registry = DriverRegistry::new();
        registry.register(Box::new(OpcuaDriverFactory));
        let manager = AcquisitionManager::new(
            registry,
            Arc::new(crate::lock::Mutex::new(crate::context::Context::with_source(
                String::new(),
            ))),
        );
        let mut rights = EditRights {
            connections: true,
            mappings: true,
        };
        let change = |action: &str, id: &str, fields: Value| {
            serde_json::from_value::<Change>(json!({"action": action, "id": id, "fields": fields}))
                .unwrap()
        };
        let create = change(
            "create_connection",
            "plc",
            json!({
                "name": "Automate", "protocol": "opcua", "config": {"endpoint": "opc.tcp://localhost:4840"}
            }),
        );
        let staged = plan(&create, &manager, rights, Default::default()).unwrap();
        assert!(staged.before.is_none());
        let mut protected = staged.connections.clone();
        let configuration = &mut protected.connections[0].config;
        configuration["authentication"] = json!("username");
        configuration["security_mode"] = json!("SignAndEncrypt");
        configuration["username"] = json!("operateur");
        configuration["password"] = json!("secret-de-test");
        let copy: Change = serde_json::from_value(json!({
            "action": "create_connection", "id": "plc2", "source_id": "plc"
        }))
        .unwrap();
        let duplicated = plan(
            &copy,
            &manager,
            rights,
            (protected.clone(), Default::default()),
        )
        .unwrap();
        assert_eq!(
            duplicated.connections.connections[1].config,
            protected.connections[0].config
        );
        let review = duplicated.after.unwrap();
        assert_eq!(review["name"], "plc2");
        assert!(review["config"].get("password").is_none());
        assert!(review["config"].get("username").is_none());
        let copy_to = |id: &str, endpoint: &str| {
            serde_json::from_value::<Change>(json!({
                "action": "create_connection", "id": id, "source_id": "plc",
                "fields": {"config": {"endpoint": endpoint}}
            }))
            .unwrap()
        };
        let batch = [
            copy_to("plc2", "opc.tcp://127.0.0.2:4840"),
            copy_to("plc3", "opc.tcp://127.0.0.3:4840"),
        ];
        let configuration = (protected, Default::default());
        let ((connections, _), reviews, affected) =
            plan_changes(&batch, &manager, rights, configuration.clone()).unwrap();
        assert_eq!(connections.connections.len(), 3);
        assert_eq!(affected, ["plc2", "plc3"]);
        assert_eq!(
            reviews[0]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.2:4840"
        );
        assert_eq!(
            reviews[1]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.3:4840"
        );
        assert!(reviews
            .iter()
            .all(|review| review["after"]["config"].get("password").is_none()));
        assert!(connections.connections[1..]
            .iter()
            .all(|entry| entry.config["password"] == "secret-de-test"));
        let update = |id, endpoint| {
            change(
                "update_connection",
                id,
                json!({
                    "config": {"endpoint": endpoint}
                }),
            )
        };
        let configured = (connections, Default::default());
        let edits = [
            update("plc2", "opc.tcp://127.0.0.20:4840"),
            update("plc3", "opc.tcp://127.0.0.30:4840"),
        ];
        let ((updated, _), reviews, _) =
            plan_changes(&edits, &manager, rights, configured.clone()).unwrap();
        assert_eq!(updated.connections.len(), 3);
        assert_eq!(
            reviews[0]["before"]["config"]["endpoint"],
            "opc.tcp://127.0.0.2:4840"
        );
        assert_eq!(
            reviews[0]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.20:4840"
        );
        assert_eq!(
            reviews[1]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.30:4840"
        );
        assert_eq!(updated.connections[1].config["password"], "secret-de-test");
        let mixed = [
            update("plc2", "opc.tcp://127.0.0.20:4840"),
            copy_to("plc4", "opc.tcp://127.0.0.4:4840"),
        ];
        let ((mixed_connections, _), mixed_reviews, affected) =
            plan_changes(&mixed, &manager, rights, configured.clone()).unwrap();
        assert_eq!(mixed_connections.connections.len(), 4);
        assert_eq!(affected, ["plc2", "plc4"]);
        assert_eq!(
            mixed_reviews[0]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.20:4840"
        );
        assert_eq!(
            mixed_reviews[1]["after"]["config"]["endpoint"],
            "opc.tcp://127.0.0.4:4840"
        );
        assert!(mixed_reviews[1]["before"].is_null());
        let invalid_mixed = [
            update("plc2", "opc.tcp://127.0.0.20:4840"),
            copy_to("plc4", "invalide"),
        ];
        assert!(plan_changes(&invalid_mixed, &manager, rights, configured.clone()).is_err());
        let duplicated_edit = [
            update("plc2", "opc.tcp://127.0.0.20:4840"),
            update("plc2", "opc.tcp://127.0.0.30:4840"),
        ];
        assert!(plan_changes(&duplicated_edit, &manager, rights, configured).is_err());
        let duplicate = [
            copy_to("plc2", "opc.tcp://127.0.0.2:4840"),
            copy_to("plc2", "opc.tcp://127.0.0.3:4840"),
        ];
        assert!(plan_changes(&duplicate, &manager, rights, configuration.clone()).is_err());
        assert_eq!(configuration.0.connections.len(), 1);
        let invalid = [
            copy_to("plc2", "opc.tcp://127.0.0.2:4840"),
            copy_to("plc3", "invalide"),
        ];
        assert!(plan_changes(&invalid, &manager, rights, configuration).is_err());
        let patch = change(
            "update_connection",
            "plc",
            json!({"config": {"poll_ms": 250}}),
        );
        let staged = plan(
            &patch,
            &manager,
            rights,
            (staged.connections, staged.mappings),
        )
        .unwrap();
        assert_eq!(staged.after.unwrap()["config"]["poll_ms"], 250);
        let mapping = change(
            "create_mapping",
            "point",
            json!({
                "connection_id": "plc", "address": "ns=2;s=Temperature",
                "context_path": "capteurs.temperature", "direction": "read"
            }),
        );
        let staged = plan(
            &mapping,
            &manager,
            rights,
            (staged.connections, staged.mappings),
        )
        .unwrap();
        let delete = change("delete_connection", "plc", Value::Null);
        let config = (staged.connections, staged.mappings);
        assert!(plan(&delete, &manager, rights, config.clone()).is_err());
        let extra = copy_to("plc2", "opc.tcp://127.0.0.2:4840");
        let with_delete = [extra, change("delete_connection", "plc", Value::Null)];
        let (_, reason) = plan_changes(&with_delete, &manager, rights, config.clone())
            .err()
            .unwrap();
        assert!(reason.contains("1 mapping"));
        let config_without_mappings = (config.0.clone(), Default::default());
        let ((connections, _), reviews, _) =
            plan_changes(&with_delete, &manager, rights, config_without_mappings).unwrap();
        assert_eq!(connections.connections.len(), 1);
        assert_eq!(connections.connections[0].id, "plc2");
        assert_eq!(reviews[1]["action"], "delete_connection");
        let edit = change(
            "update_mapping",
            "point",
            json!({"context_path": "capteurs.mesure"}),
        );
        let staged = plan(&edit, &manager, rights, config).unwrap();
        assert_eq!(staged.after.unwrap()["context_path"], "capteurs.mesure");
        let mut batch_config = (staged.connections.clone(), staged.mappings.clone());
        let mut removals = Vec::new();
        for index in 0..40 {
            let id = format!("inva-{index}");
            let mut point = batch_config.1.mappings[0].clone();
            point.id = id.clone();
            point.context_path = format!("capteurs.inva{index}");
            batch_config.1.mappings.push(point);
            removals.push(change("delete_mapping", &id, Value::Null));
        }
        let ((connections, mappings), reviews, affected) =
            plan_changes(&removals, &manager, rights, batch_config.clone()).unwrap();
        assert_eq!(connections.connections.len(), 1);
        assert_eq!(mappings.mappings.len(), 1);
        assert_eq!(mappings.mappings[0].id, "point");
        assert_eq!(reviews.len(), 40);
        assert_eq!(affected, ["plc"]);
        removals.push(change("delete_mapping", "introuvable", Value::Null));
        assert!(plan_changes(&removals, &manager, rights, batch_config.clone()).is_err());

        let mixed = [
            change("delete_mapping", "inva-0", Value::Null),
            change("update_mapping", "inva-1", json!({"context_path": "capteurs.corrige"})),
            change("create_mapping", "new", json!({
                "connection_id": "plc", "address": "ns=2;s=New",
                "context_path": "capteurs.nouveau", "direction": "read"
            })),
        ];
        let ((_, mappings), reviews, affected) =
            plan_changes(&mixed, &manager, rights, batch_config).unwrap();
        assert_eq!(affected, ["plc"]);
        assert_eq!(reviews[0]["action"], "delete_mapping");
        assert_eq!(reviews[1]["after"]["context_path"], "capteurs.corrige");
        assert_eq!(reviews[2]["after"]["id"], "new");
        assert!(!mappings.mappings.iter().any(|mapping| mapping.id == "inva-0"));

        let remove = change("delete_mapping", "point", Value::Null);
        let staged = plan(
            &remove,
            &manager,
            rights,
            (staged.connections, staged.mappings),
        )
        .unwrap();
        assert!(staged.after.is_none());
        let config = (staged.connections, staged.mappings);
        let secret = change(
            "update_connection",
            "plc",
            json!({"config": {"password": "cache"}}),
        );
        assert!(plan(&secret, &manager, rights, config.clone()).is_err());
        assert!(plan(&delete, &manager, rights, config.clone())
            .unwrap()
            .connections
            .connections
            .is_empty());
        rights = EditRights {
            connections: false,
            mappings: false,
        };
        assert_eq!(
            plan(&patch, &manager, rights, config).err().unwrap().0,
            ErrorKind::Forbidden
        );
    }
}
