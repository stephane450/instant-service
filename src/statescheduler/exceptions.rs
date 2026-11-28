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
//! Sélection des exceptions horaires indépendamment du calendrier et du transport.

use super::holidays::Holidays;
use chrono::{NaiveDate, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ExceptionCalendar {
    DateRange { start: NaiveDate, end: NaiveDate },
    Holidays,
    Calendar { calendar: Holidays },
}

/// Bornes inclusives de validité du planning. Une borne absente est ouverte.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectivePeriod {
    pub start: Option<NaiveDate>,
    pub end: Option<NaiveDate>,
}

impl EffectivePeriod {
    pub(crate) fn contains(self, date: NaiveDate) -> bool {
        self.start.is_none_or(|start| date >= start) && self.end.is_none_or(|end| date <= end)
    }

    pub(crate) fn validate(self) -> Result<(), String> {
        if matches!((self.start, self.end), (Some(start), Some(end)) if start > end) {
            return Err("La fin de la période de validité précède son début.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExceptionTransition {
    pub time: NaiveTime,
    /// Une valeur nulle rend la main aux exceptions suivantes ou au planning de base.
    pub state: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleException {
    pub calendar: ExceptionCalendar,
    pub priority: u8,
    pub transitions: Vec<ExceptionTransition>,
}

impl ScheduleException {
    pub(super) fn validate(&self) -> Result<(), &'static str> {
        if !(1..=16).contains(&self.priority) {
            return Err("La priorité doit être comprise entre 1 et 16.");
        }
        if matches!(self.calendar, ExceptionCalendar::DateRange { start, end } if start > end) {
            return Err("La date de fin précède la date de début.");
        }
        if self.transitions.is_empty() {
            return Err("Ajoutez au moins une transition.");
        }
        if self.transitions.iter().any(|entry| {
            let nanos = entry.time.nanosecond();
            nanos >= 1_000_000_000 || nanos % 10_000_000 != 0
        }) {
            return Err("Les heures doivent être exprimées au centième de seconde au plus.");
        }
        if self
            .transitions
            .windows(2)
            .any(|pair| pair[0].time >= pair[1].time)
        {
            return Err("Les transitions doivent être dans l'ordre horaire et sans doublon.");
        }
        Ok(())
    }

    fn state_at(&self, date: NaiveDate, time: NaiveTime, holiday: bool) -> Option<i32> {
        let applies = match &self.calendar {
            ExceptionCalendar::DateRange { start, end } => (*start..=*end).contains(&date),
            ExceptionCalendar::Holidays => holiday,
            ExceptionCalendar::Calendar { calendar } => calendar.contains(date),
        };
        if !applies {
            return None;
        }
        let count = self.transitions.partition_point(|entry| entry.time <= time);
        count
            .checked_sub(1)
            .and_then(|index| self.transitions[index].state)
    }
}

/// À priorité égale, la première exception active dans la configuration prévaut.
pub(super) fn state_at(
    exceptions: &[ScheduleException],
    date: NaiveDate,
    time: NaiveTime,
    holiday: bool,
) -> Option<i32> {
    exceptions
        .iter()
        .filter_map(|entry| Some((entry.priority, entry.state_at(date, time, holiday)?)))
        .min_by_key(|&(priority, _)| priority)
        .map(|(_, state)| state)
}
