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
//! Index de références croisées entre symboles (templates, méthodes, fonctions,
//! instances globales). Voir docs/internals/hot-reload-impact.md.
//!
//! Limite connue (v1) : la résolution du template récepteur d'un appel de méthode
//! est une heuristique best-effort (instanciation directe ou identifiant d'instance
//! globale connue). Les chaînes d'appels plus complexes (champ.champ.methode()) ne
//! sont pas résolues et ne génèrent donc pas de référence.

use crate::ast::*;
use crate::context::Context;
use crate::visitors::visitor::{ExprAcceptor, ExprVisitor, StatementAcceptor, StatementVisitor};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
pub enum SymbolId {
    Template(String),
    Method { template: String, name: String },
    Function(String),
    GlobalInstance { section: String, name: String },
}

pub(crate) fn describe_symbol(symbol: &SymbolId) -> String {
    match symbol {
        SymbolId::Template(name) => format!("template '{}'", name),
        SymbolId::Function(name) => format!("fonction '{}'", name),
        SymbolId::Method { template, name } => format!("méthode '{}.{}'", template, name),
        SymbolId::GlobalInstance { section, name } => format!("instance '{}.{}'", section, name),
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Reference {
    pub from: SymbolId,
    pub to: SymbolId,
    pub byte_pos: usize,
}

/// Index des références, orienté "qui référence ce symbole" (utilisé pour l'impact).
#[derive(Default)]
pub struct ReferenceIndex {
    incoming: HashMap<SymbolId, Vec<Reference>>,
}

fn collect_type_references(
    field_type: &FieldType,
    from: &SymbolId,
    byte_pos: usize,
    refs: &mut Vec<Reference>,
) {
    match field_type {
        FieldType::Template(name) => refs.push(Reference {
            from: from.clone(),
            to: SymbolId::Template(name.clone()),
            byte_pos,
        }),
        FieldType::List(element) => collect_type_references(element, from, byte_pos, refs),
        FieldType::Map(key, value) => {
            collect_type_references(key, from, byte_pos, refs);
            collect_type_references(value, from, byte_pos, refs);
        }
        _ => {}
    }
}

fn collect_signature(func: &FunctionDef, from: &SymbolId, refs: &mut Vec<Reference>) {
    collect_type_references(&func.return_type, from, func.byte_pos, refs);
    for (_, field_type) in &func.params {
        collect_type_references(field_type, from, func.byte_pos, refs);
    }
}

impl ReferenceIndex {
    pub fn referrers_of(&self, sym: &SymbolId) -> &[Reference] {
        self.incoming.get(sym).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Reconstruit l'index complet à partir des définitions actuellement chargées dans `ctx`.
    pub fn rebuild(ctx: &Context) -> Self {
        let mut refs = Vec::new();

        for (name, func) in &ctx.functions {
            let symbol = SymbolId::Function(name.clone());
            collect_signature(func, &symbol, &mut refs);
            let mut collector = ReferenceCollector::new(ctx, symbol);
            collector.collect_statements(&func.body);
            refs.append(&mut collector.refs);
        }

        for (tname, tdef) in &ctx.templates {
            if let Some(parent) = &tdef.parent {
                refs.push(Reference {
                    from: SymbolId::Template(tname.clone()),
                    to: SymbolId::Template(parent.clone()),
                    byte_pos: tdef.byte_pos,
                });
            }
            for field in &tdef.fields {
                collect_type_references(
                    &field.field_type,
                    &SymbolId::Template(tname.clone()),
                    field.byte_pos,
                    &mut refs,
                );
                if let Some(default) = &field.default_value {
                    let mut collector =
                        ReferenceCollector::new(ctx, SymbolId::Template(tname.clone()));
                    collector.current_byte_pos = field.byte_pos;
                    default.accept(&mut collector);
                    refs.append(&mut collector.refs);
                }
            }
            for method in &tdef.methods {
                let sym = SymbolId::Method {
                    template: tname.clone(),
                    name: method.name.clone(),
                };
                collect_signature(method, &sym, &mut refs);
                let mut collector = ReferenceCollector::new(ctx, sym);
                collector.collect_statements(&method.body);
                refs.append(&mut collector.refs);
            }
        }

        for (section_name, section) in &ctx.global_section_names {
            for (instance_name, template_name, field_inits) in &section.instances {
                let sym = SymbolId::GlobalInstance {
                    section: section_name.clone(),
                    name: instance_name.clone(),
                };
                refs.push(Reference {
                    from: sym.clone(),
                    to: SymbolId::Template(template_name.clone()),
                    byte_pos: section.byte_pos,
                });
                let mut collector = ReferenceCollector::new(ctx, sym);
                collector.current_byte_pos = section.byte_pos;
                for (_field_name, expr) in field_inits {
                    expr.accept(&mut collector);
                }
                refs.append(&mut collector.refs);
            }
        }

        let mut incoming: HashMap<SymbolId, Vec<Reference>> = HashMap::new();
        for r in refs {
            incoming.entry(r.to.clone()).or_default().push(r);
        }
        ReferenceIndex { incoming }
    }
}

/// Nature d'une redéfinition détectée par `find_changed_symbols` (voir plus bas).
#[derive(Debug, Clone, Serialize)]
pub enum ChangeKind {
    Added,
    BodyChanged,
    /// Le symbole (identifié par son nom d'origine) n'a plus d'équivalent par nom dans la
    /// nouvelle définition — suppression volontaire ou renommage, le résultat pour les
    /// appelants est identique : l'ancien nom n'existe plus.
    Removed,
}

/// Entrée d'impact : un symbole modifié et la liste de ceux qui le référencent.
#[derive(Debug, Clone, Serialize)]
pub struct ImpactEntry {
    pub changed_symbol: SymbolId,
    pub change_kind: ChangeKind,
    pub referrers: Vec<Reference>,
}

/// Analyse d'impact avant hot reload : ne remonte QUE les symboles dont le nom d'origine
/// disparaît (suppression ou renommage) — le seul cas qui casse silencieusement du code
/// existant. Un simple changement de contenu à nom constant, ou un ajout, ne casse aucun
/// appelant existant et n'a donc pas sa place dans ce garde-fou bloquant (voir
/// docs/internals/hot-reload-impact.md). Cette détection informationnelle est conservée
/// séparément dans `find_changed_symbols`, en vue de la fonctionnalité « Rechercher les
/// références » (indépendante du hot reload, voir docs/internals/find-references.md).
///
/// `original_name` est le nom de l'élément tel qu'il était chargé dans l'éditeur avant
/// modification, transmis tel quel par le front-end (aucune analyse côté client). Chercher
/// un symbole par son *nouveau* nom ne peut jamais trouver de référents, puisque personne ne
/// l'appelle encore sous ce nom : on compare donc explicitement l'ancienne définition (par
/// nom d'origine) à la nouvelle.
///
/// Si `original_name` est absent, on retombe sur une recherche par le nom du nouvel AST
/// (ne peut alors détecter que les suppressions de méthodes/instances à nom de conteneur
/// inchangé, pas un renommage du symbole racine).
pub fn compute_impact(
    ctx: &Context,
    ast: &[Statement],
    original_kind: Option<&str>,
    original_name: Option<&str>,
) -> Vec<ImpactEntry> {
    let index = ReferenceIndex::rebuild(ctx);
    let mut entries = Vec::new();

    let old_key = |expected_kind: &str, fallback: &str| -> String {
        if original_kind == Some(expected_kind) {
            original_name.unwrap_or(fallback).to_string()
        } else {
            fallback.to_string()
        }
    };

    for stmt in ast {
        match stmt {
            Statement::TemplateDef(new_def) => {
                let key = old_key("template", &new_def.name);
                if let Some(existing) = ctx.templates.get(&key) {
                    if existing.name != new_def.name {
                        // Le template d'origine disparaît entièrement : lui-même et toutes ses méthodes
                        let sym = SymbolId::Template(existing.name.clone());
                        entries.push(ImpactEntry {
                            referrers: index.referrers_of(&sym).to_vec(),
                            changed_symbol: sym,
                            change_kind: ChangeKind::Removed,
                        });
                        for old_method in &existing.methods {
                            let sym = SymbolId::Method {
                                template: existing.name.clone(),
                                name: old_method.name.clone(),
                            };
                            entries.push(ImpactEntry {
                                referrers: index.referrers_of(&sym).to_vec(),
                                changed_symbol: sym,
                                change_kind: ChangeKind::Removed,
                            });
                        }
                    } else {
                        // Méthodes supprimées ou renommées (nom d'origine absent des nouvelles méthodes)
                        for old_method in &existing.methods {
                            let still_present =
                                new_def.methods.iter().any(|m| m.name == old_method.name);
                            if !still_present {
                                let sym = SymbolId::Method {
                                    template: new_def.name.clone(),
                                    name: old_method.name.clone(),
                                };
                                entries.push(ImpactEntry {
                                    referrers: index.referrers_of(&sym).to_vec(),
                                    changed_symbol: sym,
                                    change_kind: ChangeKind::Removed,
                                });
                            }
                        }
                    }
                }
            }
            Statement::FunctionDef(new_def) => {
                let key = old_key("function", &new_def.name);
                if let Some(existing) = ctx.functions.get(&key) {
                    if existing.name != new_def.name {
                        let sym = SymbolId::Function(existing.name.clone());
                        entries.push(ImpactEntry {
                            referrers: index.referrers_of(&sym).to_vec(),
                            changed_symbol: sym,
                            change_kind: ChangeKind::Removed,
                        });
                    }
                }
            }
            Statement::GlobalSection(new_section) => {
                let key = old_key("global", &new_section.name);
                if let Some(existing) = ctx.global_section_names.get(&key) {
                    if existing.name != new_section.name {
                        // La section d'origine disparaît : toutes ses instances sont impactées
                        for (instance_name, _template_name, _) in &existing.instances {
                            let sym = SymbolId::GlobalInstance {
                                section: existing.name.clone(),
                                name: instance_name.clone(),
                            };
                            entries.push(ImpactEntry {
                                referrers: index.referrers_of(&sym).to_vec(),
                                changed_symbol: sym,
                                change_kind: ChangeKind::Removed,
                            });
                        }
                    } else {
                        // Instances supprimées, renommées, ou dont le TYPE a changé (nom
                        // d'origine conservé mais template différent) : dans les trois cas,
                        // les appelants existants (ex. `instance.methode()`) ne sont plus
                        // garantis puisque le nouveau type ne possède pas forcément les
                        // mêmes méthodes/champs que l'ancien.
                        for (instance_name, old_template_name, _) in &existing.instances {
                            let new_def = new_section
                                .instances
                                .iter()
                                .find(|(n, _, _)| n == instance_name);
                            let impacted = match new_def {
                                None => true,
                                Some((_, new_template_name, _)) => {
                                    new_template_name != old_template_name
                                }
                            };
                            if impacted {
                                let sym = SymbolId::GlobalInstance {
                                    section: new_section.name.clone(),
                                    name: instance_name.clone(),
                                };
                                entries.push(ImpactEntry {
                                    referrers: index.referrers_of(&sym).to_vec(),
                                    changed_symbol: sym,
                                    change_kind: ChangeKind::Removed,
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Cas d'une suppression complète : l'élément original (identifié par original_kind/
    // original_name) n'apparaît plus DU TOUT dans le nouveau code, donc la boucle
    // ci-dessus (qui ne parcourt que les instructions présentes dans `ast`) ne peut rien
    // détecter — il n'y a aucune instruction correspondante à comparer. C'est le cas d'une
    // suppression de section/template/fonction entière (pas une simple redéfinition).
    if let (Some(kind), Some(name)) = (original_kind, original_name) {
        match kind {
            "global" => {
                let still_submitted = ast
                    .iter()
                    .any(|s| matches!(s, Statement::GlobalSection(gs) if gs.name == name));
                if !still_submitted {
                    if let Some(existing) = ctx.global_section_names.get(name) {
                        for (instance_name, _template_name, _) in &existing.instances {
                            let sym = SymbolId::GlobalInstance {
                                section: existing.name.clone(),
                                name: instance_name.clone(),
                            };
                            entries.push(ImpactEntry {
                                referrers: index.referrers_of(&sym).to_vec(),
                                changed_symbol: sym,
                                change_kind: ChangeKind::Removed,
                            });
                        }
                    }
                }
            }
            "template" => {
                let still_submitted = ast
                    .iter()
                    .any(|s| matches!(s, Statement::TemplateDef(td) if td.name == name));
                if !still_submitted {
                    if let Some(existing) = ctx.templates.get(name) {
                        let external_referrers = |symbol: &SymbolId| {
                            index
                                .referrers_of(symbol)
                                .iter()
                                .filter(|reference| match &reference.from {
                                    SymbolId::Template(owner) => owner != name,
                                    SymbolId::Method { template, .. } => template != name,
                                    _ => true,
                                })
                                .cloned()
                                .collect()
                        };
                        let sym = SymbolId::Template(existing.name.clone());
                        entries.push(ImpactEntry {
                            referrers: external_referrers(&sym),
                            changed_symbol: sym,
                            change_kind: ChangeKind::Removed,
                        });
                        for old_method in &existing.methods {
                            let sym = SymbolId::Method {
                                template: existing.name.clone(),
                                name: old_method.name.clone(),
                            };
                            entries.push(ImpactEntry {
                                referrers: external_referrers(&sym),
                                changed_symbol: sym,
                                change_kind: ChangeKind::Removed,
                            });
                        }
                    }
                }
            }
            "function" => {
                let still_submitted = ast
                    .iter()
                    .any(|s| matches!(s, Statement::FunctionDef(fd) if fd.name == name));
                if !still_submitted {
                    if let Some(existing) = ctx.functions.get(name) {
                        let sym = SymbolId::Function(existing.name.clone());
                        entries.push(ImpactEntry {
                            referrers: index.referrers_of(&sym).to_vec(),
                            changed_symbol: sym,
                            change_kind: ChangeKind::Removed,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    // Un nom disparu sans aucun référent actuel ne casse rien : pas la peine de bloquer
    // l'utilisateur avec une confirmation pour une suppression qui n'a aucun effet.
    entries.retain(|e| !e.referrers.is_empty());
    entries
}

/// Détection informationnelle (non bloquante) des symboles ajoutés ou modifiés à nom
/// constant — extrait de `compute_impact` car ça ne casse aucun appelant existant et n'a
/// donc pas sa place dans le garde-fou de hot reload. Conservé comme brique de base pour la
/// fonctionnalité « Rechercher les références » (voir docs/internals/find-references.md,
/// pas encore exposée via REST/UI — todo).
#[allow(dead_code)]
pub fn find_changed_symbols(
    ctx: &Context,
    ast: &[Statement],
    original_kind: Option<&str>,
    original_name: Option<&str>,
) -> Vec<ImpactEntry> {
    let index = ReferenceIndex::rebuild(ctx);
    let mut entries = Vec::new();

    let old_key = |expected_kind: &str, fallback: &str| -> String {
        if original_kind == Some(expected_kind) {
            original_name.unwrap_or(fallback).to_string()
        } else {
            fallback.to_string()
        }
    };

    for stmt in ast {
        match stmt {
            Statement::TemplateDef(new_def) => {
                let key = old_key("template", &new_def.name);
                if let Some(existing) = ctx.templates.get(&key) {
                    if existing.name == new_def.name {
                        if !crate::versioning::templates_content_equal(existing, new_def) {
                            let sym = SymbolId::Template(new_def.name.clone());
                            entries.push(ImpactEntry {
                                referrers: index.referrers_of(&sym).to_vec(),
                                changed_symbol: sym,
                                change_kind: ChangeKind::BodyChanged,
                            });
                        }
                        for new_method in &new_def.methods {
                            let old_method =
                                existing.methods.iter().find(|m| m.name == new_method.name);
                            let sym = SymbolId::Method {
                                template: new_def.name.clone(),
                                name: new_method.name.clone(),
                            };
                            match old_method {
                                None => entries.push(ImpactEntry {
                                    changed_symbol: sym,
                                    change_kind: ChangeKind::Added,
                                    referrers: vec![],
                                }),
                                Some(m)
                                    if !crate::versioning::functions_content_equal(
                                        m, new_method,
                                    ) =>
                                {
                                    entries.push(ImpactEntry {
                                        referrers: index.referrers_of(&sym).to_vec(),
                                        changed_symbol: sym,
                                        change_kind: ChangeKind::BodyChanged,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            Statement::FunctionDef(new_def) => {
                let key = old_key("function", &new_def.name);
                if let Some(existing) = ctx.functions.get(&key) {
                    if existing.name == new_def.name
                        && !crate::versioning::functions_content_equal(existing, new_def)
                    {
                        let sym = SymbolId::Function(new_def.name.clone());
                        entries.push(ImpactEntry {
                            referrers: index.referrers_of(&sym).to_vec(),
                            changed_symbol: sym,
                            change_kind: ChangeKind::BodyChanged,
                        });
                    }
                }
            }
            Statement::GlobalSection(new_section) => {
                let key = old_key("global", &new_section.name);
                if let Some(existing) = ctx.global_section_names.get(&key) {
                    if existing.name == new_section.name {
                        for (instance_name, new_template, new_inits) in &new_section.instances {
                            let old_instance = existing
                                .instances
                                .iter()
                                .find(|(n, _, _)| n == instance_name);
                            let sym = SymbolId::GlobalInstance {
                                section: new_section.name.clone(),
                                name: instance_name.clone(),
                            };
                            match old_instance {
                                None => entries.push(ImpactEntry {
                                    changed_symbol: sym,
                                    change_kind: ChangeKind::Added,
                                    referrers: vec![],
                                }),
                                Some((_, old_template, old_inits))
                                    if old_template != new_template || old_inits != new_inits =>
                                {
                                    entries.push(ImpactEntry {
                                        referrers: index.referrers_of(&sym).to_vec(),
                                        changed_symbol: sym,
                                        change_kind: ChangeKind::BodyChanged,
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    entries
}

/// Recherche des référents actuels d'un symbole donné, indépendamment de tout hot reload —
/// voir docs/internals/find-references.md.
pub fn find_references(ctx: &Context, symbol: &SymbolId) -> Vec<Reference> {
    ReferenceIndex::rebuild(ctx).referrers_of(symbol).to_vec()
}

struct ReferenceCollector<'a> {
    ctx: &'a Context,
    current: SymbolId,
    current_byte_pos: usize,
    refs: Vec<Reference>,
}

impl<'a> ReferenceCollector<'a> {
    fn new(ctx: &'a Context, current: SymbolId) -> Self {
        Self {
            ctx,
            current,
            current_byte_pos: 0,
            refs: Vec::new(),
        }
    }

    fn collect_statements(&mut self, stmts: &[Statement]) {
        for s in stmts {
            s.accept(self);
        }
    }

    fn push(&mut self, to: SymbolId) {
        self.refs.push(Reference {
            from: self.current.clone(),
            to,
            byte_pos: self.current_byte_pos,
        });
    }

    /// Heuristique best-effort de résolution du template d'une expression réceptrice.
    fn resolve_receiver_template(&self, obj: &Expr) -> Option<String> {
        match obj {
            Expr::NewTemplate(name, _) => Some(name.clone()),
            Expr::Identifier(name) => self.ctx.global_section_names.values().find_map(|section| {
                section
                    .instances
                    .iter()
                    .find_map(|(instance_name, template_name, _)| {
                        (instance_name == name).then(|| template_name.clone())
                    })
            }),
            _ => None,
        }
    }
}

impl<'a> ExprVisitor<()> for ReferenceCollector<'a> {
    fn visit_integer(&mut self, _value: i64) {}
    fn visit_float(&mut self, _value: f64) {}
    fn visit_string(&mut self, _value: &str) {}
    fn visit_boolean(&mut self, _value: bool) {}
    fn visit_null(&mut self) {}
    // Une instance globale référencée par son nom (ex. `holidays: frenchHolidays` dans les
    // field_inits d'une section globale) est une référence à part entière : sans ceci,
    // supprimer une instance encore référencée ailleurs ne déclenchait aucune alerte
    // d'impact avant hot reload.
    fn visit_identifier(&mut self, name: &str) {
        if let Some(section_name) = self.ctx.global_section_names.values().find_map(|section| {
            section
                .instances
                .iter()
                .any(|(instance_name, _, _)| instance_name == name)
                .then(|| section.name.clone())
        }) {
            self.push(SymbolId::GlobalInstance {
                section: section_name,
                name: name.to_string(),
            });
        }
    }
    fn visit_add(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_sub(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_mul(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_div(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_less(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_greater(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_less_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_greater_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_not_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_and(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_or(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        right.accept(self);
    }
    fn visit_not(&mut self, expr: &Expr) {
        expr.accept(self);
    }
    fn visit_new_template(&mut self, template_name: &str, fields: &[(String, Expr)]) {
        self.push(SymbolId::Template(template_name.to_string()));
        for (_name, expr) in fields {
            expr.accept(self);
        }
    }
    fn visit_field_access(&mut self, object: &Expr, _field_name: &str) {
        object.accept(self);
    }
    fn visit_method_call(&mut self, object: &Expr, method_name: &str, args: &[Expr]) {
        if let Some(template) = self.resolve_receiver_template(object) {
            self.push(SymbolId::Method {
                template,
                name: method_name.to_string(),
            });
        }
        object.accept(self);
        for arg in args {
            arg.accept(self);
        }
    }
    fn visit_function_call(&mut self, function_name: &str, args: &[Expr]) {
        self.push(SymbolId::Function(function_name.to_string()));
        for arg in args {
            arg.accept(self);
        }
    }
    fn visit_spawn(&mut self, expr: &Expr) {
        expr.accept(self);
    }
    fn visit_join(&mut self, expr: &Expr) {
        expr.accept(self);
    }
    fn visit_list_literal(&mut self, elements: &[Expr]) {
        for e in elements {
            e.accept(self);
        }
    }
    fn visit_map_literal(&mut self, entries: &[(Expr, Expr)]) {
        for (k, v) in entries {
            k.accept(self);
            v.accept(self);
        }
    }
    fn visit_index(&mut self, object: &Expr, index: &Expr) {
        object.accept(self);
        index.accept(self);
    }
}

impl<'a> StatementVisitor<()> for ReferenceCollector<'a> {
    fn visit_var(&mut self, _name: &str, expr: &Expr, byte_pos: usize) {
        self.current_byte_pos = byte_pos;
        expr.accept(self);
    }
    fn visit_assign(&mut self, _name: &str, expr: &Expr, byte_pos: usize) {
        self.current_byte_pos = byte_pos;
        expr.accept(self);
    }
    fn visit_field_assign(
        &mut self,
        object: &Expr,
        _field_name: &str,
        value: &Expr,
        byte_pos: usize,
    ) {
        self.current_byte_pos = byte_pos;
        object.accept(self);
        value.accept(self);
    }
    fn visit_expr(&mut self, expr: &Expr, byte_pos: usize) {
        self.current_byte_pos = byte_pos;
        expr.accept(self);
    }
    fn visit_if(
        &mut self,
        condition: &Expr,
        then_block: &[Statement],
        else_block: &[Statement],
        byte_pos: usize,
    ) {
        self.current_byte_pos = byte_pos;
        condition.accept(self);
        self.collect_statements(then_block);
        self.collect_statements(else_block);
    }
    fn visit_while(&mut self, condition: &Expr, body: &[Statement], byte_pos: usize) {
        self.current_byte_pos = byte_pos;
        condition.accept(self);
        self.collect_statements(body);
    }
    fn visit_foreach(
        &mut self,
        _var_key: &str,
        _var_value_opt: &Option<String>,
        collection: &Expr,
        body: &[Statement],
        byte_pos: usize,
    ) {
        self.current_byte_pos = byte_pos;
        collection.accept(self);
        self.collect_statements(body);
    }
    fn visit_template_def(&mut self, _template_def: &TemplateDef) {} // gérés par ReferenceIndex::rebuild
    fn visit_function_def(&mut self, _function_def: &FunctionDef) {} // idem
    fn visit_global_section(&mut self, _global_section: &GlobalSection) {} // idem
    fn visit_return(&mut self, expr: &Expr, byte_pos: usize) {
        self.current_byte_pos = byte_pos;
        expr.accept(self);
    }
}
