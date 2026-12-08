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
//! Convertit le Schedule lu par rustbac en transitions consultables dans StateScheduler.
//! L'automate calcule la valeur active et applique ses périodes et exceptions.

use super::wire::Client;
use crate::{
    context::Context,
    statescheduler::statescheduler::{ImportedWeeklySchedule, WeeklyTransition},
};
use rustbac_client::{schedule::decode_weekly_schedule, ClientDataValue};
use rustbac_core::types::{ObjectId, PropertyId};
use crate::lock::Mutex;

pub(super) async fn read(
    client: &Client,
    object: ObjectId,
    owner: u64,
) -> Result<ImportedWeeklySchedule, String> {
    let present = client.read(object, PropertyId::PresentValue).await?;
    let observed_at = chrono::Local::now();
    let default = client.read(object, PropertyId::ScheduleDefault).await?;
    let weekly = client.read_optional(object, PropertyId::WeeklySchedule).await?;
    let weekly_supported = weekly.is_some();
    let weekly = match weekly {
        Some(weekly) => transitions(&weekly)?,
        None => vec![Vec::new(); 7],
    };
    Ok(ImportedWeeklySchedule {
        owner,
        active: state(present)?,
        weekly_supported,
        observed_at,
        comparison: None,
        default: state(default)?,
        weekly,
    })
}

pub(super) fn state(value: ClientDataValue) -> Result<Option<i32>, String> {
    let incompatible = || "Le Schedule BACnet doit contenir des états discrets i32".to_string();
    match value {
        ClientDataValue::Null => Ok(None),
        ClientDataValue::Boolean(value) => Ok(Some(i32::from(value))),
        ClientDataValue::Signed(value) => Ok(Some(value)),
        ClientDataValue::Unsigned(value) | ClientDataValue::Enumerated(value) => {
            i32::try_from(value).map(Some).map_err(|_| incompatible())
        }
        _ => Err(incompatible()),
    }
}

pub(super) fn transitions(value: &ClientDataValue) -> Result<Vec<Vec<WeeklyTransition>>, String> {
    let invalid = || "Structure de planning hebdomadaire BACnet invalide".to_string();
    let ClientDataValue::Constructed { tag_num: 3, values } = value else {
        return Err(invalid());
    };
    // Le décodeur rustbac est permissif sur la forme. Un import doit conserver
    // chaque transition et respecter les sept jours, du lundi au dimanche.
    if values.len() != 7
        || values.iter().any(|day| match day {
            ClientDataValue::Constructed { tag_num: 0, values } => {
                !values.chunks_exact(2).remainder().is_empty()
                    || values
                        .chunks_exact(2)
                        .any(|pair| !matches!(pair[0], ClientDataValue::Time(_)))
            }
            _ => true,
        })
    {
        return Err(invalid());
    }

    decode_weekly_schedule(value)
        .ok_or_else(invalid)?
        .into_iter()
        .map(|day| {
            day.into_iter()
                .map(|entry| {
                    let time = entry.time;
                    if time.hour >= 24
                        || time.minute >= 60
                        || time.second >= 60
                        || time.hundredths >= 100
                    {
                        return Err("Heure de transition BACnet invalide".into());
                    }
                    Ok(WeeklyTransition {
                        time: format!(
                            "{:02}:{:02}:{:02}.{:02}",
                            time.hour, time.minute, time.second, time.hundredths
                        ),
                        state: state(entry.value)?,
                    })
                })
                .collect()
        })
        .collect()
}

/// La résolution à chaque publication permet de suivre le rechargement du projet.
/// Un ancien worker ne peut pas effacer le planning publié par son remplaçant.
pub(super) fn publish(
    context: &Mutex<Context>,
    target: &str,
    owner: u64,
    imported: Option<ImportedWeeklySchedule>,
) -> Result<(), String> {
    let scheduler = context
        .lock()
        .unwrap()
        .statescheduler_registry
        .lock()
        .unwrap()
        .get(target)
        .cloned()
        .ok_or_else(|| format!("StateScheduler introuvable : {target}"))?;
    let mut scheduler = scheduler.lock().unwrap();
    let current = scheduler
        .imported_weekly
        .as_ref()
        .map(|snapshot| snapshot.owner);
    if (imported.is_some() && current.map_or(true, |current| current <= owner))
        || (imported.is_none() && current == Some(owner))
    {
        scheduler.imported_weekly = imported.map(|mut snapshot| {
            let local = scheduler.get_state_at_instant(snapshot.observed_at);
            snapshot.comparison = Some(crate::statescheduler::statescheduler::ScheduleComparison {
                observed_at: snapshot.observed_at,
                local,
                diverged: local != snapshot.active,
            });
            snapshot
        });
    }
    Ok(())
}
