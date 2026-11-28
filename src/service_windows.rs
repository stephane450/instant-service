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
//! Intégration Windows Service Control Manager (SCM).
//!
//! Ce module n'est compilé que sous Windows (`#[cfg(windows)]` dans main.rs) : il n'a
//! aucun impact sur les builds Linux/macOS. Il permet à l'exécutable, lorsqu'il est
//! lancé avec `--service` par `sc.exe`/le SCM, de répondre correctement au protocole
//! attendu (déclaration du service, accusé des demandes Stop/Shutdown) au lieu de se
//! contenter d'être un process lancé "à l'aveugle" par `sc.exe create`.

use std::ffi::OsString;
use std::sync::mpsc;
use std::time::Duration;

use windows_service::service::{
    ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::{define_windows_service, service_dispatcher};

const SERVICE_NAME: &str = "InstantService";
const SERVICE_TYPE: ServiceType = ServiceType::OWN_PROCESS;

define_windows_service!(ffi_service_main, service_main);

/// Enregistre le process auprès du SCM et bloque jusqu'à l'arrêt du service.
/// À appeler uniquement quand l'exécutable a été démarré par le SCM (flag `--service`).
pub fn run_service() -> windows_service::Result<()> {
    service_dispatcher::start(SERVICE_NAME, ffi_service_main)
}

fn service_main(_arguments: Vec<OsString>) {
    if let Err(e) = run_service_impl() {
        eprintln!("Erreur d'exécution du service Windows: {:?}", e);
    }
}

fn run_service_impl() -> windows_service::Result<()> {
    // Signal partagé entre le handler de contrôle SCM (thread dédié Windows) et le
    // runtime tokio ci-dessous : reçu = arrêt demandé (Stop ou Shutdown système).
    let (shutdown_tx, shutdown_rx) = mpsc::channel::<()>();

    let event_handler = move |control_event| -> ServiceControlHandlerResult {
        match control_event {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = shutdown_tx.send(());
                ServiceControlHandlerResult::NoError
            }
            ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
            _ => ServiceControlHandlerResult::NotImplemented,
        }
    };

    let status_handle = service_control_handler::register(SERVICE_NAME, event_handler)?;

    status_handle.set_service_status(ServiceStatus {
        service_type: SERVICE_TYPE,
        current_state: ServiceState::Running,
        controls_accepted: ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    // Le canal std est bloquant : on l'attend dans une tâche bloquante dédiée pour ne
    // pas geler le runtime tokio, et on en fait la future d'arrêt d'axum.
    let shutdown_signal: crate::rest::ShutdownFuture = Box::pin(async move {
        let _ = tokio::task::spawn_blocking(move || shutdown_rx.recv()).await;
    });

    let rt = tokio::runtime::Runtime::new().expect("Impossible de créer le runtime tokio");
    rt.block_on(crate::async_main(shutdown_signal));

    status_handle.set_service_status(ServiceStatus {
        service_type: SERVICE_TYPE,
        current_state: ServiceState::Stopped,
        controls_accepted: ServiceControlAccept::empty(),
        exit_code: ServiceExitCode::Win32(0),
        checkpoint: 0,
        wait_hint: Duration::default(),
        process_id: None,
    })?;

    Ok(())
}
