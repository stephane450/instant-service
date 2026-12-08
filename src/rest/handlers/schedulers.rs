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
//! Handlers pour les opérations sur les schedulers

use super::super::models::{
    HolidaysResponse, HolidaysSaveRequest, SchedulerInfo, SchedulerMethodRequest,
    SchedulerMethodResponse,
};
use super::functions::json_to_value;
use crate::ai::AiState;
use crate::ast::{BuiltinData, TemplateInstance, Value};
use crate::context::Context;
use crate::rest::auth_guard::AuthUser;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Json,
};
use std::sync::Arc;
use crate::lock::Mutex;

type AppState = (Arc<Mutex<Context>>, Arc<AiState>);

/// Droit builtin requis pour appeler une méthode StateScheduler donnée : la création/
/// modification des définitions d'états est plus sensible (edit_states) que la simple
/// édition des intervalles/config (edit_intervals) ; tout le reste est de la lecture (view).
fn required_right_for_method(method: &str) -> &'static str {
    match method {
        "add_state" | "remove_state" | "update_state" | "clear_states" => "schedulers.edit_states",
        "add_interval"
        | "add_interval_overwrite"
        | "add_interval_with_dates"
        | "add_interval_overwrite_with_dates"
        | "add_timed_interval"
        | "add_holidays_interval"
        | "add_holidays_interval_overwrite"
        | "clear"
        | "set_holidays"
        | "clear_holidays"
        | "load_from_file"
        | "load_from_json"
        | "set_exceptions_json"
        | "configure_exceptions_json"
        | "load_bacnet_schedule"
        | "publish_bacnet_schedule"
        | "load_bacnet_exceptions"
        | "publish_bacnet_exceptions"
        | "save"
        | "save_to_file"
        | "set_description"
        | "load_bacnet_weekly"
        | "publish_bacnet_weekly" => "schedulers.edit_intervals",
        _ => "schedulers.view",
    }
}

/// Handler pour lister tous les schedulers disponibles
pub async fn list_schedulers_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
) -> Result<Json<Vec<SchedulerInfo>>, (StatusCode, String)> {
    auth.require_builtin("schedulers.view")?;
    let bacnet_links = crate::acquisition::drivers::bacnet::schedule_link::linked_names();
    let ctx = ctx.lock().unwrap();
    let registry = ctx.statescheduler_registry.lock().unwrap();
    let infos: Vec<SchedulerInfo> = registry
        .iter()
        .map(|(name, scheduler_arc)| {
            let scheduler = scheduler_arc.lock().unwrap();
            SchedulerInfo {
                name: name.clone(),
                description: scheduler.get_description().map(|s| s.to_string()),
                bacnet_linked: bacnet_links.contains(name),
                bacnet_schedule_mismatch: scheduler.bacnet_schedule_mismatch(),
            }
        })
        .collect();
    Ok(Json(infos))
}

/// Handler pour appeler une méthode sur un scheduler
pub async fn scheduler_method_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Path((name, method)): Path<(String, String)>,
    Json(payload): Json<SchedulerMethodRequest>,
) -> Result<Json<SchedulerMethodResponse>, (StatusCode, String)> {
    auth.require_builtin(required_right_for_method(&method))?;

    use crate::acquisition::drivers::bacnet::{exception_transfer, schedule_link};
    if method == "diagnose_bacnet_clock" {
        let diagnostic =
            crate::acquisition::drivers::bacnet::schedule_diagnostic::clock(&ctx, &name).await;
        return Ok(Json(match diagnostic {
            Ok(report) => SchedulerMethodResponse {
                success: true,
                result: Some(report.to_string()),
                error: None,
            },
            Err(error) => SchedulerMethodResponse {
                success: false,
                result: None,
                error: Some(error),
            },
        }));
    }

    let transfer = match method.as_str() {
        "load_bacnet_weekly" => Some(schedule_link::load_linked(&ctx, &name).await),
        "publish_bacnet_weekly" => Some(schedule_link::publish_linked(&ctx, &name).await),
        "load_bacnet_schedule" | "load_bacnet_exceptions" => {
            Some(exception_transfer::load(&ctx, &name, method == "load_bacnet_schedule").await)
        }
        "publish_bacnet_schedule" | "publish_bacnet_exceptions" => {
            let write_calendars = match payload.args.as_slice() {
                [] => false,
                [serde_json::Value::Bool(allowed)] => *allowed,
                _ => {
                    return Err((
                        StatusCode::BAD_REQUEST,
                        "Autorisation de modification des calendriers invalide.".into(),
                    ))
                }
            };
            Some(
                exception_transfer::publish(
                    &ctx,
                    &name,
                    write_calendars,
                    method == "publish_bacnet_schedule",
                )
                .await,
            )
        }
        _ => None,
    };
    if let Some(result) = transfer {
        let success = result.is_ok();
        return Ok(Json(SchedulerMethodResponse {
            success,
            result: None,
            error: result.err(),
        }));
    }

    let mut ctx = ctx.lock().unwrap();

    let registry = ctx.statescheduler_registry.lock().unwrap();
    let scheduler_arc = match registry.get(&name) {
        Some(s) => s.clone(),
        None => {
            return Ok(Json(SchedulerMethodResponse {
                success: false,
                result: None,
                error: Some(format!("Scheduler '{}' non trouvé", name)),
            }))
        }
    };
    drop(registry);

    let builtin_method = match ctx.builtin_methods.get_method("StateScheduler", &method) {
        Some(m) => m.func,
        None => {
            return Ok(Json(SchedulerMethodResponse {
                success: false,
                result: None,
                error: Some(format!("Méthode '{}' non trouvée", method)),
            }))
        }
    };

    let mut invoke = |scheduler| {
        let instance = TemplateInstance {
            template_name: "StateScheduler".into(),
            fields: std::collections::HashMap::new(),
            builtin_data: Some(BuiltinData::StateScheduler(scheduler)),
        };
        let mut args = vec![Value::Template(Arc::new(Mutex::new(instance)))];
        args.extend(payload.args.iter().map(json_to_value));
        builtin_method(&args, &mut ctx)
    };
    let result = if payload.persist
        && matches!(
            method.as_str(),
            "add_state"
                | "remove_state"
                | "update_state"
                | "clear_states"
                | "clear"
                | "load_from_json"
                | "set_exceptions_json"
                | "configure_exceptions_json"
                | "add_interval"
                | "add_interval_overwrite"
                | "add_interval_with_dates"
                | "add_interval_overwrite_with_dates"
                | "add_timed_interval"
                | "add_holidays_interval"
                | "add_holidays_interval_overwrite"
        ) {
        scheduler_arc.lock().unwrap().edit_and_save(&name, invoke)
    } else {
        invoke(scheduler_arc)
    };
    match result {
        Ok(result) => Ok(Json(SchedulerMethodResponse {
            success: true,
            result: Some(format!("{:?}", result)),
            error: None,
        })),
        Err(e) => Ok(Json(SchedulerMethodResponse {
            success: false,
            result: None,
            error: Some(e),
        })),
    }
}

/// Handler pour récupérer les holidays d'un scheduler
pub async fn get_scheduler_holidays_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<HolidaysResponse>, (StatusCode, String)> {
    auth.require_builtin("schedulers.view")?;
    let ctx = ctx.lock().unwrap();
    let registry = ctx.statescheduler_registry.lock().unwrap();

    let scheduler_arc = match registry.get(&name) {
        Some(s) => s.clone(),
        None => {
            return Ok(Json(HolidaysResponse {
                success: false,
                has_holidays: false,
                entries: None,
                error: Some(format!("Scheduler '{}' non trouvé", name)),
            }))
        }
    };
    drop(registry);
    drop(ctx);

    let scheduler = scheduler_arc.lock().unwrap();

    if let Some(holidays_ref) = &scheduler.holidays_ref {
        let holidays = holidays_ref.lock().unwrap();
        Ok(Json(HolidaysResponse {
            success: true,
            has_holidays: true,
            entries: Some(holidays.entries.clone()),
            error: None,
        }))
    } else {
        Ok(Json(HolidaysResponse {
            success: true,
            has_holidays: false,
            entries: None,
            error: None,
        }))
    }
}

/// Handler pour sauvegarder les holidays d'un scheduler
pub async fn save_scheduler_holidays_handler(
    auth: AuthUser,
    State((ctx, _)): State<AppState>,
    Path(name): Path<String>,
    Json(payload): Json<HolidaysSaveRequest>,
) -> Result<Json<HolidaysResponse>, (StatusCode, String)> {
    auth.require_builtin("schedulers.edit_holidays")?;
    let ctx = ctx.lock().unwrap();
    let registry = ctx.statescheduler_registry.lock().unwrap();

    let scheduler_arc = match registry.get(&name) {
        Some(s) => s.clone(),
        None => {
            return Ok(Json(HolidaysResponse {
                success: false,
                has_holidays: false,
                entries: None,
                error: Some(format!("Scheduler '{}' non trouvé", name)),
            }))
        }
    };
    drop(registry);
    drop(ctx);

    let scheduler = scheduler_arc.lock().unwrap();

    if let Some(holidays_ref) = &scheduler.holidays_ref {
        let mut holidays = holidays_ref.lock().unwrap();
        holidays.entries = payload.entries.clone();

        if let Err(e) = holidays.save() {
            return Ok(Json(HolidaysResponse {
                success: false,
                has_holidays: true,
                entries: None,
                error: Some(format!("Erreur de sauvegarde: {}", e)),
            }));
        }

        Ok(Json(HolidaysResponse {
            success: true,
            has_holidays: true,
            entries: Some(holidays.entries.clone()),
            error: None,
        }))
    } else {
        Ok(Json(HolidaysResponse {
            success: false,
            has_holidays: false,
            entries: None,
            error: Some("Ce scheduler n'a pas de holidays associés".to_string()),
        }))
    }
}
