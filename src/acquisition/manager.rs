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
//! Acquisition Manager : démarre une tâche autonome par connexion active, et
//! fournit aux drivers les helpers génériques de pont vers le Context (résolution
//! de `context_path`, avec un log anti-boucle déclenché uniquement sur transition
//! d'état — jamais à chaque cycle de poll). Le hot-reload du Context n'a aucun
//! impact ici : les drivers partagent le même `Arc<Mutex<Context>>`, muté en place.

use std::collections::HashMap;
use std::convert::TryFrom;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::sync::watch;

use crate::ast::Value;
use crate::context::Context;
use crate::runtime::builtin_measurements::{create_io_measurement, QUALITY_BAD, QUALITY_GOOD};

use super::model::{FieldValue, MappingEntry};
use super::registry::DriverRegistry;
use super::ConnectionConfig;

#[derive(Debug, Clone, PartialEq)]
enum ResolutionStatus {
    /// Aucune tentative encore confirmée (ni succès ni échec) : état initial.
    Unknown,
    Ok,
    Failed(String),
}

/// État de résolution d'un mapping, à conserver tant que la connexion tourne (une
/// instance par mapping actif), pour ne logger que sur une transition d'état.
#[derive(Debug)]
pub struct MappingRuntimeState {
    last_status: ResolutionStatus,
    reporter: Option<super::runtime::RuntimeReporter>,
}

impl Default for MappingRuntimeState {
    fn default() -> Self {
        Self {
            last_status: ResolutionStatus::Unknown,
            reporter: None,
        }
    }
}

impl MappingRuntimeState {
    pub fn needs_resolution(&self) -> bool {
        self.last_status != ResolutionStatus::Ok
    }
    pub fn with_reporter(reporter: Option<super::runtime::RuntimeReporter>) -> Self {
        Self {
            reporter,
            ..Self::default()
        }
    }
    fn report(&self, mapping: &MappingEntry, result: &Result<(), String>) {
        if let Some(reporter) = &self.reporter {
            reporter.record(&mapping.id, "resolution", result.as_ref().err().cloned());
        }
    }
}

/// Calcule le message à logger (le cas échéant) pour une transition d'état, sans
/// effet de bord — permet de tester la logique anti-boucle sans capturer stdout.
/// `None` si l'état de résolution n'a pas changé depuis le dernier appel. Le tout
/// premier succès est loggué UNE fois (preuve que le pont fonctionne), pas les
/// suivants — sinon un succès permanent depuis le début ne produirait jamais
/// aucun message, indistinguable d'un échec jamais tenté.
fn transition_message(
    state: &mut MappingRuntimeState,
    context_path: &str,
    result: &Result<(), String>,
) -> Option<String> {
    match (result, &state.last_status) {
        (Err(e), ResolutionStatus::Ok) | (Err(e), ResolutionStatus::Unknown) => {
            let msg = format!(
                "[AVERTISSEMENT] Mapping '{}': résolution impossible ({}) — logs suivants supprimés jusqu'à rétablissement",
                context_path, e
            );
            state.last_status = ResolutionStatus::Failed(e.clone());
            Some(msg)
        }
        (Ok(()), ResolutionStatus::Failed(_)) => {
            state.last_status = ResolutionStatus::Ok;
            Some(format!(
                "[OK] Mapping '{}': résolution rétablie",
                context_path
            ))
        }
        (Ok(()), ResolutionStatus::Unknown) => {
            state.last_status = ResolutionStatus::Ok;
            Some(format!(
                "[OK] Mapping '{}': résolution établie (premier succès)",
                context_path
            ))
        }
        _ => None,
    }
}

/// Pousse une valeur vers le Context (mappings Read/Bidirectional). À appeler par
/// tout driver après décodage + scaling/deadband de sa donnée protocole-spécifique.
pub fn push_to_context(
    context: &Arc<Mutex<Context>>,
    mapping: &MappingEntry,
    state: &mut MappingRuntimeState,
    value: FieldValue,
) {
    apply_received_measurement(context, mapping, state, value, true);
}

pub(crate) fn apply_received_measurement(
    context: &Arc<Mutex<Context>>,
    mapping: &MappingEntry,
    state: &mut MappingRuntimeState,
    received: FieldValue,
    update_data: bool,
) {
    let result = (|| -> Result<(), String> {
        let mut context = context.lock().unwrap();
        let expected_type = resolve_io_type(&context, mapping)?;
        if received.io_type() != expected_type {
            return Err(format!(
                "type incompatible : attendu {}, re\u{00e7}u {}",
                expected_type.template_name(),
                received.io_type().template_name()
            ));
        }

        let target = measurement_path(&context, &mapping.context_path);
        let value = if update_data {
            received
        } else {
            let path = format!("{target}.data");
            let current = context.get_value_by_path(&path)
                .ok_or_else(|| format!("Mesure introuvable : {path}"))?;
            let current = FieldValue::try_from(current).map_err(|error| error.to_string())?;
            if current.io_type() != expected_type {
                return Err(format!("Type IO incompatible : {path}"));
            }
            current
        };

        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?;
        let timestamp = i64::try_from(elapsed.as_micros()).map_err(|e| e.to_string())?;
        let (_, measurement) = create_io_measurement(value, QUALITY_GOOD, timestamp, timestamp);
        context.set_runtime_value_by_path(target, measurement).map_err(|e| e.to_string())
    })();

    state.report(mapping, &result);
    if let Some(msg) = transition_message(state, &mapping.context_path, &result) {
        if result.is_err() {
            eprintln!("{}", msg);
        } else {
            println!("{}", msg);
        }
    }
}

/// Invalide une mesure existante sans remplacer sa donnée ni ses derniers horodatages de succès.
/// Le remplacement via le contexte conserve les notifications habituelles aux observateurs.
pub fn mark_bad_quality(context: &Arc<Mutex<Context>>, mapping: &MappingEntry) {
    let Ok(mut context) = context.lock() else {
        return;
    };
    let target = measurement_path(&context, &mapping.context_path).to_owned();
    let Some(Value::Template(instance)) = context.get_value_by_path(&target) else {
        return;
    };
    let mut updated = {
        let Ok(instance) = instance.lock() else {
            return;
        };
        if !crate::runtime::builtin_measurements::is_io_template(&instance.template_name)
            || matches!(
                instance.fields.get("quality"),
                Some(Value::Integer(QUALITY_BAD))
            )
        {
            return;
        }
        instance.clone()
    };
    updated
        .fields
        .insert("quality".into(), Value::Integer(QUALITY_BAD));
    // Ne pas créer de mesure pour un chemin absent : seule la qualité d’un objet IO existant change.
    let _ =
        context.set_runtime_value_by_path(&target, Value::Template(Arc::new(Mutex::new(updated))));
}

/// Le chemin public .data désigne la mesure ; les mises à jour internes portent sur
/// l’objet complet pour garder la donnée, la qualité et les horodatages cohérents.
fn measurement_path<'a>(context: &Context, path: &'a str) -> &'a str {
    if let Some(parent) = path.strip_suffix(".data") {
        if let Some(Value::Template(instance)) = context.get_value_by_path(parent) {
            if crate::runtime::builtin_measurements::is_io_template(
                &instance.lock().unwrap().template_name,
            ) {
                return parent;
            }
        }
    }
    path
}

fn resolve_io_type(
    context: &Context,
    mapping: &MappingEntry,
) -> Result<super::model::IoType, String> {
    if let Some(io_type) = mapping.io_type {
        return Ok(io_type);
    }
    let path = measurement_path(context, &mapping.context_path);
    if let Some(Value::Template(instance)) = context.get_value_by_path(path) {
        let instance = instance.lock().unwrap();
        if let Some(io_type) = [
            super::model::IoType::Int,
            super::model::IoType::Float,
            super::model::IoType::String,
            super::model::IoType::Bool,
        ]
        .into_iter()
        .find(|io_type| io_type.template_name() == instance.template_name)
        {
            return Ok(io_type);
        }
    }
    Err(format!(
        "Type IO non résolu pour '{}' : chemin absent ou IO non déclaré",
        mapping.context_path
    ))
}

/// Lit une valeur depuis le Context (mappings Write/Bidirectional), même logique
/// anti-boucle que `push_to_context`. `None` si la résolution échoue.
pub fn pull_from_context(
    context: &Arc<Mutex<Context>>,
    mapping: &MappingEntry,
    state: &mut MappingRuntimeState,
) -> Option<FieldValue> {
    let (expected_type, resolved) = {
        let context = context.lock().unwrap();
        (
            resolve_io_type(&context, mapping),
            context.get_value_by_path(measurement_path(&context, &mapping.context_path)),
        )
    };
    let expected_type = match expected_type {
        Ok(io_type) => io_type,
        Err(error) => {
            let result = Err(error);
            state.report(mapping, &result);
            if let Some(message) = transition_message(state, &mapping.context_path, &result) {
                eprintln!("{message}");
            }
            return None;
        }
    };

    let (result, field_value) = match resolved {
        Some(Value::Template(instance)) => {
            let instance = instance.lock().unwrap();
            if instance.template_name != expected_type.template_name() {
                (
                    Err(format!(
                        "type incompatible : attendu {}",
                        expected_type.template_name()
                    )),
                    None,
                )
            } else {
                match instance
                    .fields
                    .get("data")
                    .cloned()
                    .map(FieldValue::try_from)
                {
                    Some(Ok(fv)) if fv.io_type() == expected_type => (Ok(()), Some(fv)),
                    _ => (
                        Err("champ data absent ou de type incompatible".to_string()),
                        None,
                    ),
                }
            }
        }
        Some(_) => (
            Err(format!("mesure {} attendue", expected_type.template_name())),
            None,
        ),
        None => (Err("chemin introuvable dans le contexte".to_string()), None),
    };

    state.report(mapping, &result);
    if let Some(msg) = transition_message(state, &mapping.context_path, &result) {
        if result.is_err() {
            eprintln!("{}", msg);
        } else {
            println!("{}", msg);
        }
    }

    field_value
}

/// Orchestration des connexions : une tâche tokio par connexion active, chacune
/// portée par son propre driver (rythme/trames/COV... 100% interne au driver).
/// Un canal d'arrêt par connexion (pas un seul global) permet de redémarrer une
/// connexion précise (ex: après édition via l'UI) sans affecter les autres.
pub struct AcquisitionManager {
    registry: DriverRegistry,
    context: Arc<Mutex<Context>>,
    shutdown_senders: Mutex<HashMap<String, watch::Sender<bool>>>,
    runtime: Mutex<HashMap<String, super::runtime::RuntimeReporter>>,
}

impl AcquisitionManager {
    pub fn new(registry: DriverRegistry, context: Arc<Mutex<Context>>) -> Self {
        Self {
            registry,
            context,
            shutdown_senders: Mutex::new(HashMap::new()),
            runtime: Mutex::new(HashMap::new()),
        }
    }

    /// Démarre une tâche par connexion activée (voir `start_connection`).
    pub fn start(&self, connections: Vec<ConnectionConfig>, mappings: Vec<MappingEntry>) {
        for connection in connections {
            let mappings_for_connection: Vec<MappingEntry> = mappings
                .iter()
                .filter(|m| m.connection_id == connection.id)
                .cloned()
                .collect();
            let name = format!("Démarrage acquisition '{}'", connection.id);
            crate::supervision::guarded(&name, || {
                self.start_connection(connection, mappings_for_connection);
            });
        }
    }

    /// Démarre (ou redémarre) une seule connexion : si une tâche tourne déjà pour cet
    /// id, elle reçoit d'abord un signal d'arrêt. N'échoue jamais globalement : une
    /// connexion en erreur se contente de ne pas démarrer.
    pub fn start_connection(&self, connection: ConnectionConfig, mappings: Vec<MappingEntry>) {
        self.stop_connection(&connection.id);
        if let Some(previous) = self.runtime.lock().unwrap().get(&connection.id) { previous.detach_projection(); }
        let reporter = super::runtime::RuntimeReporter::for_connection(
            &connection.id,
            &mappings,
            connection.enabled,
        );
        self.runtime
            .lock()
            .unwrap()
            .insert(connection.id.clone(), reporter.clone());
        if let Err(error) = super::model::validate_connection_id(&connection.id) {
            reporter.all("connection", Some(error.to_owned()));
            eprintln!("[ERREUR] Acquisition : connexion '{}' refusée : {error}", connection.id);
            return;
        }
        crate::runtime::system_communications::upsert(&mut self.context.lock().unwrap(), &connection, &reporter);
        if !connection.enabled {
            return;
        }

        let Some(factory) = self.registry.get(&connection.protocol) else {
            reporter.all(
                "driver",
                Some(format!("Protocole inconnu : {}", connection.protocol)),
            );
            eprintln!(
                "[ERREUR] Acquisition: protocole '{}' inconnu pour la connexion '{}'",
                connection.protocol, connection.id
            );
            return;
        };

        let mut driver = match factory.build(connection.config.clone()) {
            Ok(driver) => driver,
            Err(e) => {
                reporter.all("driver", Some(e.to_string()));
                eprintln!(
                    "[ERREUR] Acquisition: config invalide pour la connexion '{}': {}",
                    connection.id, e
                );
                return;
            }
        };

        if mappings.is_empty() {
            println!(
                "  [AVERTISSEMENT] Acquisition: aucun mapping pour la connexion '{}'",
                connection.id
            );
            return;
        }

        {
            let context = self.context.lock().unwrap();
            for mapping in mappings.iter().filter(|mapping| driver.uses_measurement(mapping)) {
                if let Err(error) = resolve_io_type(&context, mapping) {
                    reporter.record(&mapping.id, "resolution", Some(error));
                }
            }
        }

        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        driver.set_runtime_reporter(reporter.clone());
        driver.set_connection_name(&connection.name);
        self.shutdown_senders
            .lock()
            .unwrap()
            .insert(connection.id.clone(), shutdown_tx);

        let context = self.context.clone();
        let connection_id = connection.id.clone();
        let mapping_count = mappings.len();

        tokio::spawn(async move {
            let name = format!("Acquisition '{connection_id}'");
            loop {
                let run = driver.run(mappings.clone(), context.clone(), shutdown_rx.clone());
                match crate::supervision::guarded_async(&name, run).await {
                    Some(Err(e)) => {
                        reporter.all("driver", Some(e.to_string()));
                        eprintln!(
                            "[ERREUR] Acquisition: connexion '{}' arrêtée en erreur: {}",
                            connection_id, e
                        );
                    }
                    Some(Ok(())) => reporter.stop(),
                    // Panique (ex. attente de verrou abandonnée) : relancer la connexion.
                    None if !*shutdown_rx.borrow() => {
                        reporter.all("driver", Some("relance après une interruption".into()));
                        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                        continue;
                    }
                    None => reporter.stop(),
                }
                break;
            }
        });

        println!(
            "[OK] Acquisition: connexion '{}' démarrée ({} mappings)",
            connection.id, mapping_count
        );
    }

    /// Signale l'arrêt de la tâche d'une connexion précise (no-op si elle ne tournait pas).
    pub fn stop_connection(&self, connection_id: &str) {
        if let Some(reporter) = self.runtime.lock().unwrap().get(connection_id) {
            reporter.stop();
        }
        if let Some(tx) = self.shutdown_senders.lock().unwrap().remove(connection_id) {
            let _ = tx.send(true);
        }
    }

    /// Arrête la connexion, détache son suivi et retire son instance système.
    pub fn remove_connection(&self, id: &str) {
        self.stop_connection(id);
        if let Some(reporter) = self.runtime.lock().unwrap().remove(id) { reporter.detach_projection(); }
        crate::runtime::system_communications::remove(&mut self.context.lock().unwrap(), id);
    }

    /// Signale l'arrêt à toutes les tâches driver en cours (ex: arrêt du serveur).
    pub fn stop_all(&self) {
        for reporter in self.runtime.lock().unwrap().values() {
            reporter.stop();
        }
        for tx in self.shutdown_senders.lock().unwrap().values() {
            let _ = tx.send(true);
        }
    }

    pub fn registry(&self) -> &DriverRegistry {
        &self.registry
    }

    pub fn connection_status(&self) -> Vec<super::runtime::ConnectionStatus> {
        self.runtime
            .lock()
            .unwrap()
            .values()
            .map(|reporter| reporter.connection_snapshot())
            .collect()
    }

    pub fn runtime_status(&self) -> Vec<super::runtime::MappingStatus> {
        self.runtime
            .lock()
            .unwrap()
            .values()
            .flat_map(|reporter| reporter.snapshot())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_message_logs_only_on_state_change() {
        let mut state = MappingRuntimeState::default();

        // Première erreur : doit logger.
        let err: Result<(), String> = Err("chemin introuvable".to_string());
        assert!(transition_message(&mut state, "sensors.zone1.temp", &err).is_some());

        // Répétition du même échec : silence.
        assert!(transition_message(&mut state, "sensors.zone1.temp", &err).is_none());
        assert!(transition_message(&mut state, "sensors.zone1.temp", &err).is_none());

        // Rétablissement : doit logger une fois.
        let ok: Result<(), String> = Ok(());
        assert!(transition_message(&mut state, "sensors.zone1.temp", &ok).is_some());

        // Répétition du succès : silence.
        assert!(transition_message(&mut state, "sensors.zone1.temp", &ok).is_none());
    }

    #[test]
    fn transition_message_logs_once_on_first_ever_success() {
        let mut state = MappingRuntimeState::default();
        let ok: Result<(), String> = Ok(());

        // Premier succès (depuis l'état initial Unknown) : doit logger, preuve que
        // le pont fonctionne — sinon un succès permanent ne produirait jamais rien,
        // indistinguable d'un échec jamais tenté.
        assert!(transition_message(&mut state, "sensors.zone1.temp", &ok).is_some());

        // Répétition du succès : silence.
        assert!(transition_message(&mut state, "sensors.zone1.temp", &ok).is_none());
    }

    #[test]
    fn bad_quality_preserves_value_and_last_success_then_recovers() {
        let ctx = Arc::new(Mutex::new(Context::new()));
        let (_, value) = create_io_measurement(FieldValue::Integer(42), QUALITY_GOOD, 123, 456);
        ctx.lock().unwrap().vars.insert("sensor".into(), value);
        let mapping: MappingEntry = serde_json::from_value(serde_json::json!({
            "connection_id":"plc", "address":"HR0:INT16", "context_path":"sensor.data", "direction":"read", "io_type":"int"
        })).unwrap();
        mark_bad_quality(&ctx, &mapping);
        let Value::Template(instance) = ctx.lock().unwrap().get_value_by_path("sensor").unwrap()
        else {
            panic!("mesure IO attendue")
        };
        {
            let instance = instance.lock().unwrap();
            assert!(matches!(
                instance.fields["quality"],
                Value::Integer(QUALITY_BAD)
            ));
            assert!(matches!(instance.fields["data"], Value::Integer(42)));
            assert!(matches!(
                instance.fields["emission_time"],
                Value::Integer(123)
            ));
            assert!(matches!(
                instance.fields["reception_time"],
                Value::Integer(456)
            ));
        }
        push_to_context(
            &ctx,
            &mapping,
            &mut MappingRuntimeState::default(),
            FieldValue::Integer(43),
        );
        let Value::Template(instance) = ctx.lock().unwrap().get_value_by_path("sensor").unwrap()
        else {
            panic!("mesure IO attendue")
        };
        let instance = instance.lock().unwrap();
        assert!(matches!(
            instance.fields["quality"],
            Value::Integer(QUALITY_GOOD)
        ));
        assert!(matches!(instance.fields["data"], Value::Integer(43)));
    }

    #[test]
    fn push_to_context_resolves_existing_top_level_variable() {
        let ctx = Arc::new(Mutex::new(Context::new()));
        let mapping = MappingEntry {
            id: "test-mapping-1".to_string(),
            connection_id: "conn1".to_string(),
            address: "HR100:FLOAT32".to_string(),
            context_path: "temperature".to_string(),
            direction: super::super::model::MappingDirection::Read,
            io_type: Some(super::super::model::IoType::Float),
            scaling: None,
            deadband: 0.0,
            description: None,
        };
        let mut state = MappingRuntimeState::default();

        push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(21.5));

        let stored = ctx.lock().unwrap().vars.get("temperature").cloned();
        match stored {
            Some(Value::Template(instance)) => {
                let instance = instance.lock().unwrap();
                assert_eq!(instance.template_name, "IoFloat");
                assert_eq!(
                    FieldValue::try_from(instance.fields["data"].clone()).unwrap(),
                    FieldValue::Float(21.5)
                );
                assert_eq!(
                    FieldValue::try_from(instance.fields["quality"].clone()).unwrap(),
                    FieldValue::Integer(0)
                );
                let Value::Integer(timestamp) = instance.fields["emission_time"] else {
                    panic!("horodatage entier attendu");
                };
                assert!(timestamp > 1_000_000_000_000_000);
                assert_eq!(
                    FieldValue::try_from(instance.fields["reception_time"].clone()).unwrap(),
                    FieldValue::Integer(timestamp)
                );
            }
            other => panic!("attendu IoFloat, reçu {:?}", other),
        }

        assert_eq!(
            pull_from_context(&ctx, &mapping, &mut state),
            Some(FieldValue::Float(21.5))
        );
        push_to_context(&ctx, &mapping, &mut state, FieldValue::Integer(42));
        assert!(
            matches!(&state.last_status, ResolutionStatus::Failed(message) if message.contains("type incompatible"))
        );
        assert_eq!(
            pull_from_context(&ctx, &mapping, &mut state),
            Some(FieldValue::Float(21.5))
        );
    }

    #[test]
    fn pull_from_context_fails_silently_logged_once_when_path_missing() {
        let ctx = Arc::new(Mutex::new(Context::new()));
        let mapping = MappingEntry {
            id: "test-mapping-2".to_string(),
            connection_id: "conn1".to_string(),
            address: "HR100:FLOAT32".to_string(),
            context_path: "inexistant.champ".to_string(),
            direction: super::super::model::MappingDirection::Write,
            io_type: Some(super::super::model::IoType::Float),
            scaling: None,
            deadband: 0.0,
            description: None,
        };
        let mut state = MappingRuntimeState::default();

        assert!(pull_from_context(&ctx, &mapping, &mut state).is_none());
        // Deuxième tentative : même échec, mais plus de log (vérifié indirectement
        // via transition_message dans le test dédié ci-dessus).
        assert!(pull_from_context(&ctx, &mapping, &mut state).is_none());
    }

    #[test]
    fn measurements_round_trip_through_global_context() {
        let code = r#"
            global sensors {
                counter: IoInt;
                temperature: IoFloat;
                device_id: IoString;
                pump_status: IoBool;
            }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let ctx = Arc::new(Mutex::new(ctx));
        for (name, value) in [
            ("counter", FieldValue::Integer(42)),
            ("temperature", FieldValue::Float(21.5)),
            ("device_id", FieldValue::String("plc".to_string())),
            ("pump_status", FieldValue::Boolean(true)),
        ] {
            let mapping = MappingEntry {
                id: name.to_string(),
                connection_id: "plc".to_string(),
                address: "HR100".to_string(),
                context_path: format!("sensors.{name}"),
                direction: super::super::model::MappingDirection::Bidirectional,
                io_type: Some(value.io_type()),
                scaling: None,
                deadband: 0.0,
                description: None,
            };
            let mut state = MappingRuntimeState::default();
            push_to_context(&ctx, &mapping, &mut state, value.clone());
            assert_eq!(state.last_status, ResolutionStatus::Ok);
            assert_eq!(pull_from_context(&ctx, &mapping, &mut state), Some(value));
            let ctx = ctx.lock().unwrap();
            let Value::Template(instance) = ctx.get_value_by_path(&mapping.context_path).unwrap()
            else {
                panic!("template attendu");
            };
            assert!(Arc::ptr_eq(
                &instance,
                &ctx.global_sections.lock().unwrap()[&mapping.context_path]
            ));
        }
    }

    #[test]
    fn push_rejects_incompatible_target_template() {
        let code = "global sensors { temperature: IoInt; }";
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let ctx = Arc::new(Mutex::new(ctx));
        let mapping = MappingEntry {
            id: "temp".to_string(),
            connection_id: "plc".to_string(),
            address: "HR100:FLOAT32".to_string(),
            context_path: "sensors.temperature".to_string(),
            direction: super::super::model::MappingDirection::Read,
            io_type: Some(super::super::model::IoType::Float),
            scaling: None,
            deadband: 0.0,
            description: None,
        };
        let mut state = MappingRuntimeState::default();
        push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(21.5));
        assert!(matches!(state.last_status, ResolutionStatus::Failed(_)));
        assert_eq!(
            ctx.lock()
                .unwrap()
                .get_value_by_path("sensors.temperature.data")
                .map(|value| FieldValue::try_from(value).unwrap()),
            Some(FieldValue::Integer(0))
        );
        assert!(pull_from_context(&ctx, &mapping, &mut state).is_none());
    }

    #[test]
    fn unresolved_mapping_recovers_when_io_is_declared_later() {
        for path in [
            "bt1.temperature",
            "bt1.temperature.data",
            "app_state.bt1.temperature.data",
        ] {
            let ctx = Arc::new(Mutex::new(Context::new()));
            let mapping = MappingEntry {
                id: "deferred".into(),
                connection_id: "test".into(),
                address: "ns=2;s=temp".into(),
                context_path: path.into(),
                direction: super::super::model::MappingDirection::Bidirectional,
                io_type: None,
                scaling: None,
                deadband: 0.0,
                description: None,
            };
            let reporter = crate::acquisition::runtime::RuntimeReporter::new(
                std::slice::from_ref(&mapping),
                true,
            );
            let mut state = MappingRuntimeState::with_reporter(Some(reporter.clone()));
            reporter.record(&mapping.id, "protocol", None);
            push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(21.5));
            assert_eq!(reporter.snapshot()[0].state, "error");
            assert!(reporter.snapshot()[0].errors["resolution"].contains("Type IO non résolu"));
            assert!(pull_from_context(&ctx, &mapping, &mut state).is_none());
            assert!(ctx.lock().unwrap().get_value_by_path("bt1").is_none());
            let code = "template Sensor { attribute temperature: IoFloat; } global app_state { bt1: Sensor; }";
            let ast = crate::validation::parse_code(code).unwrap();
            crate::validation::load_code_full(&mut ctx.lock().unwrap(), &ast).unwrap();
            push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(21.5));
            assert_eq!(reporter.snapshot()[0].state, "ok");
            assert!(reporter.snapshot()[0].errors.is_empty());
            assert_eq!(
                pull_from_context(&ctx, &mapping, &mut state),
                Some(FieldValue::Float(21.5))
            );
        }
    }

    #[test]
    fn nested_data_mapping_updates_measurement_and_reads_back() {
        let code =
            "template Sensor { attribute temperature: IoFloat; } global app_state { bt1: Sensor; }";
        let mut ctx = Context::with_source(code.into());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let ctx = Arc::new(Mutex::new(ctx));
        for path in ["bt1.temperature.data", "app_state.bt1.temperature.data"] {
            let mut mapping = MappingEntry {
                id: "temperature".into(),
                connection_id: "test2".into(),
                address: "HR100:FLOAT32".into(),
                context_path: path.into(),
                direction: super::super::model::MappingDirection::Bidirectional,
                io_type: Some(super::super::model::IoType::Float),
                scaling: None,
                deadband: 0.0,
                description: None,
            };
            let mut state = MappingRuntimeState::default();
            push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(23.5));
            assert_eq!(state.last_status, ResolutionStatus::Ok);
            assert_eq!(
                pull_from_context(&ctx, &mapping, &mut state),
                Some(FieldValue::Float(23.5))
            );
            assert!(
                matches!(ctx.lock().unwrap().get_value_by_path("bt1.temperature.reception_time"), Some(Value::Integer(ts)) if ts > 0)
            );
            mapping.io_type = Some(super::super::model::IoType::Int);
            push_to_context(&ctx, &mapping, &mut state, FieldValue::Integer(42));
            assert!(matches!(state.last_status, ResolutionStatus::Failed(_)));
            assert!(pull_from_context(&ctx, &mapping, &mut state).is_none());
            assert!(matches!(
                ctx.lock().unwrap().get_value_by_path(path),
                Some(Value::Float(23.5))
            ));
        }
    }

    #[test]
    fn acquisition_notifies_measurement_fields_and_namespace_aliases() {
        let code = "global sensors { temperature: IoFloat; }";
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let observer = crate::rest::websocket::observer::ContextObserver::new(32);
        let mut receiver = observer.subscribe();
        ctx.set_websocket_observer(observer);
        let ctx = Arc::new(Mutex::new(ctx));
        let mapping = MappingEntry {
            id: "temp".to_string(),
            connection_id: "plc".to_string(),
            address: "HR100:FLOAT32".to_string(),
            context_path: "sensors.temperature".to_string(),
            direction: super::super::model::MappingDirection::Read,
            io_type: Some(super::super::model::IoType::Float),
            scaling: None,
            deadband: 0.0,
            description: None,
        };
        let mut state = MappingRuntimeState::default();
        for value in [21.5, 22.0] {
            push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(value));
            let mut changes = Vec::new();
            while let Ok(batch) = receiver.try_recv() {
                changes.extend(batch);
            }
            for prefix in ["temperature", "sensors.temperature"] {
                assert!(changes
                    .iter()
                    .any(|change| change.path == format!("{prefix}.data")
                        && change.value == serde_json::json!(value)));
                assert!(changes.iter().any(|change| change.path == prefix
                    && change.value["data"] == serde_json::json!(value)));
            }
        }

        let timestamp = |field| match ctx.lock().unwrap().get_value_by_path(field) {
            Some(Value::Integer(value)) => value,
            other => panic!("Expected a timestamp, got {other:?}"),
        };
        let previous = [
            timestamp("temperature.emission_time"),
            timestamp("temperature.reception_time"),
        ];
        mark_bad_quality(&ctx, &mapping);
        let mut invalidation = Vec::new();
        while let Ok(batch) = receiver.try_recv() {
            invalidation.extend(batch);
        }
        assert!(invalidation.iter().any(|change| {
            change.path == "sensors.temperature.quality"
                && change.value == serde_json::json!(QUALITY_BAD)
        }));

        std::thread::sleep(std::time::Duration::from_millis(20));
        push_to_context(&ctx, &mapping, &mut state, FieldValue::Float(22.0));
        let mut changes = Vec::new();
        while let Ok(batch) = receiver.try_recv() {
            changes.extend(batch);
        }
        for prefix in ["temperature", "sensors.temperature"] {
            assert!(!changes.iter().any(|change| change.path == format!("{prefix}.data")));
            assert!(changes.iter().any(|change| {
                change.path == format!("{prefix}.quality")
                    && change.value == serde_json::json!(QUALITY_GOOD)
            }));
            for (field, old) in ["emission_time", "reception_time"].into_iter().zip(previous) {
                assert!(changes.iter().any(|change| {
                    change.path == format!("{prefix}.{field}")
                        && change.value.as_i64().is_some_and(|new| new > old)
                }));
            }
        }
    }
}
