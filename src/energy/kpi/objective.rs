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

use chrono::{DateTime, Datelike, NaiveDate, TimeZone};
use chrono_tz::Tz;

use super::{
    calendar::Window,
    model::{
        CalculationPeriod, KpiObjective, ObjectiveComparison, ObjectiveDirection, ObjectiveStatus,
    },
};

/// Reconstruit la période civile N-1 dans le même fuseau, sans soustraire 365 jours.
/// Attend une fenêtre calendaire complète ; une date sans équivalent (29 février)
/// ou un minuit local ambigu/inexistant ne fournit pas de référence.
pub(super) fn previous_year(
    window: Window,
    period: CalculationPeriod,
    timezone: &str,
) -> Option<Window> {
    let tz: Tz = timezone.parse().ok()?;
    let start = DateTime::from_timestamp_millis(window.from)?.with_timezone(&tz);
    let date = start.date_naive().with_year(start.year().checked_sub(1)?)?;
    let next = match period {
        CalculationPeriod::Daily => date.succ_opt()?,
        CalculationPeriod::Monthly => {
            let (year, month) = if date.month() == 12 {
                (date.year() + 1, 1)
            } else {
                (date.year(), date.month() + 1)
            };
            NaiveDate::from_ymd_opt(year, month, 1)?
        }
        CalculationPeriod::Yearly => NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)?,
    };
    let midnight = |date: NaiveDate| {
        Some(
            tz.from_local_datetime(&date.and_hms_opt(0, 0, 0)?)
                .single()?
                .timestamp_millis(),
        )
    };
    Some(Window {
        from: midnight(date)?,
        to: midnight(next)?,
        partial: false,
    })
}

/// Cible N-1 = référence × (1 + variation / 100), ou cible fixe configurée.
/// L'écart est réel moins cible, indépendamment du sens de réussite ; le pourcentage
/// divise par la valeur absolue de la cible et reste absent pour une cible nulle.
/// Une période partielle prime sur le verdict atteint/manqué ou indisponible.
pub(super) fn compare(
    objective: &KpiObjective,
    actual: Option<f64>,
    reference: Option<f64>,
    partial: bool,
) -> ObjectiveComparison {
    let (target, direction) = match *objective {
        KpiObjective::Fixed { value, direction } => (Some(value), direction),
        KpiObjective::PreviousYear {
            change_percent,
            direction,
        } => (
            reference.map(|value| value * (1.0 + change_percent / 100.0)),
            direction,
        ),
    };
    let target = target.filter(|value| value.is_finite());
    let deviation = actual
        .zip(target)
        .map(|(actual, target)| actual - target)
        .filter(|v| v.is_finite());
    let deviation_percent = deviation.zip(target).and_then(|(delta, target)| {
        (target != 0.0)
            .then(|| delta / target.abs() * 100.0)
            .filter(|v| v.is_finite())
    });
    let status = if partial {
        ObjectiveStatus::Partial
    } else if let Some((actual, target)) = actual.zip(target) {
        let met = match direction {
            ObjectiveDirection::AtMost => actual <= target,
            ObjectiveDirection::AtLeast => actual >= target,
        };
        if met {
            ObjectiveStatus::Met
        } else {
            ObjectiveStatus::Missed
        }
    } else {
        ObjectiveStatus::Unavailable
    };
    ObjectiveComparison {
        target,
        reference,
        deviation,
        deviation_percent,
        status,
    }
}

/// Construit une comparaison sans données numériques avec la cause fournie.
pub(super) fn unavailable(status: ObjectiveStatus) -> ObjectiveComparison {
    ObjectiveComparison {
        target: None,
        reference: None,
        deviation: None,
        deviation_percent: None,
        status,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(date: &str) -> i64 {
        DateTime::parse_from_rfc3339(date)
            .unwrap()
            .timestamp_millis()
    }

    #[test]
    fn reference_uses_calendar_year_not_365_days() {
        let window = Window {
            from: ts("2025-02-01T00:00:00Z"),
            to: ts("2025-03-01T00:00:00Z"),
            partial: false,
        };
        let reference = previous_year(window, CalculationPeriod::Monthly, "UTC").unwrap();
        assert_eq!(reference.from, ts("2024-02-01T00:00:00Z"));
        assert_eq!(reference.to, ts("2024-03-01T00:00:00Z"));
        let leap = Window {
            from: ts("2024-02-29T00:00:00Z"),
            to: ts("2024-03-01T00:00:00Z"),
            partial: false,
        };
        assert!(previous_year(leap, CalculationPeriod::Daily, "UTC").is_none());
        let dst = Window {
            from: ts("2026-03-28T23:00:00Z"),
            to: ts("2026-03-29T22:00:00Z"),
            partial: false,
        };
        let reference = previous_year(dst, CalculationPeriod::Daily, "Europe/Paris").unwrap();
        assert_eq!(reference.from, ts("2025-03-28T23:00:00Z"));
        assert_eq!(reference.to - reference.from, 24 * 3_600_000);
        let year = Window {
            from: ts("2025-01-01T00:00:00Z"),
            to: ts("2026-01-01T00:00:00Z"),
            partial: false,
        };
        let reference = previous_year(year, CalculationPeriod::Yearly, "UTC").unwrap();
        assert_eq!(reference.from, ts("2024-01-01T00:00:00Z"));
        assert_eq!(reference.to - reference.from, 366 * 86_400_000);
    }

    #[test]
    fn targets_handle_directions_zero_missing_and_partial() {
        let objective = KpiObjective::PreviousYear {
            change_percent: -5.0,
            direction: ObjectiveDirection::AtMost,
        };
        let comparison = compare(&objective, Some(96.0), Some(100.0), false);
        assert_eq!(comparison.target, Some(95.0));
        assert_eq!(comparison.deviation, Some(1.0));
        assert_eq!(comparison.status, ObjectiveStatus::Missed);
        assert_eq!(
            compare(&objective, Some(95.0), Some(100.0), false).status,
            ObjectiveStatus::Met
        );
        assert_eq!(
            compare(&objective, Some(0.0), None, false).status,
            ObjectiveStatus::Unavailable
        );
        assert_eq!(
            compare(&objective, Some(0.0), Some(100.0), true).status,
            ObjectiveStatus::Partial
        );
        let objective = KpiObjective::Fixed {
            value: 0.0,
            direction: ObjectiveDirection::AtLeast,
        };
        let comparison = compare(&objective, Some(1.0), None, false);
        assert_eq!(comparison.status, ObjectiveStatus::Met);
        assert_eq!(comparison.deviation_percent, None);
    }

    #[test]
    fn historical_target_recalculates_ratio_on_reference_window() {
        use super::super::{
            calendar,
            model::KpiConfig,
            trend_calc::{self, HistoricalSeries},
        };
        let config: KpiConfig = serde_json::from_str(r#"{"indicators":[{
            "id":"ratio","name":"Ratio","unit":"kWh/DJU","formula":"energy / dju","inputs":[
            {"name":"energy","type":"context","path":"energy","aggregation":"delta"},
            {"name":"dju","type":"context","path":"temperature","aggregation":"integral_hours","sample_formula":"max(18-value,0)","factor":0.041666666666666664}]}]}"#).unwrap();
        let windows = calendar::windows(
            ts("2026-01-01T00:00:00Z"),
            ts("2026-04-01T00:00:00Z"),
            CalculationPeriod::Monthly,
            "UTC",
        )
        .unwrap();
        let mut energy = Vec::new();
        let mut temperature = Vec::new();
        let mut index = 0.0;
        for year in 2025..=2026 {
            for month in 1..=3 {
                let date = |month| {
                    NaiveDate::from_ymd_opt(year, month, 1)
                        .unwrap()
                        .and_hms_opt(0, 0, 0)
                        .unwrap()
                        .and_utc()
                        .timestamp_millis()
                };
                let from = date(month);
                let to = date(month + 1);
                let outside = if year == 2025 { 10.0 } else { 12.0 };
                let ratio = if year == 2025 {
                    100.0
                } else if month % 2 == 0 {
                    98.0
                } else {
                    92.0
                };
                energy.push((from * 1000, Some(index)));
                temperature.push((from * 1000, Some(outside)));
                index += ratio * (18.0 - outside) * (to - from) as f64 / 86_400_000.0;
                energy.push((to * 1000, Some(index)));
                temperature.push((to * 1000, Some(outside)));
            }
        }
        energy.sort_by_key(|point| point.0);
        energy.dedup_by_key(|point| point.0);
        temperature.sort_by_key(|point| point.0);
        temperature.dedup_by_key(|point| point.0);
        let series = HistoricalSeries::from([
            ("energy".into(), Ok(energy)),
            ("temperature".into(), Ok(temperature)),
        ]);
        let actual = trend_calc::evaluate(&config, "ratio", &windows, &series, &[]);
        let objective = KpiObjective::PreviousYear {
            change_percent: -5.0,
            direction: ObjectiveDirection::AtMost,
        };
        for (index, &window) in windows.iter().enumerate() {
            let reference = previous_year(window, CalculationPeriod::Monthly, "UTC").unwrap();
            let reference = trend_calc::evaluate(&config, "ratio", &[reference], &series, &[])[0].1;
            let result = compare(&objective, actual[index].1, reference, false);
            assert!((result.target.unwrap() - 95.0).abs() < 1e-9);
            assert_eq!(
                result.status,
                if index == 1 {
                    ObjectiveStatus::Missed
                } else {
                    ObjectiveStatus::Met
                }
            );
        }
    }
}
