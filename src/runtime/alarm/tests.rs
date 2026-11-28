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
//! Tests du catalogue, du cycle de vie et de la persistance des alarmes.
use super::{
    catalog::AlarmRow,
    store::AlarmStore,
    writer::{write_batch, AlarmWriter, Command},
};
use super::{AlarmLifecycle, CatalogEvent, HistoryQuery, Occurrence};
use crate::{ast::Value, context::Context, rest::websocket::observer::ContextObserver};
use tokio::sync::oneshot;

#[test]
fn golden_test_alarm_explorer_demo_snapshot_tracks_runtime_changes() {
    let source = [
        include_str!("../../../tests/fixtures/project/templates/Inverseur.is"),
        include_str!("../../../tests/fixtures/project/templates/AlarmDemoPump.is"),
        include_str!("../../../tests/fixtures/project/templates/AlarmDemoTank.is"),
        include_str!("../../../tests/fixtures/project/global/alarm_demo_pumps.is"),
        include_str!("../../../tests/fixtures/project/global/alarm_demo_tanks.is"),
    ]
    .join("\n");
    let ast = crate::validation::parse_code(&source).unwrap();
    let mut ctx = Context::with_source(source);
    let observer = ContextObserver::new(8);
    let mut events = observer.subscribe_alarms();
    ctx.set_websocket_observer(observer);
    crate::validation::load_code_full(&mut ctx, &ast).unwrap();
    let CatalogEvent::Changed(initial, delta) = events.try_recv().unwrap() else {
        panic!("expected initial alarms");
    };
    assert_eq!(delta.len(), 26);

    let snapshot = ctx.alarm_catalog.lock().unwrap().snapshot();
    let demo_alarms: Vec<_> = snapshot
        .values()
        .filter(|alarm| {
            alarm.path.first().is_some_and(|section| {
                matches!(section.as_str(), "alarm_demo_pumps" | "alarm_demo_tanks")
            })
        })
        .collect();
    assert_eq!(demo_alarms.len(), 150);
    assert_eq!(demo_alarms.iter().filter(|alarm| alarm.active).count(), 26);

    ctx.set_runtime_value_by_path("alarm_demo_pumps.pump_01.pressure", Value::Float(1.0))
        .unwrap();
    let snapshot = ctx.alarm_catalog.lock().unwrap().snapshot();
    let row = snapshot
        .values()
        .find(|alarm| alarm.path == ["alarm_demo_pumps", "pump_01", "low_pressure"])
        .unwrap();
    assert!(row.active);
    assert_eq!(row.severity, "high");
    assert_eq!(row.display_label, "Pression basse");
    assert!(row.timestamp > 0);
    let CatalogEvent::Changed(version, delta) = events.try_recv().unwrap() else {
        panic!("expected changed alarm");
    };
    assert_eq!(version.revision, initial.revision + 1);
    assert_eq!(delta.len(), 1);
    assert_eq!(delta[0].alarm, *row);
    assert!(delta[0].acknowledged_at.is_none());
    assert!(events.try_recv().is_err());
}

#[test]
fn golden_test_alarm_catalog_collection_aliases_and_reload() {
    let source = r#"
        template Probe {
            attribute hot: bool = false;
            alarm overheat when hot;
        }
        template Rack {
            attribute probes: list<Probe> = [];
        }
        global plant { rack: Rack {}; probe: Probe {}; }
        function attach() { add(plant.rack.probes, plant.probe); }
        function detach() { removeat(plant.rack.probes, 0); }
    "#;
    let ast = crate::validation::parse_code(source).unwrap();
    let mut ctx = Context::with_source(source.into());
    let observer = ContextObserver::new(8);
    let mut events = observer.subscribe_alarms();
    ctx.set_websocket_observer(observer);
    crate::validation::load_code_full(&mut ctx, &ast).unwrap();
    assert!(events.try_recv().is_err());

    ctx.run_function("attach").unwrap();
    assert!(events.try_recv().is_err());
    ctx.set_runtime_value_by_path("plant.probe.hot", Value::Boolean(true))
        .unwrap();
    let CatalogEvent::Changed(_, delta) = events.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(delta.len(), 2);
    assert!(delta.iter().all(|row| row.alarm.active));

    ctx.run_function("detach").unwrap();
    let CatalogEvent::Changed(_, delta) = events.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(
        delta[0].alarm.path,
        ["plant", "rack", "probes", "0", "overheat"]
    );
    assert!(!delta[0].alarm.active);
    assert!(delta[0].acknowledged_at.is_none());

    let reload = crate::validation::parse_code("global plant { rack: Rack {}; }").unwrap();
    crate::validation::validate_and_load_code(&mut ctx, &reload).unwrap();
    let CatalogEvent::Changed(_, delta) = events.try_recv().unwrap() else {
        panic!()
    };
    assert_eq!(delta[0].alarm.path, ["plant", "probe", "overheat"]);
    assert!(!delta[0].alarm.active);
    assert!(ctx.alarm_catalog.lock().unwrap().snapshot().is_empty());
}

fn occurrence(timestamp: i64, active: bool) -> Occurrence {
    Occurrence {
        id: uuid::Uuid::new_v4(),
        alarm: AlarmRow {
            path: vec!["atelier".into(), "cuve".into(), "niveau".into()],
            label: "Niveau".into(),
            display_label: "Niveau élevé".into(),
            severity: "Maintenance".into(),
            priority: 10,
            active,
            timestamp,
        },
        activated_at: timestamp,
        cleared_at: (!active).then_some(timestamp),
        acknowledged_at: None,
        acknowledged_by: None,
    }
}

#[tokio::test]
async fn golden_test_alarm_sqlite_wal_pagination_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alarms.sqlite");
    let store = AlarmStore::open(&path).await.unwrap();
    let mut tx = store.begin().await.unwrap();
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&mut *tx)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    tx.rollback().await.unwrap();

    let pending = occurrence(10, false);
    let active = occurrence(15, true);
    let mut closed: Vec<_> = (0..135).map(|_| occurrence(50, false)).collect();
    for row in &mut closed {
        row.acknowledge("alice", 50);
    }
    let writer = AlarmWriter::start(store.clone());
    writer.save(vec![pending.clone(), active.clone()]);
    for batch in closed.chunks(8) {
        writer.save(batch.to_vec());
    }
    let (committed, confirmation) = oneshot::channel();
    writer.after_commit(move || {
        let _ = committed.send(());
    });
    confirmation.await.unwrap();
    let reopened = AlarmLifecycle::open(&path).await.unwrap();
    assert_eq!(reopened.snapshot().len(), 1);
    assert_eq!(reopened.snapshot()[0].id, active.id);
    assert_eq!(reopened.snapshot()[0].activated_at, 15);
    let archived = store
        .history(HistoryQuery {
            to: Some(20),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(archived.rows[0].id, pending.id);
    assert!(archived.rows[0].acknowledged_at.is_none());

    let mut seen = std::collections::HashSet::new();
    let mut cursor = None;
    loop {
        let page = store
            .history(HistoryQuery {
                from: Some(40),
                to: Some(60),
                limit: Some(17),
                cursor,
                path: Some("atelier.cuve".into()),
                search: Some("ÉLEVÉ".into()),
                severities: Some("[\"Maintenance\"]".into()),
            })
            .await
            .unwrap();
        assert!(page.rows.len() <= 17);
        for row in page.rows {
            assert!(seen.insert(row.id));
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            break;
        }
    }
    assert_eq!(seen.len(), closed.len());
}

#[tokio::test]
async fn golden_test_alarm_sqlite_archives_disappeared_immediately() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alarms.sqlite");
    let mut running = AlarmLifecycle::open(&path).await.unwrap();
    let source = occurrence(10, true);
    let first = running.apply(vec![source.alarm.clone()], vec![])[0].id;
    let mut normal = source.alarm.clone();
    normal.active = false;
    normal.timestamp = 20;
    running.apply(vec![normal], vec![]);
    assert!(!running.contains_active(first));
    assert!(running.snapshot().is_empty());

    let mut reactivation = source.alarm;
    reactivation.timestamp = 30;
    let active = running.apply(vec![reactivation.clone()], vec![])[0].id;
    assert_ne!(first, active);
    let writer = running.writer().unwrap().unwrap();
    writer.flush().await;

    let mut restarted = AlarmLifecycle::open(&path).await.unwrap();
    reactivation.timestamp = 40;
    restarted.reconcile([reactivation]);
    assert!(!restarted.contains_active(first));
    assert_eq!(restarted.snapshot()[0].id, active);
    assert_eq!(restarted.snapshot()[0].activated_at, 30);

    // Une condition déjà normale au démarrage est archivée directement.
    restarted.reconcile([]);
    assert!(restarted.snapshot().is_empty());
    restarted.writer().unwrap().unwrap().flush().await;
    let rows = writer
        .store
        .history(HistoryQuery::default())
        .await
        .unwrap()
        .rows;
    assert_eq!(rows.len(), 2);
    assert!(rows
        .iter()
        .all(|row| !row.alarm.active && row.acknowledged_at.is_none()));
}

#[tokio::test]
async fn golden_test_alarm_sqlite_archives_legacy_inactive_rows_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("alarms.sqlite");
    let store = AlarmStore::open(&path).await.unwrap();
    let pending = occurrence(10, false);
    let mut tx = store.begin().await.unwrap();
    sqlx::query("PRAGMA user_version = 0")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO alarm_open VALUES (?, ?)")
        .bind(pending.id.to_string())
        .bind(serde_json::to_string(&pending).unwrap())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    for _ in 0..2 {
        let reopened = AlarmStore::open(&path).await.unwrap();
        assert!(reopened.open_occurrences().await.unwrap().is_empty());
        let rows = reopened
            .history(HistoryQuery::default())
            .await
            .unwrap()
            .rows;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, pending.id);
    }
}

#[tokio::test]
async fn golden_test_alarm_sqlite_preserves_acknowledgement_during_clear() {
    let dir = tempfile::tempdir().unwrap();
    let store = AlarmStore::open(&dir.path().join("alarms.sqlite"))
        .await
        .unwrap();
    let active = occurrence(10, true);
    let mut cleared = active.clone();
    cleared.alarm.active = false;
    cleared.alarm.timestamp = 20;
    cleared.cleared_at = Some(20);
    let (reply, _) = oneshot::channel();
    let output = write_batch(
        &store,
        &[
            Command::Save(vec![active.clone()]),
            Command::Acknowledge(active.id, "alice".into(), reply),
            Command::Save(vec![cleared]),
        ],
    )
    .await
    .unwrap();
    assert_eq!(
        output[0].as_ref().unwrap().acknowledged_by.as_deref(),
        Some("alice")
    );
    assert!(store.open_occurrences().await.unwrap().is_empty());
    let rows = store.history(HistoryQuery::default()).await.unwrap().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].cleared_at, Some(20));
    assert_eq!(rows[0].acknowledged_by.as_deref(), Some("alice"));
}
