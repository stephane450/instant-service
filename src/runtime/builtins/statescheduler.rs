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

use super::{BuiltinField, BuiltinMethod, BuiltinTypeRegistry};
use crate::ast::{FieldType, Value};
use crate::context::Context;
use crate::statescheduler::statescheduler::{StateInterval, TimeOfDay, WeekDay};
use std::collections::HashMap;

// Macro helper pour extraire le StateScheduler d'un Value::Template
macro_rules! extract_statescheduler {
    ($value:expr) => {
        match $value {
            Value::Template(inst_arc) => {
                let inst = inst_arc.lock().unwrap();
                if let Some(crate::ast::BuiltinData::StateScheduler(scheduler_arc)) =
                    &inst.builtin_data
                {
                    Some(scheduler_arc.clone())
                } else {
                    None
                }
            }
            _ => None,
        }
    };
}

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

// Conversion int -> WeekDay
fn int_to_weekday(day: i64) -> Result<WeekDay, String> {
    match day {
        0 => Ok(WeekDay::Monday),
        1 => Ok(WeekDay::Tuesday),
        2 => Ok(WeekDay::Wednesday),
        3 => Ok(WeekDay::Thursday),
        4 => Ok(WeekDay::Friday),
        5 => Ok(WeekDay::Saturday),
        6 => Ok(WeekDay::Sunday),
        _ => Err(format!(
            "Jour invalide: {}. Doit être entre 0 (lundi) et 6 (dimanche)",
            day
        )),
    }
}

// ============================================================================
// Factory
// ============================================================================

pub fn register_statescheduler_factory(registry: &mut BuiltinTypeRegistry) {
    registry
        .factories
        .insert("StateScheduler".to_string(), |instance_name| {
            use crate::ast::{BuiltinData, TemplateInstance};
            use crate::statescheduler::statescheduler::StateScheduler;
            use std::collections::HashMap;
            use std::sync::Arc;
            use crate::lock::Mutex;

            let mut scheduler = StateScheduler::default();

            // Charger automatiquement le fichier par défaut: config/schedulers/<nom_instance>.json
            // (fallback sur <nom_instance>.json à la racine pour compatibilité avec l'existant)
            let default_file =
                crate::config_paths::find_scheduler_file_str(&format!("{}.json", instance_name));
            let _ = scheduler.load_from_file(&default_file);

            // Si la description est vide, utiliser le nom de l'instance
            if scheduler.description.is_none()
                || scheduler
                    .description
                    .as_ref()
                    .map(|s| s.is_empty())
                    .unwrap_or(false)
            {
                scheduler.description = Some(instance_name.to_string());
            }

            let scheduler_arc = Arc::new(Mutex::new(scheduler));

            // Créer un TemplateInstance avec le StateScheduler dans builtin_data
            let instance = TemplateInstance {
                template_name: "StateScheduler".to_string(),
                fields: HashMap::new(),
                builtin_data: Some(BuiltinData::StateScheduler(scheduler_arc)),
            };

            Value::Template(Arc::new(Mutex::new(instance)))
        });
}

// ============================================================================
// Methods
// ============================================================================

pub fn register_statescheduler_methods(registry: &mut BuiltinTypeRegistry) {
    let mut methods = HashMap::new();

    methods.insert(
        "set_holidays".to_string(),
        BuiltinMethod {
            func: statescheduler_set_holidays,
            params: vec![FieldType::Template("Holidays".to_string())],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "get_holidays".to_string(),
        BuiltinMethod {
            func: statescheduler_get_holidays,
            params: vec![],
            return_type: FieldType::Template("Holidays".to_string()),
        },
    );

    methods.insert(
        "clear_holidays".to_string(),
        BuiltinMethod {
            func: statescheduler_clear_holidays,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "load_from_file".to_string(),
        BuiltinMethod {
            func: statescheduler_load_from_file,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "load_from_json".to_string(),
        BuiltinMethod {
            func: statescheduler_load_from_json,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "set_exceptions_json".to_string(),
        BuiltinMethod {
            func: statescheduler_set_exceptions_json,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "configure_exceptions_json".to_string(),
        BuiltinMethod {
            func: statescheduler_configure_exceptions_json,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "get_bacnet_schedule_mismatch".to_string(),
        BuiltinMethod {
            func: statescheduler_get_bacnet_schedule_mismatch,
            params: vec![],
            return_type: FieldType::Boolean,
        },
    );

    methods.insert(
        "get_state".to_string(),
        BuiltinMethod {
            func: statescheduler_get_state,
            params: vec![FieldType::Integer, FieldType::Integer, FieldType::Integer],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "get_state_at_date".to_string(),
        BuiltinMethod {
            func: statescheduler_get_state_at_date,
            params: vec![
                FieldType::Integer,
                FieldType::Integer,
                FieldType::Integer,
                FieldType::String,
            ],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "get_current_state".to_string(),
        BuiltinMethod {
            func: statescheduler_get_current_state,
            params: vec![],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "get_state_at_time".to_string(),
        BuiltinMethod {
            func: statescheduler_get_state_at_time,
            params: vec![FieldType::Integer, FieldType::String, FieldType::String],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "add_timed_interval".to_string(),
        BuiltinMethod {
            func: statescheduler_add_timed_interval,
            params: vec![
                FieldType::Integer, // jour
                FieldType::String,  // début
                FieldType::String,  // fin
                FieldType::Integer, // état
                FieldType::String,  // date de début
                FieldType::String,  // date de fin
                FieldType::Boolean, // plage fériée
                FieldType::Boolean, // remplacement des plages recouvertes
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_interval".to_string(),
        BuiltinMethod {
            func: statescheduler_add_interval,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_interval_overwrite".to_string(),
        BuiltinMethod {
            func: statescheduler_add_interval_overwrite,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_interval_with_dates".to_string(),
        BuiltinMethod {
            func: statescheduler_add_interval_with_dates,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
                FieldType::String,  // start_date (optional as string)
                FieldType::String,  // end_date (optional as string)
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_interval_overwrite_with_dates".to_string(),
        BuiltinMethod {
            func: statescheduler_add_interval_overwrite_with_dates,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
                FieldType::String,  // start_date (optional as string)
                FieldType::String,  // end_date (optional as string)
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_holidays_interval".to_string(),
        BuiltinMethod {
            func: statescheduler_add_holidays_interval,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
                FieldType::String,  // start_date (optional as string)
                FieldType::String,  // end_date (optional as string)
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "add_holidays_interval_overwrite".to_string(),
        BuiltinMethod {
            func: statescheduler_add_holidays_interval_overwrite,
            params: vec![
                FieldType::Integer, // day
                FieldType::Integer, // start_hour
                FieldType::Integer, // start_minute
                FieldType::Integer, // end_hour
                FieldType::Integer, // end_minute
                FieldType::Integer, // state
                FieldType::String,  // start_date (optional as string)
                FieldType::String,  // end_date (optional as string)
            ],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "clear".to_string(),
        BuiltinMethod {
            func: statescheduler_clear,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "len".to_string(),
        BuiltinMethod {
            func: statescheduler_len,
            params: vec![],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "is_empty".to_string(),
        BuiltinMethod {
            func: statescheduler_is_empty,
            params: vec![],
            return_type: FieldType::Boolean,
        },
    );

    methods.insert(
        "to_json".to_string(),
        BuiltinMethod {
            func: statescheduler_to_json,
            params: vec![],
            return_type: FieldType::String,
        },
    );

    // Méthodes de gestion des états
    methods.insert(
        "add_state".to_string(),
        BuiltinMethod {
            func: statescheduler_add_state,
            params: vec![FieldType::Integer, FieldType::String, FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "remove_state".to_string(),
        BuiltinMethod {
            func: statescheduler_remove_state,
            params: vec![FieldType::Integer],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "update_state".to_string(),
        BuiltinMethod {
            func: statescheduler_update_state,
            params: vec![FieldType::Integer, FieldType::String, FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "get_states_json".to_string(),
        BuiltinMethod {
            func: statescheduler_get_states_json,
            params: vec![],
            return_type: FieldType::String,
        },
    );

    methods.insert(
        "clear_states".to_string(),
        BuiltinMethod {
            func: statescheduler_clear_states,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "states_count".to_string(),
        BuiltinMethod {
            func: statescheduler_states_count,
            params: vec![],
            return_type: FieldType::Integer,
        },
    );

    methods.insert(
        "save".to_string(),
        BuiltinMethod {
            func: statescheduler_save,
            params: vec![],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "save_to_file".to_string(),
        BuiltinMethod {
            func: statescheduler_save_to_file,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "set_description".to_string(),
        BuiltinMethod {
            func: statescheduler_set_description,
            params: vec![FieldType::String],
            return_type: FieldType::Void,
        },
    );

    methods.insert(
        "get_description".to_string(),
        BuiltinMethod {
            func: statescheduler_get_description,
            params: vec![],
            return_type: FieldType::String,
        },
    );

    registry
        .methods
        .insert("StateScheduler".to_string(), methods);
}

// ============================================================================
// Fields
// ============================================================================

pub fn register_statescheduler_fields(registry: &mut BuiltinTypeRegistry) {
    let mut fields = HashMap::new();

    // Champ description: getter et setter
    fields.insert(
        "description".to_string(),
        BuiltinField {
            field_type: FieldType::String,
            getter: |value| match value {
                Value::Template(inst_arc) => {
                    let inst = inst_arc.lock().unwrap();
                    if let Some(crate::ast::BuiltinData::StateScheduler(scheduler_arc)) =
                        &inst.builtin_data
                    {
                        let scheduler = scheduler_arc.lock().unwrap();
                        Ok(Value::String(
                            scheduler.get_description().unwrap_or("").to_string(),
                        ))
                    } else {
                        Err("Données builtin manquantes pour StateScheduler".to_string())
                    }
                }
                _ => Err("Type invalide pour accès au champ description".to_string()),
            },
            setter: Some(|value, new_val| match (value, new_val) {
                (Value::Template(inst_arc), Value::String(desc)) => {
                    let inst = inst_arc.lock().unwrap();
                    if let Some(crate::ast::BuiltinData::StateScheduler(scheduler_arc)) =
                        &inst.builtin_data
                    {
                        let mut scheduler = scheduler_arc.lock().unwrap();
                        scheduler.set_description(desc);
                        Ok(())
                    } else {
                        Err("Données builtin manquantes pour StateScheduler".to_string())
                    }
                }
                _ => Err("Type invalide pour modification du champ description".to_string()),
            }),
        },
    );

    // Champ holidays: getter et setter
    fields.insert(
        "holidays".to_string(),
        BuiltinField {
            field_type: FieldType::Template("Holidays".to_string()),
            getter: |value| match value {
                Value::Template(inst_arc) => {
                    let inst = inst_arc.lock().unwrap();
                    if let Some(crate::ast::BuiltinData::StateScheduler(scheduler_arc)) =
                        &inst.builtin_data
                    {
                        let scheduler = scheduler_arc.lock().unwrap();
                        if let Some(holidays_arc) = scheduler.get_holidays() {
                            use crate::ast::{BuiltinData, TemplateInstance};
                            use std::collections::HashMap;
                            use std::sync::Arc;
                            use crate::lock::Mutex;

                            let instance = TemplateInstance {
                                template_name: "Holidays".to_string(),
                                fields: HashMap::new(),
                                builtin_data: Some(BuiltinData::Holidays(holidays_arc)),
                            };
                            Ok(Value::Template(Arc::new(Mutex::new(instance))))
                        } else {
                            Ok(Value::Void)
                        }
                    } else {
                        Err("Données builtin manquantes pour StateScheduler".to_string())
                    }
                }
                _ => Err("Type invalide pour accès au champ holidays".to_string()),
            },
            setter: Some(|value, new_val| match value {
                Value::Template(inst_arc) => {
                    let inst = inst_arc.lock().unwrap();
                    if let Some(crate::ast::BuiltinData::StateScheduler(scheduler_arc)) =
                        &inst.builtin_data
                    {
                        if let Some(holidays_arc) = extract_holidays!(&new_val) {
                            let mut scheduler = scheduler_arc.lock().unwrap();
                            scheduler.set_holidays_ref(holidays_arc);
                            Ok(())
                        } else {
                            Err("Valeur doit être une instance Holidays".to_string())
                        }
                    } else {
                        Err("Données builtin manquantes pour StateScheduler".to_string())
                    }
                }
                _ => Err("Type invalide pour modification du champ holidays".to_string()),
            }),
        },
    );

    registry.fields.insert("StateScheduler".to_string(), fields);
}

// ============================================================================
// Method Implementations
// ============================================================================

fn statescheduler_set_holidays(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, holidays_val) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                if let Some(holidays_arc) = extract_holidays!(holidays_val) {
                    let mut scheduler = scheduler_arc.lock().unwrap();
                    scheduler.set_holidays_ref(holidays_arc);
                    Ok(Value::Void)
                } else {
                    Err("Deuxième argument doit être un Holidays".to_string())
                }
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
    }
}

fn statescheduler_get_holidays(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        if let Some(holidays_arc) = scheduler.get_holidays() {
            use crate::ast::{BuiltinData, TemplateInstance};
            use std::collections::HashMap;
            use std::sync::Arc;
            use crate::lock::Mutex;

            let instance = TemplateInstance {
                template_name: "Holidays".to_string(),
                fields: HashMap::new(),
                builtin_data: Some(BuiltinData::Holidays(holidays_arc)),
            };
            Ok(Value::Template(Arc::new(Mutex::new(instance))))
        } else {
            Ok(Value::Void)
        }
    } else {
        Err("Argument invalide pour get_holidays()".to_string())
    }
}

fn statescheduler_clear_holidays(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let mut scheduler = scheduler_arc.lock().unwrap();
        scheduler.clear_holidays();
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour clear_holidays()".to_string())
    }
}

fn statescheduler_load_from_file(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(filepath)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.load_from_file(filepath)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour load_from_file(string)".to_string()),
    }
}

fn statescheduler_load_from_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1]) {
        (val, Value::String(json_str)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.load_from_json(json_str)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour load_from_json(string)".to_string()),
    }
}

/// Remplace les exceptions du planning local sans modifier les intervalles.
fn statescheduler_set_exceptions_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    let [instance, Value::String(json)] = args else {
        return Err("Arguments invalides pour set_exceptions_json(string)".into());
    };
    let scheduler = extract_statescheduler!(instance)
        .ok_or_else(|| "Le premier argument doit être un StateScheduler.".to_string())?;
    scheduler.lock().unwrap().set_exceptions_json(json)?;
    Ok(Value::Void)
}

/// Enregistre les exceptions et la période de validité ensemble.
fn statescheduler_configure_exceptions_json(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    let [instance, Value::String(json)] = args else {
        return Err("Arguments invalides pour configure_exceptions_json(string)".into());
    };
    let scheduler = extract_statescheduler!(instance)
        .ok_or_else(|| "Le premier argument doit être un StateScheduler.".to_string())?;
    scheduler.lock().unwrap().configure_exceptions_json(json)?;
    Ok(Value::Void)
}

/// Expose la comparaison à la supervision et aux expressions d'alarme.
fn statescheduler_get_bacnet_schedule_mismatch(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    let [instance] = args else {
        return Err("Arguments invalides pour get_bacnet_schedule_mismatch()".into());
    };
    let scheduler = extract_statescheduler!(instance)
        .ok_or_else(|| "Le premier argument doit être un StateScheduler.".to_string())?;
    let status = scheduler.lock().unwrap().bacnet_schedule_mismatch();
    Ok(status.map_or(Value::Null, Value::Boolean))
}

fn statescheduler_get_current_state(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        match scheduler.get_current_state() {
            Some(state) => Ok(Value::Integer(state as i64)),
            None => Ok(Value::Null),
        }
    } else {
        Err("Argument invalide pour get_current_state()".to_string())
    }
}

fn statescheduler_get_state(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1], &args[2], &args[3]) {
        (val, Value::Integer(day), Value::Integer(hour), Value::Integer(minute)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;
                let time = TimeOfDay::new(*hour as u8, *minute as u8);
                match scheduler.get_state(weekday, time) {
                    Some(state) => Ok(Value::Integer(state as i64)),
                    None => Ok(Value::Null),
                }
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour get_state(int day, int hour, int minute)".to_string()),
    }
}

/// Comme `get_state`, mais pour une date explicite plutôt que la date système du jour.
/// Permet de tester de façon déterministe les jours fériés (Holidays) et les intervalles
/// bornés par des dates (start_date/end_date), sans dépendre de la date d'exécution réelle.
fn statescheduler_get_state_at_date(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1], &args[2], &args[3], &args[4]) {
        (val, Value::Integer(day), Value::Integer(hour), Value::Integer(minute), Value::String(date_str)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;
                let time = TimeOfDay::new(*hour as u8, *minute as u8);
                let date = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d")
                    .map_err(|e| format!("Format de date invalide '{}': {}", date_str, e))?;
                match scheduler.get_state_at_date(weekday, time, date) {
                    Some(state) => Ok(Value::Integer(state as i64)),
                    None => Ok(Value::Null)
                }
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour get_state_at_date(int day, int hour, int minute, string date)".to_string())
    }
}

// Point d’entrée script et REST pour lire un état à une heure précise.
fn statescheduler_get_state_at_time(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    let [instance, Value::Integer(day), Value::String(time), Value::String(date)] = args else {
        return Err(
            "Arguments invalides pour get_state_at_time(int day, string time, string date)".into(),
        );
    };
    let scheduler =
        extract_statescheduler!(instance).ok_or("Premier argument doit être un StateScheduler")?;
    let time = TimeOfDay::parse(time)?;
    if time == TimeOfDay::END_OF_DAY {
        return Err("24:00 est réservé aux fins d'intervalle".into());
    }
    let date = chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|error| format!("Date invalide : {error}"))?;
    let state = scheduler
        .lock()
        .unwrap()
        .get_state_at_date(int_to_weekday(*day)?, time, date);
    Ok(state.map_or(Value::Null, |value| Value::Integer(value.into())))
}

// Traduit les arguments de l’API avant de déléguer la validation au modèle.
fn statescheduler_add_timed_interval(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    let [instance, Value::Integer(day), Value::String(start), Value::String(end), Value::Integer(state), start_date, end_date, Value::Boolean(holiday), Value::Boolean(overwrite)] =
        args
    else {
        return Err("Arguments invalides pour add_timed_interval".into());
    };
    let scheduler =
        extract_statescheduler!(instance).ok_or("Premier argument doit être un StateScheduler")?;
    let date = |value: &Value| match value {
        Value::String(text) if !text.is_empty() && text != "null" => {
            chrono::NaiveDate::parse_from_str(text, "%Y-%m-%d")
                .map(Some)
                .map_err(|error| format!("Date invalide : {error}"))
        }
        Value::String(_) | Value::Null => Ok(None),
        _ => Err("La date doit être une chaîne ou null".into()),
    };
    let interval = StateInterval {
        day: int_to_weekday(*day)?,
        start: TimeOfDay::parse(start)?,
        end: TimeOfDay::parse(end)?,
        state: i32::try_from(*state).map_err(|_| "Valeur d'état hors limites")?,
        start_date: date(start_date)?,
        end_date: date(end_date)?,
    };
    scheduler
        .lock()
        .unwrap()
        .add_timed_interval(interval, *holiday, *overwrite)?;
    Ok(Value::Void)
}

fn statescheduler_add_interval(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state)
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;
                scheduler.add_interval_params(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_interval(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state)".to_string())
    }
}

fn statescheduler_add_interval_overwrite(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state)
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;
                scheduler.add_interval_overwrite_params(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_interval_overwrite(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state)".to_string())
    }
}

fn statescheduler_add_holidays_interval(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    use chrono::NaiveDate;

    if args.len() != 9 {
        return Err("Arguments invalides pour add_holidays_interval(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string());
    }

    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6], &args[7], &args[8]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state),
            start_date_val,
            end_date_val
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;

                // Parser les dates optionnelles
                let start_date = match start_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de début invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("start_date doit être une chaîne ou null".to_string())
                };

                let end_date = match end_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de fin invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("end_date doit être une chaîne ou null".to_string())
                };

                scheduler.add_holidays_interval(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                    start_date,
                    end_date,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_holidays_interval(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string())
    }
}

fn statescheduler_add_holidays_interval_overwrite(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    use chrono::NaiveDate;

    if args.len() != 9 {
        return Err("Arguments invalides pour add_holidays_interval_overwrite(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string());
    }

    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6], &args[7], &args[8]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state),
            start_date_val,
            end_date_val
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;

                let start_date = match start_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de début invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("start_date doit être une chaîne ou null".to_string())
                };

                let end_date = match end_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de fin invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("end_date doit être une chaîne ou null".to_string())
                };

                scheduler.add_holidays_interval_overwrite(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                    start_date,
                    end_date,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_holidays_interval_overwrite(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string())
    }
}

fn statescheduler_add_interval_with_dates(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    use chrono::NaiveDate;

    if args.len() != 9 {
        return Err("Arguments invalides pour add_interval_with_dates(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string());
    }

    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6], &args[7], &args[8]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state),
            start_date_val,
            end_date_val
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;

                // Parser les dates optionnelles
                let start_date = match start_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de début invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("start_date doit être une chaîne ou null".to_string())
                };

                let end_date = match end_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de fin invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("end_date doit être une chaîne ou null".to_string())
                };

                scheduler.add_interval_params_with_dates(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                    start_date,
                    end_date,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_interval_with_dates(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string())
    }
}

fn statescheduler_add_interval_overwrite_with_dates(
    args: &[Value],
    _ctx: &mut Context,
) -> Result<Value, String> {
    use chrono::NaiveDate;

    if args.len() != 9 {
        return Err("Arguments invalides pour add_interval_overwrite_with_dates(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string());
    }

    match (&args[0], &args[1], &args[2], &args[3], &args[4], &args[5], &args[6], &args[7], &args[8]) {
        (
            val,
            Value::Integer(day),
            Value::Integer(start_hour),
            Value::Integer(start_minute),
            Value::Integer(end_hour),
            Value::Integer(end_minute),
            Value::Integer(state),
            start_date_val,
            end_date_val
        ) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                let weekday = int_to_weekday(*day)?;

                // Parser les dates optionnelles
                let start_date = match start_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de début invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("start_date doit être une chaîne ou null".to_string())
                };

                let end_date = match end_date_val {
                    Value::String(s) if !s.is_empty() && s != "null" => {
                        Some(NaiveDate::parse_from_str(s, "%Y-%m-%d")
                            .map_err(|e| format!("Date de fin invalide '{}': {}", s, e))?)
                    },
                    Value::Null | Value::String(_) => None,
                    _ => return Err("end_date doit être une chaîne ou null".to_string())
                };

                scheduler.add_interval_overwrite_params_with_dates(
                    weekday,
                    *start_hour as u8,
                    *start_minute as u8,
                    *end_hour as u8,
                    *end_minute as u8,
                    *state as i32,
                    start_date,
                    end_date,
                )?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_interval_overwrite_with_dates(int day, int start_hour, int start_minute, int end_hour, int end_minute, int state, string start_date, string end_date)".to_string())
    }
}

fn statescheduler_clear(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let mut scheduler = scheduler_arc.lock().unwrap();
        scheduler.clear();
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour clear()".to_string())
    }
}

fn statescheduler_len(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        Ok(Value::Integer(scheduler.len() as i64))
    } else {
        Err("Argument invalide pour len()".to_string())
    }
}

fn statescheduler_is_empty(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        Ok(Value::Boolean(scheduler.is_empty()))
    } else {
        Err("Argument invalide pour is_empty()".to_string())
    }
}

fn statescheduler_to_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        let json = scheduler.to_json()?;
        Ok(Value::String(json))
    } else {
        Err("Argument invalide pour to_json()".to_string())
    }
}

// === Fonctions de gestion des états ===

fn statescheduler_add_state(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    // Supporte deux formes :
    //  - add_state(self, value, name, color)
    //  - add_state(self, value, name, color, is_default)
    if args.len() != 4 && args.len() != 5 {
        return Err(
            "add_state() nécessite 4 ou 5 arguments (self, value, name, color[, is_default])"
                .to_string(),
        );
    }

    let is_default = if args.len() == 5 {
        match &args[4] {
            Value::Boolean(b) => *b,
            _ => return Err("Le 5ème argument is_default doit être un boolean".to_string()),
        }
    } else {
        false
    };

    match (&args[0], &args[1], &args[2], &args[3]) {
        (val, Value::Integer(value), Value::String(name), Value::String(color)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.add_state(*value as i32, name.clone(), color.clone(), is_default)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour add_state(int value, string name, string color[, bool is_default])".to_string())
    }
}

fn statescheduler_remove_state(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("remove_state() nécessite 2 arguments (self, value)".to_string());
    }

    match (&args[0], &args[1]) {
        (val, Value::Integer(value)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.remove_state(*value as i32)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour remove_state(int value)".to_string()),
    }
}

fn statescheduler_update_state(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    // Supporte deux formes :
    //  - update_state(self, value, name, color)
    //  - update_state(self, value, name, color, is_default)
    if args.len() != 4 && args.len() != 5 {
        return Err(
            "update_state() nécessite 4 ou 5 arguments (self, value, name, color[, is_default])"
                .to_string(),
        );
    }

    let is_default = if args.len() == 5 {
        match &args[4] {
            Value::Boolean(b) => *b,
            _ => return Err("Le 5ème argument is_default doit être un boolean".to_string()),
        }
    } else {
        false
    };

    match (&args[0], &args[1], &args[2], &args[3]) {
        (val, Value::Integer(value), Value::String(name), Value::String(color)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.update_state(*value as i32, name.clone(), color.clone(), is_default)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour update_state(int value, string name, string color[, bool is_default])".to_string())
    }
}

fn statescheduler_get_states_json(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        let json = scheduler.get_states_json()?;
        Ok(Value::String(json))
    } else {
        Err("Argument invalide pour get_states_json()".to_string())
    }
}

fn statescheduler_clear_states(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let mut scheduler = scheduler_arc.lock().unwrap();
        scheduler.clear_states();
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour clear_states()".to_string())
    }
}

fn statescheduler_states_count(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        Ok(Value::Integer(scheduler.states_count() as i64))
    } else {
        Err("Argument invalide pour states_count()".to_string())
    }
}

fn statescheduler_save(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let mut scheduler = scheduler_arc.lock().unwrap();
        // If a source file is already known, use it. Otherwise derive a default filename
        // from the scheduler description and persist to that file.
        match &scheduler.source_file {
            Some(path) => {
                scheduler.save_to_file(path)?;
            }
            None => {
                let name = scheduler.get_description().unwrap_or("scheduler");
                let filename =
                    crate::config_paths::find_scheduler_file_str(&format!("{}.json", name));
                scheduler.save_to_file(&filename)?;
                scheduler.source_file = Some(filename);
            }
        }
        Ok(Value::Void)
    } else {
        Err("Argument invalide pour save()".to_string())
    }
}

fn statescheduler_save_to_file(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("save_to_file() nécessite 2 arguments (self, filepath)".to_string());
    }

    match (&args[0], &args[1]) {
        (val, Value::String(filepath)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let scheduler = scheduler_arc.lock().unwrap();
                scheduler.save_to_file(filepath)?;
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour save_to_file(string filepath)".to_string()),
    }
}

fn statescheduler_set_description(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if args.len() != 2 {
        return Err("set_description() nécessite 2 arguments (self, description)".to_string());
    }

    match (&args[0], &args[1]) {
        (val, Value::String(description)) => {
            if let Some(scheduler_arc) = extract_statescheduler!(val) {
                let mut scheduler = scheduler_arc.lock().unwrap();
                scheduler.set_description(description.clone());
                Ok(Value::Void)
            } else {
                Err("Premier argument doit être un StateScheduler".to_string())
            }
        }
        _ => Err("Arguments invalides pour set_description(string description)".to_string()),
    }
}

fn statescheduler_get_description(args: &[Value], _ctx: &mut Context) -> Result<Value, String> {
    if let Some(scheduler_arc) = extract_statescheduler!(&args[0]) {
        let scheduler = scheduler_arc.lock().unwrap();
        Ok(Value::String(
            scheduler.get_description().unwrap_or("").to_string(),
        ))
    } else {
        Err("Argument invalide pour get_description()".to_string())
    }
}
