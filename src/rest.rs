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
//! Module du serveur web REST API

use crate::acquisition;
use crate::ai::{AiConfig, AiState};
use crate::context::{Context, ExistenceQuery};
use crate::energy;
use crate::historian;
use axum::extract::DefaultBodyLimit;
use axum::http::{HeaderName, HeaderValue, Method, StatusCode};
use axum::response::IntoResponse;
use axum::{
    routing::{delete, get, patch, post, put},
    Router,
};
use std::net::SocketAddr;
use std::sync::Arc;
use crate::lock::Mutex;
use tower_http::cors::{AllowHeaders, AllowMethods, AllowOrigin, Any, CorsLayer};
use tower_http::services::ServeDir;

async fn load_web_tls_config(
    security: &config::WebSecurityConfig,
    host: &str,
) -> axum_server::tls_rustls::RustlsConfig {
    let cert_path =
        crate::config_paths::adapt_relative_path(&format!("pki/{}", security.certificate_path));
    let key_path =
        crate::config_paths::adapt_relative_path(&format!("pki/{}", security.private_key_path));

    let result = async {
        if web_tls::ensure_certificate(&cert_path, &key_path, host)? {
            let event = crate::journal::events::web_certificate_generated(cert_path.display());
            println!("{} ({})", event.message, cert_path.display());
            crate::journal::record(event);
        }

        Ok::<_, Box<dyn std::error::Error>>(
            axum_server::tls_rustls::RustlsConfig::from_pem_file(&cert_path, &key_path).await?,
        )
    }
    .await;

    result.unwrap_or_else(|error| {
        let message = format!(
            "Impossible de préparer le certificat TLS web ({} / {}) : {error}",
            cert_path.display(),
            key_path.display(),
        );
        crate::journal::record(crate::journal::events::server_failed("tls", &message));
        eprintln!("{message}");
        std::process::exit(1);
    })
}

/// Conservé pour une éventuelle réactivation future d'un mode HTTP nu : TLS est désormais
/// obligatoire (voir `load_web_tls_config`), cette branche n'est plus appelée.
#[allow(dead_code)]
async fn serve_plain_http(addr: SocketAddr, app: Router, shutdown: ShutdownFuture) {
    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
        .unwrap();
}

/// Construit la couche CORS à partir de `config/server_config.json` (`cors.allow_*`).
/// "*" conserve le comportement historique (tout autoriser, sans credentials). Une liste
/// explicite d'origines (séparées par des virgules) active `allow_credentials` afin que le
/// cookie de session puisse être envoyé par un front hébergé sur une origine distincte.
fn interrupted_request(panic: Box<dyn std::any::Any + Send>) -> axum::response::Response {
    let message = crate::supervision::panic_message(panic.as_ref());
    eprintln!("[SUPERVISION] Requête HTTP interrompue par une panique ({message})");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Opération interrompue : ressource indisponible, réessayer.",
    )
        .into_response()
}

fn build_cors_layer(settings: &config::CorsSettings) -> CorsLayer {
    let mut layer = CorsLayer::new();

    layer = if settings.allow_origin.trim() == "*" {
        layer.allow_origin(Any)
    } else {
        let origins: Vec<HeaderValue> = settings
            .allow_origin
            .split(',')
            .filter_map(|o| o.trim().parse::<HeaderValue>().ok())
            .collect();
        layer
            .allow_origin(AllowOrigin::list(origins))
            .allow_credentials(true)
    };

    layer = if settings.allow_methods.trim() == "*" {
        layer.allow_methods(Any)
    } else {
        let methods: Vec<Method> = settings
            .allow_methods
            .split(',')
            .filter_map(|m| m.trim().parse::<Method>().ok())
            .collect();
        layer.allow_methods(AllowMethods::list(methods))
    };

    layer = if settings.allow_headers.trim() == "*" {
        layer.allow_headers(Any)
    } else {
        let headers: Vec<HeaderName> = settings
            .allow_headers
            .split(',')
            .filter_map(|h| h.trim().parse::<HeaderName>().ok())
            .collect();
        layer.allow_headers(AllowHeaders::list(headers))
    };

    layer
}

/// Relaie les changements de variables du contexte vers Historian : un abonné de plus au
/// même canal de broadcast déjà utilisé pour le WebSocket (voir `WebSocketState::observer`),
/// le runtime/Context n'a besoin de rien connaître d'Historian au-delà de ça.
/// Les mesures Io transportent leur valeur et leur qualité dans le même événement.
fn spawn_historian_bridge(
    observer: Arc<websocket::observer::ContextObserver>,
    manager: Arc<historian::HistorianManager>,
    context: Arc<Mutex<Context>>,
) {
    let mut rx = observer.subscribe();
    tokio::spawn(async move {
        let mut revision = None;
        let mut synchronize = |context: &Context| {
            use std::sync::atomic::Ordering;
            let generation = context.reload_generation.load(Ordering::Acquire);
            if revision.as_ref().is_some_and(|(previous, number)| {
                Arc::ptr_eq(previous, &context.reload_generation) && *number == generation
            }) {
                return;
            }
            manager.replace_declared_subscriptions(context.historized_subscriptions());
            revision = Some((context.reload_generation.clone(), generation));
        };
        let mut sampling = tokio::time::interval(std::time::Duration::from_millis(100));
        sampling.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                // Un cycle abandonné (verrou anormalement long) ne doit pas arrêter le pont.
                _ = sampling.tick() => {
                    crate::supervision::guarded("Historian (échantillonnage)", || {
                        let context = context.lock().unwrap();
                        synchronize(&context);
                        manager.sample_periodic(&context);
                    });
                }
                event = rx.recv() => match event {
                    Ok(changes) => {
                        crate::supervision::guarded("Historian (changements)", || {
                            synchronize(&context.lock().unwrap());
                            for change in changes {
                                manager.record_json_value(change.path, &change.value);
                            }
                        });
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });
}

pub mod auth_guard;
pub mod config;
pub mod handlers;
pub mod models;
pub(crate) mod persistent_login;
pub mod trend_configs;
mod web_tls;
pub mod websocket;

use config::{EndpointConfig, ServerConfig};
use handlers::*;
use websocket::{websocket_handler, WebSocketState};

/// État partagé de l'application
#[derive(Clone)]
struct AppState {
    context: Arc<Mutex<Context>>,
    ai_state: Arc<AiState>,
    ws_state: WebSocketState,
    modules: config::ModulesConfig,
    ui: config::UiConfig,
    auth_state: crate::rights::auth::SessionStore,
    acquisition_manager: Arc<acquisition::AcquisitionManager>,
    historian_manager: Option<Arc<historian::HistorianManager>>,
    historian_read_config: Option<historian::HistorianConfig>,
    energy_alert_manager: Option<Arc<energy::alerting::EnergyAlertManager>>,
    trend_config_store: Option<trend_configs::Store>,
}

// Le stockage personnel est independant du contexte interprete et de son hot reload.
impl axum::extract::FromRef<AppState> for Option<trend_configs::Store> {
    fn from_ref(state: &AppState) -> Self {
        state.trend_config_store.clone()
    }
}

// Implémentation pour extraire les sous-états
impl axum::extract::FromRef<AppState> for Arc<Mutex<Context>> {
    fn from_ref(state: &AppState) -> Self {
        state.context.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<AiState> {
    fn from_ref(state: &AppState) -> Self {
        state.ai_state.clone()
    }
}

impl axum::extract::FromRef<AppState> for Option<Arc<energy::alerting::EnergyAlertManager>> {
    fn from_ref(state: &AppState) -> Self {
        state.energy_alert_manager.clone()
    }
}

impl axum::extract::FromRef<AppState> for WebSocketState {
    fn from_ref(state: &AppState) -> Self {
        state.ws_state.clone()
    }
}

// État pour les handlers qui utilisent le tuple (ctx, ai_state)
impl axum::extract::FromRef<AppState> for (Arc<Mutex<Context>>, Arc<AiState>) {
    fn from_ref(state: &AppState) -> Self {
        (state.context.clone(), state.ai_state.clone())
    }
}

impl axum::extract::FromRef<AppState> for config::ModulesConfig {
    fn from_ref(state: &AppState) -> Self {
        state.modules.clone()
    }
}

impl axum::extract::FromRef<AppState> for config::UiConfig {
    fn from_ref(state: &AppState) -> Self {
        state.ui.clone()
    }
}

impl axum::extract::FromRef<AppState> for crate::rights::auth::SessionStore {
    fn from_ref(state: &AppState) -> Self {
        state.auth_state.clone()
    }
}

impl axum::extract::FromRef<AppState> for Arc<acquisition::AcquisitionManager> {
    fn from_ref(state: &AppState) -> Self {
        state.acquisition_manager.clone()
    }
}

impl axum::extract::FromRef<AppState> for Option<Arc<historian::HistorianManager>> {
    fn from_ref(state: &AppState) -> Self {
        state.historian_manager.clone()
    }
}

impl axum::extract::FromRef<AppState> for Option<historian::HistorianConfig> {
    fn from_ref(state: &AppState) -> Self {
        state.historian_read_config.clone()
    }
}

// État pour les handlers d'authentification qui utilisent le tuple (ctx, sessions)
impl axum::extract::FromRef<AppState> for (Arc<Mutex<Context>>, crate::rights::auth::SessionStore) {
    fn from_ref(state: &AppState) -> Self {
        (state.context.clone(), state.auth_state.clone())
    }
}

/// Handler qui expose la configuration des modules actifs
async fn modules_config_handler(
    axum::extract::State(modules): axum::extract::State<config::ModulesConfig>,
) -> axum::Json<config::ModulesConfig> {
    axum::Json(modules)
}

async fn ui_config_handler(
    axum::extract::State(ui): axum::extract::State<config::UiConfig>,
) -> axum::Json<config::UiConfig> {
    axum::Json(ui)
}

/// Future d'arrêt type-effacée : permet d'injecter, selon la plateforme/le mode de
/// lancement, un signal d'arrêt différent (Ctrl+C/SIGTERM en mode normal, notification du
/// Service Control Manager Windows en mode service) sans dupliquer la logique du serveur.
pub type ShutdownFuture = std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>;

/// Signal d'arrêt propre multiplateforme : Ctrl+C partout, et SIGTERM en plus sous
/// Unix (c'est le signal envoyé par systemd/launchd pour arrêter le service).
/// Sous Windows en mode service, c'est le Service Control Manager qui pilote l'arrêt
/// en fournissant son propre signal d'arrêt à `async_main` (voir `service_windows.rs`).
pub async fn default_shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("Impossible d'installer le handler Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("Impossible d'installer le handler SIGTERM")
            .recv()
            .await;
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

pub(crate) fn load_server_config() -> ServerConfig {
    ServerConfig::load_or_create("server_config.json").unwrap_or_else(|error| {
        crate::journal::record(crate::journal::events::server_failed(
            "configuration",
            &error,
        ));
        panic!("Impossible de démarrer le serveur web : {error}")
    })
}

pub(crate) async fn start_web_server_with_runtime<F, Fut>(
    config: ServerConfig,
    ctx: Arc<Mutex<Context>>,
    shutdown: ShutdownFuture,
    start_runtime: F,
) where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    let tls_config = load_web_tls_config(&config.security, &config.server.host).await;

    let endpoints = EndpointConfig::default();

    println!("\nConfiguration du serveur:");
    println!("  - Adresse: {}:{}", config.server.host, config.server.port);
    println!("  - Modules actifs:");
    println!(
        "      éditeur      : {}",
        if config.modules.editor { "oui" } else { "non" }
    );
    println!(
        "      designer     : {}",
        if config.modules.designer {
            "oui"
        } else {
            "non"
        }
    );
    println!(
        "      planificateurs: {}",
        if config.modules.schedulers {
            "oui"
        } else {
            "non"
        }
    );
    println!(
        "      assistant IA : {}",
        if config.modules.assistant {
            "oui"
        } else {
            "non"
        }
    );
    println!(
        "      admin        : {}",
        if config.modules.admin { "oui" } else { "non" }
    );
    println!(
        "      acquisition  : {}",
        if config.modules.acquisition {
            "oui"
        } else {
            "non"
        }
    );
    println!(
        "      energy       : {}",
        if config.modules.energy_manager {
            "oui"
        } else {
            "non"
        }
    );

    // Initialiser le module AI (conditionné par config.modules.assistant)
    let ai_state = if config.modules.assistant {
        println!("\nInitialisation du module Instant Assistant...");
        let ai_config_path = crate::config_paths::find_config_file_str("ai_config.json");
        let ai_config = match AiConfig::load_or_create(&ai_config_path) {
            Ok(cfg) => cfg,
            Err(e) => {
                eprintln!("Impossible de charger/créer {}: {}", ai_config_path, e);
                let mut cfg = AiConfig::default();
                cfg.adapt_paths();
                cfg
            }
        };
        match AiState::new(ai_config).await {
            Ok(state) => {
                println!("Base de données SQLite initialisée");
                if state.ollama.health_check().await.unwrap_or(false) {
                    println!("Ollama connecté ({})", state.config.ollama_model);
                } else {
                    println!("Ollama non disponible - vérifiez qu'il est démarré");
                    println!("   Commande: ollama serve");
                    println!("   Modèle: ollama pull {}", state.config.ollama_model);
                }
                state.start_session_cleanup();
                Arc::new(state)
            }
            Err(e) => {
                eprintln!("Erreur initialisation AI: {}", e);
                let mut fallback_config = AiConfig::default();
                fallback_config.adapt_paths();
                match AiState::new(fallback_config).await {
                    Ok(state) => Arc::new(state),
                    Err(e2) => {
                        eprintln!("Module AI non disponible: {}", e2);
                        panic!("Module AI non disponible");
                    }
                }
            }
        }
    } else {
        println!("\nModule Instant Assistant désactivé.");
        let mut disabled_config = AiConfig::default();
        disabled_config.adapt_paths();
        match AiState::new(disabled_config).await {
            Ok(state) => Arc::new(state),
            Err(e) => {
                eprintln!("Impossible de créer l'état AI par défaut: {}", e);
                panic!("Module AI non disponible");
            }
        }
    };

    // Initialiser l'état WebSocket
    println!("Initialisation du système WebSocket...");
    let ws_state = WebSocketState::new(1000, ctx.clone());
    let scheduler_observation = websocket::scheduler_states::observe(ws_state.clone());
    println!(
        "  - WebSocket: wss://{}:{}/ws",
        config.server.host, config.server.port
    );
    println!("  - Buffer d'événements: 1000");

    // Lire la configuration avant de lancer les tâches qui utilisent le contexte.
    let (session_duration_hours, session_max_duration_hours, persistent_users) = {
        let mut context = ctx.lock().unwrap();
        context.set_websocket_observer((*ws_state.observer).clone());
        println!("  - Observer WebSocket connecté au runtime");
        let persistent_users = context
            .users_config
            .users
            .iter()
            .filter(|user| crate::rights::persistent::allowed(user, &context.rights_config))
            .map(|user| user.username.clone())
            .collect::<Vec<_>>();
        (
            context.rights_config.session_duration_hours,
            context.rights_config.session_max_duration_hours,
            persistent_users,
        )
    };

    // Historian (QuestDB) : un abonné de plus au même canal de broadcast que le WebSocket,
    // le runtime/Context n'a besoin de rien connaître d'Historian au-delà de ça.
    println!("Initialisation du module Historian...");
    let historian_config_path = crate::config_paths::find_config_file_str("historian_config.json");
    let historian_config = historian::HistorianConfig::load_or_create(&historian_config_path)
        .unwrap_or_else(|e| {
            eprintln!(
                "Impossible de charger/créer {}: {}",
                historian_config_path, e
            );
            historian::HistorianConfig::default()
        });
    let historian_manager: Option<Arc<historian::HistorianManager>> = if historian_config.enabled {
        let (host, port) = historian_config.pg_host_port();
        match historian::HistorianClient::connect_with_config(
            host,
            port,
            &historian_config.questdb.pool,
        )
        .await
        {
            Ok(_) => println!("[Historian] Table historian_data prête (QuestDB PostgreSQL: {host}:{port})"),
            Err(error) => eprintln!(
                "[Historian] Impossible d'initialiser la table historian_data (QuestDB PostgreSQL: {host}:{port}): {error}"
            ),
        }
        let manager = Arc::new(historian::HistorianManager::from_config(&historian_config));
        if config.modules.energy_manager {
            let energy_meters = energy::config::EnergyMeters::load_or_default(
                &energy::config::EnergyMeters::path(),
            );
            for meter in &energy_meters.meters {
                energy::historian_bridge::provision_meter_subscription(&manager, meter);
            }
        }
        spawn_historian_bridge(ws_state.observer.clone(), manager.clone(), ctx.clone());
        println!(
            "  - Historian actif (QuestDB ILP: {})",
            historian_config.questdb.ilp_address
        );
        Some(manager)
    } else {
        println!("  - Module Historian désactivé");
        None
    };
    // Conservé à part de `historian_manager` : les handlers de consommation ont besoin de
    // l'adresse PostgreSQL (lecture), pas de l'adresse ILP (écriture) ni du writer.
    let historian_read_config: Option<historian::HistorianConfig> = if historian_config.enabled {
        Some(historian_config.clone())
    } else {
        None
    };
    let energy_alert_manager = if config.modules.energy_manager {
        let path =
            crate::config_paths::adapt_relative_path_str("project/data/energy/alerts.sqlite");
        match energy::alerting::EnergyAlertManager::open(std::path::Path::new(&path)).await {
            Ok(manager) => {
                let manager = Arc::new(manager);
                if let Some(alert_config) = historian_read_config.as_ref() {
                    energy::alerting::spawn_evaluator(alert_config.clone(), manager.clone());
                }
                Some(manager)
            }
            Err(error) => {
                eprintln!("[Energy] Registre d'alertes indisponible: {error}");
                None
            }
        }
    } else {
        None
    };

    // Acquisition terrain (drivers Modbus/OPCUA/...) : ajouter un protocole =
    // l'enregistrer ici, sans toucher au noyau générique (src/acquisition/).
    println!("Initialisation de l'acquisition terrain...");
    let mut acquisition_registry = acquisition::DriverRegistry::new();
    acquisition_registry.register(Box::new(acquisition::drivers::modbus::ModbusDriverFactory));
    acquisition_registry.register(Box::new(acquisition::drivers::bacnet::BacnetDriverFactory));
    acquisition_registry.register(Box::new(acquisition::drivers::opcua::OpcuaDriverFactory));
    let acquisition_manager = Arc::new(acquisition::AcquisitionManager::new(
        acquisition_registry,
        ctx.clone(),
    ));
    if config.modules.acquisition {
        let acquisition_connections = acquisition::config::AcquisitionConnections::load_or_default(
            &acquisition::config::AcquisitionConnections::path(),
        );
        let acquisition_mappings = acquisition::config::AcquisitionMappings::migrate_project(&acquisition_connections)
            .unwrap_or_else(|error| {
                eprintln!("Configuration des mappings d'acquisition : {error}");
                acquisition::config::AcquisitionMappings::load_project(&acquisition_connections)
                    .unwrap_or_default()
            });
        acquisition_manager.start(
            acquisition_connections.connections,
            acquisition_mappings.mappings,
        );
    } else {
        println!("  - Module acquisition désactivé");
    }

    // Sessions d'authentification : store en mémoire, séparé du Context (qui est recréé à
    // chaque hot reload de projet), durée paramétrée par projet (rights_config.json)
    let auth_state =
        crate::rights::auth::SessionStore::new(session_duration_hours, session_max_duration_hours)
            .with_login_rate_limit(config.security.login_rate_limit.clone());
    let persistent_path =
        crate::config_paths::adapt_relative_path("project/security/persistent_logins.sqlite");
    let persistent_store = crate::rights::persistent::Store::open(
        &persistent_path,
        config.security.persistent_login_max_duration_hours,
    )
    .await
    .unwrap_or_else(|error| {
        eprintln!(
            "[Authentification] Initialisation des connexions persistantes impossible : {error}"
        );
        panic!("Impossible de demarrer le stockage des connexions persistantes");
    });
    persistent_store
        .retain_users(&persistent_users)
        .await
        .unwrap_or_else(|error| {
            eprintln!("[Authentification] Revocation initiale des connexions persistantes impossible : {error}");
            panic!("Impossible de verifier les connexions persistantes au demarrage");
        });
    let auth_state = auth_state.with_persistent(persistent_store);
    let auth_state = match crate::journal::current() {
        Some(journal) => auth_state.with_journal(journal),
        None => auth_state,
    };
    println!(
        "  - Sessions d'authentification : inactivité {}h, durée max {}h",
        session_duration_hours, session_max_duration_hours
    );
    let rl = &config.security.login_rate_limit;
    if rl.enabled {
        println!(
            "  - Limitation du login : {} échecs / {}s par IP, verrouillage {}s",
            rl.max_attempts, rl.window_seconds, rl.lockout_seconds
        );
    } else {
        println!("  - Limitation du login : désactivée");
    }

    println!();

    let cors = build_cors_layer(&config.cors);
    // Un echec est explicite dans les logs et les routes renverront 503, sans
    // empecher la consultation des historiques existants.
    let trend_config_path =
        crate::config_paths::adapt_relative_path("project/data/trends/configurations.sqlite");
    let trend_config_store = match trend_configs::Store::open(&trend_config_path).await {
        Ok(store) => Some(store),
        Err(error) => {
            eprintln!("[Courbes] Initialisation des configurations impossible : {error}");
            None
        }
    };

    // Adapter les chemins web en fonction du répertoire d'exécution
    // Services pour les fichiers statiques de chaque module
    let serve_designer = ServeDir::new(crate::config_paths::adapt_relative_path_str("web/viewer"));
    let serve_editor = ServeDir::new(crate::config_paths::adapt_relative_path_str("web/editor"));
    let serve_schedulers = ServeDir::new(crate::config_paths::adapt_relative_path_str(
        "web/schedulers",
    ));
    let serve_assistant = ServeDir::new(crate::config_paths::adapt_relative_path_str(
        "web/assistant",
    ));
    let serve_admin = ServeDir::new(crate::config_paths::adapt_relative_path_str("web/admin"));
    let serve_acquisition = ServeDir::new(crate::config_paths::adapt_relative_path_str(
        "web/acquisition",
    ));
    let serve_energy = ServeDir::new(crate::config_paths::adapt_relative_path_str("web/energy"));
    let serve_common = ServeDir::new(crate::config_paths::adapt_relative_path_str("web/common"));
    let serve_root = ServeDir::new(crate::config_paths::adapt_relative_path_str("web"));

    let mut app = Router::new()
        // WebSocket endpoint (toujours actif)
        .route("/ws", get(websocket_handler))
        .route("/api/alarms/history", get(handlers::alarm_history::history))
        // Routes contexte de base (toujours actives)
        .route("/api/execute", post(execute_code_handler))
        .route("/api/run", post(execute_code_handler)) // Alias pour compatibilité avec l'éditeur
        .route("/api/preview", post(preview_code_handler))
        .route("/api/context/snapshot", get(context_snapshot_handler))
        .route("/api/historian/paths", get(historian_paths_handler))
        .route("/api/historian/samples", get(historian_samples_handler))
        .route(
            "/api/trends/configurations",
            get(trend_configs::list).post(trend_configs::create),
        )
        .route(
            "/api/trends/configurations/{id}",
            put(trend_configs::update).delete(trend_configs::delete),
        )
        .route("/api/context/source_code", get(get_source_code_handler))
        .route("/api/context/history", get(history_handler))
        .route("/api/context/history/source", get(history_source_handler))
        .route("/api/context/references", get(references_handler))
        .route("/api/context/commit-version", post(commit_version_handler))
        .route("/api/context/metadata", get(context_metadata_handler))
        .route("/api/context/restart", post(restart_context_handler))
        // Configuration des modules (pour le frontend)
        .route("/api/config/modules", get(modules_config_handler))
        // Authentification (toujours active, indépendante des modules activés)
        .route("/api/auth/login", post(login_handler))
        .route("/api/auth/verify_totp", post(verify_totp_handler))
        .route("/api/auth/logout", post(logout_handler))
        .route("/api/auth/change_password", post(change_password_handler))
        .route("/api/auth/me", get(me_handler));

    if config.modules.debug {
        app = app
            .route(
                "/api/debug/context",
                get(handlers::debug::browse_context_handler),
            )
            .nest_service(
                "/debug",
                ServeDir::new(crate::config_paths::adapt_relative_path_str("web/debug")),
            );
    }

    // Module éditeur (project/code/, hot reload, arborescence du contexte)
    if config.modules.editor {
        app = app
            .route("/api/code", get(list_code_files_handler))
            .route("/api/code/startup", get(get_startup_config_handler))
            .route("/api/code/{filename}", get(get_code_file_handler))
            .route("/api/code/{filename}", post(save_code_file_handler))
            .route("/api/code/{filename}", delete(delete_code_file_handler))
            .route(
                "/api/code/{filename}/active",
                put(set_code_file_active_handler),
            )
            .route(
                "/api/context/instance_properties",
                get(instance_properties_handler),
            )
            .route(
                "/api/context/preview_section_changes",
                post(preview_section_changes_handler),
            )
            .route(
                "/api/context/template_editor",
                post(crate::rest::handlers::template_editor::describe_handler),
            )
            .route(
                "/api/context/section/{name}",
                delete(delete_section_handler),
            )
            .route(
                "/api/context/template/{name}",
                delete(handlers::context::delete_template_handler),
            )
            .nest_service("/editor", serve_editor);
    }

    // Module designer + runtime (vues, variables bindables)
    if config.modules.designer {
        app = app
            .nest_service(
                "/monaco",
                ServeDir::new(crate::config_paths::adapt_relative_path_str(
                    "web/editor/monaco-editor/min",
                )),
            )
            .route(
                "/api/context/bindable_variables",
                get(bindable_variables_handler),
            )
            .route("/api/context/variable_values", get(variable_values_handler))
            .route(
                "/api/context/published_collections",
                get(published_collection_paths_handler),
            )
            .route(
                "/api/context/published_collection",
                get(published_collection_handler),
            )
            .route("/api/context/set_variable", post(set_variable_handler))
            .route(
                "/api/faceplates",
                get(crate::rest::handlers::faceplates::list_faceplates_handler),
            )
            .route(
                "/api/faceplates/{id}",
                get(crate::rest::handlers::faceplates::get_faceplate_handler)
                    .post(crate::rest::handlers::faceplates::save_faceplate_handler)
                    .delete(crate::rest::handlers::faceplates::delete_faceplate_handler),
            )
            .route(
                "/api/faceplates/{id}/symbol",
                post(crate::rest::handlers::views::save_faceplate_symbol_handler)
                    .layer(DefaultBodyLimit::max(config.server.max_view_bytes())),
            )
            .route("/api/views", get(list_views_handler))
            .route(
                "/api/view-toolsets",
                get(list_toolsets_handler)
                    .post(create_toolset_handler)
                    .patch(rename_toolset_handler)
                    .delete(delete_toolset_handler),
            )
            .route("/api/view-toolsets/move-view", post(move_view_handler))
            .route("/api/views/{filename}", get(get_view_handler))
            // Une vue peut embarquer des images, dont un fond de plan DXF de plusieurs Mio.
            .route(
                "/api/views/{filename}",
                post(save_view_handler).layer(DefaultBodyLimit::max(config.server.max_view_bytes())),
            )
            .route("/api/views/{filename}", delete(delete_view_handler))
            .route(
                "/api/views/{old_filename}/{new_filename}",
                patch(rename_view_handler),
            )
            // Import de fond de plan DXF : ouverture (fichier brut), puis itérations sur la
            // session jusqu'à l'image finale.
            .route(
                "/api/designer/dxf-import",
                post(handlers::dxf_import::open_handler)
                    .layer(DefaultBodyLimit::max(config.server.max_dxf_upload_bytes())),
            )
            .route(
                "/api/designer/dxf-import/{id}",
                delete(handlers::dxf_import::close_handler),
            )
            .route(
                "/api/designer/dxf-import/{id}/preview",
                post(handlers::dxf_import::preview_handler),
            )
            .route(
                "/api/designer/dxf-import/{id}/pick",
                post(handlers::dxf_import::pick_handler),
            )
            .route(
                "/api/designer/dxf-import/{id}/finalize",
                post(handlers::dxf_import::finalize_handler),
            )
            .nest_service("/designer", serve_designer);
    }

    // Module planificateurs (StateScheduler, Holidays)
    if config.modules.schedulers {
        app = app
            .route(&endpoints.call_function, post(call_function_handler))
            .route(&endpoints.list_schedulers, get(list_schedulers_handler))
            .route(&endpoints.scheduler_method, post(scheduler_method_handler))
            .route(
                &endpoints.get_scheduler_holidays,
                get(get_scheduler_holidays_handler),
            )
            .route(
                &endpoints.save_scheduler_holidays,
                put(save_scheduler_holidays_handler),
            )
            .nest_service("/schedulers", serve_schedulers);
    }

    // Module Instant Assistant (IA, RAG)
    if config.modules.assistant {
        if config.modules.editor {
            app = app.route(
                "/api/ai/editor/proposal",
                post(handlers::ai::editor::propose_editor_code)
                    .layer(DefaultBodyLimit::max(20 * 1024 * 1024)),
            );
            app = app
                .route(
                    "/api/ai/editor/chatgpt",
                    get(handlers::ai::chatgpt::status),
                )
                .route(
                    "/api/ai/editor/chatgpt/start",
                    post(handlers::ai::chatgpt::start),
                )
                .route(
                    "/api/ai/editor/chatgpt/disconnect",
                    post(handlers::ai::chatgpt::disconnect),
                );
        }
        if config.modules.designer {
            let max_body_bytes = config.server.max_designer_proposal_bytes();
            app = app.route(
                "/api/ai/designer/proposal",
                post(handlers::ai::designer::propose_designer_view)
                    .layer(DefaultBodyLimit::max(max_body_bytes))
                    .get(move || async move { axum::Json(serde_json::json!({ "max_body_bytes": max_body_bytes })) }),
            ).route(
                "/api/ai/designer/faceplate",
                post(handlers::ai::designer::apply_designer_faceplate)
                    .layer(DefaultBodyLimit::max(20 * 1024 * 1024)),
            ).route(
                "/api/ai/designer/combined/apply",
                post(handlers::ai::designer::apply_combined),
            );
        }
        if config.modules.acquisition {
            app = app
                .route("/api/ai/acquisition/proposal",
                    post(handlers::ai::acquisition::propose)
                        .layer(DefaultBodyLimit::max(20 * 1024 * 1024)))
                .route("/api/ai/acquisition/apply",
                    post(handlers::ai::acquisition::apply));
        }
        if config.modules.editor || config.modules.designer || config.modules.acquisition {
            app = app
                .route(
                    "/api/ai/conversation",
                    get(handlers::ai::session::conversation_history)
                        .delete(handlers::ai::session::reset_conversation),
                )
                .route("/api/ai/chatgpt", get(handlers::ai::chatgpt::status))
                .route("/api/ai/chatgpt/start", post(handlers::ai::chatgpt::start))
                .route("/api/ai/chatgpt/disconnect", post(handlers::ai::chatgpt::disconnect));
        }
        app = app
            .route("/api/ai/health", get(handlers::ai::rag::health_handler))
            .route("/api/ai/topics", get(handlers::ai::documents::list_topics_handler))
            .route("/api/ai/topics", post(handlers::ai::documents::create_topic_handler))
            .route("/api/ai/topics/{id}", delete(handlers::ai::documents::delete_topic_handler))
            .route("/api/ai/documents", get(handlers::ai::documents::list_documents_handler))
            .route(
                "/api/ai/documents/{id}/active",
                put(handlers::ai::documents::set_document_active_handler),
            )
            .route("/api/ai/documents/{id}", delete(handlers::ai::documents::delete_document_handler))
            .route(
                "/api/ai/documents/upload",
                post(handlers::ai::documents::upload_document_handler).layer(DefaultBodyLimit::max(100 * 1024 * 1024)),
            )
            .route("/api/ai/knowledge", get(handlers::ai::knowledge::list_knowledge_handler))
            .route("/api/ai/knowledge", post(handlers::ai::knowledge::create_knowledge_handler))
            .route("/api/ai/knowledge/{id}", get(handlers::ai::knowledge::get_knowledge_handler))
            .route("/api/ai/knowledge/{id}", put(handlers::ai::knowledge::update_knowledge_handler))
            .route("/api/ai/knowledge/{id}", delete(handlers::ai::knowledge::delete_knowledge_handler))
            .route("/api/ai/query/stream", post(handlers::ai::rag::query_stream_handler))
            .route("/api/ai/session/reset", post(handlers::ai::rag::reset_session_handler))
            .route("/api/ai/session/topic", post(handlers::ai::rag::set_session_topic_handler))
            .route("/api/ai/metrics", get(handlers::ai::rag::metrics_handler))
            .nest_service("/assistant", serve_assistant);
    }

    // Module administration
    if config.modules.admin {
        app = app
            .route(
                "/api/admin/configuration/{name}",
                get(handlers::system_configuration::get_configuration)
                    .put(handlers::system_configuration::save_configuration)
                    .layer(DefaultBodyLimit::max(128 * 1024)),
            )
            .route("/api/admin/websocket/metrics", get(get_metrics_handler))
            .route("/api/admin/websocket/clients", get(get_clients_handler))
            .route("/api/admin/websocket/config", get(get_config_handler))
            .route("/api/admin/websocket/config", post(update_config_handler))
            .route("/api/admin/websocket/actions", post(admin_actions_handler))
            .route("/api/admin/websocket/buffer", get(get_buffer_stats_handler))
            .route("/api/admin/users", get(list_users_handler))
            .route("/api/admin/users", post(create_user_handler))
            .route("/api/admin/users/{username}", put(update_user_handler))
            .route("/api/admin/users/{username}", delete(delete_user_handler))
            .route(
                "/api/admin/users/{username}/revoke_persistent",
                post(handlers::rights::revoke_persistent_handler),
            )
            .route(
                "/api/admin/users/{username}/reset_password",
                post(reset_password_handler),
            )
            .route("/api/admin/profiles", get(list_profiles_handler))
            .route("/api/admin/profiles", post(create_profile_handler))
            .route("/api/admin/profiles/{name}", put(update_profile_handler))
            .route("/api/admin/profiles/{name}", delete(delete_profile_handler))
            .route("/api/admin/rights/custom", get(list_custom_rights_handler))
            .route(
                "/api/admin/rights/custom",
                post(create_custom_right_handler),
            )
            .route(
                "/api/admin/rights/custom/{name}",
                put(update_custom_right_handler),
            )
            .route(
                "/api/admin/rights/custom/{name}",
                delete(delete_custom_right_handler),
            )
            .route(
                "/api/admin/rights/builtin",
                get(list_builtin_rights_handler),
            )
            .nest_service("/admin", serve_admin);
    }

    // Module acquisition terrain (connexions/mappings Modbus, BACnet, ...)
    if config.modules.acquisition {
        app = app
            .route("/api/acquisition/protocols", get(list_protocols_handler))
            .route(
                "/api/acquisition/connections/{id}/assistance",
                post(prepare_assistance_handler).layer(DefaultBodyLimit::max(64 * 1024)),
            )
            .route("/api/acquisition/status", get(runtime_status_handler))
            .route(
                "/api/acquisition/connections/status",
                get(connection_status_handler),
            )
            .route(
                "/api/acquisition/validate_address",
                post(validate_address_handler),
            )
            .route(
                "/api/acquisition/connections",
                get(list_connections_handler),
            )
            .route(
                "/api/acquisition/connections",
                post(create_connection_handler),
            )
            .route(
                "/api/acquisition/connections/{id}",
                put(update_connection_handler),
            )
            .route(
                "/api/acquisition/connections/{id}",
                delete(delete_connection_handler),
            )
            .route("/api/acquisition/mappings", get(list_mappings_handler))
            .route("/api/acquisition/mappings", post(create_mapping_handler))
            .route(
                "/api/acquisition/mappings/validate",
                post(validate_mappings_handler).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
            )
            .route(
                "/api/acquisition/mappings/apply",
                post(apply_mappings_handler).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
            )
            .route(
                "/api/acquisition/mappings/{id}",
                put(update_mapping_handler),
            )
            .route(
                "/api/acquisition/mappings/{id}",
                delete(delete_mapping_handler),
            )
            .nest_service("/acquisition", serve_acquisition);
    }

    // Module Energy Manager (localisations, usages énergétiques, suivi RT2012)
    if config.modules.energy_manager {
        app = app
            .route(
                "/api/energy/dashboards/public",
                get(handlers::energy_dashboards::list_public),
            )
            .route(
                "/api/energy/dashboards/public/{id}/evaluate",
                post(handlers::energy_dashboards::evaluate_public),
            )
            .route(
                "/api/energy/dashboards",
                get(handlers::energy_dashboards::list).post(handlers::energy_dashboards::create),
            )
            .route(
                "/api/energy/dashboards/evaluate",
                post(handlers::energy_dashboards::evaluate),
            )
            .route(
                "/api/energy/dashboards/{id}",
                put(handlers::energy_dashboards::update)
                    .delete(handlers::energy_dashboards::delete),
            )
            .route("/api/energy/locations", get(list_locations_handler))
            .route("/api/energy/locations", post(create_location_handler))
            .route("/api/energy/locations/{id}", put(update_location_handler))
            .route(
                "/api/energy/locations/{id}",
                delete(delete_location_handler),
            )
            .route("/api/energy/usages", get(list_usages_handler))
            .route("/api/energy/usages", post(create_usage_handler))
            .route("/api/energy/usages/{id}", put(update_usage_handler))
            .route("/api/energy/usages/{id}", delete(delete_usage_handler))
            .route(
                "/api/energy/meters/csv/preview",
                post(energy_csv_preview_handler).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
            )
            .route(
                "/api/energy/meters/csv/apply",
                post(energy_csv_apply_handler).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
            )
            .route(
                "/api/energy/meters/csv/export",
                post(energy_csv_export_handler).layer(DefaultBodyLimit::max(32 * 1024 * 1024)),
            )
            .route(
                "/api/energy/integration-units",
                get(handlers::energy::integration_units_handler),
            )
            .route("/api/energy/meters", get(list_meters_handler))
            .route("/api/energy/meters", post(create_meter_handler))
            .route("/api/energy/meters/{id}", put(update_meter_handler))
            .route("/api/energy/meters/{id}", delete(delete_meter_handler))
            .route(
                "/api/energy/meters/{id}/trend",
                get(energy_meter_trend_handler),
            )
            .route(
                "/api/energy/meters/{id}/samples",
                get(energy_meter_samples_handler),
            )
            .route(
                "/api/energy/readings/permissions",
                get(handlers::energy_readings::permissions),
            )
            .route(
                "/api/energy/meters/{id}/readings",
                get(handlers::energy_readings::list),
            )
            .route(
                "/api/energy/meters/{id}/readings/edit",
                post(handlers::energy_readings::edit).layer(DefaultBodyLimit::max(512 * 1024)),
            )
            .route(
                "/api/energy/meters/{id}/readings/add",
                post(handlers::energy_readings::add).layer(DefaultBodyLimit::max(512 * 1024)),
            )
            .route(
                "/api/energy/meters/{id}/readings/delete-period",
                post(handlers::energy_readings::delete_period).layer(DefaultBodyLimit::max(16 * 1024)),
            )
            .route(
                "/api/energy/meters/{id}/readings/export",
                get(handlers::energy_readings::export),
            )
            .route(
                "/api/energy/meters/{id}/readings/apply",
                post(handlers::energy_readings::apply)
                    .layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
            )
            .route(
                "/api/energy/meters/{id}/readings/preview",
                post(handlers::energy_readings::preview)
                    .layer(DefaultBodyLimit::max(64 * 1024 * 1024)),
            )
            .route("/api/energy/trend-tags", get(energy_trend_tags_handler))
            .route("/api/energy/consumption", get(get_consumption_handler))
            .route("/api/energy/alerts", get(list_energy_alerts_handler))
            .route("/api/energy/alerts/history", get(alert_history_handler))
            .route("/api/energy/alerts/health", get(alert_health_handler))
            .route("/api/energy/alerts/public", get(public_alerts_handler))
            .route(
                "/api/energy/alerts/{id}/journal",
                get(alert_journal_handler),
            )
            .route(
                "/api/energy/alerts/{id}/acknowledge",
                post(acknowledge_alert_handler),
            )
            .route(
                "/api/energy/alerts/{id}/validate-index",
                post(validate_index_handler),
            )
            .route(
                "/api/kpi/config",
                get(get_kpi_config_handler).put(save_kpi_config_handler),
            )
            .route(
                "/api/kpi/evaluate",
                get(evaluate_kpis_handler).post(preview_kpis_handler),
            )
            .route("/api/kpi/public", get(handlers::kpi::public_kpis_handler))
            .route("/api/kpi/trend-tags", get(handlers::kpi::trend::tags))
            .route("/api/kpi/{id}/trend", get(handlers::kpi::trend::samples))
            .route(
                "/api/energy/meters/{id}/period-samples",
                get(handlers::kpi::trend::meter_samples),
            )
            .nest_service("/energy", serve_energy);
    }

    // Middleware : bloquer les chemins des modules désactivés avant tout routage et avant fallback_service
    let mut disabled_paths = Vec::<String>::new();
    if !config.modules.editor {
        disabled_paths.push("/editor".to_string());
    }
    if !config.modules.designer {
        disabled_paths.push("/designer".to_string());
    }
    if !config.modules.schedulers {
        disabled_paths.push("/schedulers".to_string());
    }
    if !config.modules.assistant {
        disabled_paths.push("/assistant".to_string());
    }
    if !config.modules.admin {
        disabled_paths.push("/admin".to_string());
    }
    if !config.modules.acquisition {
        disabled_paths.push("/acquisition".to_string());
    }
    if !config.modules.energy_manager {
        disabled_paths.push("/energy".to_string());
    }

    let persistent_state = (ctx.clone(), auth_state.clone());
    let app = app
        .route("/api/modules", get(modules_config_handler))
        .route("/api/config/ui", get(ui_config_handler))
        .nest_service("/common", serve_common)
        .fallback_service(serve_root)
        .with_state(AppState {
            context: ctx,
            ai_state,
            ws_state,
            modules: config.modules.clone(),
            ui: config.ui.clone(),
            auth_state,
            acquisition_manager,
            historian_manager,
            historian_read_config,
            energy_alert_manager,
            trend_config_store,
        })
        .layer(axum::middleware::from_fn_with_state(
            persistent_state,
            persistent_login::renew,
        ))
        .layer(cors)
        // Une requête abandonnée (attente de verrou anormale) répond 500 au lieu de
        // couper la connexion.
        .layer(tower_http::catch_panic::CatchPanicLayer::custom(interrupted_request));

    // Envelopper l'app dans le middleware de blocage (s'exécute avant tout le reste)
    let app = if !disabled_paths.is_empty() {
        let blocked = Arc::new(disabled_paths);
        app.layer(axum::middleware::from_fn(
            move |req: axum::extract::Request, next: axum::middleware::Next| {
                let blocked = blocked.clone();
                async move {
                    let path = req.uri().path().to_string();
                    if blocked.iter().any(|p| path.starts_with(p.as_str())) {
                        return (StatusCode::NOT_FOUND, "Module désactivé").into_response();
                    }
                    next.run(req).await
                }
            },
        ))
    } else {
        app
    };

    let addr = SocketAddr::from((
        config.server.host.parse::<std::net::IpAddr>().unwrap(),
        config.server.port,
    ));
    let scheme = "https";

    println!(
        "Démarrage du serveur web sur {}://{}:{}",
        scheme, config.server.host, config.server.port
    );

    println!("Appuyez sur Ctrl+C pour arrêter");

    // Les clones du handle pilotent le même serveur : ils permettent d'observer sa
    // mise en écoute et de demander son arrêt depuis des tâches indépendantes.
    let handle = axum_server::Handle::new();
    let listening_handle = handle.clone();
    let listening_task = tokio::spawn(async move {
        // Attendre la confirmation d'ouverture du port avant de journaliser le succès.
        // Une erreur de démarrage ne doit pas produire un faux événement « en écoute ».
        if let Some(address) = listening_handle.listening().await {
            crate::journal::record(crate::journal::events::server_listening(address));
            start_runtime().await;
        }
    });
    let shutdown_handle = handle.clone();
    tokio::spawn(async move {
        // Le signal provient de Ctrl+C/SIGTERM ou du gestionnaire de service Windows.
        // À sa réception, arrêter les nouvelles connexions et laisser aux connexions
        // en cours au maximum 30 secondes pour se terminer avant de les interrompre.
        shutdown.await;
        shutdown_handle.graceful_shutdown(Some(std::time::Duration::from_secs(30)));
    });
    // Ouvrir le serveur HTTPS et attendre sa fin. ConnectInfo rend l'adresse du
    // client disponible aux handlers, notamment pour limiter les tentatives de connexion.
    let scheduler_task = tokio::spawn(scheduler_observation);
    let result = axum_server::bind_rustls(addr, tls_config)
        .handle(handle)
        .serve(app.into_make_service_with_connect_info::<SocketAddr>())
        .await;
    // Le serveur est terminé : ne pas conserver une tâche d'observation en attente,
    // notamment si l'ouverture du port a échoué avant la mise en écoute.
    listening_task.abort();
    scheduler_task.abort();
    // Distinguer l'arrêt normal d'une erreur fatale, journalisée avant la panic.
    match result {
        Ok(()) => crate::journal::record(crate::journal::events::server_stopped()),
        Err(error) => {
            crate::journal::record(crate::journal::events::server_failed("https", &error));
            panic!("Erreur du serveur HTTPS : {error}");
        }
    }
}
