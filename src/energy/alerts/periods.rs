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
//! Quantites journalieres selon un fuseau IANA et clotures aux bornes civiles.
//! Les changements d'heure modifient la duree reelle d'une journee, pas sa date locale.

use chrono::{DateTime, Days, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use chrono_tz::Tz;

use super::windows::{aligned_consumption, MeterSeries, MAX_REPLAY_OBSERVATIONS};
use crate::energy::model::{AlertPeriod, EnergyAlertRule, EnergyMeter};

/// Une absence de donnees est distincte d'une consommation nulle.
pub enum Observation {
    Value { timestamp_ms: i64, value: f64 },
    Index { timestamp_ms: i64, index: f64 },
    PeriodStart { timestamp_ms: i64 },
    Unavailable,
}

impl super::engine::AlertEngine {
    /// Avance la journée de la règle et réinitialise le maintien. Une période déjà
    /// connue est ignorée ; l'ancien épisode est clos à la fin de son jour civil,
    /// même si la nouvelle période est constatée plus tard après une interruption.
    pub fn begin_period(&mut self, meter_id: &str, rule_id: &str, timestamp_ms: i64) {
        let key = (meter_id.to_owned(), rule_id.to_owned());
        let state = self.runtime.entry(key.clone()).or_default();
        if state
            .period_start_ms
            .is_some_and(|previous| timestamp_ms <= previous)
        {
            return;
        }
        let previous = state.period_start_ms;
        let resolution_at = previous
            .and_then(|previous| {
                let AlertPeriod::CalendarDay { timezone, .. } =
                    &state.rule_snapshot.as_ref()?.period
                else {
                    return None;
                };
                day_bounds(previous, timezone).map(|(_, end)| end)
            })
            .unwrap_or(timestamp_ms);
        state.period_start_ms = Some(timestamp_ms);
        state.above_since_ms = None;
        if previous.is_some() {
            self.resolve(&key, resolution_at, "period_ended", None);
        }
    }
}

/// Fait avancer les journées avec l'horloge, même sans nouvelles mesures Historian.
pub(crate) fn advance_calendar_periods(
    manager: &super::service::EnergyAlertManager,
    meters: &[EnergyMeter],
    now_ms: i64,
) {
    for meter in meters.iter().filter(|meter| meter.enabled) {
        for rule in meter.alert_rules.iter().filter(|rule| rule.enabled) {
            if let AlertPeriod::CalendarDay { timezone, .. } = &rule.period {
                if let Some((timestamp_ms, _)) = day_bounds(now_ms, timezone) {
                    manager.apply_observation(
                        meter,
                        rule,
                        Observation::PeriodStart { timestamp_ms },
                    );
                }
            }
        }
    }
}

/// Bornes UTC en millisecondes de la journee locale contenant le timestamp.
pub fn day_bounds(timestamp_ms: i64, timezone: &str) -> Option<(i64, i64)> {
    let timezone: Tz = timezone.parse().ok()?;
    let date = DateTime::<Utc>::from_timestamp_millis(timestamp_ms)?
        .with_timezone(&timezone)
        .date_naive();
    let start = midnight(timezone, date)?;
    let end = midnight(timezone, date.checked_add_days(Days::new(1))?)?;
    Some((start, end))
}

fn midnight(timezone: Tz, date: NaiveDate) -> Option<i64> {
    local_timestamp(timezone, date.and_time(NaiveTime::MIN))
}

fn local_timestamp(timezone: Tz, mut local: NaiveDateTime) -> Option<i64> {
    // Une heure manquante avance au premier instant valide ; une heure double prend le premier.
    for _ in 0..=26 * 60 {
        if let Some(date) = timezone.from_local_datetime(&local).earliest() {
            return Some(date.timestamp_millis());
        }
        local = local.checked_add_signed(Duration::minutes(1))?;
    }
    None
}

/// Rejoue les quantites depuis minuit apres l'heure de controle, sans extrapolation.
pub fn replay_calendar(
    series: &MeterSeries<'_>,
    rule: &EnergyAlertRule,
    previous: Option<i64>,
) -> Option<Vec<Observation>> {
    let AlertPeriod::CalendarDay {
        timezone,
        check_after_ms,
    } = &rule.period
    else {
        return None;
    };
    let latest = series.samples.last()?.0 / 1_000;
    let initial = previous.unwrap_or(latest.saturating_sub(i64::try_from(rule.for_ms).ok()?));
    let (mut day_start, mut day_end) = day_bounds(initial, timezone)?;
    let mut observations = Vec::new();
    loop {
        if observations.len() >= MAX_REPLAY_OBSERVATIONS {
            return None;
        }
        observations.push(Observation::PeriodStart {
            timestamp_ms: day_start,
        });
        let zone: Tz = timezone.parse().ok()?;
        let date = DateTime::<Utc>::from_timestamp_millis(day_start)?
            .with_timezone(&zone)
            .date_naive();
        let check_time = NaiveTime::from_num_seconds_from_midnight_opt(
            (*check_after_ms / 1_000) as u32,
            ((*check_after_ms % 1_000) * 1_000_000) as u32,
        )?;
        let check = local_timestamp(zone, date.and_time(check_time))?;
        let mut timestamp = initial.max(check).max(day_start);
        if previous.is_some_and(|previous| timestamp <= previous) {
            timestamp = timestamp.saturating_add(30_000).min(latest);
        }
        let end = latest.min(day_end - 1);
        while timestamp <= end && previous.is_none_or(|previous| timestamp > previous) {
            if observations.len() >= MAX_REPLAY_OBSERVATIONS {
                return None;
            }
            let consumption = aligned_consumption(
                series,
                day_start.checked_mul(1_000)?,
                timestamp.checked_mul(1_000)?,
            );
            observations.push(match consumption {
                Some(value) => Observation::Value {
                    timestamp_ms: timestamp,
                    value,
                },
                None => Observation::Unavailable,
            });
            if timestamp == end {
                break;
            }
            timestamp = timestamp.saturating_add(30_000).min(end);
        }
        if day_end > latest {
            break;
        }
        day_start = day_end;
        day_end = day_bounds(day_start, timezone)?.1;
    }
    Some(observations)
}
