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
//! Transfert des exceptions et de la période. Le modèle local reste autonome.

use super::{
    calendar::{self, group, tagged},
    schedule,
    schedule_link::{linked_target, scheduler_by_name, TRANSFER},
    wire::Client,
};
use crate::{
    context::Context,
    statescheduler::{
        exceptions::{ExceptionCalendar, ExceptionTransition, ScheduleException},
        holidays::{HolidayEntry, Holidays},
    },
};
use chrono::{NaiveTime, Timelike};
use rustbac_client::ClientDataValue as Value;
use rustbac_core::types::{ObjectId, ObjectType, PropertyId, Time};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

fn calendar_id(value: &Value) -> Result<ObjectId, String> {
    let Value::ContextTagged { tag_num: 1, data } = value else {
        return Err("Référence Calendar BACnet invalide.".into());
    };
    let raw = data
        .as_slice()
        .try_into()
        .map_err(|_| "Identifiant Calendar BACnet invalide.")?;
    let object = ObjectId::from_raw(u32::from_be_bytes(raw));
    if object.object_type() != ObjectType::Calendar || object.instance() > super::MAX_INSTANCE {
        return Err("La référence d'exception doit désigner un objet Calendar.".into());
    }
    Ok(object)
}

fn decode_transitions(value: &Value) -> Result<Vec<ExceptionTransition>, String> {
    let Value::Constructed { tag_num: 2, values } = value else {
        return Err("Liste de transitions BACnet invalide.".into());
    };
    let pairs = values.chunks_exact(2);
    if !pairs.remainder().is_empty() {
        return Err("Transition BACnet incomplète.".into());
    }
    pairs
        .map(|pair| {
            let Value::Time(time) = pair[0] else {
                return Err("Heure de transition BACnet attendue.".into());
            };
            let time = NaiveTime::from_hms_milli_opt(
                time.hour.into(),
                time.minute.into(),
                time.second.into(),
                u32::from(time.hundredths) * 10,
            )
            .filter(|_| time.hundredths < 100)
            .ok_or("Heure de transition BACnet invalide.")?;
            Ok(ExceptionTransition {
                time,
                state: schedule::state(pair[1].clone())?,
            })
        })
        .collect()
}

fn priority(value: &Value) -> Result<u8, String> {
    let Value::ContextTagged { tag_num: 3, data } = value else {
        return Err("Priorité d'exception BACnet absente.".into());
    };
    if (1..=4).contains(&data.len()) {
        let mut bytes = [0; 4];
        bytes[4 - data.len()..].copy_from_slice(data);
        let value = u32::from_be_bytes(bytes);
        if (1..=16).contains(&value) {
            return Ok(value as u8);
        }
    }
    Err("Priorité d'exception BACnet hors limites.".into())
}

fn inline_period(value: &Value) -> Result<ExceptionCalendar, String> {
    let Value::Constructed { tag_num: 0, values } = value else {
        return Err("Date d'exception BACnet invalide.".into());
    };
    let [entry] = values.as_slice() else {
        return Err("Une seule entrée de calendrier est attendue.".into());
    };
    let entry = calendar::decode_entry(entry)?;
    match entry {
        HolidayEntry::DateRange {
            start: Some(start),
            end: Some(end),
        } => Ok(ExceptionCalendar::DateRange { start, end }),
        entry => Ok(ExceptionCalendar::Calendar {
            calendar: Holidays {
                name: String::new(),
                entries: vec![entry],
            },
        }),
    }
}

async fn read_calendar(client: &Client, object: ObjectId) -> Result<Holidays, String> {
    let raw = client.read(object, PropertyId::DateList).await?;
    let entries = calendar::values(&raw)
        .iter()
        .map(calendar::decode_entry)
        .collect::<Result<_, _>>()?;
    Ok(Holidays {
        name: format!("calendar:{}", object.instance()),
        entries,
    })
}

async fn read_exceptions(client: &Client, raw: &Value) -> Result<Vec<ScheduleException>, String> {
    let entries = calendar::values(raw).chunks_exact(3);
    if !entries.remainder().is_empty() {
        return Err("Exception_Schedule BACnet incomplet.".into());
    }
    let mut calendars = BTreeMap::<u32, Holidays>::new();
    let mut exceptions = Vec::new();
    for entry in entries {
        let priority = priority(&entry[2])?;
        let transitions = decode_transitions(&entry[1])?;
        let calendar = match &entry[0] {
            Value::ContextTagged { tag_num: 1, .. } => {
                let object = calendar_id(&entry[0])?;
                let calendar = match calendars.entry(object.instance()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(read_calendar(client, object).await?)
                    }
                };
                ExceptionCalendar::Calendar {
                    calendar: calendar.clone(),
                }
            }
            inline => inline_period(inline)?,
        };
        exceptions.push(ScheduleException {
            calendar,
            priority,
            transitions,
        });
    }
    Ok(exceptions)
}

pub(crate) async fn load(context: &Mutex<Context>, name: &str, full: bool) -> Result<(), String> {
    let _transfer = TRANSFER.lock().await;
    let (endpoint, object) = linked_target(name)?;
    load_at(context, name, full, endpoint, object).await
}

async fn load_at(
    context: &Mutex<Context>,
    name: &str,
    full: bool,
    endpoint: std::net::SocketAddrV4,
    object: ObjectId,
) -> Result<(), String> {
    let handle = scheduler_by_name(context, name)?;
    let client = Client::connect(endpoint).await?;
    let weekly = if full {
        Some(schedule::read(&client, object, 0).await?)
    } else {
        None
    };
    let period = client.read(object, PropertyId::EffectivePeriod).await?;
    let period = calendar::decode_range(calendar::values(&period))?;
    let raw = client
        .read_optional(object, PropertyId::ExceptionSchedule)
        .await?
        .unwrap_or(Value::Null);
    let exceptions = read_exceptions(&client, &raw).await?;
    if !Arc::ptr_eq(&handle, &scheduler_by_name(context, name)?) {
        return Err("Le StateScheduler a été rechargé pendant la lecture BACnet.".into());
    }
    let result = handle.lock().unwrap().edit_and_save(name, |staged| {
        let mut scheduler = staged.lock().unwrap();
        let states: std::collections::BTreeSet<_> = exceptions
            .iter()
            .flat_map(|exception| {
                exception
                    .transitions
                    .iter()
                    .filter_map(|transition| transition.state)
            })
            .collect();
        scheduler.configure_exceptions(exceptions, Some(period))?;
        if let Some(weekly) = weekly {
            super::schedule_link::load_week(&mut scheduler, &weekly)?;
            scheduler.preserve_null_default = weekly.default.is_none();
        }
        for state in states {
            if scheduler.get_state_def(state).is_none() {
                let mut label = format!("État BACnet {state}");
                while scheduler
                    .states
                    .iter()
                    .any(|entry| entry.name.eq_ignore_ascii_case(&label))
                {
                    label.push('*');
                }
                scheduler.add_state(state, label, "#667eea".into(), false)?;
            }
        }
        Ok(())
    });
    result
}

fn encode_transition(
    transition: &ExceptionTransition,
    reference: &Value,
) -> Result<[Value; 2], String> {
    let time = transition.time;
    let state = encoded_state(transition.state, reference)?;
    Ok([
        Value::Time(Time {
            hour: time.hour() as u8,
            minute: time.minute() as u8,
            second: time.second() as u8,
            hundredths: (time.nanosecond() / 10_000_000) as u8,
        }),
        state,
    ])
}

fn encoded_state(state: Option<i32>, reference: &Value) -> Result<Value, String> {
    Ok(
        match super::schedule_link::encode_state(state, reference)? {
            rustbac_core::types::DataValue::Null => Value::Null,
            rustbac_core::types::DataValue::Signed(value) => Value::Signed(value),
            rustbac_core::types::DataValue::Unsigned(value) => Value::Unsigned(value),
            rustbac_core::types::DataValue::Enumerated(value) => Value::Enumerated(value),
            rustbac_core::types::DataValue::Boolean(value) => Value::Boolean(value),
            _ => return Err("Type d'état BACnet non pris en charge.".into()),
        },
    )
}

fn calendar_entries(calendar: &Holidays) -> Result<Vec<Value>, String> {
    calendar
        .entries
        .iter()
        .map(calendar::encode_entry)
        .collect()
}

fn encode_exceptions(
    exceptions: &[ScheduleException],
    holidays: Option<&Holidays>,
    reference: &Value,
) -> Result<(Vec<Value>, BTreeMap<u32, Vec<Value>>), String> {
    let mut events = Vec::new();
    let mut calendars = BTreeMap::new();
    for exception in exceptions {
        let periods = match &exception.calendar {
            ExceptionCalendar::DateRange { start, end } => vec![group(
                0,
                vec![calendar::encode_entry(&HolidayEntry::DateRange {
                    start: Some(*start),
                    end: Some(*end),
                })?],
            )],
            ExceptionCalendar::Holidays => {
                calendar_entries(holidays.ok_or("Aucun calendrier Holidays associé.")?)?
                    .into_iter()
                    .map(|value| group(0, vec![value]))
                    .collect()
            }
            ExceptionCalendar::Calendar { calendar } => {
                let values = calendar_entries(calendar)?;
                if let Some(instance) = calendar.name.strip_prefix("calendar:") {
                    let instance: u32 = instance
                        .parse()
                        .map_err(|_| "Instance Calendar BACnet invalide.")?;
                    if instance > super::MAX_INSTANCE {
                        return Err("Instance Calendar BACnet hors limites.".into());
                    }
                    if let Some(previous) = calendars.insert(instance, values.clone()) {
                        if previous != values {
                            return Err(format!("Plusieurs listes de dates se contredisent pour Calendar {instance}."));
                        }
                    }
                    let obj = ObjectId::new(ObjectType::Calendar, instance);
                    vec![tagged(1, obj.raw().to_be_bytes())]
                } else {
                    values
                        .into_iter()
                        .map(|value| group(0, vec![value]))
                        .collect()
                }
            }
        };
        let transitions = exception
            .transitions
            .iter()
            .map(|entry| encode_transition(entry, reference))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        let transitions = group(2, transitions);
        for period in periods {
            events.extend([period, transitions.clone(), tagged(3, [exception.priority])]);
        }
    }
    Ok((events, calendars))
}

struct Write {
    object: ObjectId,
    property: PropertyId,
    values: Vec<Value>,
    packet: Vec<u8>,
}

impl Write {
    fn new(object: ObjectId, property: PropertyId, values: Vec<Value>) -> Result<Self, String> {
        let wire = values
            .iter()
            .map(calendar::wire_value)
            .collect::<Result<Vec<_>, _>>()?;
        let packet = Client::prepare_write(object, property, &wire)?;
        Ok(Self {
            object,
            property,
            values,
            packet,
        })
    }

    fn label(&self) -> String {
        super::address::PropertyPoint {
            object: self.object,
            property: self.property,
        }
        .address()
    }

    async fn apply(&self, client: &Client) -> Result<(), String> {
        client.send_write(&self.packet).await?;
        let value = client
            .read(self.object, self.property)
            .await
            .map_err(|error| format!("Écriture acquittée, relecture impossible : {error}"))?;
        let read = calendar::values(&value);
        let same = match self.property {
            PropertyId::EffectivePeriod => {
                calendar::decode_range(read)? == calendar::decode_range(&self.values)?
            }
            PropertyId::ExceptionSchedule => same_events(read, &self.values)?,
            PropertyId::ScheduleDefault => self.values.as_slice() == std::slice::from_ref(&value),
            _ => read == self.values,
        };
        if !same {
            return Err("Écriture acquittée, la valeur relue diffère.".into());
        }
        Ok(())
    }
}

/// Compare les priorités numériquement, quelle que soit leur largeur d'encodage.
fn same_events(actual: &[Value], expected: &[Value]) -> Result<bool, String> {
    if actual.len() != expected.len() {
        return Ok(false);
    }
    for (left, right) in actual.chunks_exact(3).zip(expected.chunks_exact(3)) {
        if left[..2] != right[..2] || priority(&left[2])? != priority(&right[2])? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Prépare la semaine et l'état par défaut avant que la publication touche l'équipement.
async fn plan_week(
    client: &Client,
    object: ObjectId,
    week: &[super::schedule_link::Day; 7],
    state: Option<i32>,
    default: &Value,
    reference: &Value,
    writes: &mut Vec<Write>,
) -> Result<(), String> {
    let desired_default = encoded_state(state, reference)?;
    if &desired_default != default {
        writes.push(Write::new(
            object,
            PropertyId::ScheduleDefault,
            vec![desired_default],
        )?);
    }
    let remote = client
        .read_optional(object, PropertyId::WeeklySchedule)
        .await?;
    if let Some(remote) = remote {
        let days = week
            .iter()
            .map(|day| {
                let mut values = Vec::with_capacity(day.len() * 2);
                for &(minute, state) in day {
                    values.push(Value::Time(Time {
                        hour: (minute / 60) as u8,
                        minute: (minute % 60) as u8,
                        second: 0,
                        hundredths: 0,
                    }));
                    values.push(encoded_state(state, reference)?);
                }
                Ok(group(0, values))
            })
            .collect::<Result<Vec<_>, String>>()?;
        if calendar::values(&remote) != days {
            writes.push(Write::new(object, PropertyId::WeeklySchedule, days)?);
        }
    } else if week
        .iter()
        .flatten()
        .any(|&(_, value)| value.is_some() && value != state)
    {
        return Err("L'équipement ne prend pas en charge Weekly_Schedule mais le planning local contient des plages hebdomadaires.".into());
    }
    Ok(())
}

pub(crate) async fn publish(
    context: &Mutex<Context>,
    name: &str,
    write_calendars: bool,
    full: bool,
) -> Result<(), String> {
    let _transfer = TRANSFER.lock().await;
    let (endpoint, object) = linked_target(name)?;
    publish_at(context, name, write_calendars, full, endpoint, object).await
}

async fn publish_at(
    context: &Mutex<Context>,
    name: &str,
    write_calendars: bool,
    full: bool,
    endpoint: std::net::SocketAddrV4,
    object: ObjectId,
) -> Result<(), String> {
    let handle = scheduler_by_name(context, name)?;
    let (exceptions, period, holidays, weekly) = {
        let scheduler = handle.lock().unwrap();
        (
            scheduler.exceptions.clone(),
            scheduler.effective_period.unwrap_or_default(),
            scheduler
                .holidays_ref
                .as_ref()
                .map(|calendar| calendar.lock().unwrap().clone()),
            if full {
                if scheduler
                    .intervals
                    .iter()
                    .any(|entry| entry.start_date.is_some() || entry.end_date.is_some())
                    || !scheduler.holidays_interval.is_empty()
                {
                    return Err("Les plages datées et fériées de l’ancien modèle local doivent être représentées comme exceptions horaires pour être publiées en BACnet.".into());
                }
                Some((
                    super::schedule_link::convert_week(&scheduler, None)?,
                    scheduler.get_default_state(),
                ))
            } else {
                None
            },
        )
    };
    let client = Client::connect(endpoint).await?;
    let default = client.read(object, PropertyId::ScheduleDefault).await?;
    let reference = if matches!(default, Value::Null) {
        client.read(object, PropertyId::PresentValue).await?
    } else {
        default.clone()
    };
    let (events, calendars) = encode_exceptions(&exceptions, holidays.as_ref(), &reference)?;
    let remote_events = client
        .read_optional(object, PropertyId::ExceptionSchedule)
        .await?;
    let remote_period = client.read(object, PropertyId::EffectivePeriod).await?;
    let mut writes = Vec::new();
    if let Some((week, state)) = weekly {
        plan_week(
            &client,
            object,
            &week,
            state,
            &default,
            &reference,
            &mut writes,
        )
        .await?;
    }
    for (instance, values) in calendars {
        let calendar = ObjectId::new(ObjectType::Calendar, instance);
        let remote = client.read(calendar, PropertyId::DateList).await?;
        if calendar::values(&remote) != values {
            if !write_calendars {
                return Err(format!("Calendar {instance} diffère. Autorisez explicitement la mise à jour des calendriers partagés."));
            }
            writes.push(Write::new(calendar, PropertyId::DateList, values)?);
        }
    }
    match remote_events {
        Some(remote) if !same_events(calendar::values(&remote), &events)? => {
            writes.push(Write::new(object, PropertyId::ExceptionSchedule, events)?);
        }
        None if !events.is_empty() => {
            return Err("L'équipement ne prend pas en charge Exception_Schedule.".into())
        }
        _ => {}
    }
    if calendar::decode_range(calendar::values(&remote_period))? != period {
        writes.push(Write::new(
            object,
            PropertyId::EffectivePeriod,
            calendar::encode_range(period)?,
        )?);
    }
    if !Arc::ptr_eq(&handle, &scheduler_by_name(context, name)?) {
        return Err(
            "Le StateScheduler a été rechargé pendant la préparation de la publication BACnet."
                .into(),
        );
    }
    let mut verified = Vec::new();
    for write in writes {
        let label = write.label();
        if let Err(error) = write.apply(&client).await {
            let previous = if verified.is_empty() {
                "aucune".into()
            } else {
                verified.join(", ")
            };
            return Err(format!(
                "{label} : {error} Propriétés déjà vérifiées : {previous}."
            ));
        }
        verified.push(label);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le pair UDP encode ses réponses indépendamment du codec du driver.
    #[tokio::test]
    async fn acquisition_bacnet_calendar_and_exceptions_round_trip() {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let addr = match socket.local_addr().unwrap() {
            std::net::SocketAddr::V4(addr) => addr,
            _ => unreachable!(),
        };
        let calendar = ObjectId::new(ObjectType::Calendar, 10);
        let schedule = ObjectId::new(ObjectType::Schedule, 12);
        // Calendar [1], transitions [2] (état énuméré puis NULL), priorité [3].
        let event_bytes = [
            0x1c, 1, 128, 0, 10, 0x2e, 0xb4, 9, 0, 15, 25, 0x91, 4, 0xb4, 12, 0, 0, 0, 0, 0x2f,
            0x39, 2,
        ];
        let dates = [0x2b, 1, 6, 1];
        let fixture = tokio::spawn(async move {
            let mut packet = [0; 128];
            let (len, peer) = socket.recv_from(&mut packet).await.unwrap();
            assert_eq!(packet[16], 23);
            assert_eq!(&packet[11..15], &calendar.raw().to_be_bytes());
            let mut ack = vec![0x81, 0x0a, 0, 0, 1, 0, 0x30, packet[8], 12];
            ack.extend_from_slice(&packet[10..len]);
            ack.push(0x3e);
            ack.extend_from_slice(&dates);
            ack.push(0x3f);
            ack[3] = ack.len() as u8;
            socket.send_to(&ack, peer).await.unwrap();

            let (len, peer) = socket.recv_from(&mut packet).await.unwrap();
            assert_eq!(packet[16], 38);
            assert_eq!(&packet[11..15], &schedule.raw().to_be_bytes());
            assert_eq!(&packet[18..len - 1], &event_bytes);
            let ack = [0x81, 0x0a, 0, 9, 1, 0, 0x20, packet[8], 15];
            socket.send_to(&ack, peer).await.unwrap();

            let (len, peer) = socket.recv_from(&mut packet).await.unwrap();
            assert_eq!(packet[16], 38);
            let mut ack = vec![0x81, 0x0a, 0, 0, 1, 0, 0x30, packet[8], 12];
            ack.extend_from_slice(&packet[10..len]);
            ack.push(0x3e);
            ack.extend_from_slice(&event_bytes);
            ack.push(0x3f);
            ack[3] = ack.len() as u8;
            socket.send_to(&ack, peer).await.unwrap();
        });

        let client = Client::connect(addr).await.unwrap();
        let value = group(
            3,
            vec![
                tagged(1, calendar.raw().to_be_bytes()),
                group(
                    2,
                    vec![
                        Value::Time(Time {
                            hour: 9,
                            minute: 0,
                            second: 15,
                            hundredths: 25,
                        }),
                        Value::Enumerated(4),
                        Value::Time(Time {
                            hour: 12,
                            minute: 0,
                            second: 0,
                            hundredths: 0,
                        }),
                        Value::Null,
                    ],
                ),
                tagged(3, [0, 2]),
            ],
        );
        let entries = read_exceptions(&client, &value).await.unwrap();
        assert_eq!(entries[0].priority, 2);
        assert_eq!(entries[0].transitions[1].state, None);
        let (values, calendars) = encode_exceptions(&entries, None, &Value::Enumerated(0)).unwrap();
        assert_eq!(calendars[&10], vec![tagged(2, [1, 6, 1])]);
        let write = Write::new(schedule, PropertyId::ExceptionSchedule, values).unwrap();
        write.apply(&client).await.unwrap();
        fixture.await.unwrap();
    }

    #[tokio::test]
    async fn acquisition_bacnet_prepares_week_and_default_in_full_publication() {
        let socket = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let std::net::SocketAddr::V4(endpoint) = socket.local_addr().unwrap() else {
            unreachable!()
        };
        let object = ObjectId::new(ObjectType::Schedule, 12);
        let fixture = tokio::spawn(async move {
            let mut packet = [0; 128];
            let (len, peer) = socket.recv_from(&mut packet).await.unwrap();
            assert_eq!(packet[16], 123);
            let mut ack = vec![0x81, 0x0a, 0, 0, 1, 0, 0x30, packet[8], 12];
            ack.extend_from_slice(&packet[10..len]);
            ack.push(0x3e);
            ack.extend_from_slice(&[0x0e, 0x0f].repeat(7));
            ack.push(0x3f);
            ack[3] = ack.len() as u8;
            socket.send_to(&ack, peer).await.unwrap();
        });
        let client = Client::connect(endpoint).await.unwrap();
        let mut week: [super::super::schedule_link::Day; 7] = std::array::from_fn(|_| Vec::new());
        week[0] = vec![(480, Some(2)), (1080, None)];
        let remote_default = Value::Enumerated(0);
        let mut writes = Vec::new();
        plan_week(
            &client,
            object,
            &week,
            Some(1),
            &remote_default,
            &remote_default,
            &mut writes,
        )
        .await
        .unwrap();
        fixture.await.unwrap();
        assert_eq!(writes.len(), 2);
        assert_eq!(writes[0].property, PropertyId::ScheduleDefault);
        assert_eq!(writes[0].values, vec![Value::Enumerated(1)]);
        assert_eq!(writes[1].property, PropertyId::WeeklySchedule);
        assert!(
            matches!(&writes[1].values[0], Value::Constructed { values, .. }
            if values[1] == Value::Enumerated(2) && values[3] == Value::Null)
        );
    }

    #[test]
    fn acquisition_bacnet_preserves_explicit_null_default_after_reload() {
        use crate::statescheduler::statescheduler::StateScheduler;
        let mut schedule = StateScheduler::default();
        schedule
            .add_state(1, "Marche".into(), "#000000".into(), false)
            .unwrap();
        schedule.preserve_null_default = true;
        let json = schedule.to_json().unwrap();
        let mut reloaded = StateScheduler::default();
        reloaded.load_from_json(&json).unwrap();
        assert_eq!(reloaded.get_default_state(), None);
    }

    #[test]
    fn acquisition_bacnet_effective_period_with_open_start_round_trip() {
        let end = chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let period = crate::statescheduler::exceptions::EffectivePeriod {
            start: None,
            end: Some(end),
        };
        let values = calendar::encode_range(period).unwrap();
        assert_eq!(calendar::decode_range(&values).unwrap(), period);
    }
}

#[cfg(test)]
#[path = "exception_transfer_tests.rs"]
mod full_transfer_tests;
