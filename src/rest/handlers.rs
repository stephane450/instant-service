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
//! Handlers REST pour les différentes fonctionnalités

pub mod acquisition;
pub mod ai;
pub(crate) mod alarm_history;
pub mod auth;
pub mod code;
pub mod context;
pub mod debug;
pub(crate) mod dxf_import;
pub mod energy;
pub mod energy_alerts;
pub mod energy_csv;
pub mod energy_dashboards;
pub mod energy_readings;
pub mod execution;
pub mod faceplates;
pub mod functions;
pub mod historian;
pub mod kpi;
pub mod rights;
pub mod schedulers;
pub mod system_configuration;
pub mod template_editor;
pub mod views;
pub mod websocket_admin;

// Re-exports pour simplifier l'accès
pub use acquisition::{
    apply_mappings_handler, connection_status_handler, create_connection_handler,
    create_mapping_handler, delete_connection_handler, delete_mapping_handler,
    list_connections_handler, list_mappings_handler, list_protocols_handler,
    prepare_assistance_handler, runtime_status_handler, update_connection_handler,
    update_mapping_handler, validate_address_handler, validate_mappings_handler,
};
pub use auth::{
    change_password_handler, login_handler, logout_handler, me_handler, verify_totp_handler,
};
pub use code::{
    delete_code_file_handler, get_code_file_handler, get_startup_config_handler,
    list_code_files_handler, save_code_file_handler, set_code_file_active_handler,
};
pub use context::{
    bindable_variables_handler, commit_version_handler, context_metadata_handler,
    context_snapshot_handler, delete_section_handler, get_source_code_handler, history_handler,
    history_source_handler, instance_properties_handler, preview_section_changes_handler,
    published_collection_handler, published_collection_paths_handler, references_handler,
    restart_context_handler, set_variable_handler, variable_values_handler,
};
pub use energy::{
    create_location_handler, create_meter_handler, create_usage_handler, delete_location_handler,
    delete_meter_handler, delete_usage_handler, energy_meter_samples_handler,
    energy_meter_trend_handler, energy_trend_tags_handler, get_consumption_handler,
    list_energy_alerts_handler, list_locations_handler, list_meters_handler, list_usages_handler,
    update_location_handler, update_meter_handler, update_usage_handler,
};
pub use energy_alerts::{
    acknowledge_alert_handler, alert_health_handler, alert_history_handler, alert_journal_handler,
    public_alerts_handler, validate_index_handler,
};
pub use execution::{execute_code_handler, preview_code_handler};
pub use functions::call_function_handler;
pub use historian::{historian_paths_handler, historian_samples_handler};
pub use kpi::{
    evaluate_kpis_handler, get_kpi_config_handler, preview_kpis_handler, save_kpi_config_handler,
};
pub use rights::{
    create_custom_right_handler, create_profile_handler, create_user_handler,
    delete_custom_right_handler, delete_profile_handler, delete_user_handler,
    list_builtin_rights_handler, list_custom_rights_handler, list_profiles_handler,
    list_users_handler, reset_password_handler, update_custom_right_handler,
    update_profile_handler, update_user_handler,
};
pub use schedulers::{
    get_scheduler_holidays_handler, list_schedulers_handler, save_scheduler_holidays_handler,
    scheduler_method_handler,
};
pub use views::{
    create_toolset_handler, delete_toolset_handler, delete_view_handler, get_view_handler,
    list_toolsets_handler, list_views_handler, move_view_handler, rename_toolset_handler,
    rename_view_handler, save_view_handler,
};
pub use websocket_admin::{
    admin_actions_handler, get_buffer_stats_handler, get_clients_handler, get_config_handler,
    get_metrics_handler, update_config_handler,
};

pub use energy_csv::{
    apply_handler as energy_csv_apply_handler, export_handler as energy_csv_export_handler,
    preview_handler as energy_csv_preview_handler,
};

use axum::http::StatusCode;

pub(crate) fn editor_service_error(
    (kind, message): crate::editor::service::ServiceError,
) -> (StatusCode, String) {
    let status = match kind {
        crate::editor::service::ErrorKind::BadRequest => StatusCode::BAD_REQUEST,
        crate::editor::service::ErrorKind::Invalid => StatusCode::UNPROCESSABLE_ENTITY,
        crate::editor::service::ErrorKind::Conflict => StatusCode::CONFLICT,
        crate::editor::service::ErrorKind::NotFound => StatusCode::NOT_FOUND,
        crate::editor::service::ErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, message)
}
