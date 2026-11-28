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
//! Lecture et écriture strictes du texte délimité, indépendantes des champs Energy.
//! Chaque enregistrement conserve sa ligne physique de début, même si une cellule
//! entre guillemets contient plusieurs lignes.
use super::Diagnostic;

#[derive(Debug)]
pub struct Record {
    pub line: usize,
    pub cells: Vec<String>,
}

fn read(text: &str, separator: char) -> Result<Vec<Record>, Diagnostic> {
    let mut records = Vec::new();
    let mut cells = Vec::new();
    let mut cell = String::new();
    let (mut quoted, mut closed) = (false, false);
    let (mut line, mut start) = (1, 1);
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cell.push('"');
                } else {
                    quoted = false;
                    closed = true;
                }
            } else {
                if c == '\n' {
                    line += 1;
                }
                cell.push(c);
            }
        } else if c == separator {
            cells.push(std::mem::take(&mut cell));
            closed = false;
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            cells.push(std::mem::take(&mut cell));
            if cells.iter().any(|s| !s.trim().is_empty()) {
                records.push(Record {
                    line: start,
                    cells: std::mem::take(&mut cells),
                });
            } else {
                cells.clear();
            }
            line += 1;
            start = line;
            closed = false;
        } else if c == '"' && cell.is_empty() && !closed {
            quoted = true;
        } else if closed || c == '"' {
            return Err(Diagnostic::error(
                start,
                "",
                "CSV_SYNTAX",
                "Guillemets CSV invalides",
            ));
        } else {
            cell.push(c);
        }
    }
    if quoted {
        return Err(Diagnostic::error(
            start,
            "",
            "CSV_SYNTAX",
            "Cellule CSV non terminée",
        ));
    }
    cells.push(cell);
    if cells.iter().any(|s| !s.trim().is_empty()) {
        records.push(Record { line: start, cells });
    }
    Ok(records)
}

/// Détecte le séparateur puis analyse strictement les enregistrements et leurs lignes.
pub fn parse(text: &str) -> Result<Vec<Record>, Diagnostic> {
    // Détecter sur l’en-tête, jamais sur les données qui peuvent contenir du JSON.
    let candidates: Vec<_> = [';', ',', '\t']
        .into_iter()
        .filter(|&separator| {
            let mut quoted = false;
            let mut found = false;
            for c in text.trim_start_matches('\u{feff}').trim_start().chars() {
                if c == '"' {
                    quoted = !quoted;
                }
                if !quoted && (c == '\n' || c == '\r') {
                    break;
                }
                if !quoted && c == separator {
                    found = true;
                }
            }
            found
        })
        .collect();
    match candidates.as_slice() {
        [separator] => read(text, *separator),
        [] => read(text, ';'), // Un fichier de mise à jour à une seule colonne (id, par exemple) est valide.
        _ => Err(Diagnostic::error(
            1,
            "",
            "CSV_SEPARATOR",
            "Séparateur ambigu",
        )),
    }
}

/// Écrit les cellules avec échappement des guillemets et fins de ligne CRLF.
pub fn stringify(rows: &[Vec<String>], separator: char) -> String {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|value| {
                    if value.contains(['"', '\r', '\n', ';', ',', '\t']) {
                        format!("\"{}\"", value.replace('"', "\"\""))
                    } else {
                        value.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join(&separator.to_string())
        })
        .collect::<Vec<_>>()
        .join("\r\n")
        + "\r\n"
}
