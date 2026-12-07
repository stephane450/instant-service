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
//! Vérifie la boucle d'acquisition BACnet en UDP local, de ReadProperty jusqu'au Context.

use super::*;
use crate::acquisition::model::{FieldValue, IoType};
use crate::{ast::Value, statescheduler::statescheduler::StateScheduler};
use rustbac_core::types::{ObjectId, ObjectType, PropertyId};
use tokio::net::UdpSocket;

#[test]
fn acquisition_bacnet_legacy_links_migrate_once() {
    use crate::acquisition::config::{AcquisitionConnections, AcquisitionMappings};
    let connections: AcquisitionConnections = serde_json::from_value(serde_json::json!({
        "connections": [{"id":"old", "name":"BACnet", "enabled":true, "protocol":"bacnet_ip",
            "config":{"endpoint":"127.0.0.1:47808", "schedule_instance":"4", "state_scheduler":"site.old"}}]
    })).unwrap();
    let mut mappings = AcquisitionMappings::default();
    assert!(mappings.import_legacy_links(&connections));
    assert_eq!(mappings.mappings[0].address, "schedule:4");
    assert_eq!(mappings.mappings[0].context_path, "site.old");
    mappings.mappings.clear();
    let saved = serde_json::to_string(&mappings).unwrap();
    let mut mappings: AcquisitionMappings = serde_json::from_str(&saved).unwrap();
    assert!(!mappings.import_legacy_links(&connections));
    assert!(mappings.mappings.is_empty());
}

#[tokio::test]
async fn acquisition_bacnet_reads_point_and_publishes_linked_schedule() {
    let server = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut driver = BacnetDriverFactory
        .build(serde_json::json!({
            "endpoint": server.local_addr().unwrap().to_string(),
        }))
        .unwrap();
    let mapping: MappingEntry = serde_json::from_value(serde_json::json!({
        "connection_id": "test", "address": "analog-input:1/present-value", "context_path": "temperature",
        "direction": "read", "io_type": "float",
    }))
    .unwrap();
    let link: MappingEntry = serde_json::from_value(serde_json::json!({
        "connection_id": "test", "address": "schedule:4", "context_path": "site.agenda",
        "direction": "read",
    }))
    .unwrap();
    let context = Arc::new(Mutex::new(Context::new()));
    let scheduler = Arc::new(Mutex::new(StateScheduler::default()));
    context
        .lock()
        .unwrap()
        .statescheduler_registry
        .lock()
        .unwrap()
        .insert("site.agenda".into(), scheduler.clone());

    let units: MappingEntry = serde_json::from_value(serde_json::json!({
        "connection_id": "test", "address": "analog-input:1/units", "context_path": "units",
        "direction": "read", "io_type": "int",
    }))
    .unwrap();

    let fixture = tokio::spawn(async move {
        let mut packet = [0; 64];
        let schedule = ObjectId::new(ObjectType::Schedule, 4).raw();
        let week = [0x0e, 0xb4, 8, 0, 0, 0, 0x91, 1, 0xb4, 17, 0, 0, 0, 0, 0x0f].repeat(7);
        for (object, property, value) in [
            (1, 85, vec![0x44, 0x41, 0xac, 0, 0]),
            (1, 117, vec![0x91, 62]),
            (schedule, 85, vec![0x91, 2]),
            (schedule, 174, vec![0x91, 0]),
            (schedule, 123, week),
        ] {
            let (size, peer) = server.recv_from(&mut packet).await.unwrap();
            assert_eq!(size, 17);
            assert_eq!(&packet[..5], &[0x81, 0x0a, 0, size as u8, 1]);
            assert_eq!(&packet[11..15], &object.to_be_bytes());
            assert_eq!(packet[16], property);
            let mut answer = vec![0x81, 0x0a, 0, 0, 1, 0, 0x30, packet[8], 12];
            answer.extend_from_slice(&packet[10..size]);
            answer.push(0x3e);
            answer.extend(value);
            answer.push(0x3f);
            answer[3] = answer.len() as u8;
            server.send_to(&answer, peer).await.unwrap();
        }
    });
    let (send, receive) = watch::channel(false);
    let task_context = context.clone();
    let worker = tokio::spawn(async move {
        driver
            .run(vec![mapping, units, link], task_context, receive)
            .await
    });
    time::timeout(Duration::from_secs(5), async {
        fixture.await.unwrap();
        loop {
            if scheduler.lock().unwrap().imported_weekly.is_some() {
                break;
            }
            time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();

    let value = context
        .lock()
        .unwrap()
        .get_value_by_path("temperature.data");
    assert!(matches!(value, Some(Value::Float(value)) if value == 21.5));
    assert!(matches!(
        context.lock().unwrap().get_value_by_path("units.data"),
        Some(Value::Integer(62))
    ));
    {
        let scheduler = scheduler.lock().unwrap();
        let exported: serde_json::Value =
            serde_json::from_str(&scheduler.to_json().unwrap()).unwrap();
        assert_eq!(exported["imported_weekly"]["active"], 2);
        assert_eq!(
            exported["imported_weekly"]["weekly"][6][0]["time"],
            "08:00:00.00"
        );
        assert!(exported["imported_weekly"]["weekly"][6][1]["state"].is_null());
        assert!(serde_json::to_value(&*scheduler)
            .unwrap()
            .get("imported_weekly")
            .is_none());
    }
    send.send(true).unwrap();
    worker.await.unwrap().unwrap();
    assert!(scheduler.lock().unwrap().imported_weekly.is_none());
}

#[tokio::test]
async fn acquisition_bacnet_reports_connection_loss_and_recovery() {
    use std::sync::atomic::AtomicBool;

    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let mut driver = BacnetDriverFactory
        .build(serde_json::json!({
            "endpoint": socket.local_addr().unwrap().to_string(), "poll_ms": 100,
        }))
        .unwrap();
    let mapping: MappingEntry = serde_json::from_value(serde_json::json!({
        "connection_id": "test", "address": "analog-input:1/present-value", "context_path": "temperature",
        "direction": "read", "io_type": "float",
    }))
    .unwrap();
    let reporter = RuntimeReporter::for_connection("test", std::slice::from_ref(&mapping), true);
    driver.set_runtime_reporter(reporter.clone());
    driver.set_connection_name("Simulateur BACnet");
    let (stop, shutdown) = watch::channel(false);

    let responding = Arc::new(AtomicBool::new(false));
    let mode = responding.clone();
    let server = tokio::spawn(async move {
        let mut first = true;
        let mut packet = [0; 64];
        loop {
            let (size, peer) = socket.recv_from(&mut packet).await.unwrap();
            if !first && !mode.load(Ordering::Relaxed) {
                continue;
            }
            first = false;
            let mut answer = vec![0x81, 0x0a, 0, 0, 1, 0, 0x30, packet[8], 12];
            answer.extend_from_slice(&packet[10..size]);
            answer.extend([0x3e, 0x44, 0x41, 0xac, 0, 0, 0x3f]);
            answer[3] = answer.len() as u8;
            socket.send_to(&answer, peer).await.unwrap();
        }
    });
    let worker = tokio::spawn(async move {
        driver
            .run(
                vec![mapping],
                Arc::new(Mutex::new(Context::new())),
                shutdown,
            )
            .await
    });
    let wait_state = |state: &'static str| {
        let reporter = reporter.clone();
        async move {
            time::timeout(Duration::from_secs(5), async {
                while reporter.connection_snapshot().state != state {
                    time::sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
        }
    };
    wait_state("connected").await;
    wait_state("error").await;
    assert!(reporter
        .connection_snapshot()
        .errors
        .contains_key("connection"));
    responding.store(true, Ordering::Relaxed);
    wait_state("connected").await;
    assert!(reporter.connection_snapshot().errors.is_empty());

    stop.send(true).unwrap();
    worker.await.unwrap().unwrap();
    server.abort();
}

#[tokio::test]
#[ignore = "requires the Python BACpypes3 simulator"]
async fn acquisition_bacnet_interoperates_with_bacpypes3() {
    let endpoint =
        std::env::var("BACNET_SIMULATOR_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:47808".into());
    use crate::acquisition::assistance::AssistanceRequest;

    let assistant = BacnetDriverFactory
        .build_assistance(serde_json::json!({ "endpoint": endpoint }))
        .unwrap();
    let (_cancel, receiver) = watch::channel(false);
    let browse = assistant
        .prepare(
            AssistanceRequest {
                capability: "browse".into(),
                reference: None,
                parameters: serde_json::json!({}),
            },
            receiver.clone(),
        )
        .await
        .unwrap();
    for (address, label) in [
        ("analog-input:1", "Temperature"),
        ("binary-value:2", "Ventilation"),
        ("multi-state-value:3", "Mode"),
        ("schedule:4", "Horaires CTA"),
    ] {
        let candidate = browse
            .candidates
            .iter()
            .find(|candidate| candidate.reference == address)
            .unwrap();
        assert_eq!(candidate.label, label);
        assert!(candidate.browsable);
        assert!(candidate.address.is_none());
    }
    let device = browse
        .candidates
        .iter()
        .find(|candidate| candidate.reference.starts_with("device:"))
        .unwrap();
    for (reference, expected) in [
        (
            "analog-input:1",
            vec![
                ("present-value", IoType::Float),
                ("units", IoType::Int),
                ("out-of-service", IoType::Bool),
                ("description", IoType::String),
            ],
        ),
        ("binary-value:2", vec![("present-value", IoType::Bool)]),
        (
            "multi-state-value:3",
            vec![("number-of-states", IoType::Int)],
        ),
        (
            device.reference.as_str(),
            vec![("object-name", IoType::String)],
        ),
    ] {
        let properties = assistant
            .prepare(
                AssistanceRequest {
                    capability: "browse".into(),
                    reference: Some(reference.into()),
                    parameters: serde_json::json!({}),
                },
                receiver.clone(),
            )
            .await
            .unwrap();
        for (property, io_type) in expected {
            let address = format!("{reference}/{property}");
            let candidate = properties
                .candidates
                .iter()
                .find(|candidate| candidate.address.as_deref() == Some(address.as_str()))
                .unwrap_or_else(|| panic!("Propriété absente du navigateur : {address}"));
            assert_eq!(candidate.io_type, Some(io_type));
        }
    }

    let preview = assistant.prepare(AssistanceRequest {
        capability: "preview".into(),
        reference: None,
        parameters: serde_json::json!({"addresses": ["analog-input:1/present-value", "binary-value:2/present-value", "multi-state-value:3/number-of-states", "analog-input:1/description"]}),
    }, receiver).await.unwrap();
    assert_eq!(preview.previews[0].value, Some(serde_json::json!(21.5)));
    assert_eq!(preview.previews[1].value, Some(serde_json::json!(true)));
    assert_eq!(preview.previews[2].value, Some(serde_json::json!(2)));
    assert_eq!(
        preview.previews[3].value,
        Some(serde_json::json!("Température simulée"))
    );

    let client = wire::Client::connect(endpoint.parse().unwrap())
        .await
        .unwrap();
    for (address, expected) in [
        ("analog-input:1/present-value", FieldValue::Float(21.5)),
        ("binary-value:2/present-value", FieldValue::Boolean(true)),
        (
            "multi-state-value:3/number-of-states",
            FieldValue::Integer(2),
        ),
    ] {
        let Address::Property(point) = Address::parse(address).unwrap() else {
            panic!("Propriété attendue");
        };
        let value = client.read(point.object, point.property).await.unwrap();
        assert_eq!(point.decode(value).unwrap(), expected);
    }
    let schedule = schedule::read(&client, ObjectId::new(ObjectType::Schedule, 4), 1)
        .await
        .unwrap();
    assert!(matches!(schedule.active, Some(0 | 1)));
    assert_eq!(schedule.default, Some(0));
    assert_eq!(schedule.weekly.len(), 7);
    for weekday in &schedule.weekly[..5] {
        assert_eq!(weekday[0].time, "08:00:00.00");
        assert_eq!(weekday[0].state, Some(1));
        assert_eq!(weekday[1].time, "18:00:00.00");
        assert_eq!(weekday[1].state, Some(0));
    }
    assert!(schedule.weekly[5..].iter().all(Vec::is_empty));

    use crate::statescheduler::statescheduler::{
        StateDefinition, StateInterval, TimeOfDay, WeekDay,
    };
    let mut local = StateScheduler::default();
    local.states.push(StateDefinition {
        value: 0,
        name: "Arrêt".into(),
        color: "#000000".into(),
        is_default: true,
    });
    local.intervals.push(StateInterval {
        day: WeekDay::Monday,
        start: TimeOfDay::new(9, 15),
        end: TimeOfDay::new(17, 30),
        state: 1,
        start_date: None,
        end_date: None,
    });
    use crate::acquisition::config::{AcquisitionConnections, AcquisitionMappings};
    let connections: AcquisitionConnections = serde_json::from_value(serde_json::json!({
        "connections": [{"id":"test", "name":"BACnet", "enabled":true, "protocol":"bacnet_ip",
            "config":{"endpoint":endpoint}}]
    }))
    .unwrap();
    let mappings: AcquisitionMappings = serde_json::from_value(serde_json::json!({
        "mappings": [{"connection_id":"test", "address":"schedule:4", "context_path":"site.agenda","direction":"read"}]
    })).unwrap();
    let (mapped_endpoint, target) =
        schedule_link::resolve_target("site.agenda", &connections, &mappings).unwrap();
    let writer = wire::Client::connect(mapped_endpoint).await.unwrap();
    let week = schedule_link::convert(&local).unwrap();
    schedule_link::write_and_verify(&writer, target, &week)
        .await
        .unwrap();
    let fresh_reader = wire::Client::connect(mapped_endpoint).await.unwrap();
    let reread = schedule::read(&fresh_reader, target, 1).await.unwrap();
    assert_eq!(
        reread.weekly[0]
            .iter()
            .map(|entry| (entry.time.as_str(), entry.state))
            .collect::<Vec<_>>(),
        [("09:15:00.00", Some(1)), ("17:30:00.00", Some(0))]
    );
    assert_eq!(reread.default, schedule.default);

    // Charger l'hebdomadaire relu sans effacer les plages datées locales.
    let mut dated = local.intervals[0].clone();
    dated.start_date = chrono::NaiveDate::from_ymd_opt(2026, 12, 4);
    local.intervals[0].start = TimeOfDay::new(6, 0);
    local.intervals.push(dated.clone());
    local.states.push(StateDefinition {
        value: 99,
        name: "Local".into(),
        color: "#123456".into(),
        is_default: true,
    });
    schedule_link::load_week(&mut local, &reread).unwrap();
    assert_eq!(local.get_default_state(), Some(0));
    assert_eq!(local.get_state_def(0).unwrap().name, "Arrêt");
    assert!(local.get_state_def(1).is_some());
    assert!(local.get_state_def(99).is_none());
    assert_eq!(local.intervals.len(), 2);
    assert_eq!(local.intervals[0].start_date, dated.start_date);
    assert_eq!(local.intervals[1].start, TimeOfDay::new(9, 15));
    assert_eq!(local.intervals[1].end, TimeOfDay::new(17, 30));

    // Rétablir les valeurs de démarrage pour pouvoir relancer le test sur le même simulateur.
    use rustbac_core::types::{DataValue, Time};
    let initial: Vec<_> = (0..7)
        .map(|day| {
            let values = if day < 5 {
                [(8, 1), (18, 0)]
                    .into_iter()
                    .flat_map(|(hour, value)| {
                        [
                            DataValue::Time(Time {
                                hour,
                                minute: 0,
                                second: 0,
                                hundredths: 0,
                            }),
                            DataValue::Signed(value),
                        ]
                    })
                    .collect()
            } else {
                Vec::new()
            };
            DataValue::Constructed { tag_num: 0, values }
        })
        .collect();
    client.write_week(target, &initial).await.unwrap();
    assert_eq!(
        schedule::read(&client, target, 1).await.unwrap().weekly,
        schedule.weekly
    );
}

#[test]
fn acquisition_bacnet_week_rejects_unspecified_hundredths() {
    use rustbac_client::ClientDataValue as Value;
    let week = |hundredths| {
        let mut days = vec![Value::Constructed { tag_num: 0, values: vec![] }; 7];
        let time = rustbac_core::types::Time {
            hour: 8,
            minute: 0,
            second: 0,
            hundredths,
        };
        days[0] = Value::Constructed {
            tag_num: 0,
            values: vec![Value::Time(time), Value::Signed(1)],
        };
        Value::Constructed { tag_num: 3, values: days }
    };
    assert!(schedule::transitions(&week(99)).is_ok());
    assert!(schedule::transitions(&week(255)).is_err());
}

#[tokio::test]
#[ignore = "nécessite le simulateur avec --exercise-week-readback"]
async fn acquisition_bacnet_week_verifies_normalized_simulator_readback() {
    use crate::statescheduler::statescheduler::TimeOfDay;

    let endpoint =
        std::env::var("BACNET_SIMULATOR_ENDPOINT").unwrap_or_else(|_| "127.0.0.1:47808".into());
    let client = wire::Client::connect(endpoint.parse().unwrap()).await.unwrap();
    let mut week: [schedule_link::Day; 7] = std::array::from_fn(|_| Vec::new());
    week[0] = vec![
        (TimeOfDay::MIDNIGHT, Some(0)),
        (TimeOfDay::parse("08:00:15.25").unwrap(), Some(1)),
        (TimeOfDay::parse("08:00:15.26").unwrap(), Some(1)),
        (TimeOfDay::parse("08:00:15.27").unwrap(), Some(0)),
    ];
    let normalized = ObjectId::new(ObjectType::Schedule, 4);
    let actual = schedule_link::write_and_verify(&client, normalized, &week)
        .await
        .unwrap();
    assert_eq!(
        actual[0]
            .iter()
            .map(|entry| entry.time.as_str())
            .collect::<Vec<_>>(),
        ["08:00:15.25", "08:00:15.27"],
    );
    assert_eq!(actual[0][1].state, None);

    let shifted = ObjectId::new(ObjectType::Schedule, 5);
    let error = schedule_link::write_and_verify(&client, shifted, &week)
        .await
        .unwrap_err();
    assert!(error.contains("diffère du planning envoyé"), "{error}");
}
