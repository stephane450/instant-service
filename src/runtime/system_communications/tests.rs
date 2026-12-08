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
use super::*;
use crate::acquisition::{manager::AcquisitionManager, registry::DriverRegistry};
use crate::acquisition::{model::ConnectionConfig, runtime::RuntimeReporter};
use crate::ast::Value;
use crate::context::Context;
use crate::rest::websocket::observer::ContextObserver;
use std::sync::Arc;
use crate::lock::Mutex;
fn config() -> ConnectionConfig {
    ConnectionConfig {
        id: "plc".into(),
        name: "Automate".into(),
        protocol: "modbus_tcp".into(),
        enabled: false,
        config: serde_json::json!({"password": "never-expose"}),
    }
}
fn context() -> (Context, RuntimeReporter) {
    let mut ctx = Context::new();
    let reporter = RuntimeReporter::for_connection("plc", &[], true);
    upsert(&mut ctx, &config(), &reporter);
    (ctx, reporter)
}
fn read(ctx: &Context, path: &str) -> serde_json::Value {
    ctx.value_to_json_ws(&ctx.get_value_by_path(path).unwrap())
}
#[test]
fn system_communications_are_typed_bindable_and_visible_without_section_prefix() {
    let (mut ctx, _) = context();
    assert_eq!(read(&ctx, "communications.plc.name"), "Automate");
    assert_eq!(read(&ctx, "system.communications.plc.state"), "idle");
    assert!(ctx
        .bindable_variables()
        .iter()
        .any(|v| v.path == "communications.plc.state" && v.field_type == "string"));
    assert!(ctx
        .variable_values()
        .iter()
        .any(|v| v.path == "communications.plc.enabled" && v.value == false));
    assert!(ctx
        .get_value_by_path("communications.plc.password")
        .is_none());
    let source = "function read(): string { return communications.plc.state; }";
    ctx.source_code = source.into();
    let ast = crate::validation::parse_code(source).unwrap();
    crate::validation::load_code_full(&mut ctx, &ast).unwrap();
    assert!(matches!(ctx.run_function("read").unwrap(), Value::String(v) if v == "idle"));
    let ctx = Arc::new(Mutex::new(ctx));
    let result = crate::debug_context::browse(
        &ctx,
        crate::debug_context::BrowseQuery {
            path: Some(r#"["communications","plc"]"#.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(result.nodes.iter().any(|node| node.name == "state"));
}
#[test]
fn system_communications_reject_dsl_and_external_writes_including_aliases() {
    let (mut ctx, _) = context();
    for source in [
        "function write() { communications.plc.state = \"bad\"; }",
        "function write() { var alias = communications.plc; alias.enabled = true; }",
        "global system { replacement: Communication; }",
        "global user { communications: Communication; }",
        "template Communication { attribute value: int; }",
        "function write() { var fake = new Communication {}; }",
    ] {
        let ast = crate::validation::parse_code(source).unwrap();
        assert!(
            crate::validation::validate_code(&ctx, &ast).is_err(),
            "{source}"
        );
    }
    ctx.vars.insert(
        "alias".into(),
        ctx.get_value_by_path("communications.plc").unwrap(),
    );
    for path in [
        "communications",
        "communications.plc",
        "communications.plc.state",
        "system.communications.plc.state",
        "alias.enabled",
    ] {
        assert!(
            ctx.set_variable_value(path, serde_json::json!(true))
                .is_err(),
            "{path}"
        );
        assert!(
            ctx.set_runtime_value_by_path(path, Value::Boolean(true))
                .is_err(),
            "{path}"
        );
    }
    let statement = crate::ast::Statement::FieldAssign(
        Box::new(crate::ast::Expr::FieldAccess(
            Box::new(crate::ast::Expr::Identifier("communications".into())),
            "plc".into(),
        )),
        "state".into(),
        crate::ast::Expr::String("bad".into()),
        0,
    );
    assert!(crate::runtime::evaluator::execute_function_body(&[statement], &mut ctx).is_err());
    assert!(ctx.delete_global_section("system").is_err());
    assert!(ctx
        .preview_section_with_changes("system", &[], &[], &[])
        .is_err());
    assert_eq!(read(&ctx, "communications.plc.state"), "idle");
}
#[test]
fn system_communications_publish_transport_changes_and_point_errors() {
    let mut ctx = Context::new();
    let observer = ContextObserver::new(100);
    let mut events = observer.subscribe();
    ctx.set_websocket_observer(observer);
    let mapping = serde_json::from_value(serde_json::json!({"id":"temp", "connection_id":"plc", "address":"HR0", "context_path":"sensor.temperature", "direction":"read"})).unwrap();
    let reporter = RuntimeReporter::for_connection("plc", &[mapping], true);
    upsert(&mut ctx, &config(), &reporter);
    while events.try_recv().is_ok() {}
    reporter.connection("connection", None);
    reporter.record("temp", "resolution", Some("missing point".into()));
    reporter.record("temp", "read", None);
    reporter.diagnostic(Some("PARTIAL"));
    assert_eq!(read(&ctx, "communications.plc.state"), "connected");
    assert_eq!(read(&ctx, "communications.plc.error_count"), 1);
    assert_eq!(read(&ctx, "communications.plc.point_count"), 1);
    assert_ne!(read(&ctx, "communications.plc.last_success"), "");
    let mut paths = Vec::new();
    while let Ok(batch) = events.try_recv() {
        paths.extend(batch.into_iter().map(|e| e.path));
    }
    assert!(paths.contains(&"communications.plc.state".into()));
    assert!(paths.contains(&"communications.plc.error_count".into()));
    reporter.stop();
    assert_eq!(read(&ctx, "communications.plc.state"), "stopped");
    assert_eq!(read(&ctx, "communications.plc.error_count"), 0);
}
#[test]
fn system_communications_survive_restart_and_detach_old_runs() {
    let (ctx, old) = context();
    let reference = ctx.get_value_by_path("communications.plc").unwrap();
    let mut restarted = Context::new();
    preserve(&ctx, &mut restarted);
    old.connection("connection", None);
    assert_eq!(read(&restarted, "communications.plc.state"), "connected");
    old.detach_projection();
    let fresh = RuntimeReporter::for_connection("plc", &[], false);
    let mut renamed = config();
    renamed.name = "Renamed".into();
    upsert(&mut restarted, &renamed, &fresh);
    old.stop();
    assert_eq!(read(&restarted, "communications.plc.name"), "Renamed");
    assert_eq!(read(&restarted, "communications.plc.state"), "stopped");
    let Value::Template(before) = reference else {
        panic!()
    };
    let Value::Template(after) = restarted.get_value_by_path("communications.plc").unwrap() else {
        panic!()
    };
    assert!(Arc::ptr_eq(&before, &after));
}
#[test]
fn system_communications_manager_creates_updates_and_removes_disabled_connections() {
    let ctx = Arc::new(Mutex::new(Context::new()));
    let manager = AcquisitionManager::new(DriverRegistry::new(), ctx.clone());
    manager.start_connection(config(), vec![]);
    assert_eq!(
        read(&ctx.lock().unwrap(), "communications.plc.state"),
        "stopped"
    );
    let mut renamed = config();
    renamed.name = "New name".into();
    manager.start_connection(renamed, vec![]);
    assert_eq!(
        read(&ctx.lock().unwrap(), "communications.plc.name"),
        "New name"
    );
    manager.remove_connection("plc");
    assert!(ctx
        .lock()
        .unwrap()
        .get_value_by_path("communications.plc")
        .is_none());
    assert!(manager.connection_status().is_empty());
}
#[test]
fn system_communications_reject_invalid_connection_keys_without_aliases() {
    use crate::acquisition::model::validate_connection_id;

    let mut ctx = Context::new();
    for id in ["plc", "plcA", "plc_a", "_plc"] {
        assert!(validate_connection_id(id).is_ok(), "{id}");
    }
    for id in ["plc-a", "if", "true", "1plc", "", "a.b", "_connection_6966", " plc", "café"] {
        assert!(validate_connection_id(id).is_err(), "{id}");
        let mut connection = config();
        connection.id = id.into();
        let reporter = RuntimeReporter::for_connection(id, &[], true);
        upsert(&mut ctx, &connection, &reporter);
    }
    let Value::Template(root) = ctx.get_value_by_path("communications").unwrap() else {
        panic!("Instance communications attendue");
    };
    assert!(root.lock().unwrap().fields.is_empty());
}

#[test]
fn system_communications_reject_invalid_enabled_connections_before_start() {
    let context = Arc::new(Mutex::new(Context::new()));
    let manager = AcquisitionManager::new(DriverRegistry::new(), context.clone());
    let mut invalid = config();
    invalid.id = "plc-a".into();
    invalid.enabled = true;
    manager.start_connection(invalid, vec![]);

    let statuses = manager.connection_status();
    assert_eq!(statuses.len(), 1);
    assert_eq!(statuses[0].state, "error");
    assert!(statuses[0].errors["connection"].contains("Identifiant de connexion invalide"));
    let root = context.lock().unwrap().get_value_by_path("communications").unwrap();
    let Value::Template(root) = root else {
        panic!("Instance communications attendue");
    };
    assert!(root.lock().unwrap().fields.is_empty());
}

#[test]
fn system_communications_monaco_metadata_matches_shared_contract() {
    let fixture: serde_json::Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/system-communications.json"
    ))
    .unwrap();
    let mut ctx = Context::new();
    for config in fixture["connections"].as_array().unwrap() {
        let config: ConnectionConfig = serde_json::from_value(config.clone()).unwrap();
        let reporter = RuntimeReporter::for_connection(&config.id, &[], false);
        upsert(&mut ctx, &config, &reporter);
    }
    let mut metadata = ctx.editor_metadata();
    metadata
        .templates
        .retain(|template| is_managed_type(&template.name));
    metadata.templates.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(
        serde_json::to_value(metadata.templates).unwrap(),
        fixture["metadata"]["templates"]
    );
    assert_eq!(
        serde_json::to_value(ctx.snapshot().global_instances).unwrap(),
        fixture["snapshot"]["global_instances"]
    );
    let schema: Vec<_> = ctx.templates[ROOT_TYPE]
        .fields
        .iter()
        .map(|field| field.name.clone())
        .collect();
    remove(&mut ctx, "ua");
    assert!(!ctx.templates[ROOT_TYPE]
        .fields
        .iter()
        .any(|field| field.name == "ua"));
    assert_eq!(schema.len(), 3);
}

#[test]
fn system_communications_context_explorer_inspects_live_values_and_diagnostics() {
    use crate::debug_context::{browse, BrowseQuery};
    let (ctx, reporter) = context();
    let ctx = Arc::new(Mutex::new(ctx));
    let root = browse(&ctx, BrowseQuery::default()).unwrap();
    assert!(root
        .nodes
        .iter()
        .any(|node| node.name == "system" && node.expandable));
    let section = browse(
        &ctx,
        BrowseQuery {
            path: Some(r#"["system"]"#.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(section
        .nodes
        .iter()
        .any(|node| node.name == "communications" && node.expandable));
    let communications = browse(
        &ctx,
        BrowseQuery {
            path: Some(r#"["communications"]"#.into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(communications
        .nodes
        .iter()
        .any(|node| node.name == "plc" && node.field_type == COMMUNICATION_TYPE));
    let inspect = || {
        browse(
            &ctx,
            BrowseQuery {
                path: Some(r#"["communications","plc"]"#.into()),
                value_selection: Some(r#"[[["system","communications","plc"],true]]"#.into()),
                ..Default::default()
            },
        )
        .unwrap()
    };
    let initial = inspect();
    assert_eq!(initial.path, vec!["system", "communications", "plc"]);
    assert_eq!(initial.nodes.len(), 10);
    assert!(initial
        .nodes
        .iter()
        .all(|node| node.value.is_some() && node.error.is_none()));
    assert_eq!(
        initial
            .nodes
            .iter()
            .find(|node| node.name == "state")
            .unwrap()
            .value,
        Some(serde_json::json!("idle"))
    );
    reporter.connection("connection", Some("Socket closed".into()));
    reporter.diagnostic(Some("OFFLINE"));
    let failed = inspect();
    for (name, value) in [
        ("state", "error"),
        ("errors", "Socket closed"),
        ("diagnostic_code", "OFFLINE"),
    ] {
        let node = failed.nodes.iter().find(|node| node.name == name).unwrap();
        assert_eq!(node.value, Some(serde_json::json!(value)));
        assert_eq!(node.field_type, "String");
    }
    reporter.connection("connection", None);
    reporter.diagnostic(None);
    assert_eq!(
        inspect()
            .nodes
            .iter()
            .find(|node| node.name == "state")
            .unwrap()
            .value,
        Some(serde_json::json!("connected"))
    );
    reporter.stop();
    let stopped = inspect();
    assert_eq!(
        stopped
            .nodes
            .iter()
            .find(|node| node.name == "state")
            .unwrap()
            .value,
        Some(serde_json::json!("stopped"))
    );
    assert_eq!(
        stopped
            .nodes
            .iter()
            .find(|node| node.name == "errors")
            .unwrap()
            .value,
        Some(serde_json::json!(""))
    );
}
