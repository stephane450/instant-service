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
//! Scénarios de transfert complet avec un pair BACnet/IP indépendant.

use super::*;
use crate::{
    context::Context,
    statescheduler::statescheduler::{StateScheduler, TimeOfDay, WeekDay},
};
use std::{collections::BTreeMap, net::SocketAddrV4};
use tokio::{net::UdpSocket, task::JoinHandle};

const SCHEDULE: u32 = (17 << 22) | 4;
const CALENDAR_ONE: u32 = (6 << 22) | 10;
const CALENDAR_TWO: u32 = (6 << 22) | 11;
const DEFAULT: u8 = 174;
const WEEK: u8 = 123;
const EXCEPTIONS: u8 = 38;
const PERIOD: u8 = 32;
const DATES: u8 = 23;

type Property = (u32, u8);
type Properties = BTreeMap<Property, Vec<u8>>;

#[derive(Clone, Copy)]
enum Fault {
    None,
    DropRead(Property),
    DropAck(Property),
    DropReadAfterWrite(Property),
}

struct Device {
    endpoint: SocketAddrV4,
    properties: Arc<Mutex<Properties>>,
    writes: Arc<Mutex<Vec<Property>>>,
    task: JoinHandle<()>,
}

impl Device {
    async fn start(properties: Properties, fault: Fault) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let std::net::SocketAddr::V4(endpoint) = socket.local_addr().unwrap() else {
            unreachable!()
        };
        let properties = Arc::new(Mutex::new(properties));
        let writes = Arc::new(Mutex::new(Vec::new()));
        let data = properties.clone();
        let record = writes.clone();
        let task = tokio::spawn(async move {
            let mut packet = [0; 1476];
            loop {
                let (size, peer) = socket.recv_from(&mut packet).await.unwrap();
                assert!(size >= 17);
                assert_eq!(packet[10], 0x0c);
                assert_eq!(packet[15], 0x19);
                let key = (
                    u32::from_be_bytes(packet[11..15].try_into().unwrap()),
                    packet[16],
                );
                let invoke = packet[8];
                let mut reply = vec![0x81, 0x0a, 0, 0, 1, 0];
                match packet[9] {
                    12 => {
                        if matches!(fault, Fault::DropRead(property) if property == key)
                            || matches!(fault, Fault::DropReadAfterWrite(property)
                                if property == key && record.lock().unwrap().contains(&key))
                        {
                            continue;
                        }
                        let value = data
                            .lock()
                            .unwrap()
                            .get(&key)
                            .cloned()
                            .expect("propriété inconnue du pair de test");
                        reply.extend([0x30, invoke, 12]);
                        reply.extend_from_slice(&packet[10..17]);
                        reply.push(0x3e);
                        reply.extend(value);
                        reply.push(0x3f);
                    }
                    15 => {
                        assert_eq!(packet[17], 0x3e);
                        assert_eq!(packet[size - 1], 0x3f);
                        record.lock().unwrap().push(key);
                        data.lock()
                            .unwrap()
                            .insert(key, packet[18..size - 1].to_vec());
                        if matches!(fault, Fault::DropAck(property) if property == key) {
                            continue;
                        }
                        reply.extend([0x20, invoke, 15]);
                    }
                    service => panic!("Service inattendu : {service}"),
                }
                let length = (reply.len() as u16).to_be_bytes();
                reply[2..4].copy_from_slice(&length);
                socket.send_to(&reply, peer).await.unwrap();
            }
        });
        Self {
            endpoint,
            properties,
            writes,
            task,
        }
    }

    fn assert_writes(&self, expected: &[Property]) {
        assert_eq!(self.writes.lock().unwrap().as_slice(), expected);
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn event(calendar: u32, start: u8, end: u8, state: u8, priority: u8) -> Vec<u8> {
    let mut value = vec![0x1c];
    value.extend(calendar.to_be_bytes());
    value.extend([
        0x2e, 0xb4, start, 0, 5, 25, 0x91, state, 0xb4, end, 0, 0, 0, 0, 0x2f, 0x39, priority,
    ]);
    value
}

fn schedule_properties() -> Properties {
    let mut week = vec![
        0x0e, 0xb4, 0, 0, 0, 0, 0, 0xb4, 8, 0, 0, 0, 0x91, 1, 0xb4, 12, 0, 0, 0, 0, 0xb4, 15, 0, 0,
        0, 0x91, 2, 0xb4, 18, 0, 0, 0, 0, 0x0f,
    ];
    week.extend([0x0e, 0xb4, 0, 0, 0, 0, 0, 0x0f].repeat(6));
    let mut events = event(CALENDAR_ONE, 9, 14, 3, 8);
    events.extend(event(CALENDAR_TWO, 10, 11, 4, 2));
    events.extend(event(CALENDAR_ONE, 10, 12, 5, 2));
    BTreeMap::from([
        ((SCHEDULE, 85), vec![0x91, 7]),
        ((SCHEDULE, DEFAULT), vec![0x91, 7]),
        ((SCHEDULE, WEEK), week),
        ((SCHEDULE, EXCEPTIONS), events),
        (
            (SCHEDULE, PERIOD),
            vec![0xa4, 126, 1, 5, 1, 0xa4, 126, 1, 31, 6],
        ),
        ((CALENDAR_ONE, DATES), vec![0x0c, 126, 1, 5, 1]),
        ((CALENDAR_TWO, DATES), vec![0x2b, 1, 1, 1]),
    ])
}

fn empty_properties() -> Properties {
    BTreeMap::from([
        ((SCHEDULE, 85), vec![0x91, 0]),
        ((SCHEDULE, DEFAULT), vec![0x91, 0]),
        ((SCHEDULE, WEEK), [0x0e, 0x0f].repeat(7)),
        ((SCHEDULE, EXCEPTIONS), vec![]),
        ((SCHEDULE, PERIOD), [0xa4, 255, 255, 255, 255].repeat(2)),
        ((CALENDAR_ONE, DATES), vec![]),
        ((CALENDAR_TWO, DATES), vec![]),
    ])
}

struct Local {
    context: Mutex<Context>,
    file: tempfile::TempDir,
}

impl Local {
    fn new() -> Self {
        let file = tempfile::tempdir().unwrap();
        let mut scheduler = StateScheduler::default();
        scheduler
            .load_from_file(file.path().join("agenda.json").to_str().unwrap())
            .unwrap();
        scheduler
            .add_state(99, "Initial".into(), "#000000".into(), true)
            .unwrap();
        scheduler.save().unwrap();
        let this = Self {
            context: Mutex::new(Context::new()),
            file,
        };
        this.install(scheduler);
        this
    }

    fn install(&self, scheduler: StateScheduler) {
        self.context
            .lock()
            .unwrap()
            .statescheduler_registry
            .lock()
            .unwrap()
            .insert("agenda".into(), Arc::new(Mutex::new(scheduler)));
    }

    fn path(&self) -> std::path::PathBuf {
        self.file.path().join("agenda.json")
    }

    fn restart(&mut self) {
        let mut scheduler = StateScheduler::default();
        scheduler
            .load_from_file(self.path().to_str().unwrap())
            .unwrap();
        self.context = Mutex::new(Context::new());
        self.install(scheduler);
    }

    async fn load(&self, device: &Device) -> Result<(), String> {
        load_at(
            &self.context,
            "agenda",
            true,
            device.endpoint,
            ObjectId::from_raw(SCHEDULE),
        )
        .await
    }

    async fn publish(&self, device: &Device, calendars: bool) -> Result<(), String> {
        publish_at(
            &self.context,
            "agenda",
            calendars,
            true,
            device.endpoint,
            ObjectId::from_raw(SCHEDULE),
        )
        .await
    }
}

#[tokio::test]
async fn acquisition_bacnet_full_round_trip_after_restart() {
    let source = Device::start(schedule_properties(), Fault::None).await;
    let mut local = Local::new();
    local.load(&source).await.unwrap();
    local.restart();
    {
        let handle = scheduler_by_name(&local.context, "agenda").unwrap();
        let scheduler = handle.lock().unwrap();
        assert_eq!(scheduler.get_default_state(), Some(7));
        for (day, date, hour, minute, expected) in [
            (WeekDay::Monday, 5, 7, 59, None),
            (WeekDay::Monday, 5, 8, 0, Some(1)),
            (WeekDay::Monday, 5, 9, 1, Some(3)),
            (WeekDay::Monday, 5, 10, 1, Some(4)),
            (WeekDay::Monday, 5, 11, 0, Some(5)),
            (WeekDay::Monday, 5, 12, 0, Some(3)),
            (WeekDay::Monday, 5, 14, 0, None),
            (WeekDay::Monday, 5, 15, 0, Some(2)),
            (WeekDay::Monday, 5, 18, 0, None),
            (WeekDay::Tuesday, 6, 0, 0, None),
            (WeekDay::Friday, 2, 10, 1, Some(7)),
        ] {
            let date = chrono::NaiveDate::from_ymd_opt(2026, 1, date).unwrap();
            assert_eq!(
                scheduler.get_state_at_date(day, TimeOfDay::new(hour, minute), date),
                expected
            );
        }
    }
    {
        use chrono::{Local, TimeZone};
        let at = Local
            .with_ymd_and_hms(2026, 1, 6, 0, 0, 0)
            .single()
            .unwrap();
        let handle = scheduler_by_name(&local.context, "agenda").unwrap();
        assert_eq!(handle.lock().unwrap().get_state_at_instant(at), Some(7));
    }
    let target = Device::start(empty_properties(), Fault::None).await;
    local.publish(&target, true).await.unwrap();
    target.assert_writes(&[
        (SCHEDULE, DEFAULT),
        (SCHEDULE, WEEK),
        (CALENDAR_ONE, DATES),
        (CALENDAR_TWO, DATES),
        (SCHEDULE, EXCEPTIONS),
        (SCHEDULE, PERIOD),
    ]);
    let expected = schedule_properties();
    let actual = target.properties.lock().unwrap();
    for property in [
        (SCHEDULE, DEFAULT),
        (SCHEDULE, WEEK),
        (SCHEDULE, EXCEPTIONS),
        (SCHEDULE, PERIOD),
        (CALENDAR_ONE, DATES),
        (CALENDAR_TWO, DATES),
    ] {
        assert_eq!(actual[&property], expected[&property], "{property:?}");
    }
}

#[tokio::test]
async fn acquisition_bacnet_failed_last_calendar_read_preserves_local_config() {
    let source = Device::start(
        schedule_properties(),
        Fault::DropRead((CALENDAR_TWO, DATES)),
    )
    .await;
    let local = Local::new();
    let before = std::fs::read(local.path()).unwrap();
    let error = local.load(&source).await.unwrap_err();
    assert!(error.contains("calendar:11/date-list"), "{error}");
    let handle = scheduler_by_name(&local.context, "agenda").unwrap();
    assert_eq!(handle.lock().unwrap().get_default_state(), Some(99));
    assert_eq!(std::fs::read(local.path()).unwrap(), before);
    source.assert_writes(&[]);
}

#[tokio::test]
async fn acquisition_bacnet_refused_shared_calendar_prevents_all_writes() {
    let source = Device::start(schedule_properties(), Fault::None).await;
    let local = Local::new();
    local.load(&source).await.unwrap();
    let mut properties = empty_properties();
    properties.insert((CALENDAR_ONE, DATES), vec![0x0c, 126, 1, 9, 5]);
    // Un deuxième Schedule utilise le même calendrier sur cet équipement.
    properties.insert(
        ((17 << 22) | 5, EXCEPTIONS),
        event(CALENDAR_ONE, 8, 18, 1, 4),
    );
    let target = Device::start(properties.clone(), Fault::None).await;
    let error = local.publish(&target, false).await.unwrap_err();
    assert!(error.contains("Calendar 10"), "{error}");
    target.assert_writes(&[]);
    assert_eq!(*target.properties.lock().unwrap(), properties);
}

#[tokio::test]
async fn acquisition_bacnet_publication_stops_after_lost_ack_or_failed_readback() {
    let source = Device::start(schedule_properties(), Fault::None).await;
    let local = Local::new();
    local.load(&source).await.unwrap();
    let week = (SCHEDULE, WEEK);
    // L'équipement applique la requête même lorsque la confirmation est perdue.
    for (fault, detail) in [
        (Fault::DropAck(week), "indéterminé"),
        (Fault::DropReadAfterWrite(week), "relecture impossible"),
    ] {
        let target = Device::start(empty_properties(), fault).await;
        let error = local.publish(&target, true).await.unwrap_err();
        for fragment in [
            "schedule:4/weekly-schedule",
            "schedule:4/schedule-default",
            detail,
        ] {
            assert!(error.contains(fragment), "{error}");
        }
        target.assert_writes(&[(SCHEDULE, DEFAULT), week]);
        assert_eq!(
            target.properties.lock().unwrap()[&week],
            schedule_properties()[&week]
        );
        // La relance ne réécrit pas les propriétés déjà appliquées sur l'équipement.
        let after_failure = target.properties.lock().unwrap().clone();
        let recovered = Device::start(after_failure, Fault::None).await;
        local.publish(&recovered, true).await.unwrap();
        recovered.assert_writes(&[
            (CALENDAR_ONE, DATES),
            (CALENDAR_TWO, DATES),
            (SCHEDULE, EXCEPTIONS),
            (SCHEDULE, PERIOD),
        ]);
    }
}

#[tokio::test]
async fn acquisition_bacnet_weekly_subminute_round_trip_after_restart() {
    let mut properties = schedule_properties();
    let week = properties.get_mut(&(SCHEDULE, WEEK)).unwrap();
    // Lundi, état 1 de 08:00:15.25 à 08:00:45.50.
    week[10..12].copy_from_slice(&[15, 25]);
    week[15..19].copy_from_slice(&[8, 0, 45, 50]);
    let expected_week = week.clone();
    let source = Device::start(properties, Fault::None).await;
    let mut local = Local::new();
    local.load(&source).await.unwrap();
    local.restart();

    {
        let handle = scheduler_by_name(&local.context, "agenda").unwrap();
        let scheduler = handle.lock().unwrap();
        let date = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
        for (time, expected) in [
            ("08:00:15.24", None),
            ("08:00:15.25", Some(1)),
            ("08:00:45.49", Some(1)),
            ("08:00:45.50", None),
        ] {
            assert_eq!(
                scheduler.get_state_at_date(WeekDay::Monday, TimeOfDay::parse(time).unwrap(), date),
                expected,
                "{time}",
            );
        }
    }

    let target = Device::start(empty_properties(), Fault::None).await;
    local.publish(&target, true).await.unwrap();
    assert_eq!(
        target.properties.lock().unwrap()[&(SCHEDULE, WEEK)],
        expected_week
    );
}

#[test]
fn acquisition_bacnet_publication_preserves_scalar_application_tags() {
    for (state, reference, expected) in [
        (Some(1), Value::Boolean(false), vec![0x11]),
        (Some(2), Value::Enumerated(0), vec![0x91, 2]),
        (Some(-1), Value::Signed(0), vec![0x31, 255]),
        (Some(2), Value::Unsigned(0), vec![0x21, 2]),
        (None, Value::Unsigned(0), vec![0]),
    ] {
        let wire = Write::new(
            ObjectId::from_raw(SCHEDULE),
            PropertyId::ScheduleDefault,
            vec![encoded_state(state, &reference).unwrap()],
        )
        .unwrap();
        let mut property_value = vec![0x3e];
        property_value.extend(expected);
        property_value.push(0x3f);
        assert!(wire.packet.ends_with(&property_value));
    }
}

#[tokio::test]
async fn acquisition_bacnet_incompatible_boolean_rejects_all_writes() {
    let source = Device::start(schedule_properties(), Fault::None).await;
    let local = Local::new();
    local.load(&source).await.unwrap();
    let mut properties = empty_properties();
    properties.insert((SCHEDULE, DEFAULT), vec![0x10]);
    let target = Device::start(properties.clone(), Fault::None).await;
    let error = local.publish(&target, true).await.unwrap_err();
    assert!(error.contains("incompatible"), "{error}");
    target.assert_writes(&[]);
    assert_eq!(*target.properties.lock().unwrap(), properties);
}

#[tokio::test]
async fn acquisition_bacnet_empty_day_releases_previous_day_at_midnight() {
    use chrono::{Local as Clock, TimeZone};

    for (wire_default, expected) in [(vec![0x91, 7], Some(7)), (vec![0], None)] {
        let mut properties = schedule_properties();
        properties.insert((SCHEDULE, DEFAULT), wire_default);
        let week = properties.get_mut(&(SCHEDULE, WEEK)).unwrap();
        let monday = week.len() - 6 * 8;
        // On termine le lundi avec l'état 2 et on laisse le mardi entièrement vide.
        drop(week.splice(monday - 7..monday + 8, [0x0f, 0x0e, 0x0f]));
        let source = Device::start(properties, Fault::None).await;
        let mut local = Local::new();
        local.load(&source).await.unwrap();
        local.restart();
        let handle = scheduler_by_name(&local.context, "agenda").unwrap();
        let scheduler = handle.lock().unwrap();
        let before = Clock
            .with_ymd_and_hms(2026, 1, 5, 23, 59, 59)
            .single()
            .unwrap();
        let midnight = Clock
            .with_ymd_and_hms(2026, 1, 6, 0, 0, 0)
            .single()
            .unwrap();
        assert_eq!(scheduler.get_state_at_instant(before), Some(2));
        assert_eq!(scheduler.get_state_at_instant(midnight), expected);
    }
}
