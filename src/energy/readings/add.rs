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
//! Validation de la saisie unitaire, adaptée au pipeline d'import existant.
//! La conversion CSV permet de partager les règles de dates, types et conflits.
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Request {
    pub timestamp: String,
    pub value: String,
    pub quality: String,
    pub value_type: String,
}
impl Request {
    /// Adapter la saisie au contrat CSV sans perdre les séparateurs, guillemets
    /// ou retours à la ligne d'une valeur texte. Aucune écriture à cette étape.
    pub fn csv(&self) -> Result<String, String> {
        if self.timestamp.len() > 100 || self.value.len() > 16384 {
            return Err("Date ou valeur trop longue".into());
        }
        super::format::parse_value(&self.value, &self.value_type)?;
        super::format::parse_quality(&self.quality)?;
        let cell = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let csv = format!(
            "{}{};{};{};{}\r\n",
            super::format::HEADER,
            cell(&self.timestamp),
            cell(&self.value),
            cell(&self.quality),
            cell(&self.value_type)
        );
        if !super::import::prepare(&csv).valid {
            return Err("Relevé invalide : vérifiez la date, la valeur et le type".into());
        }
        Ok(csv)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn manual_entry_roundtrips_csv_special_characters() {
        let request = Request {
            timestamp: "2026-11-01T00:00:00Z".into(),
            value: "a;\"b\"\nc".into(),
            quality: "Good".into(),
            value_type: "string".into(),
        };
        let preview = super::super::import::prepare(&request.csv().unwrap());
        assert!(preview.valid);
        assert_eq!(preview.rows.len(), 1);
        assert!(Request {
            value_type: "invalid".into(),
            ..request
        }
        .csv()
        .is_err());
    }
}
