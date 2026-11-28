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
//! Orchestration d'un import : validation complète, comparaison et une seule écriture.
//! Le verrou sérialise les imports Energy de ce processus. Il ne verrouille pas les
//! producteurs externes : ne pas importer une période alimentée simultanément ailleurs.
use super::import::{prepare, Candidate};
use crate::energy::csv::Diagnostic;
use crate::historian::{DataPoint, DataValue, HistorianClient, HistorianConfig};
use futures::StreamExt;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

pub(super) static WRITE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[derive(Serialize)]
pub struct Outcome {
    pub state: &'static str,
    pub inserted: usize,
    pub skipped: usize,
    pub diagnostics: Vec<Diagnostic>,
    pub message: String,
}
impl Outcome {
    fn new(state: &'static str, message: impl Into<String>) -> Self {
        Self {
            state,
            inserted: 0,
            skipped: 0,
            diagnostics: vec![],
            message: message.into(),
        }
    }
}

fn identical(candidate: &Candidate, point: &DataPoint) -> bool {
    let same_value = match (&candidate.value, &point.value) {
        (DataValue::Int(a), DataValue::Int(b)) => a == b,
        (DataValue::Float(a), DataValue::Float(b)) => a == b,
        (DataValue::Bool(a), DataValue::Bool(b)) => a == b,
        (DataValue::String(a), DataValue::String(b)) => a == b,
        _ => false,
    };
    same_value && candidate.quality == point.quality
}

/// Isoler les règles de conflit du transport QuestDB permet de les tester sans base.
fn classify<'a>(
    candidates: &'a [Candidate],
    existing: &[DataPoint],
) -> (Vec<&'a Candidate>, Vec<Diagnostic>) {
    let by_time: HashMap<_, _> = candidates
        .iter()
        .map(|row| (row.timestamp_us, row))
        .collect();
    let mut found = HashSet::new();
    let mut conflicts = HashSet::new();
    let mut diagnostics = vec![];
    for point in existing {
        if let Some(candidate) = by_time.get(&point.timestamp) {
            found.insert(point.timestamp);
            if !identical(candidate, point) && conflicts.insert(point.timestamp) {
                diagnostics.push(Diagnostic::error(
                    candidate.line,
                    "timestamp",
                    "EXISTING_CONFLICT",
                    "Un relevé différent existe déjà à cette date ; aucune donnée ne sera écrasée",
                ));
            }
        }
    }
    (
        candidates
            .iter()
            .filter(|row| !found.contains(&row.timestamp_us))
            .collect(),
        diagnostics,
    )
}

pub async fn apply(
    config: &HistorianConfig,
    path: &str,
    csv: &str,
    author: &str,
) -> Result<Outcome, String> {
    let preview = prepare(csv);
    if !preview.valid {
        let mut outcome = Outcome::new(
            "invalid",
            "Le fichier contient des erreurs. Aucune écriture effectuée.",
        );
        outcome.diagnostics = preview.diagnostics;
        return Ok(outcome);
    }
    // Valider la compatibilité avec le stockage avant tout accès en écriture.
    let mut diagnostics = vec![];
    for row in &preview.rows {
        if let Err(error) = crate::historian::insert::validate_value(&row.value) {
            diagnostics.push(Diagnostic::error(row.line, "value", "STORAGE_VALUE", error));
        }
    }
    if !diagnostics.is_empty() {
        let mut outcome = Outcome::new(
            "invalid",
            "Valeurs incompatibles avec le stockage. Aucune écriture effectuée.",
        );
        outcome.diagnostics = diagnostics;
        return Ok(outcome);
    }
    let _guard = WRITE_LOCK.lock().await;
    let (host, port) = config.pg_host_port();
    let client = HistorianClient::connect_with_config(host, port, &config.questdb.pool)
        .await
        .map_err(|error| error.to_string())?;
    client
        .ensure_energy_readings_source()
        .await
        .map_err(|error| error.to_string())?;
    if !client
        .historian_wal_ready()
        .await
        .map_err(|error| error.to_string())?
    {
        return Ok(Outcome::new("pending", "QuestDB applique encore des écritures ou son WAL est suspendu. Aucune écriture envoyée ; réessayez après synchronisation."));
    }
    let from = preview
        .rows
        .iter()
        .map(|row| row.timestamp_us)
        .min()
        .unwrap();
    let to = preview
        .rows
        .iter()
        .map(|row| row.timestamp_us)
        .max()
        .unwrap();
    let wanted: HashSet<_> = preview.rows.iter().map(|row| row.timestamp_us).collect();
    let stream = client
        .stream_raw(path, from, to)
        .await
        .map_err(|error| error.to_string())?;
    futures::pin_mut!(stream);
    let mut existing = vec![];
    while let Some(point) = stream.next().await {
        let point = point.map_err(|error| error.to_string())?;
        if wanted.contains(&point.timestamp) {
            existing.push(point);
        }
    }
    let (missing, conflicts) = classify(&preview.rows, &existing);
    if !conflicts.is_empty() {
        let mut outcome = Outcome::new(
            "conflict",
            "Conflits avec les relevés existants. Aucune écriture effectuée.",
        );
        outcome.diagnostics = conflicts;
        return Ok(outcome);
    }
    let skipped = preview.rows.len() - missing.len();
    if missing.is_empty() {
        let mut outcome = Outcome::new(
            "committed",
            "Tous les relevés sont déjà présents à l’identique.",
        );
        outcome.skipped = skipped;
        return Ok(outcome);
    }
    let points: Vec<_> = missing
        .iter()
        .map(|row| {
            let mut point = DataPoint::from_path_value(path.into(), row.value.clone(), row.quality);
            point.timestamp = row.timestamp_us;
            point
        })
        .collect();
    let batches = crate::historian::insert::batches(&points)?;
    let staging = format!("energy_import_stage_{}", uuid::Uuid::new_v4().simple());
    if let Err(error) = client.stage_import(&staging, &batches).await {
        cleanup_staging(config, &client, &staging).await;
        return Err(format!("Préparation QuestDB : {error}"));
    }
    // Les petits lots ne deviennent des relevés qu'après ce commit atomique unique.
    let audit = super::audit::event("energy.readings.import", "Import CSV de relevés", author)
        .field("path", path)
        .field("from_us", from)
        .field("to_us", to)
        .field("inserted", points.len())
        .field("skipped", skipped);
    crate::journal::record(audit.clone().field("state", "requested"));
    let committed = client.commit_energy_import(&staging).await;
    cleanup_staging(config, &client, &staging).await;
    let outcome: Result<Outcome, String> = match committed {
        Ok(count) if count == points.len() as u64 => {
            eprintln!("[Energy] Import QuestDB auteur={author:?} série={path:?} insérés={} ignorés={skipped} début_us={from} fin_us={to}", points.len());
            // Une réponse de commit n'implique pas une visibilité immédiate en WAL.
            // L'attente est bornée, sans jamais renvoyer l'INSERT.
            let mut visible = false;
            for _ in 0..20 {
                match client.historian_wal_ready().await {
                    Ok(true) => {
                        visible = true;
                        break;
                    }
                    Ok(false) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
                    Err(error) => {
                        eprintln!("[Energy] Vérification WAL après import : {error}");
                        break;
                    }
                }
            }
            let mut outcome = Outcome::new(
                "committed",
                if visible {
                    "Import enregistré. Cliquez sur Consulter pour actualiser les relevés."
                } else {
                    "Import accepté par QuestDB ; son application WAL est encore en attente. Ne relancez pas l’import."
                },
            );
            outcome.inserted = points.len();
            outcome.skipped = skipped;
            Ok(outcome)
        }
        Err(error) if error.as_db_error().is_some() => {
            eprintln!(
                "[Energy] Import atomique refusé auteur={author:?} série={path:?} erreur={error}"
            );
            Ok(Outcome::new("failed", "QuestDB a refusé l’import atomique. Aucune écriture n’a été validée. Consultez le journal serveur pour le détail."))
        }
        result => {
            eprintln!("[Energy] Import QuestDB résultat incertain auteur={author:?} série={path:?} résultat={result:?}");
            Ok(Outcome::new("unknown", "Résultat de l’écriture non confirmé. Vérifiez les relevés avant toute nouvelle tentative ; l’import n’est pas relancé automatiquement."))
        }
    };
    if let Ok(result) = &outcome {
        crate::journal::record(audit.field("state", result.state));
    }
    outcome
}

/// Un échec réseau peut avoir fermé la connexion ; nettoyer avec une autre connexion
/// sans masquer le résultat du commit et sans réémettre l'écriture cible.
async fn cleanup_staging(config: &HistorianConfig, client: &HistorianClient, table: &str) {
    if client.drop_import_table(table).await.is_ok() {
        return;
    }
    let (host, port) = config.pg_host_port();
    match HistorianClient::connect_with_config(host, port, &config.questdb.pool).await {
        Ok(client) => {
            if let Err(error) = client.drop_import_table(table).await {
                eprintln!("[Energy] Table de préparation à nettoyer {table:?} : {error}");
            }
        }
        Err(error) => eprintln!("[Energy] Nettoyage de {table:?} indisponible : {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historian::Quality;
    #[test]
    fn keeps_missing_rows_skips_identical_and_refuses_conflicting_duplicates() {
        let candidates =
            prepare("timestamp;value\n1970-01-01T00:00:01Z;1\n1970-01-01T00:00:02Z;2").rows;
        let mut point = DataPoint::from_path_value("m".into(), DataValue::Float(1.), Quality::Good);
        point.timestamp = 1_000_000;
        let (missing, conflicts) = classify(&candidates, &[point.clone()]);
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].timestamp_us, 2_000_000);
        assert!(conflicts.is_empty());
        point.quality = Quality::Bad;
        let (_, conflicts) = classify(&candidates, &[point]);
        assert_eq!(conflicts[0].code, "EXISTING_CONFLICT");
    }
    #[tokio::test]
    async fn storage_incompatible_values_are_refused_without_database_access() {
        let csv = "timestamp;value;value_type\n1970-01-01T00:00:01Z;9223372036854775807;int";
        let outcome = apply(&HistorianConfig::default(), "m", csv, "test")
            .await
            .unwrap();
        assert_eq!(outcome.state, "invalid");
        assert_eq!(outcome.diagnostics[0].code, "STORAGE_VALUE");
    }

    #[test]
    fn a_conflict_cannot_be_hidden_by_an_identical_row_at_the_same_timestamp() {
        let candidates = prepare("timestamp;value\n1970-01-01T00:00:01Z;1").rows;
        let mut same = DataPoint::from_path_value("m".into(), DataValue::Float(1.), Quality::Good);
        same.timestamp = 1_000_000;
        let mut other = same.clone();
        other.value = DataValue::Float(2.);
        let (_, conflicts) = classify(&candidates, &[same, other]);
        assert_eq!(conflicts.len(), 1);
    }

    #[tokio::test]
    async fn invalid_files_are_rejected_before_connecting() {
        let outcome = apply(&HistorianConfig::default(), "m", "invalid", "test")
            .await
            .unwrap();
        assert_eq!(outcome.state, "invalid");
        assert_eq!(outcome.inserted, 0);
    }
}
