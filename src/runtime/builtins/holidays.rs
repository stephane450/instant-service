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

use super::{BuiltinMethod, BuiltinTypeRegistry};
use crate::ast::{FieldType, Value};
use crate::context::Context;
use crate::statescheduler::holidays::HolidayEntry;
use std::collections::HashMap;

// Macro helper pour extraire Holidays d'un Value::Template
macro_rules! extract_holidays {
    ($value:expr) => {
        match $value {
            Value::Template(inst_arc) => {
                let inst = inst_arc.lock().unwrap();
                if let Some(crate::ast::BuiltinData::Holidays(holidays_arc)) = &inst.builtin_data {
                    Some(holidays_arc.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
}

// ============================================================================
// Factory
// ============================================================================

pub fn register_holidays_factory(registry: &mut BuiltinTypeRegistry) {
    registry
        .factories
        .insert("Holidays".to_string(), |instance_name| {
            use crate::ast::{BuiltinData, TemplateInstance};
            use crate::statescheduler::holidays::Holidays;
            use std::collections::HashMap;
            use std::sync::Arc;
            use crate::lock::Mutex;

            let mut holidays = Holidays::new(instance_name.to_string());

            // Tenter de charger depuis le fichier si il existe (config/schedulers/<nom>.json,
            // avec fallback sur <nom>.json à la racine pour compatibilité avec l'existant)
            let filepath =
                crate::config_paths::find_scheduler_file_str(&format!("{}.json", instance_name));
            if let Ok(loaded) = Holidays::load_from_file(&filepath) {
                holidays = loaded;
            }

            let holidays_arc = Arc::new(Mutex::new(holidays));

            let instance = TemplateInstance {
                template_name: "Holidays".to_string(),
                fields: HashMap::new(),
                builtin_data: Some(BuiltinData::Holidays(holidays_arc)),
            };

            Value::Template(Arc::new(Mutex::new(instance)))
        });
}

// ============================================================================
// Methods
// ============================================================================

pub fn register_holidays_methods(registry: &mut BuiltinTypeRegistry) {
    let mut methods = HashMap::new();

    methods.insert(
        "add_date".to_string(),
        BuiltinMethod {
            func: holidays_add_date,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "remove_date".to_string(),
        BuiltinMethod {
            func: holidays_remove_date,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "clear".to_string(),
        BuiltinMethod {
            func: holidays_clear,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "len".to_string(),
        BuiltinMethod {
            func: holidays_len,
            params: vec![],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "is_empty".to_string(),
        BuiltinMethod {
            func: holidays_is_empty,
            params: vec![],
            return_type: FieldType::Boolean,
        },
    );

    methods.insert(
        "to_json".to_string(),
        BuiltinMethod {
            func: holidays_to_json,
            params: vec![],
            return_type: FieldType::String,
        },
    );

    methods.insert(
        "load_from_json".to_string(),
        BuiltinMethod {
            func: holidays_load_from_json,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "contains".to_string(),
        BuiltinMethod {
            func: holidays_contains,
            params: vec![FieldType::String],
            return_type: FieldType::Boolean,
        },
    );

    methods.insert(
        "save".to_string(),
        BuiltinMethod {
            func: holidays_save,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "save_to_file".to_string(),
        BuiltinMethod {
            func: holidays_save_to_file,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    registry.methods.insert("Holidays".to_string(), methods);
}

// ============================================================================
// Method Implementations
// ============================================================================

fn holidays_add_date(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(date_str)) => {
            if let Some(holidays_arc) = extract_holidays!(val) {
                let mut holidays = holidays_arc.lock().unwrap();
                let date = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .map_err(|e| format!("Format de date invalide '{}': {}", date_str, e))?;

                // Reconstruire les entrées à date fixe : collecter les dates fixes existantes, ajouter la nouvelle, trier/supprimer les doublons
                let mut fixed_dates: Vec<chrono::NaiveDate> = holidays
                    .entries
                    .iter()
                    .filter_map(|e| match e {
                        HolidayEntry::FixedDate { date } => Some(*date),
                        _ => None,
                    })
                    .collect();
                fixed_dates.push(date);
                fixed_dates.sort();
                fixed_dates.dedup();

                // Conserver les entrées non fixes, puis ajouter les dates fixes
                let mut new_entries: Vec<HolidayEntry> = holidays
                    .entries
                    .iter()
                    .filter_map(|e| match e {
                        HolidayEntry::FixedDate { .. } => None,
                        other => Some(other.clone()),
                    })
                    .collect();
                for d in fixed_dates {
                    new_entries.push(HolidayEntry::FixedDate { date: d });
                }
                holidays.entries = new_entries;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un Holidays".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_date(string date)".to_string()),
    }
}

fn holidays_remove_date(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(date_str)) => {
            if let Some(holidays_arc) = extract_holidays!(val) {
                let mut holidays = holidays_arc.lock().unwrap();
                let date = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .map_err(|e| format!("Format de date invalide '{}': {}", date_str, e))?;
                holidays.entries.retain(|e| match e {
                    HolidayEntry::FixedDate { date: d } => d != &date,
                    _ => true,
                });
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un Holidays".to_string())
            }
        }
        _ => Err("Arguments invalides pour remove_date(string date)".to_string()),
    }
}

fn holidays_clear(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(holidays_arc) = extract_holidays!(&args[0]) {
        let mut holidays = holidays_arc.lock().unwrap();
        holidays
            .entries
            .retain(|e| !matches!(e, HolidayEntry::FixedDate { .. }));
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour clear()".to_string())
    }
}

fn holidays_len(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(holidays_arc) = extract_holidays!(&args[0]) {
        let holidays = holidays_arc.lock().unwrap();
        let cnt = holidays
            .entries
            .iter()
            .filter(|e| matches!(e, HolidayEntry::FixedDate { .. }))
            .count();
        Ok(Value::Integer(cnt as i64))
    } else {
        Err("Argument invalide pour len()".to_string())
    }
}

fn holidays_is_empty(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(holidays_arc) = extract_holidays!(&args[0]) {
        let holidays = holidays_arc.lock().unwrap();
        let empty = !holidays
            .entries
            .iter()
            .any(|e| matches!(e, HolidayEntry::FixedDate { .. }));
        Ok(Value::Boolean(empty))
    } else {
        Err("Argument invalide pour is_empty()".to_string())
    }
}

fn holidays_to_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(holidays_arc) = extract_holidays!(&args[0]) {
        let holidays = holidays_arc.lock().unwrap();
        let json = serde_json::to_string_pretty(&*holidays)
            .map_err(|e| format!("Erreur de sérialisation JSON: {}", e))?;
        Ok(Value::String(json))
    } else {
        Err("Argument invalide pour to_json()".to_string())
    }
}

fn holidays_load_from_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(json_str)) => {
            if let Some(holidays_arc) = extract_holidays!(val) {
                let mut holidays = holidays_arc.lock().unwrap();
                let loaded: crate::statescheduler::holidays::Holidays =
                    serde_json::from_str(json_str)
                        .map_err(|e| format!("Erreur de désérialisation JSON: {}", e))?;
                *holidays = loaded;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un Holidays".to_string())
            }
        }
        _ => Err("Arguments invalides pour load_from_json(string json)".to_string()),
    }
}

fn holidays_contains(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(date_str)) => {
            if let Some(holidays_arc) = extract_holidays!(val) {
                let holidays = holidays_arc.lock().unwrap();
                let date = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .map_err(|e| format!("Format de date invalide '{}': {}", date_str, e))?;
                let found = holidays.entries.iter().any(|e| match e {
                    HolidayEntry::FixedDate { date: d } => d == &date,
                    _ => false,
                });
                Ok(Value::Boolean(found))
            } else {
                Err("Premier argument doit être un Holidays".to_string())
            }
        }
        _ => Err("Arguments invalides pour contains(string date)".to_string()),
    }
}

fn holidays_save(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(holidays_arc) = extract_holidays!(&args[0]) {
        let holidays = holidays_arc.lock().unwrap();
        holidays.save()?;
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour save()".to_string())
    }
}

fn holidays_save_to_file(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(filepath)) => {
            if let Some(holidays_arc) = extract_holidays!(val) {
                let holidays = holidays_arc.lock().unwrap();
                holidays.save_to_file(filepath)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un Holidays".to_string())
            }
        }
        _ => Err("Arguments invalides pour save_to_file(string filepath)".to_string()),
    }
}
