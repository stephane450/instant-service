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
mod acquisition;
mod ai;
mod ast;
mod config_paths;
mod context;
mod debug_context;
mod dxf;
mod editor;
mod energy;
mod error;
mod historian;
mod journal;
mod lexer;
mod lock;
mod opcua;
mod rest;
mod rights;
mod runtime;
mod semantic;
mod startup;
mod statescheduler;
mod supervision;
mod system_configuration;
mod tests;
mod validation;
mod versioning;
mod visitors;
mod xref;

#[cfg(windows)]
mod service_windows;

// Imports pour le serveur web
use std::sync::Arc;
use crate::lock::Mutex;

// Le parser généré par LALRPOP
#[allow(clippy::all)]
mod grammar {
    include!(concat!(env!("OUT_DIR"), "/grammar.rs"));
}

use context::Context;
use std::env;

#[cfg(test)]
mod startup_tests {
    use crate::startup::run_main_if_present;
    use crate::{context::Context, validation};

    #[test]
    fn empty_project_can_deploy_its_first_global_section_without_main() {
        let mut context = Context::new();
        validation::load_code_full(&mut context, &[]).unwrap();
        run_main_if_present(&mut context).unwrap();
        assert!(context.project_errors.is_empty());

        let ast = validation::parse_code("global toto { temperature: IoFloat; }").unwrap();
        validation::preview_changes(&context, &ast).unwrap();
        validation::validate_and_load_code(&mut context, &ast).unwrap();
        run_main_if_present(&mut context).unwrap();
        assert!(context.global_section_names.contains_key("toto"));
    }

    #[test]
    fn startup_still_executes_main_when_present() {
        let mut context = Context::new();
        let ast = validation::parse_code(
            "template Probe { attribute value: int = 0; } global state { probe: Probe; } function main() { state.probe.value = 42; }",
        )
        .unwrap();
        validation::load_code_full(&mut context, &ast).unwrap();
        run_main_if_present(&mut context).unwrap();
        let probe = context.global_sections.lock().unwrap()["state.probe"].clone();
        assert!(matches!(
            probe.lock().unwrap().fields["value"],
            crate::ast::Value::Integer(42)
        ));
    }

    #[test]
    fn startup_keeps_errors_from_an_existing_main() {
        let mut context = Context::new();
        let ast = validation::parse_code("function main() { sqrt(-1); }").unwrap();
        validation::load_code_full(&mut context, &ast).unwrap();
        assert!(run_main_if_present(&mut context).is_err());
    }
}

async fn run_interval_function(
    context: Arc<Mutex<Context>>,
    function_name: &str,
) -> Result<(), String> {
    let function_name = function_name.to_string();
    tokio::task::spawn_blocking(move || {
        let mut context = context
            .lock()
            .map_err(|error| format!("Verrou du contexte empoisonné: {error}"))?;
        context
            .run_function(&function_name)
            .map(|_| ())
            .map_err(|error| error.to_string())
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod interval_tests {
    use super::run_interval_function;
    use crate::{context::Context, validation};
    use std::sync::Arc;
    use crate::lock::Mutex;

    #[tokio::test]
    async fn interval_callback_waits_for_the_context_and_executes() {
        let mut context = Context::new();
        let ast = validation::parse_code("function interval_probe() : void {}").unwrap();
        validation::load_code_full(&mut context, &ast).unwrap();
        let context = Arc::new(Mutex::new(context));
        let guard = context.lock().unwrap();
        let callback = tokio::spawn(run_interval_function(context.clone(), "interval_probe"));
        drop(guard);
        assert!(callback.await.unwrap().is_ok());
    }
}

/// Point d'entrée synchrone : sous Windows, `--service` bascule vers le mode service
/// (piloté par le Service Control Manager, voir `service_windows`) ; sinon (console,
/// Linux, macOS, ou Windows sans `--service`) on lance un runtime tokio classique avec
/// un arrêt propre sur Ctrl+C/SIGTERM.
fn main() {
    std::panic::set_hook(Box::new(|_| {
        eprintln!("[SERVICE] Une opération a été interrompue par une erreur interne.");
    }));
    let args: Vec<String> = env::args().collect();
    let is_service = args.iter().any(|a| a == "--service");

    // Ancrer le répertoire de travail sur celui de l'exécutable UNIQUEMENT en mode service :
    // un service Windows (SCM démarre avec cwd = System32), systemd ou launchd ne
    // garantissent pas un cwd cohérent avec l'emplacement de l'exe, ce dont dépend toute la
    // résolution de chemins relatifs (voir config_paths.rs). En lancement console/dev
    // (`cargo run`, exe lancé à la main), le cwd choisi par l'utilisateur (ex. racine du
    // repo) doit être respecté tel quel, sinon "project/" etc. ne s'y résolvent plus.
    if is_service {
        if let Ok(exe_path) = env::current_exe() {
            if let Some(exe_dir) = exe_path.parent() {
                let _ = env::set_current_dir(exe_dir);
            }
        }
    }

    #[cfg(windows)]
    {
        if is_service {
            if let Err(e) = service_windows::run_service() {
                eprintln!("Erreur service Windows: {:?}", e);
                std::process::exit(1);
            }
            return;
        }
    }

    let rt = tokio::runtime::Runtime::new().expect("Impossible de créer le runtime tokio");
    rt.block_on(async_main(Box::pin(rest::default_shutdown_signal())));
}

async fn open_alarm_store(ctx: &Context, reconcile: bool) {
    let path = config_paths::adapt_relative_path("project/data/alarms/occurrences.sqlite");
    let lifecycle = runtime::alarm::AlarmLifecycle::open(&path).await;
    crate::supervision::guarded("Initialisation du stockage des alarmes", || {
        ctx.alarm_catalog.lock().unwrap().install_lifecycle(lifecycle, reconcile);
    });
}

async fn flush_alarm_store(context: &Arc<Mutex<Context>>) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let writer = (|| {
        let context = crate::lock::lock_until(context, deadline)?;
        let catalog = crate::lock::lock_until(&context.alarm_catalog, deadline)?;
        Ok::<_, crate::lock::Busy>(catalog.writer())
    })();
    let Ok(writer) = writer else {
        eprintln!("Arrêt du runtime : verrou indisponible pour vider les écritures des alarmes");
        return;
    };
    if let Ok(Some(writer)) = writer {
        if tokio::time::timeout(std::time::Duration::from_secs(5), writer.flush()).await.is_err() {
            eprintln!("Arrêt du runtime avant la fin des écritures SQLite des alarmes");
        }
    }
}

async fn async_main(shutdown: rest::ShutdownFuture) {
    if let Err(error) = journal::initialize() {
        eprintln!("[ERREUR] Initialisation du journal impossible : {}", error);
        std::process::exit(1);
    }
    journal::record(journal::events::server_starting());
    let server_config = rest::load_server_config();
    let execution_timeout =
        std::time::Duration::from_secs(server_config.server.execution_timeout_secs.get().into());
    // Récupérer le fichier depuis les arguments
    let args: Vec<String> = env::args().collect();

    // Vérifier si l'option --debug-ast est présente
    let debug_ast = args.contains(&"--debug-ast".to_string());

    // Vérifier si l'option --server-only est présente
    let server_only = args.contains(&"--server-only".to_string());

    // Mode serveur uniquement
    if server_only {
        eprintln!("{}", "=".repeat(50));
        println!("Démarrage du serveur web...\n");
        let mut ctx = Context::with_source(String::new());
        ctx.execution_timeout = execution_timeout;
        open_alarm_store(&ctx, false).await;
        let ctx_arc = Arc::new(Mutex::new(ctx));
        rest::start_web_server_with_runtime(server_config, ctx_arc.clone(), shutdown, || async {})
            .await;
        flush_alarm_store(&ctx_arc).await;
        return;
    }

    // Chercher le nom du fichier (tout argument qui n'est pas une option et n'est pas le nom du programme)
    let filename = args
        .iter()
        .find(|arg| !arg.starts_with("--") && *arg != &args[0])
        .cloned()
        .unwrap_or_else(|| {
            // Si aucun fichier n'est spécifié, utiliser project/context.is par défaut
            config_paths::adapt_relative_path_str("project/context.is")
        });

    println!("Fichier source: {}", filename);
    if debug_ast {
        println!("Mode: DEBUG AST");
    }
    println!("Exécution:\n");

    let mut ctx = Context::new();
    ctx.execution_timeout = execution_timeout;
    let mut has_errors = false;

    // Charger l'ensemble des fichiers du projet (project/code/, filename, project/global/*.is)
    // L'AST complet est assemblé avant d'être validé sémantiquement et chargé
    let load_result = crate::supervision::guarded("Chargement du projet IS", || {
        startup::load_project_context(&mut ctx, &filename)
    });
    let combined_ast = match load_result {
        Some(Ok(ast)) => ast,
        Some(Err(errs)) => {
            has_errors = true;
            eprintln!("{}", "=".repeat(50));
            eprintln!("ERREURS LORS DU CHARGEMENT DU PROJET:");
            eprintln!("{}", "=".repeat(50));
            for e in &errs {
                eprintln!("  {}", e);
            }
            Vec::new()
        }
        None => {
            has_errors = true;
            ctx = Context::new();
            ctx.execution_timeout = execution_timeout;
            ctx.project_errors.push("Chargement du projet IS interrompu".into());
            Vec::new()
        }
    };

    // Ouvre SQLite avant que main puisse modifier les conditions d’alarme.
    open_alarm_store(&ctx, !has_errors).await;

    // Afficher l'AST en mode debug
    if debug_ast && !combined_ast.is_empty() {
        visitors::debug_visitor::print_ast(&combined_ast);
        println!();
    }

    // Un projet neuf ou purement déclaratif n'a pas nécessairement de main().
    if !has_errors {
        if let Err(e) = startup::run_main_if_present(&mut ctx) {
            has_errors = true;
            ctx.project_errors
                .push(format!("Erreur d'exécution: {}", e));
            eprintln!("{}", "=".repeat(50));
            eprintln!("ERREUR D'EXÉCUTION:");
            eprintln!("{}", "=".repeat(50));
            eprintln!("  Erreur d'exécution: {}", e);
        }
    }

    // Démarrage du serveur web en arrière-plan
    eprintln!("{}", "=".repeat(50));
    if has_errors {
        eprintln!("Des erreurs ont été rencontrées lors du chargement/exécution.");
        eprintln!("    Le serveur web sera démarré avec le contexte actuel.");
        eprintln!("{}", "=".repeat(50));
    }
    println!("Démarrage du serveur web...\n");

    let ctx_arc = Arc::new(Mutex::new(ctx));

    // Préparer les intervalles avant de publier le contexte aux tâches de fond.
    let intervals = ctx_arc.lock().unwrap().intervals.lock().unwrap().clone();
    let runtime_context = ctx_arc.clone();
    rest::start_web_server_with_runtime(server_config, ctx_arc.clone(), shutdown, move || async move {
        start_project_runtime(runtime_context, intervals).await;
    })
    .await;
    flush_alarm_store(&ctx_arc).await;
}

async fn start_project_runtime(ctx: Arc<Mutex<Context>>, intervals: Vec<(String, u64)>) {
    for (function_name, interval_ms) in intervals {
        let context = ctx.clone();
        let name = function_name.clone();
        tokio::spawn(async move {
            let mut interval =
                tokio::time::interval(tokio::time::Duration::from_millis(interval_ms));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            interval.tick().await;
            loop {
                interval.tick().await;
                if let Err(error) = run_interval_function(context.clone(), &name).await {
                    eprintln!("Erreur dans l’intervalle '{name}': {error}");
                }
            }
        });
        println!("[OK] Intervalle démarré: {function_name} toutes les {interval_ms} ms");
    }

    let config_path = config_paths::find_config_file_str("opcua_server_config.json");
    let config = opcua::OpcuaServerConfig::load_or_default(&config_path);
    if config.enabled {
        match opcua::server::start_opcua_server(config, ctx).await {
            Ok(_) => println!("[OK] Serveur OPC UA démarré"),
            Err(error) => eprintln!("[ERREUR] Erreur serveur OPC UA: {error}"),
        }
    }
}
