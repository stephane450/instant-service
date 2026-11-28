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
//! Encodage d'une insertion atomique dans le schéma Historian existant.
//! Aucun identifiant SQL n'est fourni par l'appelant : seuls les littéraux sont variables.
use super::{DataPoint, DataValue};
use chrono::{DateTime, SecondsFormat};

fn literal(value: &str) -> Result<String, String> {
    if value.contains('\0') {
        return Err("Le caractère NUL n'est pas accepté par QuestDB".into());
    }
    Ok(format!("'{}'", value.replace('\'', "''")))
}

/// QuestDB stocke `value` en DOUBLE. Refuser une perte de précision des entiers
/// plutôt que d'enregistrer silencieusement une valeur différente du CSV.
pub fn validate_value(value: &DataValue) -> Result<(), String> {
    match value {
        DataValue::Int(value) if (*value as f64) as i128 != *value as i128 => Err(
            "Cet entier ne peut pas être stocké exactement dans la colonne DOUBLE de l’Historian"
                .into(),
        ),
        DataValue::Float(value) if !value.is_finite() => Err("Nombre fini requis".into()),
        DataValue::String(value) if value.contains('\0') => {
            Err("Le caractère NUL n'est pas accepté par QuestDB".into())
        }
        _ => Ok(()),
    }
}

pub fn statement(points: &[DataPoint]) -> Result<String, String> {
    if points.is_empty() {
        return Err("Aucun relevé à écrire".into());
    }
    // INSERT ... VALUES est validé en entier puis commité en une transaction.
    // QuestDB 10.0.1 réserve le mot-clé ATOMIC à INSERT ... SELECT.
    let mut sql = String::from(
        "INSERT INTO historian_data (timestamp,path,value_type,value,value_str,quality) VALUES ",
    );
    for (index, point) in points.iter().enumerate() {
        validate_value(&point.value)?;
        let date = DateTime::from_timestamp_micros(point.timestamp)
            .ok_or("Date hors limites")?
            .to_rfc3339_opts(SecondsFormat::Micros, true);
        let (kind, number, text) = match &point.value {
            DataValue::Int(value) => ("int", (*value as f64).to_string(), ""),
            DataValue::Float(value) => ("float", value.to_string(), ""),
            DataValue::Bool(value) => ("bool", if *value { "1" } else { "0" }.into(), ""),
            DataValue::String(value) => ("string", "0".into(), value.as_str()),
        };
        if index > 0 {
            sql.push(',');
        }
        sql.push_str(&format!(
            "({},{},'{}',{},{},{})",
            literal(&date)?,
            literal(&point.path)?,
            kind,
            number,
            literal(text)?,
            point.quality as u32
        ));
    }
    Ok(sql)
}

/// Préparer des messages SQL assez petits pour le buffer PG de QuestDB.
/// Les lots alimentent uniquement une table de préparation, jamais la table cible.
pub fn batches(points: &[DataPoint]) -> Result<Vec<String>, String> {
    const MAX_BYTES: usize = 256 * 1024;
    const HEADER: &str =
        "INSERT INTO historian_data (timestamp,path,value_type,value,value_str,quality) VALUES ";
    let mut batches = Vec::new();
    let mut batch = String::from(HEADER);
    let mut rows = 0;
    for point in points {
        let sql = statement(std::slice::from_ref(point))?;
        let tuple = sql.strip_prefix(HEADER).unwrap();
        if HEADER.len() + tuple.len() > MAX_BYTES {
            return Err(
                "Un relevé dépasse la taille maximale de 256 Kio pour l’écriture QuestDB".into(),
            );
        }
        if rows > 0 && (rows >= 1000 || batch.len() + tuple.len() + 1 > MAX_BYTES) {
            batches.push(batch);
            batch = String::from(HEADER);
            rows = 0;
        }
        if rows > 0 {
            batch.push(',');
        }
        batch.push_str(tuple);
        rows += 1;
    }
    if rows > 0 {
        batches.push(batch);
    }
    Ok(batches)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historian::Quality;
    #[test]
    fn encodes_one_atomic_statement_and_escapes_literals() {
        let mut point = DataPoint::from_path_value(
            "meter.'one".into(),
            DataValue::String("x'); DROP TABLE historian_data; --\nnext".into()),
            Quality::Bad,
        );
        point.timestamp = 1_000_001;
        let sql = statement(&[point]).unwrap();
        assert!(sql.starts_with("INSERT INTO historian_data"));
        assert!(sql.contains("'meter.''one'"));
        assert!(sql.contains("'x''); DROP TABLE historian_data; --\nnext'"));
        assert!(sql.contains("1970-01-01T00:00:01.000001Z"));
        assert!(sql.ends_with(",2147483648)"));
    }
    #[test]
    fn encodes_numeric_types_in_the_existing_historian_schema() {
        let points: Vec<_> = [
            DataValue::Int(42),
            DataValue::Float(1.25),
            DataValue::Bool(true),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, value)| {
            let mut point = DataPoint::from_path_value("m".into(), value, Quality::Good);
            point.timestamp = index as i64;
            point
        })
        .collect();
        let sql = statement(&points).unwrap();
        assert!(sql.contains("'int',42,'',0"));
        assert!(sql.contains("'float',1.25,'',0"));
        assert!(sql.contains("'bool',1,'',0"));
        assert_eq!(sql.matches("INSERT INTO").count(), 1);
    }

    #[test]
    fn staging_batches_respect_pg_message_size_and_keep_every_reading() {
        let points: Vec<_> = (0..2501)
            .map(|index| {
                let mut point = DataPoint::from_path_value(
                    "m".into(),
                    DataValue::Float(index as f64),
                    Quality::Good,
                );
                point.timestamp = index;
                point
            })
            .collect();
        let batches = batches(&points).unwrap();
        assert_eq!(batches.len(), 3);
        assert!(batches.iter().all(|sql| sql.len() <= 256 * 1024));
        assert_eq!(
            batches
                .iter()
                .map(|sql| sql.matches("('").count())
                .sum::<usize>(),
            points.len()
        );
        let oversized = DataPoint::from_path_value(
            "m".into(),
            DataValue::String("x".repeat(256 * 1024)),
            Quality::Good,
        );
        assert!(super::batches(&[oversized]).is_err());
    }

    #[test]
    fn refuses_lossy_integers_and_nul_strings() {
        assert!(validate_value(&DataValue::Int(i64::MAX)).is_err());
        assert!(validate_value(&DataValue::Int(9_007_199_254_740_992)).is_ok());
        assert!(validate_value(&DataValue::String("a\0b".into())).is_err());
    }
}
