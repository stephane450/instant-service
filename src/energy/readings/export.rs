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
//! Encodage CSV des relevés bruts, indépendant de la pagination et du transport.
use super::Reading;
use crate::historian::DataValue;
use chrono::{DateTime, SecondsFormat};

pub use super::format::HEADER;

/// Une ligne conserve la précision microseconde et la qualité de la mesure.
/// Le même échappement CSV que les autres exports Energy est réutilisé.
pub fn row(reading: &Reading) -> String {
    let timestamp = DateTime::from_timestamp_micros(reading.timestamp_us)
        .expect("Les timestamps des relevés proviennent de Chrono")
        .to_rfc3339_opts(SecondsFormat::Micros, true);
    let (value, kind) = match &reading.value {
        DataValue::Int(value) => (value.to_string(), "int"),
        DataValue::Float(value) => (value.to_string(), "float"),
        DataValue::Bool(value) => (value.to_string(), "bool"),
        DataValue::String(value) => (value.clone(), "string"),
    };
    crate::energy::csv::table::stringify(
        &[vec![
            timestamp,
            value,
            format!("{:?}", reading.quality),
            kind.into(),
        ]],
        ';',
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::historian::Quality;
    #[test]
    fn exported_data_is_an_import_template_without_losing_types_or_quality() {
        let original = [
            Reading {
                timestamp_us: 1_000_001,
                value: DataValue::Float(123.45),
                quality: Quality::Good,
            },
            Reading {
                timestamp_us: 2_000_002,
                value: DataValue::Int(i64::MAX),
                quality: Quality::Bad,
            },
            Reading {
                timestamp_us: 3_000_003,
                value: DataValue::Bool(false),
                quality: Quality::Uncertain,
            },
            Reading {
                timestamp_us: 4_000_004,
                value: DataValue::String(" a;\"b\"\nnext ".into()),
                quality: Quality::Good,
            },
        ];
        let csv = format!("{HEADER}{}", original.iter().map(row).collect::<String>());
        let preview = crate::energy::readings::import::prepare(&csv);
        assert!(preview.valid);
        assert_eq!(preview.rows.len(), original.len());
        for (candidate, expected) in preview.rows.iter().zip(&original) {
            assert_eq!(candidate.timestamp_us, expected.timestamp_us);
            assert_eq!(candidate.quality, expected.quality);
            assert_eq!(
                serde_json::to_value(&candidate.value).unwrap(),
                serde_json::to_value(&expected.value).unwrap()
            );
        }
    }

    #[test]
    fn export_preserves_precision_quality_and_escaped_values() {
        let reading = Reading {
            timestamp_us: 1_000_001,
            value: DataValue::String("a;\"b\"\nnext".into()),
            quality: Quality::Uncertain,
        };
        let csv = format!("{HEADER}{}", row(&reading));
        let records = crate::energy::csv::table::parse(&csv).unwrap();
        assert_eq!(
            records[1].cells,
            [
                "1970-01-01T00:00:01.000001Z",
                "a;\"b\"\nnext",
                "Uncertain",
                "string"
            ]
        );
    }
}
