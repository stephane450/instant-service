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
//! Lit les échantillons Historian utilisés par les courbes génériques et Énergie.
//! Les échantillons de mauvaise qualité ou non finis sont représentés par une valeur absente.

use super::{HistorianClient, HistorianConfig, Quality};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Error {
    Invalid,
    Disabled,
    Unavailable,
    TooManySamples,
}

const MAX_SAMPLES: i64 = 20_000;

#[derive(Deserialize)]
pub struct TrendQuery {
    pub path: String,
    pub from: i64,
    pub to: i64,
}

impl TrendQuery {
    /// Convertit la période en microsecondes UTC et vérifie le chemin.
    fn bounds(&self) -> Result<(i64, i64), Error> {
        let bounds = self.from.checked_mul(1_000).zip(self.to.checked_mul(1_000));
        if self.path.trim().is_empty()
            || self.path.len() > 1024
            || self.from >= self.to
            || bounds.is_none()
        {
            return Err(Error::Invalid);
        }
        Ok(bounds.unwrap())
    }
}

#[derive(Serialize)]
pub struct TrendSamples {
    pub path: String,
    pub samples: Vec<(i64, Option<f64>)>,
}

/// Lit les échantillons triés en millisecondes, dans la limite prévue par les courbes.
pub(crate) async fn read_trend_samples(
    config: Option<&HistorianConfig>,
    query: TrendQuery,
) -> Result<TrendSamples, Error> {
    let (from, to) = query.bounds()?;
    let config = config.ok_or(Error::Disabled)?;
    let client = connect(config).await?;
    let points = client
        .query_raw(&query.path, from, to, MAX_SAMPLES + 1)
        .await
        .map_err(db_error)?;
    if points.len() > MAX_SAMPLES as usize {
        return Err(Error::TooManySamples);
    }
    let mut samples: Vec<_> = points
        .into_iter()
        .map(|point| {
            let value = if point.quality == Quality::Good {
                point.value.as_f64().filter(|value| value.is_finite())
            } else {
                None
            };
            (point.timestamp / 1_000, value)
        })
        .collect();
    samples.sort_by_key(|sample| sample.0);
    Ok(TrendSamples {
        path: query.path,
        samples,
    })
}

/// Journalise une erreur de lecture et masque le détail du stockage.
pub(crate) fn db_error(error: impl std::fmt::Display) -> Error {
    eprintln!("[Historian] Lecture courbes: {}", error);
    Error::Unavailable
}

/// Ouvre une connexion de lecture avec les paramètres du projet.
pub(crate) async fn connect(config: &HistorianConfig) -> Result<HistorianClient, Error> {
    let (host, port) = config.pg_host_port();
    HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|_| Error::Unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trend_bounds_convert_milliseconds_and_reject_invalid_requests() {
        let query = TrendQuery {
            path: "sensor.value".into(),
            from: 1000,
            to: 2000,
        };
        assert_eq!(query.bounds().unwrap(), (1_000_000, 2_000_000));
        assert!(TrendQuery {
            path: "".into(),
            ..query
        }
        .bounds()
        .is_err());
        assert!(TrendQuery {
            path: "sensor.value".into(),
            from: 2,
            to: 1
        }
        .bounds()
        .is_err());
        assert!(TrendQuery {
            path: "sensor.value".into(),
            from: 0,
            to: i64::MAX
        }
        .bounds()
        .is_err());
    }
}
