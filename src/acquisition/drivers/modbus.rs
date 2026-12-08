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
//! Driver Modbus TCP : premier driver concret du noyau d'acquisition, Cadence 100% interne
//! (une boucle par trame de lecture + une boucle de détection des écritures),
//! isolation des pannes par trame, résolution adresse->trame une seule fois au
//! démarrage (pas à chaque poll).

pub mod address;
mod assistance;
pub mod config;

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::Duration;

use tokio::sync::watch;
use tokio_modbus::client::{tcp, Context as ModbusContext, Reader, Writer};
use tokio_modbus::slave::Slave;

use crate::context::Context;

use self::address::{parse_tag_address, ByteOrder, DataFormat, ModbusAddress, RegisterKind};
use self::config::{
    resolve_frame, resolve_write_function, ModbusConnectionConfig, ReadFrame, ReadFunction,
    WriteFunction, WriteRule,
};

use super::super::driver::{
    AddressError, AddressHelp, ConfigError, DriverError, DriverFactory, FieldDriver,
};
use super::super::manager::{
    mark_bad_quality, pull_from_context, push_to_context, MappingRuntimeState,
};
use super::super::model::{
    apply_scaling, exceeds_deadband, FieldValue, MappingDirection, MappingEntry,
};

pub struct ModbusDriver {
    config: ModbusConnectionConfig,
    reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
}

impl ModbusDriver {
    pub fn new(config: ModbusConnectionConfig) -> Self {
        Self {
            config,
            reporter: None,
        }
    }
}

struct ResolvedReadMapping {
    mapping: MappingEntry,
    address: ModbusAddress,
    frame_index: usize,
}

struct ResolvedWriteMapping {
    mapping: MappingEntry,
    address: ModbusAddress,
}

enum FrameBuffer {
    Bits(Vec<bool>),
    Registers(Vec<u16>),
}

/// Erreur d'une opération Modbus : seule `Transport` indique une connexion TCP
/// morte (déclenche une reconnexion) ; `Exception`/`Invalid` sont des erreurs
/// logiques (adresse illégale, format non supporté...) qui n'affectent que le
/// mapping/la trame concernés, pas la connexion.
#[derive(Debug)]
enum ModbusOpError {
    Transport(String),
    Exception(String),
    Invalid(String),
}

impl std::fmt::Display for ModbusOpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ModbusOpError::Transport(e)
            | ModbusOpError::Exception(e)
            | ModbusOpError::Invalid(e) => write!(f, "{}", e),
        }
    }
}

/// État de santé à transition (connexion, trame ou mapping en écriture) : ne logue
/// qu'au changement d'état, jamais à chaque cycle — évite le flood de logs en cas
/// de panne durable (voir docs/internals/acquisition-architecture.md).
#[derive(Default)]
struct HealthState {
    failing: bool,
    reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
    targets: Vec<String>,
    source: &'static str,
}

impl HealthState {
    fn runtime(
        reporter: Option<crate::acquisition::runtime::RuntimeReporter>,
        targets: Vec<String>,
        source: &'static str,
    ) -> Self {
        Self {
            reporter,
            targets,
            source,
            ..Self::default()
        }
    }
    fn report(&mut self, label: &str, result: &Result<(), String>) -> Option<String> {
        if let Some(reporter) = &self.reporter {
            if self.source == "connection" {
                reporter.connection("connection", result.as_ref().err().cloned());
            }
            for id in &self.targets {
                reporter.record(
                    id,
                    self.source,
                    result
                        .as_ref()
                        .err()
                        .map(|error| format!("{label}: {error}")),
                );
            }
        }
        match (result, self.failing) {
            (Err(e), false) => {
                self.failing = true;
                Some(format!(
                    "[ERREUR] Modbus: {} en échec ({}) — logs suivants supprimés jusqu'au rétablissement",
                    label, e
                ))
            }
            (Ok(()), true) => {
                self.failing = false;
                Some(format!("[OK] Modbus: {} rétablie", label))
            }
            _ => None,
        }
    }
}

/// (Re)connecte si nécessaire : appelé avant chaque lecture/écriture, pas de
/// boucle de retry dédiée — le rythme des trames/écritures sert déjà de cadence
/// de nouvelle tentative (voir `run`).
async fn ensure_connected(
    modbus_ctx: &mut Option<ModbusContext>,
    host: &str,
    port: u16,
    unit_id: u8,
) -> Result<(), String> {
    if modbus_ctx.is_some() {
        return Ok(());
    }
    let socket_addr = resolve_socket_addr(host, port)
        .await
        .map_err(|e| format!("résolution de '{}:{}' impossible: {}", host, port, e))?;
    let ctx = tcp::connect_slave(socket_addr, Slave(unit_id))
        .await
        .map_err(|e| format!("connexion à {}:{} impossible: {}", host, port, e))?;
    *modbus_ctx = Some(ctx);
    Ok(())
}

#[async_trait::async_trait]
impl FieldDriver for ModbusDriver {
    fn set_runtime_reporter(&mut self, reporter: crate::acquisition::runtime::RuntimeReporter) {
        self.reporter = Some(reporter);
    }
    async fn run(
        &mut self,
        mappings: Vec<MappingEntry>,
        context: Arc<Mutex<Context>>,
        mut shutdown: watch::Receiver<bool>,
    ) -> Result<(), DriverError> {
        // Connexion paresseuse (établie au premier cycle via `ensure_connected`) :
        // une absence de connexion au démarrage ou une coupure en cours de route ne
        // doit jamais arrêter la tâche, seulement suspendre lectures/écritures
        // jusqu'au rétablissement (reconnexion automatique, pas de redémarrage
        // manuel requis).
        let mut modbus_ctx: Option<ModbusContext> = None;
        let mut connection_health = HealthState::runtime(
            self.reporter.clone(),
            mappings.iter().map(|m| m.id.clone()).collect(),
            "connection",
        );

        let mut read_mappings: Vec<ResolvedReadMapping> = Vec::new();
        let mut write_mappings: Vec<ResolvedWriteMapping> = Vec::new();
        let mut states: HashMap<String, MappingRuntimeState> = HashMap::new();

        for mapping in mappings {
            let (address, frame_id) = match parse_tag_address(&mapping.address) {
                Ok(parsed) => parsed,
                Err(e) => {
                    if let Some(reporter) = &self.reporter {
                        reporter.record(&mapping.id, "address", Some(e.to_string()));
                    }
                    eprintln!(
                        "[ERREUR] Modbus: adresse '{}' invalide pour le mapping '{}': {}",
                        mapping.address, mapping.context_path, e
                    );
                    continue;
                }
            };

            states
                .entry(mapping.context_path.clone())
                .or_insert_with(|| MappingRuntimeState::with_reporter(self.reporter.clone()));

            let needs_read = matches!(
                mapping.direction,
                MappingDirection::Read | MappingDirection::Bidirectional
            );
            let needs_write = matches!(
                mapping.direction,
                MappingDirection::Write | MappingDirection::Bidirectional
            );

            if needs_read {
                match resolve_frame(&self.config.read_frames, &address, frame_id.as_deref()) {
                    Ok(frame_index) => read_mappings.push(ResolvedReadMapping {
                        mapping: mapping.clone(),
                        address: address.clone(),
                        frame_index,
                    }),
                    Err(e) => {
                        if let Some(reporter) = &self.reporter {
                            reporter.record(&mapping.id, "address", Some(e.to_string()));
                        }
                        eprintln!(
                            "[ERREUR] Modbus: mapping '{}' ignoré en lecture ({})",
                            mapping.context_path, e
                        );
                    }
                }
            }
            if needs_write {
                write_mappings.push(ResolvedWriteMapping {
                    mapping: mapping.clone(),
                    address,
                });
            }
        }

        if read_mappings.is_empty() && write_mappings.is_empty() {
            return Err(DriverError(
                "aucun mapping exploitable après résolution des adresses".to_string(),
            ));
        }

        let mut frame_health: Vec<HealthState> = self
            .config
            .read_frames
            .iter()
            .enumerate()
            .map(|(index, _)| {
                HealthState::runtime(
                    self.reporter.clone(),
                    read_mappings
                        .iter()
                        .filter(|r| r.frame_index == index)
                        .map(|r| r.mapping.id.clone())
                        .collect(),
                    "read",
                )
            })
            .collect();
        let mut write_health: Vec<HealthState> = write_mappings
            .iter()
            .map(|resolved| {
                HealthState::runtime(
                    self.reporter.clone(),
                    vec![resolved.mapping.id.clone()],
                    "write",
                )
            })
            .collect();

        // Si aucune trame de lecture n'est configurée, un intervalle "dormant" évite
        // de construire un select_all vide (qui panique) tout en ne se déclenchant
        // jamais en pratique.
        let mut read_intervals: Vec<tokio::time::Interval> = if self.config.read_frames.is_empty() {
            vec![tokio::time::interval(Duration::from_secs(
                60 * 60 * 24 * 365,
            ))]
        } else {
            self.config
                .read_frames
                .iter()
                .map(|f| tokio::time::interval(Duration::from_millis(f.poll_ms.max(1))))
                .collect()
        };
        let mut write_interval =
            tokio::time::interval(Duration::from_millis(self.config.write_poll_ms.max(1)));
        let mut last_written: HashMap<String, FieldValue> = HashMap::new();

        loop {
            let read_ticks: Vec<_> = read_intervals
                .iter_mut()
                .map(|iv| Box::pin(iv.tick()))
                .collect();

            tokio::select! {
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
                _ = write_interval.tick() => {
                    if let Err(e) = ensure_connected(&mut modbus_ctx, &self.config.host, self.config.port, self.config.unit_id).await {
                        if let Some(msg) = connection_health.report("connexion Modbus", &Err(e)) { eprintln!("{}", msg); }
                        for point in &read_mappings { mark_bad_quality(&context, &point.mapping); }
                    } else {
                        if let Some(msg) = connection_health.report("connexion Modbus", &Ok(())) { println!("{}", msg); }
                        for (index, resolved) in write_mappings.iter().enumerate() {
                            // Connexion perdue pendant ce cycle d'écriture : on arrête là,
                            // les écritures restantes attendront la reconnexion au tick suivant.
                            if modbus_ctx.is_none() {
                                break;
                            }
                            let state = states.entry(resolved.mapping.context_path.clone()).or_default();
                            let Some(mut value) = pull_from_context(&context, &resolved.mapping, state) else {
                                continue;
                            };
                            if let Some(scaling) = &resolved.mapping.scaling {
                                value = apply_scaling(value, scaling);
                            }
                            let should_write = exceeds_deadband(last_written.get(&resolved.mapping.context_path), &value, resolved.mapping.deadband);
                            if !should_write {
                                continue;
                            }
                            let ctx_ref = modbus_ctx.as_mut().unwrap();
                            match write_value(ctx_ref, &resolved.address, &value, &self.config.write_rules).await {
                                Ok(()) => {
                                    last_written.insert(resolved.mapping.context_path.clone(), value);
                                    if let Some(msg) = write_health[index].report(&format!("écriture '{}'", resolved.mapping.context_path), &Ok(())) { println!("{}", msg); }
                                }
                                Err(ModbusOpError::Transport(e)) => {
                                    if let Some(msg) = connection_health.report("connexion Modbus", &Err(e)) { eprintln!("{}", msg); }
                        for point in &read_mappings { mark_bad_quality(&context, &point.mapping); }
                                    modbus_ctx = None;
                                }
                                Err(e) => {
                                    if let Some(msg) = write_health[index].report(&format!("écriture '{}'", resolved.mapping.context_path), &Err(e.to_string())) { eprintln!("{}", msg); }
                                }
                            }
                        }
                    }
                }
                (_, frame_index, _) = futures::future::select_all(read_ticks) => {
                    if self.config.read_frames.is_empty() {
                        continue;
                    }
                    let frame = &self.config.read_frames[frame_index];

                    if let Err(e) = ensure_connected(&mut modbus_ctx, &self.config.host, self.config.port, self.config.unit_id).await {
                        if let Some(msg) = connection_health.report("connexion Modbus", &Err(e)) { eprintln!("{}", msg); }
                        for point in &read_mappings { mark_bad_quality(&context, &point.mapping); }
                        continue;
                    }
                    if let Some(msg) = connection_health.report("connexion Modbus", &Ok(())) { println!("{}", msg); }

                    let ctx_ref = modbus_ctx.as_mut().unwrap();
                    match read_frame_buffer(ctx_ref, frame).await {
                        Ok(buffer) => {
                            if let Some(msg) = frame_health[frame_index].report(&format!("trame #{}", frame_index), &Ok(())) { println!("{}", msg); }
                            for resolved in read_mappings.iter().filter(|r| r.frame_index == frame_index) {
                                let Some(mut value) = extract_value(&buffer, frame.start, &resolved.address) else {
                                    if let Some(reporter) = &self.reporter { reporter.record(&resolved.mapping.id, "decode", Some("Valeur de trame incompatible avec l'adresse".into())); }
                                    mark_bad_quality(&context, &resolved.mapping);
                                    continue;
                                };
                                if let Some(reporter) = &self.reporter { reporter.record(&resolved.mapping.id, "decode", None); }
                                if let Some(scaling) = &resolved.mapping.scaling {
                                    value = apply_scaling(value, scaling);
                                }
                                let state = states.entry(resolved.mapping.context_path.clone()).or_default();
                                push_to_context(&context, &resolved.mapping, state, value);
                            }
                        }
                        Err(ModbusOpError::Transport(e)) => {
                            if let Some(msg) = connection_health.report("connexion Modbus", &Err(e)) { eprintln!("{}", msg); }
                        for point in &read_mappings { mark_bad_quality(&context, &point.mapping); }
                            modbus_ctx = None;
                        }
                        Err(e) => {
                            let label = format!("trame #{} ({:?} @{})", frame_index, frame.function, frame.start);
                            if let Some(msg) = frame_health[frame_index].report(&label, &Err(e.to_string())) { eprintln!("{}", msg); }
                            for point in read_mappings.iter().filter(|point| point.frame_index == frame_index) { mark_bad_quality(&context, &point.mapping); }
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn validate_mapping(&self, mapping: &MappingEntry) -> Result<(), AddressError> {
        let (address, frame) = parse_tag_address(&mapping.address).map_err(AddressError)?;
        if matches!(
            mapping.direction,
            MappingDirection::Read | MappingDirection::Bidirectional
        ) {
            resolve_frame(&self.config.read_frames, &address, frame.as_deref())
                .map_err(AddressError)?;
        }
        if matches!(
            mapping.direction,
            MappingDirection::Write | MappingDirection::Bidirectional
        ) {
            let function =
                resolve_write_function(&self.config.write_rules, &address).map_err(AddressError)?;
            let compatible = matches!(
                (&address.kind, &function),
                (
                    RegisterKind::Coil,
                    WriteFunction::WriteSingleCoil | WriteFunction::WriteMultipleCoils
                ) | (
                    RegisterKind::Holding,
                    WriteFunction::WriteSingleRegister | WriteFunction::WriteMultipleRegisters
                )
            );
            if !compatible
                || (function == WriteFunction::WriteSingleRegister
                    && address.format.register_count() != 1)
            {
                return Err(AddressError(
                    "fonction d'écriture incompatible avec l'adresse ou le format".into(),
                ));
            }
        }
        Ok(())
    }

    fn validate_address(&self, text: &str) -> Result<(), AddressError> {
        // Validation de syntaxe uniquement : la résolution de trame dépend de la
        // direction du mapping (Read/Write/Bidirectional), non visible ici — elle
        // est contrôlée par `validate_mapping` et au démarrage de `run()` (échec
        // loggé une fois, mapping ignoré), comme pour la résolution Context.
        parse_tag_address(text).map(|_| ()).map_err(AddressError)
    }
}

async fn resolve_socket_addr(host: &str, port: u16) -> std::io::Result<SocketAddr> {
    let mut addrs = tokio::net::lookup_host((host, port)).await?;
    addrs
        .next()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "aucune adresse résolue"))
}

fn flatten_modbus_result<T>(result: tokio_modbus::Result<T>) -> Result<T, ModbusOpError> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(exception)) => Err(ModbusOpError::Exception(format!(
            "exception modbus: {:?}",
            exception
        ))),
        Err(e) => Err(ModbusOpError::Transport(format!("erreur transport: {}", e))),
    }
}

async fn read_frame_buffer(
    ctx: &mut ModbusContext,
    frame: &ReadFrame,
) -> Result<FrameBuffer, ModbusOpError> {
    match frame.function {
        ReadFunction::Coils => {
            flatten_modbus_result(ctx.read_coils(frame.start, frame.quantity).await)
                .map(FrameBuffer::Bits)
        }
        ReadFunction::DiscreteInputs => {
            flatten_modbus_result(ctx.read_discrete_inputs(frame.start, frame.quantity).await)
                .map(FrameBuffer::Bits)
        }
        ReadFunction::HoldingRegisters => flatten_modbus_result(
            ctx.read_holding_registers(frame.start, frame.quantity)
                .await,
        )
        .map(FrameBuffer::Registers),
        ReadFunction::InputRegisters => {
            flatten_modbus_result(ctx.read_input_registers(frame.start, frame.quantity).await)
                .map(FrameBuffer::Registers)
        }
    }
}

fn extract_value(
    buffer: &FrameBuffer,
    frame_start: u16,
    address: &ModbusAddress,
) -> Option<FieldValue> {
    match buffer {
        FrameBuffer::Bits(bits) => {
            let offset = (address.address - frame_start) as usize;
            bits.get(offset).map(|b| FieldValue::Boolean(*b))
        }
        FrameBuffer::Registers(regs) => {
            let offset = (address.address - frame_start) as usize;
            if let Some(bit) = address.bit {
                let reg = *regs.get(offset)?;
                return Some(FieldValue::Boolean((reg >> bit) & 1 == 1));
            }
            let count = address.format.register_count() as usize;
            let slice = regs.get(offset..offset + count)?;
            decode_registers(slice, &address.format, address.order)
        }
    }
}

fn combine_u32(a: u16, b: u16, order: ByteOrder) -> u32 {
    let (hi, lo) = match order {
        ByteOrder::Be => (a, b),
        ByteOrder::Le => (b, a),
        ByteOrder::BeSwap => (a.swap_bytes(), b.swap_bytes()),
        ByteOrder::LeSwap => (b.swap_bytes(), a.swap_bytes()),
    };
    ((hi as u32) << 16) | (lo as u32)
}

// A single word has no word order; SWAP exchanges its two bytes.
fn single_word(raw: u16, order: ByteOrder) -> u16 {
    match order {
        ByteOrder::BeSwap | ByteOrder::LeSwap => raw.swap_bytes(),
        ByteOrder::Be | ByteOrder::Le => raw,
    }
}

fn decode_registers(regs: &[u16], format: &DataFormat, order: ByteOrder) -> Option<FieldValue> {
    match format {
        DataFormat::Uint16 => Some(FieldValue::Integer(single_word(regs[0], order) as i64)),
        DataFormat::Int16 => Some(FieldValue::Integer(
            single_word(regs[0], order) as i16 as i64
        )),
        DataFormat::Uint32 => Some(FieldValue::Integer(
            combine_u32(regs[0], regs[1], order) as i64
        )),
        DataFormat::Int32 => Some(FieldValue::Integer(
            combine_u32(regs[0], regs[1], order) as i32 as i64,
        )),
        DataFormat::Float32 => Some(FieldValue::Float(f32::from_bits(combine_u32(
            regs[0], regs[1], order,
        )) as f64)),
        DataFormat::Float64 => {
            let (hi_pair, lo_pair) = match order {
                ByteOrder::Be | ByteOrder::BeSwap => ((regs[0], regs[1]), (regs[2], regs[3])),
                ByteOrder::Le | ByteOrder::LeSwap => ((regs[2], regs[3]), (regs[0], regs[1])),
            };
            let hi = combine_u32(hi_pair.0, hi_pair.1, order);
            let lo = combine_u32(lo_pair.0, lo_pair.1, order);
            let bits = ((hi as u64) << 32) | (lo as u64);
            Some(FieldValue::Float(f64::from_bits(bits)))
        }
        DataFormat::StringN(len) => {
            let mut bytes = Vec::with_capacity(regs.len() * 2);
            for r in regs {
                bytes.push((r >> 8) as u8);
                bytes.push((r & 0xFF) as u8);
            }
            bytes.truncate(*len as usize);
            String::from_utf8(bytes).ok().map(FieldValue::String)
        }
        DataFormat::Bit => None,
    }
}

fn split_u32(raw: u32, order: ByteOrder) -> Vec<u16> {
    let hi = (raw >> 16) as u16;
    let lo = (raw & 0xFFFF) as u16;
    match order {
        ByteOrder::Be => vec![hi, lo],
        ByteOrder::Le => vec![lo, hi],
        ByteOrder::BeSwap => vec![hi.swap_bytes(), lo.swap_bytes()],
        ByteOrder::LeSwap => vec![lo.swap_bytes(), hi.swap_bytes()],
    }
}

fn encode_registers(
    value: &FieldValue,
    format: &DataFormat,
    order: ByteOrder,
) -> Result<Vec<u16>, ModbusOpError> {
    match format {
        DataFormat::Uint16 | DataFormat::Int16 => {
            let raw = value.as_f64().ok_or_else(|| {
                ModbusOpError::Invalid("valeur non numérique pour un registre entier".to_string())
            })? as i64;
            Ok(vec![single_word(raw as u16, order)])
        }
        DataFormat::Uint32 | DataFormat::Int32 => {
            let raw = value
                .as_f64()
                .ok_or_else(|| ModbusOpError::Invalid("valeur non numérique".to_string()))?
                as i64 as u32;
            Ok(split_u32(raw, order))
        }
        DataFormat::Float32 => {
            let raw = value
                .as_f64()
                .ok_or_else(|| ModbusOpError::Invalid("valeur non numérique".to_string()))?
                as f32;
            Ok(split_u32(raw.to_bits(), order))
        }
        DataFormat::Float64 | DataFormat::StringN(_) => Err(ModbusOpError::Invalid(
            "écriture non supportée pour ce format (hors scope v1)".to_string(),
        )),
        DataFormat::Bit => Err(ModbusOpError::Invalid(
            "format bit non écrivable via un registre (utiliser un coil)".to_string(),
        )),
    }
}

async fn write_value(
    ctx: &mut ModbusContext,
    address: &ModbusAddress,
    value: &FieldValue,
    write_rules: &[WriteRule],
) -> Result<(), ModbusOpError> {
    let function = resolve_write_function(write_rules, address).map_err(ModbusOpError::Invalid)?;

    match (address.kind, function) {
        (RegisterKind::Coil, WriteFunction::WriteSingleCoil) => {
            let b = value.as_f64().map(|f| f != 0.0).unwrap_or(false);
            flatten_modbus_result(ctx.write_single_coil(address.address, b).await)
        }
        (RegisterKind::Coil, WriteFunction::WriteMultipleCoils) => {
            let b = value.as_f64().map(|f| f != 0.0).unwrap_or(false);
            flatten_modbus_result(ctx.write_multiple_coils(address.address, &[b]).await)
        }
        (RegisterKind::Holding, WriteFunction::WriteSingleRegister) => {
            let regs = encode_registers(value, &address.format, address.order)?;
            if regs.len() != 1 {
                return Err(ModbusOpError::Invalid(
                    "WriteSingleRegister ne supporte qu'un format tenant sur 1 registre"
                        .to_string(),
                ));
            }
            flatten_modbus_result(ctx.write_single_register(address.address, regs[0]).await)
        }
        (RegisterKind::Holding, WriteFunction::WriteMultipleRegisters) => {
            let regs = encode_registers(value, &address.format, address.order)?;
            flatten_modbus_result(ctx.write_multiple_registers(address.address, &regs).await)
        }
        (RegisterKind::Coil, _) => Err(ModbusOpError::Invalid(
            "fonction d'écriture incompatible avec un coil".to_string(),
        )),
        (RegisterKind::Holding, _) => Err(ModbusOpError::Invalid(
            "fonction d'écriture incompatible avec un holding register".to_string(),
        )),
        (RegisterKind::DiscreteInput, _) | (RegisterKind::Input, _) => Err(ModbusOpError::Invalid(
            "adresse en lecture seule (discrete input / input register)".to_string(),
        )),
    }
}

pub struct ModbusDriverFactory;

impl DriverFactory for ModbusDriverFactory {
    fn assistance_capabilities(&self) -> Vec<crate::acquisition::assistance::AssistanceCapability> {
        assistance::capabilities()
    }
    fn build_assistance(
        &self,
        config: serde_json::Value,
    ) -> Result<Box<dyn crate::acquisition::assistance::DriverAssistance>, ConfigError> {
        self.build(config.clone())?;
        Ok(Box::new(assistance::Assistant(
            serde_json::from_value(config).map_err(|e| ConfigError(e.to_string()))?,
        )))
    }

    fn protocol_id(&self) -> &'static str {
        "modbus_tcp"
    }

    fn connection_config_schema(&self) -> serde_json::Value {
        serde_json::json!({
            "type": "object",
            "required": ["host", "unit_id"],
            "properties": {
                "host": { "type": "string", "title": "Adresse IP / hostname" },
                "port": { "type": "integer", "title": "Port TCP", "default": 502 },
                "unit_id": { "type": "integer", "title": "Unit ID (esclave)" },
                "write_poll_ms": { "type": "integer", "title": "Cadence de détection des écritures (ms)", "default": 1000 },
                "read_frames": {
                    "type": "array",
                    "title": "Trames de lecture",
                    "items": {
                        "type": "object",
                        "required": ["function", "start", "quantity", "poll_ms"],
                        "properties": {
                            "id": { "type": "string", "title": "Identifiant (optionnel, pour lever une ambiguïté @frame_id)" },
                            "function": { "type": "string", "enum": ["coils", "discrete_inputs", "holding_registers", "input_registers"] },
                            "start": { "type": "integer" },
                            "quantity": { "type": "integer" },
                            "poll_ms": { "type": "integer" }
                        }
                    }
                },
                "write_rules": {
                    "type": "array",
                    "title": "Règles d'écriture par plage",
                    "items": {
                        "type": "object",
                        "required": ["range", "function"],
                        "properties": {
                            "range": {
                                "type": "array",
                                "title": "Plage d'adresses (inclusive)",
                                "items": [
                                    { "type": "integer", "title": "start" },
                                    { "type": "integer", "title": "quantity" }
                                ]
                            },
                            "function": { "type": "string", "enum": ["write_single_coil", "write_single_register", "write_multiple_coils", "write_multiple_registers"] }
                        }
                    }
                }
            }
        })
    }

    fn address_help(&self) -> AddressHelp {
        AddressHelp {
            placeholder: "HR100:FLOAT32:BE".to_string(),
            example: "HR104:FLOAT32:BE_SWAP, COIL12, DI5, HR100.3, HR104:FLOAT32@fast_block"
                .to_string(),
            description:
                "Préfixe HR/IR/CO(COIL)/DI + adresse, bit optionnel (.N), format/ordre optionnels \
                (UINT16/INT16/UINT32/INT32/FLOAT32/FLOAT64/STRING<n>, BE/LE/BE_SWAP/LE_SWAP). \
                Suffixe @frame_id pour lever une ambiguïté entre trames qui se chevauchent."
                    .to_string(),
        }
    }

    fn build(&self, raw_config: serde_json::Value) -> Result<Box<dyn FieldDriver>, ConfigError> {
        let config: ModbusConnectionConfig = serde_json::from_value(raw_config)
            .map_err(|e| ConfigError(format!("config Modbus invalide: {}", e)))?;
        Ok(Box::new(ModbusDriver::new(config)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn simulator_disconnect_marks_last_value_bad() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        // Une lecture réussit, puis le simulateur ferme la session et son port d’écoute.
        let server = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = [0u8; 12];
            socket.read_exact(&mut request).await.unwrap();
            socket
                .write_all(&[request[0], request[1], 0, 0, 0, 5, 1, 3, 2, 0, 42])
                .await
                .unwrap();
            socket.shutdown().await.unwrap();
        });
        let config = serde_json::from_value(serde_json::json!({
            "host":"127.0.0.1", "port":port, "unit_id":1,
            "read_frames":[{"function":"holding_registers", "start":0, "quantity":1, "poll_ms":10}]
        }))
        .unwrap();
        let mapping: MappingEntry = serde_json::from_value(serde_json::json!({
            "connection_id":"plc", "address":"HR0:INT16", "context_path":"sensor.data", "direction":"read", "io_type":"int"
        })).unwrap();
        let context = Arc::new(Mutex::new(Context::new()));
        let (_, value) = crate::runtime::builtin_measurements::create_io_measurement(
            FieldValue::Integer(0),
            0,
            0,
            0,
        );
        context.lock().unwrap().vars.insert("sensor".into(), value);
        let (tx, rx) = watch::channel(false);
        let driver_context = context.clone();
        let driver = tokio::spawn(async move {
            ModbusDriver::new(config)
                .run(vec![mapping], driver_context, rx)
                .await
        });
        let observed = tokio::time::timeout(Duration::from_secs(3), async {
            loop {
                let value = context.lock().unwrap().get_value_by_path("sensor").unwrap();
                if let crate::ast::Value::Template(instance) = value {
                    let instance = instance.lock().unwrap();
                    if matches!(instance.fields["data"], crate::ast::Value::Integer(42))
                        && matches!(
                            instance.fields["quality"],
                            crate::ast::Value::Integer(
                                crate::runtime::builtin_measurements::QUALITY_BAD
                            )
                        )
                    {
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        tx.send(true).unwrap();
        driver.await.unwrap().unwrap();
        server.await.unwrap();
        assert!(
            observed.is_ok(),
            "la dernière valeur doit rester à 42 avec une mauvaise qualité après déconnexion"
        );
    }

    #[test]
    fn single_register_byte_swap_round_trips() {
        for order in [
            ByteOrder::Be,
            ByteOrder::Le,
            ByteOrder::BeSwap,
            ByteOrder::LeSwap,
        ] {
            let expected = if matches!(order, ByteOrder::BeSwap | ByteOrder::LeSwap) {
                0x3412
            } else {
                0x1234
            };
            for format in [DataFormat::Int16, DataFormat::Uint16] {
                let encoded =
                    encode_registers(&FieldValue::Integer(0x1234), &format, order).unwrap();
                assert_eq!(encoded, vec![expected]);
                assert_eq!(
                    decode_registers(&encoded, &format, order),
                    Some(FieldValue::Integer(0x1234))
                );
            }
        }
    }

    #[test]
    fn decodes_float32_big_endian() {
        let raw = 65.0f32.to_bits();
        let regs = [((raw >> 16) as u16), (raw & 0xFFFF) as u16];
        let value = decode_registers(&regs, &DataFormat::Float32, ByteOrder::Be).unwrap();
        match value {
            FieldValue::Float(f) => assert!((f - 65.0).abs() < 0.001),
            other => panic!("attendu Float, reçu {:?}", other),
        }
    }

    #[test]
    fn encode_decode_round_trip_float32_word_swap() {
        let original = FieldValue::Float(21.5);
        let regs = encode_registers(&original, &DataFormat::Float32, ByteOrder::BeSwap).unwrap();
        let decoded = decode_registers(&regs, &DataFormat::Float32, ByteOrder::BeSwap).unwrap();
        match decoded {
            FieldValue::Float(f) => assert!((f - 21.5).abs() < 0.001),
            other => panic!("attendu Float, reçu {:?}", other),
        }
    }

    #[test]
    fn decodes_uint32_little_endian() {
        let raw: u32 = 0x1234_5678;
        let regs = [(raw & 0xFFFF) as u16, (raw >> 16) as u16]; // mot bas en premier (LE)
        let value = decode_registers(&regs, &DataFormat::Uint32, ByteOrder::Le).unwrap();
        assert_eq!(value, FieldValue::Integer(raw as i64));
    }

    #[test]
    fn extract_value_reads_bit_within_register() {
        let buffer = FrameBuffer::Registers(vec![0b0000_1000]);
        let address = ModbusAddress {
            kind: RegisterKind::Holding,
            address: 100,
            bit: Some(3),
            format: DataFormat::Uint16,
            order: ByteOrder::Be,
        };
        let value = extract_value(&buffer, 100, &address).unwrap();
        assert_eq!(value, FieldValue::Boolean(true));
    }

    #[test]
    fn extract_value_reads_coil_from_bits_buffer() {
        let buffer = FrameBuffer::Bits(vec![false, true, false]);
        let address = ModbusAddress {
            kind: RegisterKind::Coil,
            address: 1,
            bit: None,
            format: DataFormat::Bit,
            order: ByteOrder::Be,
        };
        let value = extract_value(&buffer, 0, &address).unwrap();
        assert_eq!(value, FieldValue::Boolean(true));
    }
}
