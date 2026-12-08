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
//! Loopback against the integrated server's actual Context getter/setter callbacks.
use super::*;
use crate::acquisition::{
    driver::DriverFactory,
    drivers::opcua::OpcuaDriverFactory,
    manager::{pull_from_context, push_to_context, MappingRuntimeState},
    model::*,
};

fn context() -> Arc<Mutex<Context>> {
    let code = "global loopback { source: IoFloat; target: IoFloat; command: IoFloat; acquired: IoFloat; duplex: IoFloat; scaled: IoFloat; }";
    let mut ctx = Context::with_source(code.into());
    let ast = crate::validation::parse_code(code).unwrap();
    crate::validation::load_code_full(&mut ctx, &ast).unwrap();
    Arc::new(Mutex::new(ctx))
}

#[test]
fn nested_io_is_exposed_as_typed_data() {
    let code = "template Sensor { attribute published temperature: IoFloat; attribute hidden: IoFloat; attribute private_value: int = 123; attribute published name: string = \"bat\"; } global app_state { bt1: Sensor; bt2: Sensor; }";
    let mut ctx = Context::with_source(code.into());
    let ast = crate::validation::parse_code(code).unwrap();
    crate::validation::load_code_full(&mut ctx, &ast).unwrap();
    let ctx = Arc::new(Mutex::new(ctx));
    let pki = tempfile::tempdir().unwrap();
    let (server, ns) = make_server(0, pki.path(), &ctx, "None");
    let space = server.read().address_space();
    let space = space.read();
    let section = NodeId::new(ns, "Section_app_state");
    let objects = space
        .find_hierarchical_references(&NodeId::objects_folder_id())
        .unwrap();
    assert!(objects.contains(&section));
    let instances = space.find_hierarchical_references(&section).unwrap();
    for name in ["bt1", "bt2"] {
        let instance = NodeId::new(ns, format!("app_state_{name}"));
        assert!(instances.contains(&instance));
        assert!(
            !objects.contains(&instance),
            "instance must be under its section"
        );
        let children = space.find_hierarchical_references(&instance).unwrap();
        let temperature = NodeId::new(ns, format!("app_state_{name}_temperature"));
        let data = NodeId::new(ns, format!("app_state_{name}_temperature_data"));
        assert!(children.contains(&temperature));
        assert!(!children.contains(&NodeId::new(ns, format!("app_state_{name}_hidden"))));
        assert!(space.find_variable(NodeId::new(ns, format!("app_state_{name}_hidden_data"))).is_none());
        assert!(children.contains(&NodeId::new(ns, format!("app_state_{name}_name"))));
        assert!(!children.contains(&NodeId::new(ns, format!("app_state_{name}_private_value"))));
        assert!(
            !children.contains(&data),
            "data must be under its IO wrapper folder"
        );
        assert!(space
            .find_hierarchical_references(&temperature)
            .unwrap()
            .contains(&data));
    }
    assert!(space
        .find_variable(NodeId::new(ns, "app_state_bt1_temperature"))
        .is_none());
    for (name, expected) in [
        ("quality", Variant::Int32(0)),
        ("emission_time", Variant::Int64(0)),
        ("reception_time", Variant::Int64(0)),
    ] {
        let id = NodeId::new(ns, format!("app_state_bt1_temperature_{name}"));
        assert_eq!(space.get_variable_value(id).unwrap().value, Some(expected));
    }
    let id = NodeId::new(ns, "app_state_bt1_temperature_data");
    assert_eq!(
        space.get_variable_value(id).unwrap().value,
        Some(Variant::Double(0.0))
    );
    let (sections, templates) = {
        let context = ctx.lock().unwrap();
        (context.global_sections.clone(), context.templates.clone())
    };
    let sections = sections.lock().unwrap();
    let mut instance = sections["app_state.bt1"].lock().unwrap();
    write_field_path(&mut instance, "temperature.data", &Variant::Double(23.5), &templates, std::time::Instant::now()).unwrap();
    assert_eq!(
        write_field_path(&mut instance, "temperature.quality", &Variant::Int32(1), &templates, std::time::Instant::now()),
        Err(StatusCode::BadNotWritable)
    );
    assert_eq!(
        read_field_path(&instance, "temperature.data"),
        Some(Variant::Double(23.5))
    );
}
fn mapping(path: &str, address: String, direction: MappingDirection) -> MappingEntry {
    MappingEntry {
        id: path.into(),
        connection_id: "loopback".into(),
        address,
        context_path: format!("loopback.{path}"),
        direction,
        io_type: Some(IoType::Float),
        scaling: None,
        deadband: 0.0,
        description: None,
    }
}
fn put(ctx: &Arc<Mutex<Context>>, name: &str, value: f64) {
    push_to_context(
        ctx,
        &mapping(name, String::new(), MappingDirection::Read),
        &mut MappingRuntimeState::default(),
        FieldValue::Float(value),
    );
}
fn get(ctx: &Arc<Mutex<Context>>, name: &str) -> Option<FieldValue> {
    pull_from_context(
        ctx,
        &mapping(name, String::new(), MappingDirection::Read),
        &mut MappingRuntimeState::default(),
    )
}
async fn wait_for(ctx: &Arc<Mutex<Context>>, name: &str, value: f64) {
    let mut state = MappingRuntimeState::default();
    let point = mapping(name, String::new(), MappingDirection::Read);
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            if pull_from_context(ctx, &point, &mut state) == Some(FieldValue::Float(value)) {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(30)).await;
        }
    })
    .await
    .unwrap_or_else(|_| panic!("timeout {name}: attendu {value}, reçu {:?}", get(ctx, name)));
}
struct Fixture {
    server: Arc<OpcuaRwLock<Server>>,
    thread: Option<std::thread::JoinHandle<()>>,
    stop: tokio::sync::watch::Sender<bool>,
    _pki: tempfile::TempDir,
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
        self.server.write().abort();
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn integrated_server_acquisition_read_write_and_shutdown() {
    loopback("None").await;
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn integrated_server_acquisition_encrypted() {
    loopback("SignAndEncrypt").await;
}

#[test]
fn integrated_server_acquisition_restores_certificate_from_existing_key() {
    use ::opcua::crypto::{CertificateStore, X509Data};

    let pki = tempfile::tempdir().unwrap();
    let cert_path = pki.path().join("own/cert.der");
    let key_path = pki.path().join("private/private.pem");
    let args = X509Data::sample_cert();
    CertificateStore::create_certificate_and_key(&args, false, &cert_path, &key_path).unwrap();
    let key = std::fs::read(&key_path).unwrap();
    std::fs::remove_file(&cert_path).unwrap();

    let (_, certificate, private_key) = CertificateStore::new_with_x509_data(
        pki.path(),
        false,
        Some(std::path::Path::new("own/cert.der")),
        Some(std::path::Path::new("private/private.pem")),
        Some(args),
    );
    assert!(certificate.is_some() && private_key.is_some());
    assert_eq!(std::fs::read(key_path).unwrap(), key);
    assert!(CertificateStore::read_cert(&cert_path).is_ok());
}

#[test]
fn integrated_server_acquisition_rejects_missing_server_certificate() {
    use ::opcua::client::prelude::{ClientBuilder, IdentityToken};
    use ::opcua::types::EndpointDescription;

    let pki = tempfile::tempdir().unwrap();
    let mut client = ClientBuilder::new()
        .application_name("certificate regression")
        .application_uri("urn:instantservice:test:certificate")
        .pki_dir(pki.path())
        .client()
        .unwrap();
    let endpoint: EndpointDescription = (
        "opc.tcp://127.0.0.1:4840",
        "Basic256Sha256",
        MessageSecurityMode::SignAndEncrypt,
        UserTokenPolicy::anonymous(),
    )
        .into();
    let session = client
        .new_session_from_info((endpoint, IdentityToken::Anonymous))
        .unwrap();
    assert_eq!(
        session.write().connect_and_activate_detailed(),
        Err((
            "GetEndpoints / certificat serveur OPC UA",
            StatusCode::BadCertificateInvalid,
        )),
    );
}

#[test]
fn discovery_disconnect_preserves_another_clients_session() {
    use ::opcua::client::prelude::{
        AttributeService, ClientBuilder, DataChangeCallback, IdentityToken, MonitoredItemService,
        SubscriptionService,
    };
    let pki = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let endpoint = format!("opc.tcp://127.0.0.1:{port}");
    let ctx = context();
    let (server, ns) = make_server(port, pki.path(), &ctx, "None");
    drop(listener);
    let running = server.clone();
    let thread = std::thread::spawn(move || Server::run_server(running));
    let (stop, _) = tokio::sync::watch::channel(false);
    let _fixture = Fixture {
        server,
        thread: Some(thread),
        stop,
        _pki: pki,
    };
    let mut client = ClientBuilder::new()
        .application_name("session regression")
        .application_uri("urn:instantservice:test:sessions")
        .pki_dir(_fixture._pki.path().join("regression-client"))
        .create_sample_keypair(true)
        .trust_server_certs(true)
        .client()
        .unwrap();
    let mut connected = None;
    for _ in 0..50 {
        match client.connect_to_endpoint(
            (
                endpoint.as_str(),
                "None",
                MessageSecurityMode::None,
                UserTokenPolicy::anonymous(),
            ),
            IdentityToken::Anonymous,
        ) {
            Ok(session) => {
                connected = Some(session);
                break;
            }
            Err(_) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    let session = connected.expect("server did not start");
    let runner = ::opcua::client::prelude::Session::run_async(session.clone());
    let reads = [ReadValueId::from(NodeId::new(ns, "loopback_source_data"))];
    let (notifications, received) = std::sync::mpsc::channel();
    let subscription = session
        .read()
        .create_subscription(
            50.0,
            100,
            10,
            0,
            0,
            true,
            DataChangeCallback::new(move |items| {
                for item in items {
                    let _ = notifications.send(item.last_value().clone());
                }
            }),
        )
        .unwrap();
    session
        .read()
        .create_monitored_items(
            subscription,
            TimestampsToReturn::Both,
            &[NodeId::new(ns, "loopback_source_data").into()],
        )
        .unwrap();
    let initial = received
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("subscription remained waiting for initial data");
    assert_eq!(initial.value, Some(Variant::Double(0.0)));
    assert!(initial
        .status
        .map(|status| status.is_good())
        .unwrap_or(true));
    session
        .read()
        .read(&reads, TimestampsToReturn::Both, 0.0)
        .unwrap();
    for _ in 0..3 {
        client
            .get_server_endpoints_from_url(endpoint.as_str())
            .unwrap();
        let other = client
            .connect_to_endpoint(
                (
                    endpoint.as_str(),
                    "None",
                    MessageSecurityMode::None,
                    UserTokenPolicy::anonymous(),
                ),
                IdentityToken::Anonymous,
            )
            .unwrap();
        // A second active transport must not consume the first client's notifications.
        put(&ctx, "source", 23.5);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        loop {
            let value = received
                .recv_timeout(deadline.saturating_duration_since(std::time::Instant::now()))
                .expect("subscription did not receive typed data on its own connection");
            if value.value == Some(Variant::Double(23.5)) {
                assert!(value.status.map(|status| status.is_good()).unwrap_or(true));
                break;
            }
        }
        other.read().disconnect();
        // Give the server time to finish the temporary discovery transport.
        std::thread::sleep(std::time::Duration::from_millis(150));
        assert_eq!(
            session
                .read()
                .read(&reads, TimestampsToReturn::Both, 0.0)
                .unwrap()[0]
                .value,
            Some(Variant::Double(23.5))
        );
        put(&ctx, "source", 0.0);
    }
    drop(runner);
    session.read().disconnect();
}

fn make_server(
    port: u16,
    pki: &std::path::Path,
    ctx: &Arc<Mutex<Context>>,
    mode: &str,
) -> (Arc<OpcuaRwLock<Server>>, u16) {
    // The SDK's sample certificate includes the machine hostname, but not
    // loopback. Issue a test certificate matching this fixture's endpoint.
    let mut cert = ::opcua::crypto::X509Data::sample_cert();
    cert.alt_host_names = vec![
        "urn:instantservice:test:server".into(),
        "127.0.0.1".into(),
        "localhost".into(),
    ];
    let (_, certificate, key) = ::opcua::crypto::CertificateStore::new_with_x509_data(
        &pki.join("server"),
        false,
        None,
        None,
        Some(cert),
    );
    assert!(certificate.is_some() && key.is_some());
    let server = ServerBuilder::new()
        .application_name("InstantService loopback test")
        .application_uri("urn:instantservice:test:server")
        .host_and_port("127.0.0.1", port)
        .discovery_urls(vec![format!("opc.tcp://127.0.0.1:{port}")])
        .discovery_server_url(None)
        .create_sample_keypair(true)
        .trust_client_certs()
        .pki_dir(pki.join("server"))
        .endpoints(vec![(
            "test",
            build_endpoint_for_security(
                mode,
                if mode == "None" {
                    "None"
                } else {
                    "Basic256Sha256"
                },
                "/",
                &[ANONYMOUS_USER_TOKEN_ID.into()],
            ),
        )])
        .server()
        .unwrap();
    let address_space = server.address_space();
    let ns = address_space
        .write()
        .register_namespace("urn:instantservice:loopback")
        .unwrap();
    initial_build(&address_space, ns, ctx, std::time::Duration::from_secs(10));
    (Arc::new(OpcuaRwLock::new(server)), ns)
}
async fn loopback(mode: &str) {
    let pki = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let endpoint = format!("opc.tcp://127.0.0.1:{port}");
    let server_context = context();
    let client_context = context();
    put(&server_context, "source", 12.5);
    put(&server_context, "duplex", 7.0);
    put(&client_context, "command", 42.0);
    let (server, ns) = make_server(port, pki.path(), &server_context, mode);
    drop(listener);
    let running = server.clone();
    let thread = std::thread::spawn(move || Server::run_server(running));
    let (stop, rx) = tokio::sync::watch::channel(false);
    let mut fixture = Fixture {
        server,
        thread: Some(thread),
        stop,
        _pki: pki,
    };
    let mut driver = OpcuaDriverFactory.build(serde_json::json!({"endpoint":endpoint,"poll_ms":50,"reconnect_ms":100,"security_mode":mode,"trust_server_certs":true,"pki_dir":fixture._pki.path().join("client")})).unwrap();
    let mut read = mapping(
        "acquired",
        format!("ns={ns};s=loopback_source_data"),
        MappingDirection::Read,
    );
    read.deadband = 1.0;
    let observer = crate::rest::websocket::observer::ContextObserver::new(256);
    let mut changes = observer.subscribe();
    client_context.lock().unwrap().set_websocket_observer(observer);
    let write = mapping(
        "command",
        format!("ns={ns};s=loopback_target_data"),
        MappingDirection::Write,
    );
    let missing = mapping(
        "missing",
        format!("ns={ns};s=does_not_exist"),
        MappingDirection::Read,
    );
    let ctx = client_context.clone();
    let duplex = mapping(
        "duplex",
        format!("ns={ns};s=loopback_duplex_data"),
        MappingDirection::Bidirectional,
    );
    let mut scaled = mapping(
        "scaled",
        format!("ns={ns};s=loopback_source_data"),
        MappingDirection::Read,
    );
    scaled.scaling = Some(ScalingConfig {
        enabled: true,
        raw_min: 0.0,
        raw_max: 100.0,
        eng_min: 0.0,
        eng_max: 10.0,
        clamp: false,
    });
    let runtime = crate::acquisition::runtime::RuntimeReporter::new(
        &[
            read.clone(),
            write.clone(),
            missing.clone(),
            duplex.clone(),
            scaled.clone(),
        ],
        true,
    );
    driver.set_runtime_reporter(runtime.clone());
    let task = tokio::spawn(async move {
        driver
            .run(vec![read, write, missing, duplex, scaled], ctx, rx)
            .await
    });
    wait_for(&client_context, "acquired", 12.5).await;
    wait_for(&server_context, "target", 42.0).await;
    wait_for(&client_context, "scaled", 1.25).await;
    wait_for(&client_context, "duplex", 7.0).await;
    while changes.try_recv().is_ok() {}
    crate::acquisition::manager::mark_bad_quality(
        &client_context,
        &mapping("acquired", String::new(), MappingDirection::Read),
    );
    put(&server_context, "source", 12.75);
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        let mut quality_restored = false;
        let mut timestamps = [0; 2];
        while !quality_restored || timestamps.iter().any(|count| *count < 3) {
            for change in changes.recv().await.unwrap() {
                match change.path.as_str() {
                    "loopback.acquired.data" => panic!("Deadband allowed a data change"),
                    "loopback.acquired.emission_time" => timestamps[0] += 1,
                    "loopback.acquired.reception_time" => timestamps[1] += 1,
                    "loopback.acquired.quality" => {
                        quality_restored |= change.value == crate::runtime::builtin_measurements::QUALITY_GOOD;
                    }
                    _ => {}
                }
            }
        }
    }).await.expect("Missing metadata notifications for a stable measurement");
    assert_eq!(get(&client_context, "acquired"), Some(FieldValue::Float(12.5)));
    let statuses = runtime.snapshot();
    assert_eq!(
        statuses
            .iter()
            .find(|status| status.id == "acquired")
            .unwrap()
            .state,
        "ok"
    );
    assert_eq!(
        statuses
            .iter()
            .find(|status| status.id == "missing")
            .unwrap()
            .state,
        "error"
    );
    // L'assistant utilise une session éphémère : sa fermeture ne doit pas
    // interrompre la session du driver déjà en acquisition.
    let assistant = OpcuaDriverFactory
        .build_assistance(serde_json::json!({
            "endpoint":endpoint, "security_mode":mode, "trust_server_certs":true,
            "pki_dir":fixture._pki.path().join("client")
        }))
        .unwrap();
    let candidates = assistant
        .prepare(
            crate::acquisition::assistance::AssistanceRequest {
                capability: "browse".into(),
                reference: None,
                parameters: serde_json::json!({"parent":format!("ns={ns};s=loopback_source")}),
            },
            fixture.stop.subscribe(),
        )
        .await
        .unwrap();
    assert!(candidates
        .candidates
        .iter()
        .any(|c| c.address.as_deref() == Some(format!("ns={ns};s=loopback_source_data").as_str())));
    let preview = assistant
        .prepare(
            crate::acquisition::assistance::AssistanceRequest {
                capability: "preview".into(),
                reference: None,
                parameters: serde_json::json!({"addresses": [format!("ns={ns};s=loopback_source_data")]}),
            },
            fixture.stop.subscribe(),
        )
        .await
        .unwrap();
    assert_eq!(preview.previews.len(), 1);
    assert_eq!(preview.previews[0].value, Some(serde_json::json!(12.75)));
    assert!(preview.previews[0].error.is_none());
    put(&client_context, "duplex", 9.0);
    wait_for(&server_context, "duplex", 9.0).await;
    put(&server_context, "duplex", 11.0);
    wait_for(&client_context, "duplex", 11.0).await;
    put(&server_context, "source", 23.5);
    put(&client_context, "command", 17.0);
    wait_for(&client_context, "acquired", 23.5).await;
    wait_for(&server_context, "target", 17.0).await;
    // Restart only the server: the same driver task must recover its session.
    fixture.server.write().abort();
    fixture.thread.take().unwrap().join().unwrap();
    put(&server_context, "source", 31.0);
    let (server, restarted_ns) = make_server(port, fixture._pki.path(), &server_context, mode);
    assert_eq!(ns, restarted_ns);
    let running = server.clone();
    fixture.server = server;
    fixture.thread = Some(std::thread::spawn(move || Server::run_server(running)));
    wait_for(&client_context, "acquired", 31.0).await;
    let recovered = runtime
        .snapshot()
        .into_iter()
        .find(|status| status.id == "acquired")
        .unwrap();
    assert_eq!(recovered.state, "ok");
    assert!(recovered.errors.is_empty());
    fixture.stop.send(true).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), task)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    put(&server_context, "source", 99.0);
    assert_eq!(
        get(&client_context, "acquired"),
        Some(FieldValue::Float(31.0))
    );
}

#[test]
fn encrypted_authentication_and_write_permissions() {
    use crate::rights::{users::User, Profile};
    use ::opcua::client::prelude::{AttributeService, ClientBuilder, IdentityToken};
    let pki = tempfile::tempdir().unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let ctx = context();
    {
        let mut ctx = ctx.lock().unwrap();
        ctx.rights_config.profiles.push(Profile {
            name: "opc".into(),
            description: String::new(),
            builtin_rights: ["opcua.connect".into()].into(),
            custom_rights: Default::default(),
        });
        ctx.users_config
            .users
            .push(User::new("operator", "secret", vec!["opc".into()]).unwrap());
    }
    let (server, ns) = make_server(port, pki.path(), &ctx, "SignAndEncrypt");
    {
        let server = server.read();
        authentication::configure_authentication(&server, &ctx, false);
        let state = server.server_state();
        let state = state.read();
        let mut config = state.config.write();
        config.user_tokens.insert(
            "platform_users".into(),
            ::opcua::server::config::ServerUserToken::user_pass("platform_users", "unused"),
        );
        let endpoint = config.endpoints.get_mut("test").unwrap();
        endpoint.user_token_ids.insert("platform_users".into());
        endpoint.user_token_ids.remove(ANONYMOUS_USER_TOKEN_ID);
    }
    drop(listener);
    let running = server.clone();
    let thread = std::thread::spawn(move || Server::run_server(running));
    let (stop, _) = tokio::sync::watch::channel(false);
    let _fixture = Fixture {
        server,
        thread: Some(thread),
        stop,
        _pki: pki,
    };
    let mut client = ClientBuilder::new()
        .application_name("auth test")
        .application_uri("urn:instantservice:test:auth")
        .pki_dir(_fixture._pki.path().join("auth-client"))
        .create_sample_keypair(true)
        .trust_server_certs(true)
        .session_retry_limit(0)
        .client()
        .unwrap();
    let endpoint = format!("opc.tcp://127.0.0.1:{port}");
    let description: EndpointDescription = (
        endpoint.as_str(),
        "Basic256Sha256",
        MessageSecurityMode::SignAndEncrypt,
        UserTokenPolicy::anonymous(),
    )
        .into();
    let mut session = None;
    for _ in 0..50 {
        if let Ok(connected) = client.connect_to_endpoint(
            description.clone(),
            IdentityToken::UserName("operator".into(), "secret".into()),
        ) {
            session = Some(connected);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let session = session.expect("valid platform credentials should authenticate");
    let write = WriteValue {
        node_id: NodeId::new(ns, "loopback_source_data"),
        attribute_id: AttributeId::Value as u32,
        index_range: UAString::null(),
        value: DataValue::new_now(Variant::Double(42.0)),
    };
    assert_eq!(
        session.read().write(std::slice::from_ref(&write)).unwrap(),
        vec![StatusCode::BadUserAccessDenied]
    );
    ctx.lock().unwrap().rights_config.profiles[0]
        .builtin_rights
        .insert("context.write_variables".into());
    assert_eq!(
        session.read().write(std::slice::from_ref(&write)).unwrap(),
        vec![StatusCode::Good]
    );
    ctx.lock().unwrap().users_config.users[0].active = false;
    assert_eq!(
        session.read().write(std::slice::from_ref(&write)).unwrap(),
        vec![StatusCode::BadUserAccessDenied]
    );
    session.write().disconnect();
    assert!(client
        .connect_to_endpoint(
            description.clone(),
            IdentityToken::UserName("operator".into(), "secret".into())
        )
        .is_err());
    ctx.lock().unwrap().users_config.users[0].active = true;
    assert!(client
        .connect_to_endpoint(
            description.clone(),
            IdentityToken::UserName("operator".into(), "wrong".into())
        )
        .is_err());
    assert!(client
        .connect_to_endpoint(description.clone(), IdentityToken::Anonymous)
        .is_err());
    {
        let server = _fixture.server.read();
        let state = server.server_state();
        let state = state.read();
        state
            .config
            .write()
            .endpoints
            .get_mut("test")
            .unwrap()
            .user_token_ids
            .insert(ANONYMOUS_USER_TOKEN_ID.into());
    }
    let anonymous = client
        .connect_to_endpoint(description, IdentityToken::Anonymous)
        .unwrap();
    let values = anonymous
        .read()
        .read(
            &[ReadValueId::from(write.node_id.clone())],
            TimestampsToReturn::Both,
            0.0,
        )
        .unwrap();
    assert_eq!(values[0].value, Some(Variant::Double(42.0)));
    assert_eq!(
        anonymous
            .read()
            .write(std::slice::from_ref(&write))
            .unwrap(),
        vec![StatusCode::BadUserAccessDenied]
    );
    authentication::configure_authentication(&_fixture.server.read(), &ctx, true);
    assert_eq!(
        anonymous.read().write(&[write]).unwrap(),
        vec![StatusCode::Good]
    );
    anonymous.write().disconnect();
}

#[test]
fn system_communications_opcua_rejects_writes() {
    let mut context = crate::context::Context::new();
    let config = crate::acquisition::ConnectionConfig { id: "plc".into(), name: "PLC".into(), protocol: "modbus_tcp".into(), enabled: false, config: serde_json::json!({}) };
    let reporter = crate::acquisition::runtime::RuntimeReporter::for_connection("plc", &[], false);
    crate::runtime::system_communications::upsert(&mut context, &config, &reporter);
    let crate::ast::Value::Template(root) = context.vars["communications"].clone() else { panic!() };
    assert_eq!(super::write_field_path(&mut root.lock().unwrap(), "plc.enabled", &opcua::types::Variant::Boolean(true), &context.templates, std::time::Instant::now()), Err(opcua::types::StatusCode::BadNotWritable));
}

fn scheduler_server() -> (
    Arc<Mutex<crate::statescheduler::statescheduler::StateScheduler>>,
    Arc<Mutex<Context>>,
) {
    let code = "global observation { planningObserve: StateScheduler; }";
    let mut context = Context::with_source(code.into());
    let ast = crate::validation::parse_code(code).unwrap();
    crate::validation::load_code_full(&mut context, &ast).unwrap();
    let scheduler = context.statescheduler_registry.lock().unwrap()["planningObserve"].clone();
    scheduler
        .lock()
        .unwrap()
        .add_state(1, "Confort".into(), "#000000".into(), true)
        .unwrap();
    (scheduler, Arc::new(Mutex::new(context)))
}

#[test]
fn locked_scheduler_serves_last_value_instead_of_empty() {
    let (scheduler, ctx) = scheduler_server();
    let pki = tempfile::tempdir().unwrap();
    let (server, ns) = make_server(0, pki.path(), &ctx, "None");
    let space = server.read().address_space();
    let id = NodeId::new(ns, "observation_planningObserve_current_state_name");
    let read = || space.read().get_variable_value(id.clone()).unwrap();
    let confort = Some(Variant::String("Confort".into()));

    let initial = read();
    assert_eq!(initial.value, confort);
    assert_eq!(initial.status, Some(StatusCode::Good));

    // Scheduler verrouillé (enregistrement, transfert BACnet…) : jamais de valeur vide.
    {
        let _held = scheduler.lock().unwrap();
        let busy = read();
        assert_eq!(busy.value, confort);
        assert_eq!(busy.status, Some(StatusCode::Good));
    }

    // Une panique sous verrou libère le planning, qui reste lisible et Good.
    let panicking = scheduler.clone();
    let _ = std::thread::spawn(move || {
        let _guard = panicking.lock().unwrap();
        panic!("panique sous le verrou du planning");
    })
    .join();
    let after_panic = read();
    assert_eq!(after_panic.value, confort);
    assert_eq!(after_panic.status, Some(StatusCode::Good));
}

#[test]
fn prolonged_lock_marks_last_value_uncertain_then_recovers() {
    let threshold = std::time::Duration::from_secs(3);
    let mut last = LastValue::new("test".into(), Variant::String("Confort".into()), threshold);
    assert_eq!(last.busy().status, Some(StatusCode::Good));
    last.busy_since = Some(std::time::Instant::now() - threshold / 2);
    assert_eq!(last.busy().status, Some(StatusCode::Good), "seuil configuré non atteint");
    last.busy_since = Some(std::time::Instant::now() - threshold);
    let stale = last.busy();
    assert_eq!(stale.value, Some(Variant::String("Confort".into())));
    assert_eq!(stale.status, Some(StatusCode::UncertainLastUsableValue));
    let fresh = last.fresh(Variant::String("Réduit".into()));
    assert_eq!(fresh.status, Some(StatusCode::Good));
    assert!(last.busy_since.is_none());
}

#[test]
fn write_to_locked_instance_is_reported() {
    let ctx = context();
    let pki = tempfile::tempdir().unwrap();
    let (server, ns) = make_server(0, pki.path(), &ctx, "None");
    let instance = ctx.lock().unwrap().global_sections.lock().unwrap()["loopback.source"].clone();
    let _held = instance.lock().unwrap();
    let space = server.read().address_space();
    let mut space = space.write();
    let variable = space
        .find_variable_mut(NodeId::new(ns, "loopback_source_data"))
        .unwrap();
    // Auparavant l'écriture était perdue en silence et acquittée Good.
    assert_eq!(
        variable.set_value(NumericRange::None, Variant::Double(1.0)),
        Err(StatusCode::BadResourceUnavailable)
    );
}

#[test]
fn write_waits_briefly_for_a_momentary_lock() {
    let ctx = context();
    let pki = tempfile::tempdir().unwrap();
    let (server, ns) = make_server(0, pki.path(), &ctx, "None");
    let instance = ctx.lock().unwrap().global_sections.lock().unwrap()["loopback.source"].clone();
    let (locked, wait_locked) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
        let _held = instance.lock().unwrap();
        locked.send(()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
    });
    wait_locked.recv().unwrap();
    let space = server.read().address_space();
    let mut space = space.write();
    let variable = space
        .find_variable_mut(NodeId::new(ns, "loopback_source_data"))
        .unwrap();
    // Un verrou momentané ne fait plus échouer l'écriture.
    assert_eq!(variable.set_value(NumericRange::None, Variant::Double(1.0)), Ok(()));
    holder.join().unwrap();
}
