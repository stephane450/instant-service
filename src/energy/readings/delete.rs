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
//! Prévisualisation et confirmation du retrait des relevés ajoutés depuis Energy.
//! Les droits et le compteur sont résolus par le handler HTTP ; le client Historian
//! assure les lectures et le module archive encode le SQL. Les lignes sont conservées.
use crate::historian::{HistorianClient, HistorianConfig};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
pub struct Request {
    pub from: i64,
    pub to: i64,
    #[serde(default)]
    pub reason: String,
    /// Empreinte renvoyée par la prévisualisation ; jamais un simple nombre de lignes.
    pub token: Option<String>,
}
impl Request {
    /// Les bornes HTTP sont en ms et la période de retrait est semi-ouverte.
    /// Un aperçu sans token reste sans mutation et n'exige pas encore de motif.
    pub fn bounds(&self) -> Result<(i64, i64), String> {
        let bounds = super::Range {
            from: self.from,
            to: self.to,
            limit: 1,
        }
        .micros()?;
        if self.from == self.to {
            return Err("La fin doit être après le début".into());
        }
        if self.token.is_some()
            && (self.reason.trim().is_empty() || self.reason.chars().count() > 500)
        {
            return Err("Un motif de suppression de 1 à 500 caractères est requis".into());
        }
        Ok(bounds)
    }
}
#[derive(Serialize)]
pub struct Outcome {
    pub state: &'static str,
    pub count: usize,
    pub token: String,
    pub message: String,
    /// Échantillon d'affichage seulement ; l'empreinte couvre tous les relevés.
    pub readings: Vec<super::Reading>,
}
/// Sans token : aperçu. Avec token : relecture, comparaison puis une seule
/// mutation. Le verrou sérialise les opérations Energy de ce processus.
pub async fn apply(
    config: &HistorianConfig,
    path: &str,
    request: &Request,
    author: &str,
) -> Result<Outcome, String> {
    let (from, to) = request.bounds()?;
    let _guard = super::write::WRITE_LOCK.lock().await;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|e| e.to_string())?;
    client
        .ensure_energy_readings_source()
        .await
        .map_err(|e| e.to_string())?;
    if !client
        .historian_wal_ready()
        .await
        .map_err(|e| e.to_string())?
    {
        return Err("Écritures en attente ; actualisez avant de supprimer".into());
    }
    let points = client
        .energy_manual_points(path, from, to)
        .await
        .map_err(|e| e.to_string())?;
    if points.len() > super::MAX_READ_ROWS {
        return Err("Plus de 100 000 relevés : réduisez la période".into());
    }
    let mut hash = Sha256::new();
    // Inclure la série, les bornes, les valeurs et la provenance ; un simple
    // décompte ne détecterait pas un remplacement entre aperçu et confirmation.
    hash.update(serde_json::to_vec(&(path, from, to, &points)).map_err(|e| e.to_string())?);
    let token = format!("{:x}", hash.finalize());
    let mut result = Outcome {
        state: "preview",
        count: points.len(),
        token,
        message: "Relevés ajoutés depuis cet onglet uniquement. Début inclus, fin exclue.".into(),
        readings: points
            .iter()
            .take(100)
            .map(|(point, _)| super::Reading {
                timestamp_us: point.timestamp,
                value: point.value.clone(),
                quality: point.quality,
            })
            .collect(),
    };
    let Some(expected) = &request.token else {
        return Ok(result);
    };
    if expected != &result.token {
        result.state = "conflict";
        result.message =
            "Les relevés ont changé. Prévisualisez à nouveau avant de supprimer.".into();
        return Ok(result);
    }
    if points.is_empty() {
        result.state = "unchanged";
        result.message = "Aucun relevé à supprimer.".into();
        return Ok(result);
    }
    let archive = format!("__energy_deleted.{}", uuid::Uuid::new_v4());
    // Chaque import est atomique et porte un UUID immuable. Une insertion par
    // une autre instance après la vérification ne peut pas entrer dans ce lot.
    let sources: std::collections::BTreeSet<_> =
        points.iter().map(|(_, source)| source.clone()).collect();
    let sql = crate::historian::archive::statement(
        path,
        from,
        to,
        &archive,
        &sources.into_iter().collect::<Vec<_>>(),
    )?;
    let event = super::audit::event(
        "energy.readings.delete",
        "Suppression de relevés sur une période",
        author,
    )
    .field("path", path)
    .field("archive_path", &archive)
    .field("from_us", from)
    .field("to_us", to)
    .field("count", points.len())
    .field("reason", request.reason.trim());
    crate::journal::record(event.clone().field("state", "requested"));
    match client.insert_statement(&sql).await {
        Ok(_) => {
            result.state = "committed";
            // Attendre la visibilité pour l'actualisation du tableau. Cette
            // attente bornée ne réémet jamais la mutation, même sur erreur réseau.
            let mut visible = false;
            for _ in 0..20 {
                if client.historian_wal_ready().await.unwrap_or(false) {
                    visible = true;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            result.message = if visible { "Suppression enregistrée." }
                else { "Suppression acceptée ; application encore en attente. Actualisez dans quelques instants." }.into();
        }
        Err(e) if e.as_db_error().is_some() => {
            result.state = "failed";
            result.message = "Suppression refusée par QuestDB.".into();
        }
        Err(_) => {
            result.state = "unknown";
            result.message =
                "Résultat non confirmé. Vérifiez les relevés avant toute nouvelle tentative."
                    .into();
        }
    }
    crate::journal::record(event.field("state", result.state));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn confirmation_requires_a_reason_and_a_nonempty_period() {
        let mut request = Request {
            from: 1,
            to: 2,
            token: None,
            reason: String::new(),
        };
        assert!(request.bounds().is_ok());
        request.token = Some("token".into());
        assert!(request.bounds().is_err());
        request.reason = "Erreur de saisie".into();
        assert!(request.bounds().is_ok());
        request.to = 1;
        assert!(request.bounds().is_err());
    }
}
