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
//! Correction conditionnelle d'une valeur, sans changement de date, de chemin ou de type.
use super::{DataValue, Quality};
use chrono::{DateTime, SecondsFormat};

fn literal(value: &str) -> Result<String, String> {
    if value.contains('\0') {
        return Err("Caractère NUL interdit".into());
    }
    Ok(format!("'{}'", value.replace('\'', "''")))
}

/// Le WHERE porte aussi sur l'ancienne valeur et sa qualité : une correction
/// concurrente ne doit jamais être écrasée par un formulaire resté ouvert.
pub fn statement(
    path: &str,
    timestamp_us: i64,
    expected: &DataValue,
    quality: Quality,
    next: &DataValue,
) -> Result<String, String> {
    super::insert::validate_value(expected)?;
    super::insert::validate_value(next)?;
    let date = DateTime::from_timestamp_micros(timestamp_us)
        .ok_or("Date invalide")?
        .to_rfc3339_opts(SecondsFormat::Micros, true);
    let (kind, before, after, text) = match (expected, next) {
        (DataValue::Float(a), DataValue::Float(b)) => {
            ("float", a.to_string(), b.to_string(), false)
        }
        (DataValue::Int(a), DataValue::Int(b)) => (
            "int",
            (*a as f64).to_string(),
            (*b as f64).to_string(),
            false,
        ),
        (DataValue::Bool(a), DataValue::Bool(b)) => (
            "bool",
            if *a { "1" } else { "0" }.into(),
            if *b { "1" } else { "0" }.into(),
            false,
        ),
        (DataValue::String(a), DataValue::String(b)) => ("string", literal(a)?, literal(b)?, true),
        _ => return Err("Le type du relevé ne peut pas être modifié".into()),
    };
    let (set, condition) = if text {
        (format!("value_str={after}"), format!("value_str={before}"))
    } else {
        (format!("value={after}"), format!("value={before}"))
    };
    Ok(format!("UPDATE historian_data SET {set} WHERE path={} AND timestamp={} AND value_type='{kind}' AND quality={} AND {condition}", literal(path)?, literal(&date)?, quality as u32))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_is_scoped_and_preserves_the_designated_timestamp() {
        let sql = statement(
            "m.'x",
            1,
            &DataValue::Float(1.),
            Quality::Good,
            &DataValue::Float(2.),
        )
        .unwrap();
        assert!(sql.starts_with("UPDATE historian_data SET value=2 WHERE path='m.''x'"));
        assert!(sql.contains("AND value_type='float' AND quality=0 AND value=1"));
        assert!(!sql.contains("SET timestamp"));
        assert!(statement(
            "m",
            1,
            &DataValue::Int(1),
            Quality::Good,
            &DataValue::Float(2.)
        )
        .is_err());
    }
}
