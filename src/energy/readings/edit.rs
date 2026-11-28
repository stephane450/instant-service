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
//! Correction manuelle d'une valeur : validation, contrôle de concurrence et journal.
//! Le transport HTTP choisit le compteur et vérifie les droits ; aucun chemin libre
//! ne peut être transmis par le navigateur. La date, la qualité et le type restent fixes.
use crate::historian::{DataValue, HistorianClient, HistorianConfig, Quality};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub struct Request {
    pub timestamp_us: i64,
    pub expected: DataValue,
    pub quality: Quality,
    pub value: String,
    pub reason: String,
}
#[derive(Serialize)]
pub struct Outcome {
    pub state: &'static str,
    pub message: String,
}
fn outcome(state: &'static str, message: &str) -> Outcome {
    Outcome {
        state,
        message: message.into(),
    }
}
fn same(a: &DataValue, b: &DataValue) -> bool {
    match (a, b) {
        (DataValue::Float(a), DataValue::Float(b)) => a == b,
        (DataValue::Int(a), DataValue::Int(b)) => a == b,
        (DataValue::Bool(a), DataValue::Bool(b)) => a == b,
        (DataValue::String(a), DataValue::String(b)) => a == b,
        _ => false,
    }
}
impl Request {
    pub fn validate(&self) -> Result<DataValue, String> {
        if self.timestamp_us < 0
            || chrono::DateTime::from_timestamp_micros(self.timestamp_us).is_none()
        {
            return Err("Date invalide".into());
        }
        if self.reason.trim().is_empty() || self.reason.chars().count() > 500 {
            return Err("Un motif de correction de 1 à 500 caractères est requis".into());
        }
        if self.value.len() > 16 * 1024
            || matches!(&self.expected, DataValue::String(value) if value.len() > 16 * 1024)
        {
            return Err("La valeur dépasse 16 Kio".into());
        }
        let kind = match self.expected {
            DataValue::Int(_) => "int",
            DataValue::Float(_) => "float",
            DataValue::Bool(_) => "bool",
            DataValue::String(_) => "string",
        };
        let value = super::format::parse_value(&self.value, kind).map_err(str::to_string)?;
        crate::historian::insert::validate_value(&self.expected)?;
        crate::historian::insert::validate_value(&value)?;
        Ok(value)
    }
}

pub async fn apply(
    config: &HistorianConfig,
    path: &str,
    request: &Request,
    author: &str,
) -> Result<Outcome, String> {
    let next = request.validate()?;
    let _guard = super::write::WRITE_LOCK.lock().await;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|error| error.to_string())?;
    if !client
        .historian_wal_ready()
        .await
        .map_err(|error| error.to_string())?
    {
        return Ok(outcome(
            "pending",
            "QuestDB applique encore des écritures. Actualisez les relevés avant de corriger.",
        ));
    }
    let current = client
        .query_raw(path, request.timestamp_us, request.timestamp_us, 2)
        .await
        .map_err(|error| error.to_string())?;
    if current.len() != 1
        || current[0].quality != request.quality
        || !same(&current[0].value, &request.expected)
    {
        return Ok(outcome(
            "conflict",
            "Le relevé a changé, est absent ou possède des doublons. Actualisez avant de corriger.",
        ));
    }
    if same(&request.expected, &next) {
        return Ok(outcome("unchanged", "La valeur est inchangée."));
    }
    let sql = crate::historian::update::statement(
        path,
        request.timestamp_us,
        &request.expected,
        request.quality,
        &next,
    )?;
    let event = super::audit::event(
        "energy.reading.edit",
        "Correction manuelle d’un relevé",
        author,
    )
    .field("path", path)
    .field("timestamp_us", request.timestamp_us)
    .field("before", serde_json::to_string(&request.expected).unwrap())
    .field("after", serde_json::to_string(&next).unwrap())
    .field("reason", request.reason.trim());
    crate::journal::record(event.clone().field("state", "requested"));
    // Une rupture après envoi ne permet pas de conclure à l'absence de correction.
    let sent = client.insert_statement(&sql).await;
    let result = match sent {
        Err(error) if error.as_db_error().is_some() => {
            eprintln!("[Energy] Correction refusée utilisateur={author:?} : {error}");
            outcome(
                "failed",
                "QuestDB a refusé la correction. Consultez le journal serveur.",
            )
        }
        Err(error) => {
            eprintln!("[Energy] Résultat de correction incertain utilisateur={author:?} : {error}");
            outcome("unknown", "Réponse de QuestDB non confirmée. Vérifiez le relevé avant toute nouvelle tentative.")
        }
        Ok(_) => {
            let mut visible = false;
            for _ in 0..20 {
                match client.historian_wal_ready().await {
                    Ok(true) => {
                        visible = true;
                        break;
                    }
                    Ok(false) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                    Err(_) => break,
                }
            }
            if !visible {
                outcome("pending", "Correction acceptée par QuestDB, application WAL en attente. Actualisez avant toute nouvelle tentative.")
            } else {
                match client.query_raw(path, request.timestamp_us, request.timestamp_us, 2).await {
                    Ok(rows) if rows.len() == 1 && rows[0].quality == request.quality && same(&rows[0].value, &next) => outcome("committed", "Valeur corrigée. Actualisez les relevés pour consulter les nouvelles données."),
                    Ok(_) => outcome("conflict", "La correction n’est pas visible : le relevé a changé pendant l’opération. Actualisez les données."),
                    Err(_) => outcome("unknown", "Correction envoyée, relecture indisponible. Vérifiez le relevé avant toute nouvelle tentative."),
                }
            }
        }
    };
    crate::journal::record(event.field("state", result.state));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validation_preserves_type_and_requires_a_reason() {
        let mut request = Request {
            timestamp_us: 1,
            expected: DataValue::Int(10),
            quality: Quality::Good,
            value: "11".into(),
            reason: "Relevé corrigé".into(),
        };
        assert!(matches!(request.validate().unwrap(), DataValue::Int(11)));
        request.value = "11.5".into();
        assert!(request.validate().is_err());
        request.value = "11".into();
        request.reason.clear();
        assert!(request.validate().is_err());
    }
}
