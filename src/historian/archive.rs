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
//! Encodage SQL de l'archivage logique : aucune exécution ni décision de droits.
//! Le chemin et les lots sont résolus côté serveur ; les bornes sont en µs UTC.
fn literal(s: &str) -> Result<String, String> {
    if s.contains('\0') {
        return Err("Caractère NUL interdit".into());
    }
    Ok(format!("'{}'", s.replace('\'', "''")))
}
/// Déplacer les lignes dans une série d'archive, sans effacement physique.
/// Les lots explicites épargnent un import concurrent portant un nouvel UUID.
pub fn statement(
    path: &str,
    from: i64,
    to: i64,
    archive: &str,
    sources: &[String],
) -> Result<String, String> {
    if sources.is_empty() {
        return Err("Aucun lot à supprimer".into());
    }
    let sources = sources
        .iter()
        .map(|s| literal(s))
        .collect::<Result<Vec<_>, _>>()?
        .join(",");
    let sql = format!("UPDATE historian_data SET path={} WHERE path={} AND timestamp >= {from} AND timestamp < {to} AND energy_source LIKE 'energy-data:%' AND energy_source IN ({sources})", literal(archive)?, literal(path)?);
    if sql.len() > 256 * 1024 {
        return Err("Trop de lots distincts : réduisez la période".into());
    }
    Ok(sql)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deletion_is_half_open_and_restricted_to_energy_provenance() {
        let sql = statement("a'b", 1000, 2000, "archive", &["energy-data:batch".into()]).unwrap();
        assert!(sql.contains("path='a''b' AND timestamp >= 1000 AND timestamp < 2000"));
        assert!(sql.ends_with("AND energy_source IN ('energy-data:batch')"));
        assert!(statement("meter", 1000, 2000, "archive", &[]).is_err());
    }
}
