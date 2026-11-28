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
//! Adaptateur de lecture QuestDB. Les détails de connexion restent hors du métier.
use super::{Range, Reading};
use crate::historian::{HistorianClient, HistorianConfig};
use serde::Serialize;

#[derive(Serialize)]
pub struct Page {
    pub readings: Vec<Reading>,
    /// Si vrai, réduire la période pour consulter les points plus anciens.
    pub truncated: bool,
}

pub async fn read(config: &HistorianConfig, path: &str, range: &Range) -> Result<Page, String> {
    let (from, to) = range.micros()?;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|error| error.to_string())?;
    // Un point supplémentaire permet de signaler explicitement une lecture tronquée.
    let mut points = client
        .query_raw(path, from, to, range.limit as i64 + 1)
        .await
        .map_err(|error| error.to_string())?;
    let truncated = points.len() > range.limit;
    points.truncate(range.limit);
    Ok(Page {
        truncated,
        readings: points
            .into_iter()
            .map(|point| Reading {
                timestamp_us: point.timestamp,
                value: point.value,
                quality: point.quality,
            })
            .collect(),
    })
}

/// Export intégral : le flux PostgreSQL puis HTTP borne la mémoire aux lignes en transit.
/// La limite de consultation ne participe jamais à cette requête.
pub async fn export(
    config: &HistorianConfig,
    path: &str,
    range: &Range,
) -> Result<
    impl futures::Stream<Item = Result<bytes::Bytes, std::io::Error>> + Send + 'static,
    String,
> {
    use futures::StreamExt;
    let (from, to) = range.micros()?;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|error| error.to_string())?;
    // Préparer la requête avant d'envoyer les en-têtes HTTP : les erreurs initiales
    // restent des erreurs API, plutôt qu'un téléchargement annoncé comme réussi.
    let rows = client
        .stream_raw(path, from, to)
        .await
        .map_err(|error| error.to_string())?;
    Ok(async_stream::try_stream! {
        yield bytes::Bytes::from_static(super::export::HEADER.as_bytes());
        futures::pin_mut!(rows);
        let mut buffer = String::with_capacity(64 * 1024);
        while let Some(point) = rows.next().await {
            let point = point.map_err(|error| {
                eprintln!("[Energy] Export CSV interrompu : {error}");
                std::io::Error::other("Export CSV interrompu")
            })?;
            let reading = Reading { timestamp_us: point.timestamp, value: point.value, quality: point.quality };
            buffer.push_str(&super::export::row(&reading));
            // Éviter un fragment HTTP par mesure tout en bornant le tampon de sortie.
            if buffer.len() >= 64 * 1024 {
                yield bytes::Bytes::from(std::mem::take(&mut buffer));
            }
        }
        if !buffer.is_empty() {
            yield bytes::Bytes::from(buffer);
        }
        // Conserver la connexion empruntée au pool pendant tout le téléchargement.
        drop(client);
    })
}
