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
//! Decoupage des tendances en jours, mois ou annees selon le fuseau configure.
//! Les fenetres partielles sont identifiees et le nombre de points est borne.

use chrono::{DateTime, Datelike, NaiveDate, TimeZone};
use chrono_tz::Tz;

use super::model::CalculationPeriod;

pub(super) const MAX_POINTS: usize = 800;

/// Fenêtre en millisecondes UTC ; `partial` indique qu'une borne demandée
/// tronque la période civile complète dans le fuseau de l'indicateur.
#[derive(Debug, Clone, Copy)]
pub(super) struct Window {
    pub from: i64,
    pub to: i64,
    pub partial: bool,
}

/// Découpe [from, to[ selon le calendrier local, puis tronque aux bornes demandées.
/// Les bornes entrantes et sortantes sont des millisecondes UTC ; un jour civil
/// peut durer 23 ou 25 heures lors d'un changement d'heure.
///
/// Refuse une plage vide/inversée, un fuseau invalide, un minuit local ambigu ou
/// inexistant et toute demande dépassant `MAX_POINTS`, sans tronquer le résultat.
pub(super) fn windows(
    from: i64,
    to: i64,
    period: CalculationPeriod,
    timezone: &str,
) -> Result<Vec<Window>, String> {
    if from >= to || from.checked_mul(1000).is_none() || to.checked_mul(1000).is_none() {
        return Err("Periode invalide (millisecondes)".into());
    }
    let timezone: Tz = timezone.parse().map_err(|_| "Fuseau horaire inconnu")?;
    let first = DateTime::from_timestamp_millis(from)
        .ok_or("Date hors plage")?
        .with_timezone(&timezone);
    let mut date = match period {
        CalculationPeriod::Daily => Some(first.date_naive()),
        CalculationPeriod::Monthly => NaiveDate::from_ymd_opt(first.year(), first.month(), 1),
        CalculationPeriod::Yearly => NaiveDate::from_ymd_opt(first.year(), 1, 1),
    }
    .ok_or("Date hors plage")?;
    let mut result = Vec::new();
    loop {
        let next = match period {
            CalculationPeriod::Daily => date.succ_opt(),
            CalculationPeriod::Monthly => {
                let (year, month) = if date.month() == 12 {
                    (date.year() + 1, 1)
                } else {
                    (date.year(), date.month() + 1)
                };
                NaiveDate::from_ymd_opt(year, month, 1)
            }
            CalculationPeriod::Yearly => NaiveDate::from_ymd_opt(date.year() + 1, 1, 1),
        }
        .ok_or("Date hors plage")?;
        let midnight = |day: NaiveDate| -> Result<i64, String> {
            timezone
                .from_local_datetime(&day.and_hms_opt(0, 0, 0).ok_or("Date hors plage")?)
                .single()
                .map(|value| value.timestamp_millis())
                .ok_or_else(|| "Borne calendaire ambigue dans ce fuseau".into())
        };
        let start = midnight(date)?;
        let end = midnight(next)?;
        if start >= to {
            break;
        }
        if result.len() == MAX_POINTS {
            return Err("Maximum 800 points KPI : reduisez la periode".into());
        }
        result.push(Window {
            from: start.max(from),
            to: end.min(to),
            partial: start < from || end > to,
        });
        if end >= to {
            break;
        }
        date = next;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn timestamp(value: &str) -> i64 {
        DateTime::parse_from_rfc3339(value)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn calendar_handles_leap_year_months_and_dst() {
        let months = windows(
            timestamp("2024-02-01T00:00:00Z"),
            timestamp("2024-04-01T00:00:00Z"),
            CalculationPeriod::Monthly,
            "UTC",
        )
        .unwrap();
        assert_eq!(months.len(), 2);
        assert_eq!(months[0].to - months[0].from, 29 * 86_400_000);
        assert!(!months[0].partial);
        let days = windows(
            timestamp("2026-03-28T23:00:00Z"),
            timestamp("2026-03-29T22:00:00Z"),
            CalculationPeriod::Daily,
            "Europe/Paris",
        )
        .unwrap();
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].to - days[0].from, 23 * 3_600_000);
        let years = windows(
            timestamp("2024-01-01T00:00:00Z"),
            timestamp("2025-01-01T00:00:00Z"),
            CalculationPeriod::Yearly,
            "UTC",
        )
        .unwrap();
        assert_eq!(years[0].to - years[0].from, 366 * 86_400_000);
    }

    #[test]
    fn calendar_marks_clipped_periods_and_bounds_work() {
        let windows = windows(
            timestamp("2026-02-02T12:00:00Z"),
            timestamp("2026-02-03T06:00:00Z"),
            CalculationPeriod::Daily,
            "UTC",
        )
        .unwrap();
        assert_eq!(windows.len(), 2);
        assert!(windows.iter().all(|window| window.partial));
        assert!(super::windows(0, 1000 * 86_400_000, CalculationPeriod::Daily, "UTC").is_err());
        assert!(super::windows(0, 1000, CalculationPeriod::Daily, "invalid").is_err());
    }
}
