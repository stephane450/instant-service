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
//! Contrat des cellules CSV partagé par la préparation des imports et leurs modèles.
use crate::historian::{DataValue, Quality};

pub const COLUMNS: &[&str] = &["timestamp", "value", "quality", "value_type"];
pub const HEADER: &str = "timestamp;value;quality;value_type\r\n";

/// Les anciennes saisies à deux colonnes restent des nombres flottants de qualité Good.
/// Les chaînes gardent leurs espaces ; les entiers ne transitent jamais par un flottant.
pub fn parse_value(text: &str, kind: &str) -> Result<DataValue, &'static str> {
    match kind {
        "float" => text
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|value| value.is_finite())
            .map(DataValue::Float)
            .ok_or("Nombre fini attendu (séparateur décimal : point)"),
        "int" => text
            .trim()
            .parse::<i64>()
            .map(DataValue::Int)
            .map_err(|_| "Entier signé sur 64 bits attendu"),
        "bool" => text
            .trim()
            .parse::<bool>()
            .map(DataValue::Bool)
            .map_err(|_| "Booléen attendu : true ou false"),
        "string" => Ok(DataValue::String(text.into())),
        _ => Err("Type attendu : float, int, bool ou string"),
    }
}

pub fn parse_quality(text: &str) -> Result<Quality, &'static str> {
    match text.trim() {
        "Good" => Ok(Quality::Good),
        "Bad" => Ok(Quality::Bad),
        "Uncertain" => Ok(Quality::Uncertain),
        _ => Err("Qualité attendue : Good, Bad ou Uncertain"),
    }
}
