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
//! Résolution des périodes civiles et des références, en millisecondes UTC.
//! Les dates personnalisées sont inclusives dans l'interface ; la fin API est exclusive.

use super::model::Period;
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, TimeZone, Utc};
use chrono_tz::Tz;
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Bounds {
    pub from: i64,
    pub to: i64,
    pub adjusted: bool,
}

fn midnight(tz: Tz, date: NaiveDate) -> Result<i64, String> {
    tz.from_local_datetime(&date.and_hms_opt(0, 0, 0).ok_or("Date invalide")?)
        .single()
        .map(|v| v.timestamp_millis())
        .ok_or_else(|| "Minuit ambigu ou inexistant dans ce fuseau".into())
}

pub fn bounds(period: &Period, timezone: &str, now: i64) -> Result<Bounds, String> {
    let tz: Tz = timezone.parse().map_err(|_| "Fuseau horaire inconnu")?;
    let today = DateTime::from_timestamp_millis(now)
        .ok_or("Date hors plage")?
        .with_timezone(&tz)
        .date_naive();
    let mut to = now;
    let from = match period.mode.as_str() {
        "month" => midnight(tz, today.with_day(1).ok_or("Date invalide")?)?,
        "year" => midnight(
            tz,
            NaiveDate::from_ymd_opt(today.year(), 1, 1).ok_or("Date invalide")?,
        )?,
        "30d" => {
            let local = DateTime::from_timestamp_millis(now)
                .ok_or("Date invalide")?
                .with_timezone(&tz);
            local
                .checked_sub_days(Days::new(30))
                .ok_or("Date invalide")?
                .timestamp_millis()
        }
        "custom" => {
            let first = NaiveDate::parse_from_str(&period.from, "%Y-%m-%d")
                .map_err(|_| "Date de début invalide")?;
            let last = NaiveDate::parse_from_str(&period.to, "%Y-%m-%d")
                .map_err(|_| "Date de fin invalide")?;
            to = midnight(tz, last.succ_opt().ok_or("Date hors plage")?)?;
            midnight(tz, first)?
        }
        _ => return Err("Période inconnue".into()),
    };
    let adjusted = to > now;
    to = to.min(now);
    if from >= to
        || from.checked_mul(1000).is_none()
        || to.checked_mul(1000).is_none()
        || to - from > 366 * 10 * 86_400_000_i64
    {
        return Err("Période vide, future ou supérieure à dix ans".into());
    }
    Ok(Bounds { from, to, adjusted })
}

pub fn reference(
    bounds: Bounds,
    comparison: &str,
    timezone: &str,
) -> Result<Option<Bounds>, String> {
    if comparison == "none" {
        return Ok(None);
    }
    let tz: Tz = timezone.parse().map_err(|_| "Fuseau inconnu")?;
    let start = DateTime::<Utc>::from_timestamp_millis(bounds.from)
        .ok_or("Date invalide")?
        .with_timezone(&tz);
    let end = DateTime::<Utc>::from_timestamp_millis(bounds.to)
        .ok_or("Date invalide")?
        .with_timezone(&tz);
    if comparison == "year" {
        let shift = |v: DateTime<Tz>| {
            v.checked_sub_months(Months::new(12))
                .ok_or("Référence N−1 invalide")
        };
        let first = shift(start)?;
        let last = shift(end)?;
        return Ok(Some(Bounds {
            from: first.timestamp_millis(),
            to: last.timestamp_millis(),
            adjusted: first.day() != start.day() || last.day() != end.day(),
        }));
    }
    // Une période civile complète conserve sa nature calendaire ; les autres
    // références ont exactement la même durée que la sélection courante.
    let months = if start.day() == 1
        && end.day() == 1
        && start.time() == chrono::NaiveTime::MIN
        && end.time() == chrono::NaiveTime::MIN
    {
        let n = (end.year() - start.year()) * 12 + end.month() as i32 - start.month() as i32;
        if n == 1 || (n == 12 && start.month() == 1) {
            Some(n as u32)
        } else {
            None
        }
    } else {
        None
    };
    let from = if let Some(n) = months {
        start
            .checked_sub_months(Months::new(n))
            .ok_or("Référence invalide")?
            .timestamp_millis()
    } else {
        bounds
            .from
            .checked_sub(bounds.to - bounds.from)
            .ok_or("Référence hors plage")?
    };
    Ok(Some(Bounds {
        from,
        to: bounds.from,
        adjusted: false,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_days_respect_dst_and_leap_reference() {
        let now = Utc::now().timestamp_millis();
        let p = Period {
            mode: "custom".into(),
            from: "2024-03-31".into(),
            to: "2024-03-31".into(),
        };
        let b = bounds(&p, "Europe/Paris", now).unwrap();
        assert_eq!(b.to - b.from, 23 * 3_600_000);
        let p = Period {
            from: "2024-02-29".into(),
            to: "2024-02-29".into(),
            ..p
        };
        assert!(
            reference(
                bounds(&p, "Europe/Paris", now).unwrap(),
                "year",
                "Europe/Paris"
            )
            .unwrap()
            .unwrap()
            .adjusted
        );
    }
    #[test]
    fn full_month_uses_previous_calendar_month() {
        let b = bounds(
            &Period {
                mode: "custom".into(),
                from: "2024-03-01".into(),
                to: "2024-03-31".into(),
            },
            "Europe/Paris",
            Utc::now().timestamp_millis(),
        )
        .unwrap();
        let r = reference(b, "previous", "Europe/Paris").unwrap().unwrap();
        assert_eq!(
            DateTime::from_timestamp_millis(r.from)
                .unwrap()
                .with_timezone(&chrono_tz::Europe::Paris)
                .date_naive()
                .to_string(),
            "2024-02-01"
        );
    }
}
