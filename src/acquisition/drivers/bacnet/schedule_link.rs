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
//! Charge ou publie l'hebdomadaire du StateScheduler via sa connexion BACnet liée.
//! Ce module convertit les intervalles locaux et vérifie les écritures par relecture.

use super::{address::Address, parse_config, schedule, wire::Client, MAX_INSTANCE};
use crate::{
    acquisition::{
        config::{AcquisitionConnections, AcquisitionMappings},
        model::{ConnectionConfig, MappingDirection, MappingEntry},
    },
    context::Context,
    statescheduler::statescheduler::{
        ImportedWeeklySchedule, StateDefinition, StateInterval, StateScheduler, TimeOfDay, WeekDay,
        WeeklyTransition,
    },
};
use chrono::{NaiveTime, Timelike};
use rustbac_client::ClientDataValue;
use rustbac_core::types::{DataValue, ObjectId, ObjectType, PropertyId, Time};
use std::{
    collections::HashSet,
    net::SocketAddrV4,
    sync::{Arc, Mutex},
};

pub(super) static TRANSFER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(super) type Day = Vec<(u16, Option<i32>)>;

pub(crate) fn mapped_object(
    connection: &ConnectionConfig,
    mapping: &MappingEntry,
) -> Option<ObjectId> {
    if connection.protocol != "bacnet_ip" {
        return None;
    }
    match Address::parse(&mapping.address).ok()? {
        Address::Schedule(object) => Some(object),
        Address::Property(_) => None,
    }
}

/// Recense les liens configurés en un passage, indépendamment de la disponibilité du relevé.
pub(crate) fn linked_names() -> HashSet<String> {
    crate::acquisition::changes::with_snapshot(|(connections, mappings)| {
        let bacnet_connections: HashSet<_> = connections
            .connections
            .iter()
            .filter(|connection| connection.protocol == "bacnet_ip")
            .map(|connection| connection.id.as_str())
            .collect();
        mappings
            .mappings
            .into_iter()
            .filter(|mapping| {
                mapping.direction == MappingDirection::Read
                    && bacnet_connections.contains(mapping.connection_id.as_str())
                    && matches!(Address::parse(&mapping.address), Ok(Address::Schedule(_)))
            })
            .map(|mapping| mapping.context_path)
            .collect()
    })
    .unwrap_or_default()
}

/// Convertit l'ancien lien de connexion en ligne de mapping stable.
pub(crate) fn legacy_mapping(connection: &ConnectionConfig) -> Option<MappingEntry> {
    if connection.protocol != "bacnet_ip" {
        return None;
    }
    let raw = connection.config.get("schedule_instance")?;
    let instance = raw.as_u64().or_else(|| raw.as_str()?.parse().ok())?;
    let target = connection.config.get("state_scheduler")?.as_str()?.trim();
    if instance > u64::from(MAX_INSTANCE) || target.is_empty() {
        return None;
    }
    Some(MappingEntry {
        id: format!("bacnet-schedule:{}", connection.id),
        connection_id: connection.id.clone(),
        address: format!("schedule:{instance}"),
        context_path: target.into(),
        direction: MappingDirection::Read,
        io_type: None,
        scaling: None,
        deadband: 0.0,
        description: None,
    })
}

pub(super) fn linked_target(name: &str) -> Result<(SocketAddrV4, ObjectId), String> {
    let connections = AcquisitionConnections::load(&AcquisitionConnections::path())
        .map_err(|error| format!("Lecture des connexions d'acquisition impossible : {error}"))?;
    let mappings = AcquisitionMappings::load_project(&connections)
        .map_err(|error| format!("Lecture des mappings d'acquisition impossible : {error}"))?;
    resolve_target(name, &connections, &mappings)
}

pub(super) fn resolve_target(
    name: &str,
    connections: &AcquisitionConnections,
    mappings: &AcquisitionMappings,
) -> Result<(SocketAddrV4, ObjectId), String> {
    let mut matching = mappings
        .mappings
        .iter()
        .filter(|mapping| {
            mapping.context_path == name && mapping.direction == MappingDirection::Read
        })
        .filter_map(|mapping| {
            let connection = connections
                .connections
                .iter()
                .find(|connection| connection.id == mapping.connection_id && connection.enabled)?;
            Some((connection, mapped_object(connection, mapping)?))
        });
    let (connection, object) = matching
        .next()
        .ok_or("Aucun mapping BACnet actif lié à ce StateScheduler.")?;
    if matching.next().is_some() {
        return Err("Plusieurs mappings BACnet sont liés à ce StateScheduler.".into());
    }
    let config = parse_config(connection.config.clone()).map_err(|error| error.to_string())?;
    Ok((config.endpoint, object))
}

pub(super) fn scheduler_by_name(
    context: &Mutex<Context>,
    name: &str,
) -> Result<Arc<Mutex<StateScheduler>>, String> {
    context
        .lock()
        .unwrap()
        .statescheduler_registry
        .lock()
        .unwrap()
        .get(name)
        .cloned()
        .ok_or_else(|| "StateScheduler introuvable.".into())
}

pub(crate) async fn load_linked(context: &Mutex<Context>, name: &str) -> Result<(), String> {
    let _transfer = TRANSFER.lock().await;
    let (endpoint, object) = linked_target(name)?;
    let handle = scheduler_by_name(context, name)?;
    let client = Client::connect(endpoint).await?;
    let source = schedule::read(&client, object, 0).await?;
    if !source.weekly_supported {
        return Err("L'objet Schedule expose uniquement des exceptions.".into());
    }
    if !Arc::ptr_eq(&handle, &scheduler_by_name(context, name)?) {
        return Err("Le StateScheduler a été rechargé pendant la lecture BACnet.".into());
    }
    let mut scheduler = handle.lock().unwrap();
    scheduler.edit_and_save(name, |staged| {
        load_week(&mut staged.lock().unwrap(), &source)
    })
}

pub(crate) async fn publish_linked(context: &Mutex<Context>, name: &str) -> Result<(), String> {
    let _transfer = TRANSFER.lock().await;
    let (endpoint, object) = linked_target(name)?;
    let scheduler = scheduler_by_name(context, name)?;
    let (week, owner) = {
        let scheduler = scheduler.lock().unwrap();
        (
            convert(&scheduler)?,
            scheduler
                .imported_weekly
                .as_ref()
                .map(|snapshot| snapshot.owner),
        )
    };
    let client = Client::connect(endpoint).await?;
    let actual = write_and_verify(&client, object, &week).await?;
    if let Some(snapshot) = &mut scheduler.lock().unwrap().imported_weekly {
        if owner == Some(snapshot.owner) {
            snapshot.weekly = actual;
        }
    }
    Ok(())
}

pub(super) fn load_week(
    scheduler: &mut StateScheduler,
    source: &ImportedWeeklySchedule,
) -> Result<(), String> {
    const DAYS: [WeekDay; 7] = [
        WeekDay::Monday,
        WeekDay::Tuesday,
        WeekDay::Wednesday,
        WeekDay::Thursday,
        WeekDay::Friday,
        WeekDay::Saturday,
        WeekDay::Sunday,
    ];
    let mut weekly = Vec::new();
    let local_default = source.default;

    for (day, transitions) in DAYS.into_iter().zip(&source.weekly) {
        let mut start = 0;
        let mut state = source.default;
        let mut add_interval = |start: u16, end: u16, state: Option<i32>| {
            if start == end || state == local_default {
                return Ok(());
            }
            let state = state.ok_or(
                "Une plage sans état BACnet est incompatible avec l'état local par défaut.",
            )?;
            weekly.push(StateInterval {
                day,
                start: local_time(start),
                end: local_time(end),
                state,
                start_date: None,
                end_date: None,
            });
            Ok::<_, String>(())
        };
        for transition in transitions {
            let time = NaiveTime::parse_from_str(&transition.time, "%H:%M:%S%.f")
                .map_err(|error| format!("Heure de transition BACnet invalide : {error}"))?;
            if time.second() != 0 || time.nanosecond() != 0 {
                return Err("Le StateScheduler est à la minute. Une transition BACnet comporte des secondes.".into());
            }
            let minute = (time.hour() * 60 + time.minute()) as u16;
            if minute < start {
                return Err("Les transitions BACnet ne sont pas dans l'ordre horaire.".into());
            }
            add_interval(start, minute, state)?;
            start = minute;
            state = transition.state.or(source.default);
        }
        add_interval(start, 1440, state)?;
    }

    // Conserver les intervalles datés et fériés locaux. Appliquer le remplacement
    // de l'hebdomadaire seulement après conversion de tous les jours.
    scheduler
        .intervals
        .retain(|entry| entry.start_date.is_some() || entry.end_date.is_some());
    scheduler.intervals.extend(weekly);

    // Weekly_Schedule contient les valeurs, pas les libellés de la palette locale.
    let values: std::collections::BTreeSet<_> = source
        .weekly
        .iter()
        .flatten()
        .filter_map(|transition| transition.state)
        .chain(source.default)
        .chain(source.active)
        .chain(
            scheduler
                .intervals
                .iter()
                .chain(&scheduler.holidays_interval)
                .map(|entry| entry.state),
        )
        .chain(scheduler.exceptions.iter().flat_map(|exception| {
            exception
                .transitions
                .iter()
                .filter_map(|transition| transition.state)
        }))
        .collect();
    scheduler
        .states
        .retain(|state| values.contains(&state.value));
    for value in values {
        let is_default = local_default == Some(value);
        if let Some(existing) = scheduler
            .states
            .iter_mut()
            .find(|state| state.value == value)
        {
            existing.is_default = is_default;
        } else {
            let base = format!("État BACnet {value}");
            let mut name = base.clone();
            let mut suffix = 2;
            while scheduler.states.iter().any(|state| state.name == name) {
                name = format!("{base} ({suffix})");
                suffix += 1;
            }
            scheduler.states.push(StateDefinition {
                value,
                name,
                color: "#667eea".into(),
                is_default,
            });
        }
    }
    Ok(())
}

fn local_time(minute: u16) -> TimeOfDay {
    TimeOfDay::new((minute / 60) as u8, (minute % 60) as u8)
}

pub(super) fn convert(scheduler: &StateScheduler) -> Result<[Day; 7], String> {
    convert_week(scheduler, scheduler.get_default_state())
}

/// Quand Schedule_Default est publié séparément, les plages libres rendent la main.
pub(super) fn convert_week(
    scheduler: &StateScheduler,
    default: Option<i32>,
) -> Result<[Day; 7], String> {
    // Seules les plages de la grille hebdomadaire alimentent Weekly_Schedule.
    let mut intervals: [Vec<_>; 7] = std::array::from_fn(|_| Vec::new());
    for interval in scheduler
        .intervals
        .iter()
        .filter(|entry| entry.start_date.is_none() && entry.end_date.is_none())
    {
        let start = interval.start.to_minutes();
        let end = interval.end.to_minutes();
        if interval.start.minute >= 60 || interval.end.minute >= 60 || start >= end || end > 1440 {
            return Err("Heure d'intervalle invalide dans StateScheduler.".into());
        }
        intervals[interval.day as usize].push((start, end, interval.state));
    }

    let mut week = std::array::from_fn(|_| Vec::new());
    for (day, mut intervals) in week.iter_mut().zip(intervals) {
        intervals.sort_unstable_by_key(|interval| interval.0);
        let mut previous_end = 0;
        for (start, end, state) in intervals {
            if start < previous_end {
                return Err("Des intervalles hebdomadaires se chevauchent.".into());
            }
            if previous_end < start {
                change(day, previous_end, default);
            }
            change(day, start, Some(state));
            previous_end = end;
        }
        if previous_end < 1440 {
            change(day, previous_end, default);
        }
    }
    Ok(week)
}

fn change(day: &mut Day, minute: u16, state: Option<i32>) {
    if day.last().map(|&(_, value)| value) != Some(state) {
        day.push((minute, state));
    }
}

pub(super) fn encode_state(
    value: Option<i32>,
    reference: &ClientDataValue,
) -> Result<DataValue<'static>, String> {
    let Some(value) = value else {
        return Ok(DataValue::Null);
    };
    let incompatible =
        || format!("L'état {value} est incompatible avec le type du Schedule BACnet.");
    match reference {
        ClientDataValue::Signed(_) => Ok(DataValue::Signed(value)),
        ClientDataValue::Unsigned(_) => u32::try_from(value)
            .map(DataValue::Unsigned)
            .map_err(|_| incompatible()),
        ClientDataValue::Enumerated(_) => u32::try_from(value)
            .map(DataValue::Enumerated)
            .map_err(|_| incompatible()),
        ClientDataValue::Boolean(_) if value == 0 || value == 1 => {
            Ok(DataValue::Boolean(value == 1))
        }
        _ => Err(incompatible()),
    }
}

pub(super) async fn write_and_verify(
    client: &Client,
    object: ObjectId,
    week: &[Day; 7],
) -> Result<Vec<Vec<WeeklyTransition>>, String> {
    let default = client.read(object, PropertyId::ScheduleDefault).await?;
    let reference = if matches!(default, ClientDataValue::Null) {
        client.read(object, PropertyId::PresentValue).await?
    } else {
        default
    };
    let mut expected = Vec::with_capacity(7);
    let mut days = Vec::with_capacity(7);
    for day in week {
        let mut values = Vec::with_capacity(day.len() * 2);
        let mut transitions = Vec::with_capacity(day.len());
        for &(minute, state) in day {
            let time = Time {
                hour: (minute / 60) as u8,
                minute: (minute % 60) as u8,
                second: 0,
                hundredths: 0,
            };
            values.push(DataValue::Time(time));
            values.push(encode_state(state, &reference)?);
            transitions.push(WeeklyTransition {
                time: format!("{:02}:{:02}:00.00", time.hour, time.minute),
                state,
            });
        }
        days.push(DataValue::Constructed { tag_num: 0, values });
        expected.push(transitions);
    }
    client.write_week(object, &days).await?;
    let actual = client
        .read(object, PropertyId::WeeklySchedule)
        .await
        .and_then(|value| schedule::transitions(&value))
        .map_err(|error| format!("Écriture acquittée, relecture BACnet impossible : {error}"))?;
    if actual != expected {
        return Err("Écriture acquittée, mais le planning relu diffère du planning envoyé.".into());
    }
    Ok(actual)
}
