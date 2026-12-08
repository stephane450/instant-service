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

use crate::ast::Statement;
use crate::context::Context;
use crate::error::RuntimeError;
use std::sync::Arc;

/// Convertit un offset en octets en numéro de ligne et colonne (1-indexé)
fn offset_to_line_col(source: &str, offset: usize) -> (usize, usize) {
    let safe_offset = offset.min(source.len());
    let prefix = &source[..safe_offset];
    let line = prefix.matches('\n').count() + 1;
    let col = prefix
        .rfind('\n')
        .map(|p| safe_offset - p)
        .unwrap_or(safe_offset + 1);
    (line, col)
}

/// Traduit les noms de terminaux LALRPOP en texte lisible
fn format_expected(expected: &[String]) -> String {
    expected
        .iter()
        .map(|s| match s.as_str() {
            "Ident" => "template identifier".to_string(),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Formate une erreur LALRPOP en message lisible avec ligne et colonne
fn format_parse_error(
    code: &str,
    e: lalrpop_util::ParseError<usize, crate::lexer::Token, String>,
) -> String {
    use lalrpop_util::ParseError as PE;
    match e {
        PE::InvalidToken { location } => {
            let (line, col) = offset_to_line_col(code, location);
            format!("ligne {}, colonne {} : token invalide", line, col)
        }
        PE::UnrecognizedEof { location, expected } => {
            let (line, col) = offset_to_line_col(code, location);
            format!(
                "ligne {}, colonne {} : fin de fichier inattendue. Attendu : {}",
                line,
                col,
                format_expected(&expected)
            )
        }
        PE::UnrecognizedToken {
            token: (start, tok, _end),
            expected,
        } => {
            let (line, col) = offset_to_line_col(code, start);
            format!(
                "ligne {}, colonne {} : token inattendu '{}'. Attendu : {}",
                line,
                col,
                tok,
                format_expected(&expected)
            )
        }
        PE::ExtraToken {
            token: (start, tok, _end),
        } => {
            let (line, col) = offset_to_line_col(code, start);
            format!("ligne {}, colonne {} : token superflu '{}'", line, col, tok)
        }
        PE::User { error } => {
            format!("erreur lexicale : {}", error)
        }
    }
}

/// Parse le code source et retourne l'AST
pub fn parse_code(code: &str) -> Result<Vec<Statement>, String> {
    let lexer = crate::lexer::Lexer::new(code);
    let parser = crate::grammar::ProgramParser::new();

    parser.parse(lexer).map_err(|e| format_parse_error(code, e))
}

/// Valide et charge le code dans le contexte de production
///
/// Cette fonction effectue:
/// 1. La validation à blanc sur une copie du contexte
/// 2. Le chargement des définitions dans le contexte de production
/// 3. L'initialisation des sections globales
///
/// Si une erreur survient, le contexte de production reste intact.
pub fn validate_and_load_code(ctx: &mut Context, ast: &[Statement]) -> Result<(), RuntimeError> {
    // Phase 1: Validation à blanc (sur un clone du contexte)
    validate_code(ctx, ast)?;
    // Phase 2: Chargement dans le contexte de production (validé) — hot reload, locked protégé
    crate::runtime::loader::load_definitions(ast, ctx, false)?;
    // Phase 3: Initialisation des sections globales
    crate::runtime::loader::initialize_global_sections(ast, ctx)?;

    // Signaler le hot reload aux observateurs (OPC UA, etc.) — voir reconcile_structure
    ctx.reload_generation
        .fetch_add(1, std::sync::atomic::Ordering::Release);

    Ok(())
}

/// Variante pour le chargement complet (démarrage / relancement) :
/// les templates et fonctions verrouillés peuvent être écrasés
pub fn load_code_full(ctx: &mut Context, ast: &[Statement]) -> Result<(), RuntimeError> {
    validate_code_internal(ctx, ast, true)?;
    crate::runtime::loader::load_definitions(ast, ctx, true)?;
    crate::runtime::loader::initialize_global_sections(ast, ctx)?;
    Ok(())
}

/// Valide le code à blanc sans modifier le contexte de production
///
/// Cette fonction crée un nouveau contexte temporaire avec les définitions du contexte
/// de production, y charge les nouvelles définitions et effectue l'analyse sémantique.
/// Le contexte de production n'est jamais modifié par cette fonction.
pub fn validate_code(ctx: &Context, ast: &[Statement]) -> Result<(), RuntimeError> {
    validate_code_internal(ctx, ast, false)
}

fn validate_code_internal(
    ctx: &Context,
    ast: &[Statement],
    override_locked: bool,
) -> Result<(), RuntimeError> {
    // Créer un contexte temporaire avec les définitions existantes
    // IMPORTANT: Copier le source_code pour que les numéros de ligne soient corrects dans les erreurs
    let mut ctx_temp = Context::with_source(ctx.source_code.clone());
    ctx_temp.execution_timeout = ctx.execution_timeout;

    // Copier les définitions existantes
    ctx_temp.templates = ctx.templates.clone();
    ctx_temp.functions = ctx.functions.clone();
    ctx_temp.vars = ctx.vars.clone();
    ctx_temp.global_section_names = ctx.global_section_names.clone();

    // Copier les fonctions natives et builtin methods (Arc clones)
    ctx_temp.native_functions = Arc::clone(&ctx.native_functions);
    ctx_temp.builtin_methods = Arc::clone(&ctx.builtin_methods);

    // Copier les sections globales (cloner le HashMap interne)
    {
        let global_sections_guard = ctx.global_sections.lock().unwrap();
        let mut temp_global_sections = ctx_temp.global_sections.lock().unwrap();
        *temp_global_sections = global_sections_guard.clone();
    }

    // Copier le registre des schedulers (cloner le HashMap interne)
    {
        let registry_guard = ctx.statescheduler_registry.lock().unwrap();
        let mut temp_registry = ctx_temp.statescheduler_registry.lock().unwrap();
        *temp_registry = registry_guard.clone();
    }

    // Charger les nouvelles définitions sur le contexte temporaire (validation à blanc,
    // ne modifie jamais le versionning : voir docs/internals/versioning.md)
    crate::runtime::loader::load_definitions(ast, &mut ctx_temp, override_locked)?;

    // Analyse sémantique sur le contexte temporaire
    crate::semantic::validate_semantics(ast, &ctx_temp)?;

    Ok(())
}

/// Prévisualise les changements qui seront apportés par le code
///
/// Cette fonction valide le code et retourne les informations sur les éléments
/// qui seront redéfinis (fonctions, templates, sections globales).
/// Le contexte n'est jamais modifié.
///
/// Retourne: (validation_ok, redefinitions)
pub fn preview_changes(
    ctx: &Context,
    ast: &[Statement],
) -> Result<crate::context::ExistenceResult, RuntimeError> {
    // Valider le code (sans modifier le contexte)
    validate_code(ctx, ast)?;

    // Extraire les noms des éléments définis dans l'AST
    let mut query = crate::context::ExistenceQuery::default();

    for stmt in ast {
        match stmt {
            Statement::FunctionDef(func_def) => {
                query.functions.push(func_def.name.clone());
            }
            Statement::TemplateDef(template_def) => {
                query.templates.push(template_def.name.clone());
            }
            Statement::GlobalSection(global_section) => {
                query.global_sections.push(global_section.name.clone());
            }
            _ => {}
        }
    }

    // Vérifier l'existence dans le contexte
    Ok(ctx.check_existence(&query))
}
