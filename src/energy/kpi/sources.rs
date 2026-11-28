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
//! Resolution des chemins de compteur et lecture bornee des series Historian.
//! Seules les mesures exploitables participent aux consommations et tendances.

use crate::energy::{EnergyMeter, MeterKind};
use crate::historian::{HistorianClient, HistorianConfig, Quality};

use super::model::KpiSource;

/// Résout un chemin brut ou celui d'un compteur activé et mesurable.
/// `None` désigne une constante ou un autre KPI, qui ne nécessite pas de lecture.
/// Un compteur absent, désactivé ou estimé produit une erreur explicite.
pub(super) fn path<'a>(
    source: &'a KpiSource,
    meters: &'a [EnergyMeter],
) -> Result<Option<&'a str>, String> {
    match source {
        KpiSource::Context { path, .. } => Ok(Some(path)),
        KpiSource::Meter { meter_id } => {
            let meter = meters
                .iter()
                .find(|meter| &meter.id == meter_id && meter.enabled);
            match meter.map(|meter| &meter.kind) {
                Some(
                    MeterKind::Cumulative { context_path, .. }
                    | MeterKind::Power { context_path, .. }
                    | MeterKind::PeriodConsumption { context_path, .. },
                ) => Ok(Some(context_path)),
                _ => Err("Compteur absent, desactive ou estime non pris en charge".into()),
            }
        }
        _ => Ok(None),
    }
}

pub(super) type TrendSeries = Result<Vec<(i64, Option<f64>)>, String>;
pub(super) const MAX_TREND_SAMPLES: usize = 500_000;

/// Lit par pages avec deux jours de marge de part et d'autre des bornes en ms,
/// afin de disposer de voisins pour interpoler les limites des fenêtres.
/// Les timestamps retournés restent en microsecondes ; les valeurs invalides
/// sont conservées comme `None` pour rendre les fenêtres concernées indisponibles.
/// Le volume total est borné et les timestamps dupliqués sont refusés après tri.
pub(crate) async fn read_trend(
    config: Option<&HistorianConfig>,
    path: &str,
    from: i64,
    to: i64,
) -> TrendSeries {
    if path.trim().is_empty() || path.len() > 1024 || from >= to {
        return Err("Chemin ou periode invalide (timestamps en millisecondes)".into());
    }
    let config = config.ok_or("Historian desactive")?;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|_| "Lecture Historian indisponible")?;
    let start = from
        .checked_sub(2 * 86_400_000)
        .and_then(|value| value.checked_mul(1000))
        .ok_or("Date hors plage")?;
    let mut end = to
        .checked_add(2 * 86_400_000)
        .and_then(|value| value.checked_mul(1000))
        .ok_or("Date hors plage")?;
    let mut samples = Vec::new();
    loop {
        let points = client
            .query_raw(path, start, end, 20_000)
            .await
            .map_err(|_| "Lecture Historian indisponible")?;
        if points.is_empty() {
            break;
        }
        let oldest = points
            .iter()
            .map(|point| point.timestamp)
            .min()
            .ok_or("Lecture vide")?;
        let complete = points.len() < 20_000;
        if samples.len() + points.len() > MAX_TREND_SAMPLES {
            return Err("Plus de 500 000 releves : reduisez la periode".into());
        }
        samples.extend(points.into_iter().map(|point| {
            (
                point.timestamp,
                (point.quality == Quality::Good)
                    .then(|| point.value.as_f64())
                    .flatten()
                    .filter(|value| value.is_finite()),
            )
        }));
        if complete || oldest <= start {
            break;
        }
        end = oldest - 1;
    }
    samples.sort_by_key(|point| point.0);
    if samples.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Err("Releves dupliques ou non chronologiques".into());
    }
    Ok(samples)
}
