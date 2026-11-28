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
//! Configuration propre au driver Modbus TCP : trames de lecture groupées (avec
//! cadence indépendante par trame) + règles d'écriture par plage (code fonction
//! choisi par équipement). Entièrement opaque au noyau générique : seul ce module l'interprète.

use serde::{Deserialize, Serialize};

use super::address::{ModbusAddress, RegisterKind};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ReadFunction {
    Coils,
    DiscreteInputs,
    HoldingRegisters,
    InputRegisters,
}

impl ReadFunction {
    fn matches_register_kind(&self, kind: RegisterKind) -> bool {
        matches!(
            (self, kind),
            (ReadFunction::Coils, RegisterKind::Coil)
                | (ReadFunction::DiscreteInputs, RegisterKind::DiscreteInput)
                | (ReadFunction::HoldingRegisters, RegisterKind::Holding)
                | (ReadFunction::InputRegisters, RegisterKind::Input)
        )
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ReadFrame {
    #[serde(default)]
    pub id: Option<String>,
    pub function: ReadFunction,
    pub start: u16,
    pub quantity: u16,
    pub poll_ms: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WriteFunction {
    WriteSingleCoil,
    WriteSingleRegister,
    WriteMultipleCoils,
    WriteMultipleRegisters,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct WriteRule {
    /// Plage [start, end] inclusive d'adresses couvertes par cette règle.
    pub range: [u16; 2],
    pub function: WriteFunction,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ModbusConnectionConfig {
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    pub unit_id: u8,
    #[serde(default)]
    pub read_frames: Vec<ReadFrame>,
    #[serde(default)]
    pub write_rules: Vec<WriteRule>,
    #[serde(default = "default_write_poll_ms")]
    pub write_poll_ms: u64,
}

fn default_port() -> u16 {
    502
}

fn default_write_poll_ms() -> u64 {
    1000
}

/// Résout une adresse déjà parsée vers l'index de la trame de lecture qui la
/// couvre (intervalle [start, start+quantity[, en tenant compte de la taille du
/// format). `explicit_frame_id` lève l'ambiguïté si plusieurs trames se chevauchent.
pub fn resolve_frame(
    frames: &[ReadFrame],
    address: &ModbusAddress,
    explicit_frame_id: Option<&str>,
) -> Result<usize, String> {
    let register_count = address.format.register_count() as u32;
    let end = address.address as u32 + register_count;

    let matches: Vec<usize> = frames
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            f.function.matches_register_kind(address.kind)
                && (address.address as u32) >= f.start as u32
                && end <= (f.start as u32 + f.quantity as u32)
        })
        .map(|(i, _)| i)
        .collect();

    if let Some(frame_id) = explicit_frame_id {
        return matches
            .into_iter()
            .find(|&i| frames[i].id.as_deref() == Some(frame_id))
            .ok_or_else(|| {
                format!(
                    "trame '{}' introuvable ou ne couvre pas cette adresse",
                    frame_id
                )
            });
    }

    match matches.len() {
        0 => Err("aucune trame configurée ne couvre cette adresse".to_string()),
        1 => Ok(matches[0]),
        n => Err(format!(
            "adresse ambiguë: {} trames la couvrent, précisez avec @frame_id",
            n
        )),
    }
}

/// Résout quel code fonction utiliser pour écrire une adresse donnée, selon les
/// règles par plage (un équipement peut n'accepter que Single ou que Multiple).
pub fn resolve_write_function(
    write_rules: &[WriteRule],
    address: &ModbusAddress,
) -> Result<WriteFunction, String> {
    write_rules
        .iter()
        .find(|r| address.address >= r.range[0] && address.address <= r.range[1])
        .map(|r| r.function.clone())
        .ok_or_else(|| "aucune règle d'écriture configurée ne couvre cette adresse".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acquisition::drivers::modbus::address::{ByteOrder, DataFormat};

    fn holding_address(addr: u16, format: DataFormat) -> ModbusAddress {
        ModbusAddress {
            kind: RegisterKind::Holding,
            address: addr,
            bit: None,
            format,
            order: ByteOrder::Be,
        }
    }

    #[test]
    fn resolves_single_covering_frame() {
        let frames = vec![ReadFrame {
            id: None,
            function: ReadFunction::HoldingRegisters,
            start: 100,
            quantity: 20,
            poll_ms: 1000,
        }];
        let addr = holding_address(104, DataFormat::Uint16);
        assert_eq!(resolve_frame(&frames, &addr, None).unwrap(), 0);
    }

    #[test]
    fn rejects_address_outside_any_frame() {
        let frames = vec![ReadFrame {
            id: None,
            function: ReadFunction::HoldingRegisters,
            start: 100,
            quantity: 20,
            poll_ms: 1000,
        }];
        let addr = holding_address(500, DataFormat::Uint16);
        assert!(resolve_frame(&frames, &addr, None).is_err());
    }

    #[test]
    fn rejects_multi_register_value_spanning_past_frame_end() {
        let frames = vec![ReadFrame {
            id: None,
            function: ReadFunction::HoldingRegisters,
            start: 100,
            quantity: 10,
            poll_ms: 1000,
        }];
        // adresse 109 + FLOAT32 (2 registres) déborde de la trame (fin = 110)
        let addr = holding_address(109, DataFormat::Float32);
        assert!(resolve_frame(&frames, &addr, None).is_err());
    }

    #[test]
    fn ambiguous_overlapping_frames_require_explicit_frame_id() {
        let frames = vec![
            ReadFrame {
                id: Some("fast".to_string()),
                function: ReadFunction::HoldingRegisters,
                start: 100,
                quantity: 4,
                poll_ms: 200,
            },
            ReadFrame {
                id: Some("full".to_string()),
                function: ReadFunction::HoldingRegisters,
                start: 100,
                quantity: 200,
                poll_ms: 5000,
            },
        ];
        let addr = holding_address(101, DataFormat::Uint16);

        assert!(resolve_frame(&frames, &addr, None).is_err());
        assert_eq!(resolve_frame(&frames, &addr, Some("fast")).unwrap(), 0);
        assert_eq!(resolve_frame(&frames, &addr, Some("full")).unwrap(), 1);
    }

    #[test]
    fn write_function_resolved_per_range() {
        let rules = vec![
            WriteRule {
                range: [100, 119],
                function: WriteFunction::WriteMultipleRegisters,
            },
            WriteRule {
                range: [200, 201],
                function: WriteFunction::WriteSingleRegister,
            },
        ];
        let addr_a = holding_address(104, DataFormat::Uint16);
        let addr_b = holding_address(200, DataFormat::Uint16);
        let addr_c = holding_address(999, DataFormat::Uint16);

        assert_eq!(
            resolve_write_function(&rules, &addr_a).unwrap(),
            WriteFunction::WriteMultipleRegisters
        );
        assert_eq!(
            resolve_write_function(&rules, &addr_b).unwrap(),
            WriteFunction::WriteSingleRegister
        );
        assert!(resolve_write_function(&rules, &addr_c).is_err());
    }
}
