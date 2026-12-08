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
use chrono::{TimeZone, Utc};
use model::{Level, LogEvent};
use std::fs;
use crate::lock::Mutex;

#[derive(Clone, Default)]
pub(crate) struct RecordingStorage(pub Arc<Mutex<Vec<LogEvent>>>);

impl LogStorage for RecordingStorage {
    fn append(&self, event: &LogEvent) -> io::Result<()> {
        self.0.lock().unwrap().push(event.clone());
        Ok(())
    }
}

#[test]
fn text_format_has_utc_level_and_one_line_even_with_untrusted_fields() {
    let mut event = LogEvent::new(Level::Warning, "auth.login_failed", "Échec\nconnexion")
        .field("username", "alice\r\n[INFO] fake=\"event\"")
        .field("key\n", "value");
    event.timestamp = Utc.with_ymd_and_hms(2026, 10, 23, 16, 0, 0).unwrap();
    let line = file::format_event(&event);
    assert!(line.starts_with("2026-10-23T16:00:00.000Z [WARNING] event=\"auth.login_failed\""));
    assert_eq!(line.lines().count(), 1);
    assert!(!line.contains('\r'));
    assert!(line.contains("alice\\r\\n"));
    assert_eq!(serde_json::to_value(event).unwrap()["level"], "warning");
}

#[test]
fn file_appends_after_reopening_and_keeps_concurrent_events_intact() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("log/application.log");
    let timestamp = Utc.with_ymd_and_hms(2026, 10, 23, 16, 0, 0).unwrap();
    let journal = Arc::new(Journal::new(file::FileLogStorage::open(&path).unwrap()));
    let threads: Vec<_> = (0..8)
        .map(|thread| {
            let journal = journal.clone();
            std::thread::spawn(move || {
                for index in 0..25 {
                    let mut event = LogEvent::new(Level::Info, "test.concurrent", "Événement")
                        .field("index", thread * 25 + index);
                    event.timestamp = timestamp;
                    journal.write(&event).unwrap();
                }
            })
        })
        .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    drop(journal);
    let mut stopped = events::server_stopped();
    stopped.timestamp = timestamp;
    Journal::new(file::FileLogStorage::open(&path).unwrap())
        .write(&stopped)
        .unwrap();
    let content =
        fs::read_to_string(directory.path().join("log/application-2026-10-23.log")).unwrap();
    assert_eq!(content.lines().count(), 201);
    let mut indices = std::collections::BTreeSet::new();
    for line in content.lines().take(200) {
        assert!(line.contains("[INFO] event=\"test.concurrent\""));
        indices.insert(line.split("\"index\"=").nth(1).unwrap().to_string());
    }
    assert_eq!(indices.len(), 200);
    assert!(content.lines().last().unwrap().contains("server.stopped"));
}

#[test]
fn daily_rotation_uses_event_utc_date_and_preserves_late_events() {
    let directory = tempfile::tempdir().unwrap();
    let storage =
        Arc::new(file::FileLogStorage::open(directory.path().join("server.log")).unwrap());
    let threads: Vec<_> = [
        Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap(),
        Utc.with_ymd_and_hms(2027, 1, 1, 0, 0, 0).unwrap(),
    ]
    .into_iter()
    .map(|timestamp| {
        let storage = storage.clone();
        std::thread::spawn(move || {
            for _ in 0..50 {
                let mut event = events::server_starting();
                event.timestamp = timestamp;
                storage.append(&event).unwrap();
            }
        })
    })
    .collect();
    for thread in threads {
        thread.join().unwrap();
    }
    for date in ["2026-12-31", "2027-01-01"] {
        let content =
            fs::read_to_string(directory.path().join(format!("server-{date}.log"))).unwrap();
        assert_eq!(content.lines().count(), 50);
        assert!(content.lines().all(|line| line.starts_with(date)));
    }
}

#[test]
fn failed_rotation_can_be_retried_without_writing_to_the_wrong_day() {
    let directory = tempfile::tempdir().unwrap();
    let storage = file::FileLogStorage::open(directory.path().join("server.log")).unwrap();
    let tomorrow = Utc::now().date_naive().succ_opt().unwrap();
    let blocked = directory.path().join(format!("server-{tomorrow}.log"));
    fs::create_dir(&blocked).unwrap();
    let mut event = events::server_starting();
    event.timestamp = tomorrow.and_hms_opt(0, 0, 0).unwrap().and_utc();
    assert!(storage.append(&event).is_err());
    fs::remove_dir(&blocked).unwrap();
    storage.append(&event).unwrap();
    assert_eq!(fs::read_to_string(blocked).unwrap().lines().count(), 1);
}

#[test]
fn backend_failures_are_returned_to_the_caller() {
    struct BrokenStorage;
    impl LogStorage for BrokenStorage {
        fn append(&self, _: &LogEvent) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "read-only"))
        }
    }
    let error = Journal::new(BrokenStorage)
        .write(&events::server_starting())
        .unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn session_events_only_follow_completed_authentication_and_real_closures() {
    let storage = RecordingStorage::default();
    let sessions = crate::rights::auth::SessionStore::new(8, 24)
        .with_journal(Arc::new(Journal::new(storage.clone())));
    let challenge = sessions.create_challenge("alice");
    assert!(storage.0.lock().unwrap().is_empty());
    assert_eq!(
        sessions.take_challenge(&challenge).as_deref(),
        Some("alice")
    );
    let session = sessions.create_test_session("alice");
    sessions.get_session(&session).unwrap();
    sessions.remove_session(&session);
    sessions.remove_session(&session);
    let events = storage.0.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].code, "auth.login");
    assert_eq!(events[0].fields["persistent"], "false");
    assert_eq!(events[1].code, "auth.logout");
    assert_eq!(events[1].fields["reason"], "logout");
    for event in events.iter() {
        assert_eq!(event.fields["username"], "alice");
        assert!(!file::format_event(event).contains(&session));
        assert!(!file::format_event(event).contains(&challenge));
    }
}

#[tokio::test]
async fn persistent_login_and_reconnection_are_logged_once_with_their_mode() {
    let directory = tempfile::tempdir().unwrap();
    let store =
        crate::rights::persistent::Store::open(&directory.path().join("persistent.sqlite"), 168)
            .await
            .unwrap();
    let user = crate::rights::users::User::new("alice", "password", vec![]).unwrap();
    let (grant, secret) = store.create(&user).await.unwrap();
    let storage = RecordingStorage::default();
    let sessions = crate::rights::auth::SessionStore::new(8, 24)
        .with_journal(Arc::new(Journal::new(storage.clone())));
    // Les connexions initiales et automatiques utilisent le même point de création.
    let initial = sessions.create_persistent_session(&grant);
    let renewed = sessions.create_persistent_session(&grant);
    let events = storage.0.lock().unwrap();
    assert_eq!(events.len(), 2);
    for event in events.iter() {
        assert_eq!(event.code, "auth.login");
        assert_eq!(event.fields["username"], "alice");
        assert_eq!(event.fields["persistent"], "true");
        let line = file::format_event(event);
        for sensitive in [&secret, &initial, &renewed, &grant.id] {
            assert!(!line.contains(sensitive));
        }
    }
}
