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
//! Comparaison ponctuelle des horloges, sans les modifier.

use super::{calendar, schedule_link, wire::Client};
use crate::context::Context;
use chrono::{Local, NaiveTime};
use rustbac_client::ClientDataValue as Value;
use rustbac_core::types::PropertyId;
use serde_json::{json, Value as Json};
use crate::lock::Mutex;

pub(crate) async fn clock(_context: &Mutex<Context>, name: &str) -> Result<Json, String> {
    let (endpoint, _) = schedule_link::linked_target(name)?;
    let client = Client::connect(endpoint).await?;
    let device = client.discover_device().await?;
    let Value::Date(first) = client.read(device, PropertyId::from_u32(56)).await? else {
        return Err("Le Device n'a pas renvoyé une Local_Date.".into());
    };
    let before = Local::now();
    let Value::Time(remote) = client.read(device, PropertyId::from_u32(57)).await? else {
        return Err("Le Device n'a pas renvoyé une Local_Time.".into());
    };
    let after = Local::now();
    let Value::Date(last) = client.read(device, PropertyId::from_u32(56)).await? else {
        return Err("Le Device n'a pas renvoyé une Local_Date.".into());
    };
    if first != last {
        return Err(
            "La date de l'équipement a changé pendant le relevé. Relancez la comparaison.".into(),
        );
    }
    let elapsed = after - before;
    if elapsed < chrono::TimeDelta::zero() {
        return Err("L'horloge du serveur a reculé pendant le relevé.".into());
    }
    let server = (before + elapsed / 2).naive_local();
    let time = NaiveTime::from_hms_milli_opt(
        remote.hour.into(),
        remote.minute.into(),
        remote.second.into(),
        u32::from(remote.hundredths) * 10,
    )
    .filter(|_| remote.hundredths < 100)
    .ok_or("Heure locale du Device invalide.")?;
    let equipment = calendar::concrete_date(first)?.and_time(time);
    Ok(json!({
        "server": server,
        "device": equipment,
        "difference_seconds": (equipment - server).num_milliseconds() as f64 / 1000.0,
        "read_duration_ms": elapsed.num_milliseconds(),
    }))
}
