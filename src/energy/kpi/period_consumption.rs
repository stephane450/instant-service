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

//! Quantités sur périodes civiles complètes ; aucune interpolation ni proratisation.
use super::{calendar, CalculationPeriod};

/// Total des seules périodes complètes et valides pour les vues de consommation.
/// Les KPI et alertes continuent d'utiliser `consumption`, strict sur la couverture.
pub(crate) fn available_consumption(
    samples: &[(i64, Option<f64>)],
    from: i64,
    to: i64,
    period: CalculationPeriod,
    timezone: &str,
) -> Result<(Option<f64>, bool), String> {
    let windows = calendar::windows(from / 1000, to / 1000, period, timezone)?;
    let mut total = None;
    let mut partial = false;
    for window in windows {
        if window.partial {
            partial = true;
            continue;
        }
        match consumption(samples, window.from * 1000, window.to * 1000, period, timezone) {
            Ok(value) => total = Some(total.unwrap_or(0.0) + value),
            Err(_) => partial = true,
        }
    }
    if total.is_some_and(|value: f64| !value.is_finite()) {
        return Err("Consommation non finie".into());
    }
    Ok((total, partial))
}

/// Bornes en microsecondes, comme les relevés Historian.
pub(crate) fn consumption(
    samples: &[(i64, Option<f64>)],
    from: i64,
    to: i64,
    period: CalculationPeriod,
    timezone: &str,
) -> Result<f64, String> {
    if from % 1000 != 0 || to % 1000 != 0 {
        return Err("Bornes de période non alignées".into());
    }
    let windows = calendar::windows(from / 1000, to / 1000, period, timezone)?;
    if windows.iter().any(|w| w.partial) {
        return Err("La comparaison exige des périodes de consommation complètes".into());
    }
    let mut total = 0.0;
    for window in windows {
        let start = window.from * 1000;
        let end = window.to * 1000;
        let first = samples.partition_point(|p| p.0 < start);
        let last = samples.partition_point(|p| p.0 < end);
        let mut points = samples[first..last].iter();
        let point = points
            .next()
            .ok_or("Consommation manquante sur une période")?;
        if points.next().is_some() {
            return Err("Une seule consommation est attendue par période".into());
        }
        total += point
            .1
            .filter(|v| v.is_finite())
            .ok_or("Consommation invalide")?;
    }
    total
        .is_finite()
        .then_some(total)
        .ok_or_else(|| "Consommation non finie".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn time(s: &str) -> i64 {
        chrono::DateTime::parse_from_rfc3339(s)
            .unwrap()
            .timestamp_micros()
    }
    #[test]
    fn usage_totals_keep_valid_periods_without_prorating_or_inventing_zero() {
        let jan = time("2026-01-01T00:00:00Z");
        let feb = time("2026-02-01T00:00:00Z");
        let mar = time("2026-03-01T00:00:00Z");
        let apr = time("2026-04-01T00:00:00Z");
        let samples = [(jan, Some(100.0)), (feb, Some(120.0)), (mar, None)];
        let calc = |a, b| available_consumption(&samples, a, b, CalculationPeriod::Monthly, "UTC").unwrap();
        assert_eq!(calc(jan + 86_400_000_000, apr), (Some(120.0), true));
        assert_eq!(calc(jan, feb), (Some(100.0), false));
        assert_eq!(calc(mar, apr), (None, true));
        assert_eq!(calc(jan + 1_000_000, feb - 1_000_000), (None, true));
        assert_eq!(available_consumption(&[(jan, Some(0.0))], jan, feb,
            CalculationPeriod::Monthly, "UTC").unwrap(), (Some(0.0), false));
        assert!(consumption(&samples, jan + 86_400_000_000, apr,
            CalculationPeriod::Monthly, "UTC").is_err());
    }

    #[test]
    fn daily_quantities_form_a_complete_local_month_across_dst() {
        let from = time("2026-03-01T00:00:00+01:00");
        let to = time("2026-04-01T00:00:00+02:00");
        let days = calendar::windows(from / 1000, to / 1000,
            CalculationPeriod::Daily, "Europe/Paris").unwrap();
        assert_eq!(days.len(), 31);
        let samples: Vec<_> = days.iter().map(|day| (day.from * 1000, Some(10.0))).collect();
        assert_eq!(consumption(&samples, from, to, CalculationPeriod::Daily,
            "Europe/Paris").unwrap(), 310.0);
        assert!(consumption(&samples, from, to, CalculationPeriod::Monthly,
            "Europe/Paris").is_err());
        assert!(consumption(&samples, from, to, CalculationPeriod::Daily, "UTC").is_err());
    }

    #[test]
    fn monthly_quantities_are_summed_with_strict_coverage() {
        let jan = time("2026-01-01T00:00:00Z");
        let feb = time("2026-02-01T00:00:00Z");
        let mar = time("2026-03-01T00:00:00Z");
        let samples = [(jan, Some(100.0)), (feb, Some(120.0)), (mar, Some(999.0))];
        let calc =
            |points: &[_], a, b| consumption(points, a, b, CalculationPeriod::Monthly, "UTC");
        assert_eq!(calc(&samples, jan, feb).unwrap(), 100.0);
        assert_eq!(calc(&samples, jan, mar).unwrap(), 220.0);
        assert!(calc(&samples[..1], jan, mar).is_err());
        assert!(calc(&samples, jan, jan + 86_400_000_000).is_err());
        assert!(calc(&[(jan, None)], jan, feb).is_err());
        assert!(calc(&[(jan, Some(0.0))], jan, feb).is_ok());
        assert!(calc(&[(jan, Some(1.0)), (jan + 1, Some(2.0))], jan, feb).is_err());
    }
    #[test]
    fn local_periods_respect_daylight_saving_time() {
        let from = time("2026-03-01T00:00:00+01:00");
        let to = time("2026-04-01T00:00:00+02:00");
        assert_eq!(
            consumption(
                &[(time("2026-03-31T23:30:00+02:00"), Some(42.0))],
                from,
                to,
                CalculationPeriod::Monthly,
                "Europe/Paris"
            )
            .unwrap(),
            42.0
        );
    }

    #[test]
    fn readings_on_any_day_represent_their_whole_month() {
        let jan = time("2026-01-01T00:00:00Z");
        let feb = time("2026-02-01T00:00:00Z");
        let mar = time("2026-03-01T00:00:00Z");
        let samples = [
            (jan - 1, Some(999.0)),
            (time("2026-01-15T12:00:00Z"), Some(100.0)),
            (time("2026-02-28T23:59:59Z"), Some(120.0)),
            (mar, Some(999.0)),
        ];
        let calc = |a, b| consumption(&samples, a, b, CalculationPeriod::Monthly, "UTC");
        assert_eq!(calc(jan, feb).unwrap(), 100.0);
        assert_eq!(calc(feb, mar).unwrap(), 120.0);
        assert_eq!(calc(jan, mar).unwrap(), 220.0);
    }
}
