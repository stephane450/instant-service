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
//! Adaptation des valeurs runtime en nœuds consultables, sans récursion ni transport HTTP.
//! Les verrous sont toujours acquis sans attente et ne sortent jamais de ce module.
use super::native::template_fields;
use super::{BrowseError, Node, MAX_SCAN};
use crate::ast::{MapKey, Value};

pub(super) fn type_label(field_type: &crate::ast::FieldType) -> String {
    use crate::ast::FieldType;
    match field_type {
        FieldType::Integer => "Int".into(),
        FieldType::Float => "Float".into(),
        FieldType::String => "String".into(),
        FieldType::Boolean => "Bool".into(),
        FieldType::Template(name) => name.clone(),
        FieldType::List(element) => format!("List<{}>", type_label(element)),
        FieldType::Map(key, value) => format!("Map<{}, {}>", type_label(key), type_label(value)),
        FieldType::Range => "Range".into(),
        FieldType::Void => "Void".into(),
    }
}

/// Copie uniquement les enfants directs et libère chaque verrou avant la récursion.
pub(super) fn children(value: &Value) -> Result<Vec<(String, String, Value)>, BrowseError> {
    let mut result: Vec<_> = match value {
        Value::Template(v) => template_fields(&*v.try_lock().map_err(|_| BrowseError::Busy)?)?
            .iter()
            .take(MAX_SCAN)
            .map(|(k, v)| (k.clone(), k.clone(), v.clone()))
            .collect(),
        Value::List(v) => v
            .try_lock()
            .map_err(|_| BrowseError::Busy)?
            .iter()
            .take(MAX_SCAN)
            .enumerate()
            .map(|(i, v)| (i.to_string(), format!("[{i}]"), v.clone()))
            .collect(),
        Value::Map(v) => v
            .try_lock()
            .map_err(|_| BrowseError::Busy)?
            .iter()
            .take(MAX_SCAN)
            .map(|(k, v)| match k {
                MapKey::String(k) => (format!("s:{k}"), format!("[{k:?}]"), v.clone()),
                MapKey::Integer(k) => (format!("i:{k}"), format!("[{k}]"), v.clone()),
            })
            .collect(),
        _ => vec![],
    };
    result.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(result)
}
/// Résout un segment sans confondre les clés de map entières et textuelles.
pub(super) fn child(value: Value, segment: &str) -> Result<Option<Value>, BrowseError> {
    Ok(match value {
        Value::Template(v) => template_fields(&*v.try_lock().map_err(|_| BrowseError::Busy)?)?
            .get(segment)
            .cloned(),
        Value::List(v) => {
            let values = v.try_lock().map_err(|_| BrowseError::Busy)?;
            segment
                .parse::<usize>()
                .ok()
                .and_then(|i| values.get(i).cloned())
        }
        Value::Map(v) => {
            let values = v.try_lock().map_err(|_| BrowseError::Busy)?;
            let key = if let Some(k) = segment.strip_prefix("s:") {
                Some(MapKey::String(k.into()))
            } else {
                segment
                    .strip_prefix("i:")
                    .and_then(|k| k.parse().ok())
                    .map(MapKey::Integer)
            };
            key.and_then(|k| values.get(&k).cloned())
        }
        _ => None,
    })
}
/// Produit un aperçu scalaire borné ; les objets restent explorables à la demande.
pub(super) fn node(name: String, path: Vec<String>, value: &Value) -> Node {
    let (field_type, scalar, expandable, error) = match value {
        Value::Integer(v) => ("Int".into(), Some(serde_json::json!(v)), false, None),
        Value::Float(v) => ("Float".into(), Some(serde_json::json!(v)), false, None),
        Value::String(v) => (
            "String".into(),
            Some(serde_json::json!(v.chars().take(4096).collect::<String>())),
            false,
            if v.chars().count() > 4096 {
                Some("Texte limité à 4096 caractères".into())
            } else {
                None
            },
        ),
        Value::Boolean(v) => ("Bool".into(), Some(serde_json::json!(v)), false, None),
        Value::Template(v) => match v.try_lock() {
            Ok(v) => (
                v.template_name.clone(),
                None,
                !v.fields.is_empty() || super::native::has_fields(&v),
                None,
            ),
            Err(_) => ("Object".into(), None, true, Some("Objet occupé".into())),
        },
        Value::List(v) => match v.try_lock() {
            Ok(v) => (
                "List".into(),
                Some(serde_json::json!(v.len())),
                !v.is_empty(),
                None,
            ),
            Err(_) => ("List".into(), None, true, Some("Objet occupé".into())),
        },
        Value::Map(v) => match v.try_lock() {
            Ok(v) => (
                "Map".into(),
                Some(serde_json::json!(v.len())),
                !v.is_empty(),
                None,
            ),
            Err(_) => ("Map".into(), None, true, Some("Objet occupé".into())),
        },
        Value::Null => ("Null".into(), Some(serde_json::Value::Null), false, None),
        Value::Void => ("Void".into(), None, false, None),
        Value::Range(_) => ("Range".into(), None, false, None),
        Value::SpawnHandle(v) => (
            "SpawnHandle".into(),
            Some(serde_json::json!(v)),
            false,
            None,
        ),
    };
    Node {
        name,
        path,
        field_type,
        value: scalar,
        value_format: matches!(value, Value::List(_) | Value::Map(_)).then_some("collection_size"),
        expandable,
        error,
    }
}

/// Seuls les objets IO déclarent ces champs comme des horodatages Unix en microsecondes.
pub(super) fn is_measurement(value: &Value) -> bool {
    match value {
        Value::Template(instance) => instance.try_lock().is_ok_and(|instance| {
            crate::runtime::builtin_measurements::is_io_template(&instance.template_name)
        }),
        _ => false,
    }
}
