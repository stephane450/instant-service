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
//! Versionning des définitions (templates, fonctions, sections globales).
//! Voir docs/internals/versioning.md.
//!
//! Le versionning est **exclusivement déclenché par une action explicite de commit**
//! (`commit_template`/`commit_function`/`commit_global_section`), jamais automatiquement par
//! un hot reload : recharger du code ne modifie jamais `version`, elle est préservée telle
//! quelle depuis la définition existante (voir `runtime/loader.rs`).

use crate::ast::{FunctionDef, GlobalSection, Statement, TemplateDef, VersionMeta};
use crate::visitors::runtime_visitor::RuntimeVisitor;
use crate::visitors::visitor::StatementVisitor;
use std::fs;
use std::io::Write;

fn now_iso8601() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

fn history_file_path(kind: &str, name: &str) -> String {
    format!("{}/{}/{}.is", crate::startup::history_dir(), kind, name)
}

fn statement_version(stmt: &Statement) -> Option<VersionMeta> {
    match stmt {
        Statement::TemplateDef(d) => d.version.clone(),
        Statement::FunctionDef(d) => d.version.clone(),
        Statement::GlobalSection(d) => d.version.clone(),
        _ => None,
    }
}

fn statement_to_source(stmt: &Statement) -> Option<String> {
    let mut visitor = RuntimeVisitor::new();
    match stmt {
        Statement::TemplateDef(d) => visitor.visit_template_def(d),
        Statement::FunctionDef(d) => visitor.visit_function_def(d),
        Statement::GlobalSection(d) => visitor.visit_global_section(d),
        _ => return None,
    }
    Some(visitor.get_output().to_string())
}

/// Liste les versions archivées d'un symbole (`kind` = "templates"|"functions"|"global"),
/// triées de la plus ancienne à la plus récente. Vide si aucun historique n'existe encore.
/// Jamais consultée au démarrage : le code courant est chargé tel quel (voir loader.rs).
pub fn list_versions(kind: &str, name: &str) -> Vec<VersionMeta> {
    let Ok(content) = fs::read_to_string(history_file_path(kind, name)) else {
        return Vec::new();
    };
    let Ok(statements) = crate::validation::parse_code(&content) else {
        return Vec::new();
    };
    statements.iter().filter_map(statement_version).collect()
}

/// Régénère le code source d'une version archivée précise, pour relecture/restauration.
pub fn load_version_source(kind: &str, name: &str, version: u64) -> Option<String> {
    let content = fs::read_to_string(history_file_path(kind, name)).ok()?;
    let statements = crate::validation::parse_code(&content).ok()?;
    statements
        .iter()
        .find(|s| statement_version(s).map(|v| v.version) == Some(version))
        .and_then(statement_to_source)
}

/// Prochain numéro de version pour un symbole : toujours dérivé de la liste des versions déjà
/// archivées (max + 1), jamais du champ `version` actuellement en mémoire. Garantit l'absence
/// de doublon quel que soit l'état courant du contexte (ex: après un redémarrage).
fn next_version_number(kind: &str, name: &str) -> u64 {
    list_versions(kind, name)
        .iter()
        .map(|v| v.version)
        .max()
        .unwrap_or(0)
        + 1
}

/// Vérifie que `def` correspond toujours au contenu archivé sous le numéro `version.version`.
/// Si le hot reload a fait diverger le contenu (ex: restauration d'une autre version, ou
/// modification manuelle) sans commit explicite, l'étiquette de version ne doit plus être
/// affichée telle quelle : elle mentirait sur l'état réel (voir docs/internals/versioning.md).
pub fn template_still_matches_version(
    name: &str,
    version: &VersionMeta,
    def: &TemplateDef,
) -> bool {
    load_version_source("templates", name, version.version)
        .and_then(|src| crate::validation::parse_code(&src).ok())
        .and_then(|stmts| {
            stmts.into_iter().find_map(|s| match s {
                Statement::TemplateDef(d)
                    if d.version.as_ref().map(|v| v.version) == Some(version.version) =>
                {
                    Some(d)
                }
                _ => None,
            })
        })
        .is_some_and(|archived| templates_content_equal(&archived, def))
}

pub fn function_still_matches_version(
    name: &str,
    version: &VersionMeta,
    def: &FunctionDef,
) -> bool {
    load_version_source("functions", name, version.version)
        .and_then(|src| crate::validation::parse_code(&src).ok())
        .and_then(|stmts| {
            stmts.into_iter().find_map(|s| match s {
                Statement::FunctionDef(d)
                    if d.version.as_ref().map(|v| v.version) == Some(version.version) =>
                {
                    Some(d)
                }
                _ => None,
            })
        })
        .is_some_and(|archived| functions_content_equal(&archived, def))
}

pub fn global_section_still_matches_version(
    name: &str,
    version: &VersionMeta,
    def: &GlobalSection,
) -> bool {
    load_version_source("global", name, version.version)
        .and_then(|src| crate::validation::parse_code(&src).ok())
        .and_then(|stmts| {
            stmts.into_iter().find_map(|s| match s {
                Statement::GlobalSection(d)
                    if d.version.as_ref().map(|v| v.version) == Some(version.version) =>
                {
                    Some(d)
                }
                _ => None,
            })
        })
        .is_some_and(|archived| global_sections_content_equal(&archived, def))
}

/// Ajoute le code source sérialisé dans l'archive append-only project/.history/<kind>/<name>.is
fn archive(kind: &str, name: &str, serialized_def: &str) -> std::io::Result<()> {
    let dir = format!("{}/{}", crate::startup::history_dir(), kind);
    fs::create_dir_all(&dir)?;
    let path = format!("{}/{}.is", dir, name);
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}\n", serialized_def)?;
    Ok(())
}

/// Commit explicite : capture l'état ACTUEL de `def` (pas l'ancien) comme nouvelle version
/// archivée, avec un commentaire optionnel. Retourne les métadonnées créées ; l'appelant doit
/// les réappliquer sur la définition en mémoire (`ctx`) et persister le fichier courant.
pub fn commit_template(
    name: &str,
    def: &TemplateDef,
    comment: Option<String>,
) -> std::io::Result<VersionMeta> {
    let meta = VersionMeta {
        version: next_version_number("templates", name),
        timestamp: now_iso8601(),
        comment,
    };
    let mut stamped = def.clone();
    stamped.version = Some(meta.clone());
    let mut visitor = RuntimeVisitor::new();
    visitor.visit_template_def(&stamped);
    archive("templates", name, visitor.get_output())?;
    Ok(meta)
}

pub fn commit_function(
    name: &str,
    def: &FunctionDef,
    comment: Option<String>,
) -> std::io::Result<VersionMeta> {
    let meta = VersionMeta {
        version: next_version_number("functions", name),
        timestamp: now_iso8601(),
        comment,
    };
    let mut stamped = def.clone();
    stamped.version = Some(meta.clone());
    let mut visitor = RuntimeVisitor::new();
    visitor.visit_function_def(&stamped);
    archive("functions", name, visitor.get_output())?;
    Ok(meta)
}

pub fn commit_global_section(
    name: &str,
    def: &GlobalSection,
    comment: Option<String>,
) -> std::io::Result<VersionMeta> {
    let meta = VersionMeta {
        version: next_version_number("global", name),
        timestamp: now_iso8601(),
        comment,
    };
    let mut stamped = def.clone();
    stamped.version = Some(meta.clone());
    let mut visitor = RuntimeVisitor::new();
    visitor.visit_global_section(&stamped);
    archive("global", name, visitor.get_output())?;
    Ok(meta)
}

/// Remet à zéro tous les `byte_pos` d'un bloc de statements (récursivement dans les
/// sous-blocs if/while/foreach), pour rendre la comparaison de contenu indépendante de la
/// position absolue dans le fichier source — utilisé par `compute_impact` (voir xref.rs) pour
/// détecter si une méthode/fonction a réellement changé de corps.
fn zero_statement_positions(stmts: &mut [Statement]) {
    for s in stmts.iter_mut() {
        match s {
            Statement::Var(_, _, pos) => *pos = 0,
            Statement::Assign(_, _, pos) => *pos = 0,
            Statement::FieldAssign(_, _, _, pos) => *pos = 0,
            Statement::Expr(_, pos) => *pos = 0,
            Statement::Return(_, pos) => *pos = 0,
            Statement::If(_, then_block, else_block, pos) => {
                *pos = 0;
                zero_statement_positions(then_block);
                zero_statement_positions(else_block);
            }
            Statement::While(_, body, pos) => {
                *pos = 0;
                zero_statement_positions(body);
            }
            Statement::Foreach(_, _, _, body, pos) => {
                *pos = 0;
                zero_statement_positions(body);
            }
            Statement::TemplateDef(_) | Statement::FunctionDef(_) | Statement::GlobalSection(_) => {
            }
        }
    }
}

fn normalize_function(def: &FunctionDef) -> FunctionDef {
    let mut d = def.clone();
    d.byte_pos = 0;
    d.version = None;
    zero_statement_positions(&mut d.body);
    d
}

fn normalize_template(def: &TemplateDef) -> TemplateDef {
    let mut d = def.clone();
    d.byte_pos = 0;
    d.version = None;
    for f in &mut d.fields {
        f.byte_pos = 0;
        // Les Expr (default_value) ne portent pas de byte_pos, rien d'autre à normaliser ici.
    }
    d.methods = d.methods.iter().map(normalize_function).collect();
    d
}

/// Compare deux définitions en ignorant les métadonnées non significatives (position dans
/// le fichier, annotation de version) — utilisé par `compute_impact` (xref.rs) pour détecter
/// un changement de contenu réel, indépendamment de l'endroit où le code a été parsé.
pub(crate) fn templates_content_equal(a: &TemplateDef, b: &TemplateDef) -> bool {
    normalize_template(a) == normalize_template(b)
}

pub(crate) fn functions_content_equal(a: &FunctionDef, b: &FunctionDef) -> bool {
    normalize_function(a) == normalize_function(b)
}

pub(crate) fn global_sections_content_equal(a: &GlobalSection, b: &GlobalSection) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    a.byte_pos = 0;
    a.version = None;
    b.byte_pos = 0;
    b.version = None;
    a == b
}
