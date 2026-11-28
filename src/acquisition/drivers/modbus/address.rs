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
//! Grammaire de l'adresse textuelle Modbus : `<Préfixe><Adresse>[.<Bit>][:<Format>[:<Ordre>]][@frame_id]`
//! Saisie directement par l'utilisateur dans l'éditeur. Opaque pour le noyau
//! générique : seul ce module sait l'interpréter.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegisterKind {
    Coil,
    DiscreteInput,
    Holding,
    Input,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ByteOrder {
    Be,
    Le,
    BeSwap,
    LeSwap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataFormat {
    Bit,
    Uint16,
    Int16,
    Uint32,
    Int32,
    Float32,
    Float64,
    StringN(u8),
}

impl DataFormat {
    /// Nombre de registres 16 bits occupés par ce format.
    pub fn register_count(&self) -> u16 {
        match self {
            DataFormat::Bit | DataFormat::Uint16 | DataFormat::Int16 => 1,
            DataFormat::Uint32 | DataFormat::Int32 | DataFormat::Float32 => 2,
            DataFormat::Float64 => 4,
            DataFormat::StringN(len) => (*len as u16 + 1) / 2,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModbusAddress {
    pub kind: RegisterKind,
    pub address: u16,
    pub bit: Option<u8>,
    pub format: DataFormat,
    pub order: ByteOrder,
}

/// Parse l'adresse complète y compris le suffixe optionnel `@frame_id` (levée
/// d'ambiguïté quand plusieurs trames couvrent la même adresse).
pub fn parse_tag_address(text: &str) -> Result<(ModbusAddress, Option<String>), String> {
    let mut parts = text.splitn(2, '@');
    let address_text = parts.next().unwrap_or("");
    let frame_id = parts.next().map(|s| s.to_string());
    let address = parse_address(address_text)?;
    Ok((address, frame_id))
}

fn parse_address(text: &str) -> Result<ModbusAddress, String> {
    let segments: Vec<&str> = text.split(':').collect();
    if segments.is_empty() || segments.len() > 3 {
        return Err(format!("adresse Modbus invalide: '{}'", text));
    }

    let addr_part = segments[0];
    let format_part = segments.get(1).copied();
    let order_part = segments.get(2).copied();

    let (kind, rest) = if let Some(r) = addr_part.strip_prefix("COIL") {
        (RegisterKind::Coil, r)
    } else if let Some(r) = addr_part.strip_prefix("CO") {
        (RegisterKind::Coil, r)
    } else if let Some(r) = addr_part.strip_prefix("DI") {
        (RegisterKind::DiscreteInput, r)
    } else if let Some(r) = addr_part.strip_prefix("HR") {
        (RegisterKind::Holding, r)
    } else if let Some(r) = addr_part.strip_prefix("IR") {
        (RegisterKind::Input, r)
    } else {
        return Err(format!(
            "préfixe d'adresse Modbus inconnu dans '{}' (attendu HR/IR/CO/COIL/DI)",
            text
        ));
    };

    let mut rest_parts = rest.splitn(2, '.');
    let address_str = rest_parts.next().unwrap_or("");
    let bit_str = rest_parts.next();

    let address: u16 = address_str
        .parse()
        .map_err(|_| format!("adresse numérique invalide: '{}'", address_str))?;

    let bit = match bit_str {
        Some(b) => {
            let value: u8 = b
                .parse()
                .map_err(|_| format!("index de bit invalide: '{}'", b))?;
            if value > 15 {
                return Err(format!("index de bit hors plage (0-15): {}", value));
            }
            Some(value)
        }
        None => None,
    };

    let is_bit_register = matches!(kind, RegisterKind::Coil | RegisterKind::DiscreteInput);

    if is_bit_register {
        if format_part.is_some() {
            return Err("un format ne peut pas être spécifié pour un coil/discrete input (toujours booléen)".to_string());
        }
        if bit.is_some() {
            return Err(
                "un index de bit n'a pas de sens sur un coil/discrete input (déjà un bit)"
                    .to_string(),
            );
        }
        return Ok(ModbusAddress {
            kind,
            address,
            bit: None,
            format: DataFormat::Bit,
            order: ByteOrder::Be,
        });
    }

    let format = match format_part {
        None => DataFormat::Uint16,
        Some(f) => parse_format(f)?,
    };

    if bit.is_some() && !matches!(format, DataFormat::Uint16 | DataFormat::Int16) {
        return Err(
            "un index de bit n'est possible que sur un format tenant sur 1 registre (UINT16/INT16)"
                .to_string(),
        );
    }

    let order = match order_part {
        None => ByteOrder::Be,
        Some(o) => parse_order(o)?,
    };

    Ok(ModbusAddress {
        kind,
        address,
        bit,
        format,
        order,
    })
}

fn parse_format(text: &str) -> Result<DataFormat, String> {
    match text {
        "UINT16" => Ok(DataFormat::Uint16),
        "INT16" => Ok(DataFormat::Int16),
        "UINT32" => Ok(DataFormat::Uint32),
        "INT32" => Ok(DataFormat::Int32),
        "FLOAT32" => Ok(DataFormat::Float32),
        "FLOAT64" => Ok(DataFormat::Float64),
        other if other.starts_with("STRING") => {
            let len: u8 = other[6..]
                .parse()
                .map_err(|_| format!("longueur STRING invalide: '{}'", other))?;
            Ok(DataFormat::StringN(len))
        }
        other => Err(format!("format de donnée inconnu: '{}'", other)),
    }
}

fn parse_order(text: &str) -> Result<ByteOrder, String> {
    match text {
        "BE" => Ok(ByteOrder::Be),
        "LE" => Ok(ByteOrder::Le),
        "BE_SWAP" => Ok(ByteOrder::BeSwap),
        "LE_SWAP" => Ok(ByteOrder::LeSwap),
        other => Err(format!(
            "ordre d'octets inconnu: '{}' (attendu BE/LE/BE_SWAP/LE_SWAP)",
            other
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_holding_register_default_format() {
        let (addr, frame) = parse_tag_address("HR100").unwrap();
        assert_eq!(addr.kind, RegisterKind::Holding);
        assert_eq!(addr.address, 100);
        assert_eq!(addr.format, DataFormat::Uint16);
        assert_eq!(addr.order, ByteOrder::Be);
        assert_eq!(frame, None);
    }

    #[test]
    fn parses_float32_with_word_swap_and_frame_suffix() {
        let (addr, frame) = parse_tag_address("HR104:FLOAT32:BE_SWAP@fast_block").unwrap();
        assert_eq!(addr.address, 104);
        assert_eq!(addr.format, DataFormat::Float32);
        assert_eq!(addr.order, ByteOrder::BeSwap);
        assert_eq!(frame, Some("fast_block".to_string()));
    }

    #[test]
    fn parses_coil_and_discrete_input() {
        let (coil, _) = parse_tag_address("COIL12").unwrap();
        assert_eq!(coil.kind, RegisterKind::Coil);
        assert_eq!(coil.format, DataFormat::Bit);

        let (co, _) = parse_tag_address("CO13").unwrap();
        assert_eq!(co.kind, RegisterKind::Coil);
        assert_eq!(co.address, 13);

        let (di, _) = parse_tag_address("DI5").unwrap();
        assert_eq!(di.kind, RegisterKind::DiscreteInput);
        assert_eq!(di.address, 5);
    }

    #[test]
    fn parses_bit_index_on_single_register_format() {
        let (addr, _) = parse_tag_address("HR100.3").unwrap();
        assert_eq!(addr.bit, Some(3));
        assert_eq!(addr.format, DataFormat::Uint16);
    }

    #[test]
    fn rejects_unknown_prefix() {
        assert!(parse_tag_address("XX100").is_err());
    }

    #[test]
    fn rejects_format_on_coil() {
        assert!(parse_tag_address("COIL12:FLOAT32").is_err());
    }

    #[test]
    fn rejects_bit_index_on_multi_register_format() {
        assert!(parse_tag_address("HR100.3:FLOAT32").is_err());
    }

    #[test]
    fn accepts_byte_order_on_single_register_format() {
        assert_eq!(
            parse_tag_address("HR100:UINT16:BE_SWAP").unwrap().0.order,
            ByteOrder::BeSwap
        );
    }

    #[test]
    fn register_count_matches_format() {
        assert_eq!(DataFormat::Uint16.register_count(), 1);
        assert_eq!(DataFormat::Float32.register_count(), 2);
        assert_eq!(DataFormat::Float64.register_count(), 4);
        assert_eq!(DataFormat::StringN(10).register_count(), 5);
    }
}
