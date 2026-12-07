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
//! Modèle de données générique (protocole-agnostique) : connexions, mappings,
//! valeur pivot et helpers de scaling/deadband partagés par tous les drivers.

use serde::{Deserialize, Serialize};
use std::convert::TryFrom;

/// Un identifiant de connexion doit pouvoir servir directement de clé sous communications.
pub(crate) fn validate_connection_id(id: &str) -> Result<(), &'static str> {
    use crate::lexer::{Lexer, Token};

    let mut tokens = Lexer::new(id);
    if !id.starts_with("_connection_")
        && matches!(tokens.next(), Some(Ok((0, Token::Identifier(_), end))) if end == id.len())
        && tokens.next().is_none()
    {
        Ok(())
    } else {
        Err("Identifiant de connexion invalide : utilisez des lettres sans accent, des chiffres ou des traits de soulignement, sans commencer par un chiffre. Les mots réservés et le préfixe _connection_ sont interdits. Exemple : automateCVC.")
    }
}

/// Type de mesure obligatoire pour un mapping d'acquisition.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IoType {
    Int,
    Float,
    String,
    Bool,
}

impl IoType {
    pub fn template_name(self) -> &'static str {
        match self {
            Self::Int => "IoInt",
            Self::Float => "IoFloat",
            Self::String => "IoString",
            Self::Bool => "IoBool",
        }
    }

    pub fn to_field_type(self) -> crate::ast::FieldType {
        match self {
            Self::Int => crate::ast::FieldType::Integer,
            Self::Float => crate::ast::FieldType::Float,
            Self::String => crate::ast::FieldType::String,
            Self::Bool => crate::ast::FieldType::Boolean,
        }
    }
}

/// Valeur pivot interne, miroir des 4 types scalaires natifs du langage IS
/// (voir `crate::ast::Value`). Template/List/Map/Range/Null/Void/SpawnHandle n'ont
/// pas de sens pour un point d'acquisition terrain et sont volontairement exclus.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
}

impl FieldValue {
    pub fn io_type(&self) -> IoType {
        match self {
            Self::Integer(_) => IoType::Int,
            Self::Float(_) => IoType::Float,
            Self::String(_) => IoType::String,
            Self::Boolean(_) => IoType::Bool,
        }
    }

    /// Vue numérique, utilisée par le scaling et le deadband (None pour String).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            FieldValue::Integer(i) => Some(*i as f64),
            FieldValue::Float(f) => Some(*f),
            FieldValue::Boolean(b) => Some(if *b { 1.0 } else { 0.0 }),
            FieldValue::String(_) => None,
        }
    }
}

impl From<FieldValue> for serde_json::Value {
    fn from(value: FieldValue) -> Self {
        match value {
            FieldValue::Integer(i) => serde_json::Value::from(i),
            FieldValue::Float(f) => serde_json::Value::from(f),
            FieldValue::String(s) => serde_json::Value::from(s),
            FieldValue::Boolean(b) => serde_json::Value::from(b),
        }
    }
}

/// Erreur de conversion depuis une `ast::Value` du Context (champ non scalaire).
#[derive(Debug, Clone, PartialEq)]
pub struct UnsupportedContextValue(pub String);

impl std::fmt::Display for UnsupportedContextValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "type de champ non exportable vers un équipement terrain: {}",
            self.0
        )
    }
}

impl std::error::Error for UnsupportedContextValue {}

impl TryFrom<crate::ast::Value> for FieldValue {
    type Error = UnsupportedContextValue;

    fn try_from(value: crate::ast::Value) -> Result<Self, Self::Error> {
        match value {
            crate::ast::Value::Integer(i) => Ok(FieldValue::Integer(i)),
            crate::ast::Value::Float(f) => Ok(FieldValue::Float(f)),
            crate::ast::Value::String(s) => Ok(FieldValue::String(s)),
            crate::ast::Value::Boolean(b) => Ok(FieldValue::Boolean(b)),
            crate::ast::Value::Template(_) => Err(UnsupportedContextValue("template".to_string())),
            crate::ast::Value::List(_) => Err(UnsupportedContextValue("list".to_string())),
            crate::ast::Value::Map(_) => Err(UnsupportedContextValue("map".to_string())),
            crate::ast::Value::Range(_) => Err(UnsupportedContextValue("range".to_string())),
            crate::ast::Value::SpawnHandle(_) => {
                Err(UnsupportedContextValue("spawn_handle".to_string()))
            }
            crate::ast::Value::Null => Err(UnsupportedContextValue("null".to_string())),
            crate::ast::Value::Void => Err(UnsupportedContextValue("void".to_string())),
        }
    }
}

/// Direction d'un mapping d'acquisition, commune aux protocoles terrain.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum MappingDirection {
    Read,
    Write,
    Bidirectional,
}

/// Mise à l'échelle linéaire optionnelle (raw <-> engineering), identique au modèle
/// OPC UA existant (src/opcua/mapping.rs).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ScalingConfig {
    pub enabled: bool,
    pub raw_min: f64,
    pub raw_max: f64,
    pub eng_min: f64,
    pub eng_max: f64,
    #[serde(default)]
    pub clamp: bool,
}

/// Applique le scaling si activé et si la valeur est numérique ; sinon, valeur inchangée.
pub fn apply_scaling(value: FieldValue, scaling: &ScalingConfig) -> FieldValue {
    if !scaling.enabled {
        return value;
    }
    let Some(raw) = value.as_f64() else {
        return value;
    };
    let span = scaling.raw_max - scaling.raw_min;
    if span == 0.0 {
        return value;
    }
    let ratio = (raw - scaling.raw_min) / span;
    let mut eng = scaling.eng_min + ratio * (scaling.eng_max - scaling.eng_min);
    if scaling.clamp {
        let (lo, hi) = if scaling.eng_min <= scaling.eng_max {
            (scaling.eng_min, scaling.eng_max)
        } else {
            (scaling.eng_max, scaling.eng_min)
        };
        eng = eng.clamp(lo, hi);
    }
    FieldValue::Float(eng)
}

/// Détermine si une nouvelle valeur doit être transmise par rapport à la dernière
/// valeur connue. Pas de valeur précédente => toujours transmettre.
pub fn exceeds_deadband(
    previous: Option<&FieldValue>,
    current: &FieldValue,
    deadband: f64,
) -> bool {
    let Some(previous) = previous else {
        return true;
    };
    if deadband <= 0.0 {
        return previous != current;
    }
    match (previous.as_f64(), current.as_f64()) {
        (Some(p), Some(c)) => (c - p).abs() >= deadband,
        _ => previous != current,
    }
}

/// Mapping protocole-agnostique : seule `address` varie en grammaire selon le driver
/// résolu via `connection_id` -> `ConnectionConfig::protocol`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MappingEntry {
    /// Identifiant stable (généré à la création), utilisé pour l'adressage REST (PUT/DELETE).
    #[serde(default = "default_mapping_id")]
    pub id: String,
    pub connection_id: String,
    pub address: String,
    pub context_path: String,
    pub direction: MappingDirection,
    #[serde(default)]
    pub io_type: Option<IoType>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scaling: Option<ScalingConfig>,
    #[serde(default)]
    pub deadband: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

fn default_mapping_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// Connexion à un équipement/serveur terrain. `config` est opaque au noyau : seul le
/// driver résolu par `protocol` sait l'interpréter (trames Modbus, device/network/COV
/// BACnet, etc.).
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ConnectionConfig {
    pub id: String,
    pub name: String,
    pub protocol: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub config: serde_json::Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_accepts_unresolved_type_but_rejects_invalid_types() {
        let mut json = serde_json::json!({
            "connection_id": "plc",
            "address": "HR100:FLOAT32",
            "context_path": "sensors.temperature",
            "direction": "read"
        });
        assert_eq!(
            serde_json::from_value::<MappingEntry>(json.clone())
                .unwrap()
                .io_type,
            None
        );
        json["io_type"] = serde_json::Value::Null;
        assert_eq!(
            serde_json::from_value::<MappingEntry>(json.clone())
                .unwrap()
                .io_type,
            None
        );
        for (name, io_type, template, field_type) in [
            ("int", IoType::Int, "IoInt", crate::ast::FieldType::Integer),
            (
                "float",
                IoType::Float,
                "IoFloat",
                crate::ast::FieldType::Float,
            ),
            (
                "string",
                IoType::String,
                "IoString",
                crate::ast::FieldType::String,
            ),
            (
                "bool",
                IoType::Bool,
                "IoBool",
                crate::ast::FieldType::Boolean,
            ),
        ] {
            json["io_type"] = serde_json::json!(name);
            let mapping: MappingEntry = serde_json::from_value(json.clone()).unwrap();
            assert_eq!(mapping.io_type, Some(io_type));
            assert_eq!(io_type.template_name(), template);
            assert_eq!(io_type.to_field_type(), field_type);
            assert_eq!(serde_json::to_value(mapping).unwrap()["io_type"], name);
        }
        for invalid in [serde_json::json!("integer"), serde_json::json!(0)] {
            json["io_type"] = invalid;
            assert!(serde_json::from_value::<MappingEntry>(json.clone()).is_err());
        }
    }

    #[test]
    fn scaling_linear_mapping() {
        let scaling = ScalingConfig {
            enabled: true,
            raw_min: 0.0,
            raw_max: 27648.0,
            eng_min: -20.0,
            eng_max: 150.0,
            clamp: false,
        };
        let result = apply_scaling(FieldValue::Integer(13824), &scaling);
        match result {
            FieldValue::Float(f) => assert!((f - 65.0).abs() < 0.01),
            other => panic!("attendu Float, reçu {:?}", other),
        }
    }

    #[test]
    fn scaling_clamp_limits_out_of_range_values() {
        let scaling = ScalingConfig {
            enabled: true,
            raw_min: 0.0,
            raw_max: 100.0,
            eng_min: 0.0,
            eng_max: 10.0,
            clamp: true,
        };
        let result = apply_scaling(FieldValue::Float(200.0), &scaling);
        assert_eq!(result, FieldValue::Float(10.0));
    }

    #[test]
    fn scaling_disabled_returns_value_unchanged() {
        let scaling = ScalingConfig {
            enabled: false,
            raw_min: 0.0,
            raw_max: 100.0,
            eng_min: 0.0,
            eng_max: 10.0,
            clamp: false,
        };
        let result = apply_scaling(FieldValue::Integer(42), &scaling);
        assert_eq!(result, FieldValue::Integer(42));
    }

    #[test]
    fn deadband_always_true_without_previous_value() {
        assert!(exceeds_deadband(None, &FieldValue::Float(1.0), 0.5));
    }

    #[test]
    fn deadband_blocks_small_variations() {
        let previous = FieldValue::Float(20.0);
        assert!(!exceeds_deadband(
            Some(&previous),
            &FieldValue::Float(20.2),
            0.5
        ));
        assert!(exceeds_deadband(
            Some(&previous),
            &FieldValue::Float(20.6),
            0.5
        ));
    }

    #[test]
    fn deadband_zero_falls_back_to_strict_inequality() {
        let previous = FieldValue::Boolean(false);
        assert!(exceeds_deadband(
            Some(&previous),
            &FieldValue::Boolean(true),
            0.0
        ));
        assert!(!exceeds_deadband(
            Some(&previous),
            &FieldValue::Boolean(false),
            0.0
        ));
    }

    #[test]
    fn field_value_try_from_rejects_non_scalar_ast_values() {
        let err = FieldValue::try_from(crate::ast::Value::Null).unwrap_err();
        assert_eq!(err, UnsupportedContextValue("null".to_string()));
    }

    #[test]
    fn field_value_try_from_accepts_scalar_ast_values() {
        assert_eq!(
            FieldValue::try_from(crate::ast::Value::Integer(7)).unwrap(),
            FieldValue::Integer(7)
        );
        assert_eq!(
            FieldValue::try_from(crate::ast::Value::Boolean(true)).unwrap(),
            FieldValue::Boolean(true)
        );
    }
}
