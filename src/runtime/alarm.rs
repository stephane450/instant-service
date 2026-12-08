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
//! Types et registre des alarmes du runtime.

mod catalog;
mod lifecycle;
mod store;
#[cfg(test)]
mod tests;
mod writer;

pub(crate) use catalog::{AlarmCatalog, CatalogEvent, CatalogVersion};
pub(crate) use lifecycle::{AlarmLifecycle, Occurrence, ACKNOWLEDGE_RIGHT};
pub(crate) use store::{HistoryPage, HistoryQuery};

use std::collections::HashMap;
use std::sync::Arc;
use crate::lock::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ast::{
    Expr, FieldMetadata, FieldType, TemplateAlarm, TemplateDef, TemplateField, TemplateInstance,
    Value,
};

pub const TYPE: &str = "Alarm";
pub const READ_ONLY: &str = "Une alarme et ses propriétés sont en lecture seule";
pub const CONFIG_KEYS: &[&str] = &[
    "label",
    "normal_label",
    "fault_label",
    "severity",
    "priority",
];

pub const PROPERTIES: &[(&str, FieldType)] = &[
    ("active", FieldType::Boolean),
    ("state", FieldType::String),
    ("label", FieldType::String),
    ("normal_label", FieldType::String),
    ("fault_label", FieldType::String),
    ("display_label", FieldType::String),
    ("severity", FieldType::String),
    ("priority", FieldType::Integer),
    ("timestamp", FieldType::Integer),
    ("activated_at", FieldType::Integer),
    ("cleared_at", FieldType::Integer),
];

pub fn definition() -> TemplateDef {
    TemplateDef {
        name: TYPE.into(),
        parent: None,
        fields: PROPERTIES
            .iter()
            .map(|(name, field_type)| TemplateField {
                name: (*name).into(),
                field_type: field_type.clone(),
                default_value: None,
                metadata: FieldMetadata::new(),
                byte_pos: 0,
            })
            .collect(),
        methods: vec![],
        alarms: vec![],
        locked: true,
        byte_pos: 0,
        version: None,
    }
}

pub fn is_alarm(value: &Value) -> bool {
    matches!(value, Value::Template(instance) if instance.lock().unwrap().template_name == TYPE)
}

pub fn update(alarm: &TemplateAlarm, active: bool, previous: Option<&Value>) -> Option<Value> {
    let previous = match previous {
        Some(Value::Template(instance)) => Some(instance.lock().unwrap()),
        _ => None,
    };
    let old = |name| previous.as_ref().and_then(|state| state.fields.get(name));
    if matches!(old("active"), Some(Value::Boolean(value)) if *value == active) {
        return None;
    }
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros() as i64;
    let configured = |name| {
        alarm
            .properties
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    };
    let property = |name, fallback: &str| match configured(name) {
        Some(Expr::String(value)) => value.clone(),
        _ => fallback.to_string(),
    };
    let priority = match configured("priority") {
        Some(Expr::Integer(value)) => *value,
        _ => 0,
    };
    let label = property("label", &alarm.name);
    let normal = property("normal_label", &label);
    let fault = property("fault_label", &label);
    let prior_time = |name| old(name).cloned().unwrap_or(Value::Integer(0));
    let fields = HashMap::from([
        ("active".into(), Value::Boolean(active)),
        (
            "state".into(),
            Value::String(if active { "active" } else { "normal" }.into()),
        ),
        ("label".into(), Value::String(label)),
        (
            "display_label".into(),
            Value::String(if active {
                fault.clone()
            } else {
                normal.clone()
            }),
        ),
        ("normal_label".into(), Value::String(normal)),
        ("fault_label".into(), Value::String(fault)),
        (
            "severity".into(),
            Value::String(property("severity", "medium")),
        ),
        ("priority".into(), Value::Integer(priority)),
        ("timestamp".into(), Value::Integer(timestamp)),
        (
            "activated_at".into(),
            if active {
                Value::Integer(timestamp)
            } else {
                prior_time("activated_at")
            },
        ),
        (
            "cleared_at".into(),
            if !active && previous.is_some() {
                Value::Integer(timestamp)
            } else {
                prior_time("cleared_at")
            },
        ),
    ]);
    Some(Value::Template(Arc::new(Mutex::new(TemplateInstance {
        template_name: TYPE.into(),
        fields,
        builtin_data: None,
    }))))
}

/// Remplace atomiquement l’état de l’alarme tout en conservant son identité partagée.
pub fn apply(fields: &mut HashMap<String, Value>, name: &str, value: &Value) -> Option<Value> {
    if let (Some(Value::Template(existing)), Value::Template(snapshot)) = (fields.get(name), value)
    {
        let updated = snapshot.lock().unwrap().fields.clone();
        let mut existing = existing.lock().unwrap();
        let previous = existing.clone();
        existing.fields = updated;
        return Some(Value::Template(Arc::new(Mutex::new(previous))));
    }
    fields.insert(name.into(), value.clone())
}
