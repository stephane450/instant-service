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

pub fn call_nested_method(
    obj_expr: &Box<crate::ast::Expr>,
    method_name: &str,
    args: &Vec<crate::ast::Expr>,
    ctx: &mut crate::context::Context,
) -> Result<crate::ast::Value, crate::error::CompilerError> {
    use crate::ast::Value;

    // 1. Évaluer l'objet pour obtenir l'instance template
    let value = eval_expression(obj_expr, ctx)?;
    // Supposons que l'analyse sémantique garantit déjà que l'objet est une instance de template
    let inst_arc = if let Value::Template(ref arc) = value {
        arc.clone()
    } else {
        return Err(crate::error::CompilerError::runtime(
            "call_nested_method appelé sur une valeur non-template : l'analyse sémantique aurait dû l'empêcher".to_string(),
            0,
        ));
    };

    // 2. Trouver la méthode dans la hiérarchie du template
    let inst = inst_arc.lock().unwrap();
    let template_name = inst.template_name.clone();
    let mut template_def = ctx.templates.get(&template_name);
    let mut method_def = None;
    while let Some(def) = template_def {
        if let Some(m) = def.methods.iter().find(|m| m.name == method_name) {
            method_def = Some(m.clone());
            break;
        }
        if let Some(parent) = &def.parent {
            template_def = ctx.templates.get(parent);
        } else {
            break;
        }
    }
    drop(inst); // Libérer le verrou
    let method = match method_def {
        Some(m) => m,
        None => return Err(crate::error::CompilerError::runtime(
            format!("Méthode '{}' non trouvée dans le template '{}': l'analyse sémantique aurait dû l'empêcher", method_name, template_name),
            0,
        )),
    };

    // 3. Évaluer les arguments
    let mut arg_values = Vec::new();
    for arg in args {
        arg_values.push(eval_expression(arg, ctx)?);
    }

    // 4. Créer un nouveau scope et injecter self
    ctx.push_scope();
    ctx.insert_local_var("self".to_string(), Value::Template(inst_arc.clone()));
    // Lier les paramètres
    for ((param_name, _), value) in method.params.iter().zip(arg_values.iter()) {
        ctx.insert_local_var(param_name.clone(), value.clone());
    }

    // 5. Exécuter le corps de la méthode
    let result = execute_function_body(&method.body, ctx);

    // 6. Restaurer le scope, y compris en cas d'erreur
    ctx.pop_scope();

    Ok(result?.unwrap_or(Value::Void))
}
use crate::ast::{Expr, FieldType, MapKey, Statement, TemplateInstance, Value};
use crate::context::Context;
use crate::error::CompilerError;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Weak};
use crate::lock::Mutex;

// Helper pour obtenir le numéro de ligne depuis byte_pos
fn get_line_number(source_code: &str, byte_pos: usize) -> usize {
    source_code[..byte_pos.min(source_code.len())]
        .chars()
        .filter(|&c| c == '\n')
        .count()
        + 1
}

// Helper pour ajouter le numéro de ligne à une erreur
fn with_line(error: String, source_code: &str, byte_pos: usize) -> CompilerError {
    let line = get_line_number(source_code, byte_pos);
    CompilerError::runtime(error, line)
}

fn expression_access_path(expression: &Expr) -> Option<String> {
    match expression {
        Expr::Identifier(name) => Some(name.clone()),
        Expr::FieldAccess(parent, field) => {
            expression_access_path(parent).map(|path| format!("{path}.{field}"))
        }
        Expr::Index(parent, index) => {
            let path = expression_access_path(parent)?;
            let index = match index.as_ref() {
                Expr::Integer(value) => value.to_string(),
                Expr::String(value) => value.clone(),
                _ => "?".to_string(),
            };
            Some(format!("{path}[{index}]"))
        }
        _ => None,
    }
}

fn expected_template_at_path(ctx: &Context, path: &str) -> Option<String> {
    let mut parts = path.split('.');
    let root = parts.next()?;
    let fields = parts.collect::<Vec<_>>();
    if fields.is_empty() {
        return None;
    }
    let Value::Template(instance) = ctx.get_value_by_path(root)? else {
        return None;
    };
    let mut template_name = instance.lock().unwrap().template_name.clone();
    for (index, field_name) in fields.iter().enumerate() {
        let template = ctx.templates.get(&template_name)?;
        let field = template
            .fields
            .iter()
            .find(|field| field.name == *field_name)?;
        match &field.field_type {
            FieldType::Template(name) if index + 1 == fields.len() => return Some(name.clone()),
            FieldType::Template(name) => template_name = name.clone(),
            _ => return None,
        }
    }
    None
}

// Helper pour additionner deux valeurs numériques
fn add_numbers(lv: &Value, rv: &Value, _ctx: &Context) -> Result<Value, CompilerError> {
    // L'analyse sémantique a déjà validé les types
    match (lv, rv) {
        (Value::Integer(l), Value::Integer(r)) => Ok(Value::Integer(l + r)),
        (Value::Float(l), Value::Float(r)) => Ok(Value::Float(l + r)),
        (Value::Integer(l), Value::Float(r)) => Ok(Value::Float(*l as f64 + r)),
        (Value::Float(l), Value::Integer(r)) => Ok(Value::Float(l + *r as f64)),
        _ => Err(crate::error::CompilerError::runtime(
            "Type validation should have been done in semantic analysis (add_numbers)".to_string(),
            0,
        )),
    }
}

// Helper pour soustraire deux valeurs numériques
fn sub_numbers(lv: &Value, rv: &Value, _ctx: &Context) -> Result<Value, CompilerError> {
    // L'analyse sémantique a déjà validé les types
    match (lv, rv) {
        (Value::Integer(l), Value::Integer(r)) => Ok(Value::Integer(l - r)),
        (Value::Float(l), Value::Float(r)) => Ok(Value::Float(l - r)),
        (Value::Integer(l), Value::Float(r)) => Ok(Value::Float(*l as f64 - r)),
        (Value::Float(l), Value::Integer(r)) => Ok(Value::Float(l - *r as f64)),
        _ => Err(crate::error::CompilerError::runtime(
            "Type validation should have been done in semantic analysis (sub_numbers)".to_string(),
            0,
        )),
    }
}

// Helper pour multiplier deux valeurs numériques
fn mul_numbers(lv: &Value, rv: &Value, _ctx: &Context) -> Result<Value, CompilerError> {
    // L'analyse sémantique a déjà validé les types
    match (lv, rv) {
        (Value::Integer(l), Value::Integer(r)) => Ok(Value::Integer(l * r)),
        (Value::Float(l), Value::Float(r)) => Ok(Value::Float(l * r)),
        (Value::Integer(l), Value::Float(r)) => Ok(Value::Float(*l as f64 * r)),
        (Value::Float(l), Value::Integer(r)) => Ok(Value::Float(l * *r as f64)),
        _ => Err(crate::error::CompilerError::runtime(
            "Type validation should have been done in semantic analysis (mul_numbers)".to_string(),
            0,
        )),
    }
}

// Helper pour diviser deux valeurs numériques
fn div_numbers(lv: &Value, rv: &Value, ctx: &Context) -> Result<Value, CompilerError> {
    // L'analyse sémantique a déjà validé les types
    let line = get_line_number(&ctx.source_code, ctx.current_byte_pos);
    match (lv, rv) {
        (Value::Integer(l), Value::Integer(r)) => {
            if *r == 0 {
                Err(CompilerError::runtime(
                    "Division par zéro".to_string(),
                    line,
                ))
            } else {
                Ok(Value::Integer(l / r))
            }
        }
        (Value::Float(l), Value::Float(r)) => {
            if *r == 0.0 {
                Err(CompilerError::runtime(
                    "Division par zéro".to_string(),
                    line,
                ))
            } else {
                Ok(Value::Float(l / r))
            }
        }
        (Value::Integer(l), Value::Float(r)) => {
            if *r == 0.0 {
                Err(CompilerError::runtime(
                    "Division par zéro".to_string(),
                    line,
                ))
            } else {
                Ok(Value::Float(*l as f64 / r))
            }
        }
        (Value::Float(l), Value::Integer(r)) => {
            if *r == 0 {
                Err(CompilerError::runtime(
                    "Division par zéro".to_string(),
                    line,
                ))
            } else {
                Ok(Value::Float(l / *r as f64))
            }
        }
        _ => Err(crate::error::CompilerError::runtime(
            "Type validation should have been done in semantic analysis (div_numbers)".to_string(),
            0,
        )),
    }
}

// Helper pour comparer deux valeurs numériques
fn compare_numbers<F>(lv: &Value, rv: &Value, op: F, _ctx: &Context) -> Result<Value, CompilerError>
where
    F: Fn(f64, f64) -> bool,
{
    // L'analyse sémantique a déjà validé les types
    let (l, r) = match (lv, rv) {
        (Value::Integer(l), Value::Integer(r)) => (*l as f64, *r as f64),
        (Value::Float(l), Value::Float(r)) => (*l, *r),
        (Value::Integer(l), Value::Float(r)) => (*l as f64, *r),
        (Value::Float(l), Value::Integer(r)) => (*l, *r as f64),
        _ => {
            return Err(crate::error::CompilerError::runtime(
                "Type validation should have been done in semantic analysis (compare_numbers)"
                    .to_string(),
                0,
            ));
        }
    };
    Ok(Value::Boolean(op(l, r)))
}

/// Vérifie si null peut être assigné à un champ donné
/// Retourne une erreur si le champ est de type natif (int, float, bool, string)
fn check_null_assignment(
    field_name: &str,
    template_name: &str,
    ctx: &Context,
    source_code: &str,
    byte_pos: usize,
) -> Result<(), CompilerError> {
    if let Some(template_def) = ctx.templates.get(template_name) {
        // Chercher le champ dans le template ou ses parents
        let field_def = template_def
            .fields
            .iter()
            .find(|f| &f.name == field_name)
            .or_else(|| {
                if let Some(parent_name) = &template_def.parent {
                    if let Some(parent_def) = ctx.templates.get(parent_name) {
                        parent_def.fields.iter().find(|f| &f.name == field_name)
                    } else {
                        None
                    }
                } else {
                    None
                }
            });

        if let Some(field) = field_def {
            match &field.field_type {
                crate::ast::FieldType::Integer
                | crate::ast::FieldType::Float
                | crate::ast::FieldType::Boolean
                | crate::ast::FieldType::String => {
                    return Err(with_line(
                        format!("Impossible d'assigner null à '{}'. Les types natifs (int, float, bool, string) ne peuvent pas être null. Seuls les types template acceptent null.", field_name),
                        source_code,
                        byte_pos
                    ));
                }
                crate::ast::FieldType::List(_) => {
                    return Err(with_line(
                        format!("Impossible d'assigner null à '{}'. Les listes ne peuvent pas être null. Utilisez une liste vide [] à la place.", field_name),
                        source_code,
                        byte_pos
                    ));
                }
                crate::ast::FieldType::Map(_, _) => {
                    return Err(with_line(
                        format!("Impossible d'assigner null à '{}'. Les maps ne peuvent pas être null. Utilisez une map vide {{}} à la place.", field_name),
                        source_code,
                        byte_pos
                    ));
                }
                crate::ast::FieldType::Range => {
                    return Err(with_line(
                        format!("Impossible d'assigner null à '{}'. Les ranges ne peuvent pas être null.", field_name),
                        source_code,
                        byte_pos
                    ));
                }
                crate::ast::FieldType::Void => {
                    return Err(with_line(
                        format!("Impossible d'assigner null à '{}'. Le type void n'est valide que pour les types de retour de fonction.", field_name),
                        source_code,
                        byte_pos
                    ));
                }
                crate::ast::FieldType::Template(_) => {
                    // OK, les templates peuvent être null
                }
            }
        }
    }
    Ok(())
}

fn check_alarm_write(instance: &Arc<Mutex<TemplateInstance>>, field: &str, ctx: &Context, byte_pos: usize) -> Result<(), CompilerError> {
    let current = {
        let instance = instance.lock().unwrap();
        if instance.template_name == crate::runtime::alarm::TYPE {
            return Err(with_line(crate::runtime::alarm::READ_ONLY.into(), &ctx.source_code, byte_pos));
        }
        instance.fields.get(field).cloned()
    };
    if current.as_ref().is_some_and(crate::runtime::alarm::is_alarm) {
        return Err(with_line(crate::runtime::alarm::READ_ONLY.into(), &ctx.source_code, byte_pos));
    }
    Ok(())
}

fn assign_nested_field(
    obj_expr: &Expr,
    field_name: &str,
    new_value: Value,
    ctx: &mut Context,
    byte_pos: usize,
) -> Result<(), CompilerError> {
    if expression_access_path(obj_expr).is_some() {
        if let Ok(Value::Template(instance)) = eval_expression(obj_expr, ctx) {
            let managed = crate::runtime::system_communications::is_managed_type(
                &instance.lock().unwrap().template_name,
            );
            if managed {
                return Err(with_line(
                    crate::runtime::system_communications::READ_ONLY.into(),
                    &ctx.source_code,
                    byte_pos,
                ));
            }
        }
    }
    if let Expr::Index(collection_expr, index_expr) = obj_expr {
        let collection = eval_expression(collection_expr, ctx)?;
        let index = eval_expression(index_expr, ctx)?;
        let indexed_value = match (&collection, &index) {
            (Value::List(values), Value::Integer(index)) => {
                let values = values.lock().unwrap();
                usize::try_from(*index)
                    .ok()
                    .and_then(|index| values.get(index).cloned())
            }
            (Value::Map(values), Value::String(key)) => values
                .lock()
                .unwrap()
                .get(&MapKey::String(key.clone()))
                .cloned(),
            (Value::Map(values), Value::Integer(key)) => {
                values.lock().unwrap().get(&MapKey::Integer(*key)).cloned()
            }
            _ => None,
        }
        .ok_or_else(|| {
            with_line(
                "Index invalide pour l'assignation d'un champ".to_string(),
                &ctx.source_code,
                byte_pos,
            )
        })?;

        let Value::Template(instance_arc) = indexed_value else {
            return Err(with_line(
                "La valeur indexée n'est pas un template".to_string(),
                &ctx.source_code,
                byte_pos,
            ));
        };

        check_alarm_write(&instance_arc, field_name, ctx, byte_pos)?;
        let mut instance = instance_arc.lock().unwrap();
        if crate::runtime::system_communications::is_managed_type(&instance.template_name) {
            return Err(with_line(crate::runtime::system_communications::READ_ONLY.into(), &ctx.source_code, byte_pos));
        }
        let old_value = instance.fields.get(field_name).cloned();
        if matches!(new_value, Value::Null) {
            check_null_assignment(
                field_name,
                &instance.template_name,
                ctx,
                &ctx.source_code,
                byte_pos,
            )?;
            instance.fields.remove(field_name);
        } else {
            instance
                .fields
                .insert(field_name.to_string(), new_value.clone());
        }
        drop(instance);

        fn path_prefix(expr: &Expr) -> Option<String> {
            match expr {
                Expr::Identifier(name) => Some(name.clone()),
                Expr::FieldAccess(parent, field) => {
                    path_prefix(parent).map(|path| format!("{}.{}", path, field))
                }
                _ => None,
            }
        }
        let index_label = match index {
            Value::Integer(index) => index.to_string(),
            Value::String(index) => serde_json::to_string(&index).unwrap_or_default(),
            _ => "?".to_string(),
        };
        let indexed_path = path_prefix(collection_expr)
            .map(|path| format!("{path}[{index_label}]"));
        refresh_alarms_after_write(ctx, &instance_arc, field_name, indexed_path.as_deref())?;
        if let Some(collection_path) = path_prefix(collection_expr) {
            ctx.notify_var_change(
                format!("{}[{}].{}", collection_path, index_label, field_name),
                &new_value,
                old_value.as_ref(),
            );
        }
        return Ok(());
    }

    // Construire le chemin d'accès
    let mut path = Vec::new();
    let mut current_expr = obj_expr;
    // Décomposer l'expression en chemin (de l'extérieur vers l'intérieur)
    loop {
        match current_expr {
            Expr::FieldAccess(inner, name) => {
                path.push(name.clone());
                current_expr = inner.as_ref();
            }
            Expr::Identifier(name) => {
                path.push(name.clone());
                break;
            }
            _ => {
                return Err(with_line(
                    "Expression d'accès invalide pour l'assignation".to_string(),
                    &ctx.source_code,
                    byte_pos,
                ))
            }
        }
    }

    // Inverser pour avoir le chemin de la racine aux feuilles
    path.reverse();

    // Cas particulier: chemin de longueur 1 (p.x = value)
    if path.len() == 1 {
        let var_name = &path[0];

        // Vérifier d'abord si c'est un type builtin
        if let Some(Value::Template(inst_arc)) = ctx.get_var(var_name).cloned() {
            let template_name = {
                let inst = inst_arc.lock().unwrap();
                inst.template_name.clone()
            };
            if ctx.builtin_methods.is_builtin_type(&template_name)
                && ctx.builtin_methods.has_field(&template_name, field_name)
            {
                // Utiliser le setter du champ builtin
                if let Some(field_def) = ctx.builtin_methods.get_field(&template_name, field_name) {
                    if let Some(setter) = &field_def.setter {
                        let template_value = Value::Template(inst_arc.clone());
                        setter(&template_value, new_value)
                            .map_err(|e| with_line(e, &ctx.source_code, byte_pos))?;
                        return Ok(());
                    } else {
                        return Err(with_line(
                            format!(
                                "Le champ '{}' de {} est en lecture seule",
                                field_name, template_name
                            ),
                            &ctx.source_code,
                            byte_pos,
                        ));
                    }
                } else {
                    return Err(with_line(
                        format!(
                            "Le champ '{}' n'existe pas dans {}",
                            field_name, template_name
                        ),
                        &ctx.source_code,
                        byte_pos,
                    ));
                }
            }
        }

        // Cas standard: template normal
        if let Some(Value::Template(instance_arc)) = ctx.get_var(var_name).cloned() {
            check_alarm_write(&instance_arc, field_name, ctx, byte_pos)?;
            let mut instance = instance_arc.lock().unwrap();
            let old_value = instance.fields.get(field_name).cloned();

            // Notifier l'observer avec le chemin complet AVANT de déplacer new_value
            let full_path = format!("{}.{}", var_name, field_name);
            ctx.notify_var_change(full_path, &new_value, old_value.as_ref());

            if matches!(new_value, Value::Null) {
                check_null_assignment(
                    field_name,
                    &instance.template_name,
                    ctx,
                    &ctx.source_code,
                    byte_pos,
                )?;
                instance.fields.remove(field_name);
            } else {
                instance.fields.insert(field_name.to_string(), new_value);
            }
            drop(instance);
            refresh_alarms_after_write(ctx, &instance_arc, field_name, Some(var_name))?;

            // No need to re-insert, Arc<Mutex<...>> is shared
            for (section_name, section_def) in &ctx.global_section_names {
                for (instance_name, _, _) in &section_def.instances {
                    if instance_name == var_name {
                        let key = format!("{}.{}", section_name, instance_name);
                        ctx.global_sections
                            .lock()
                            .unwrap()
                            .insert(key, Arc::clone(&instance_arc));
                        return Ok(());
                    }
                }
            }
            return Ok(());
        }
        return Err(with_line(
            format!("Variable '{}' n'est pas une instance de template", var_name),
            &ctx.source_code,
            byte_pos,
        ));
    }

    // Cas général: chemin de longueur >= 2
    // Exemple: ["section1", "r", "top"] pour section1.r.top.x

    // Étape 1: Récupérer l'instance racine
    let root_name = &path[0];
    let root_instance_arc = if ctx.global_section_names.contains_key(root_name) {
        let instance_name = &path[1];
        let key = format!("{}.{}", root_name, instance_name);
        ctx.global_sections
            .lock()
            .unwrap()
            .get(&key)
            .ok_or_else(|| {
                with_line(
                    format!(
                        "Instance '{}' non trouvée dans la section '{}'",
                        instance_name, root_name
                    ),
                    &ctx.source_code,
                    byte_pos,
                )
            })?
            .clone()
    } else if let Some(Value::Template(instance_arc)) = ctx.get_var(root_name) {
        instance_arc.clone()
    } else {
        return Err(crate::error::CompilerError::runtime(
            format!("'{}' n'est pas une section globale ou une instance de template : l'analyse sémantique aurait dû l'empêcher", root_name),
            byte_pos,
        ));
    };

    let is_global_section = ctx.global_section_names.contains_key(root_name);
    let start_index = if is_global_section { 2 } else { 1 };
    if start_index >= path.len() {
        // Cas: section1.p.x où p est l'instance directe
        check_alarm_write(&root_instance_arc, field_name, ctx, byte_pos)?;
        let mut root_instance = root_instance_arc.lock().unwrap();
        let old_value = root_instance.fields.get(field_name).cloned();

        // Notifier l'observer avec le chemin complet AVANT de déplacer new_value
        let full_path = if is_global_section {
            format!("{}.{}", &path[1], field_name)
        } else {
            format!("{}.{}", root_name, field_name)
        };
        ctx.notify_var_change(full_path, &new_value, old_value.as_ref());

        if matches!(new_value, Value::Null) {
            check_null_assignment(
                field_name,
                &root_instance.template_name,
                ctx,
                &ctx.source_code,
                byte_pos,
            )?;
            root_instance.fields.remove(field_name);
        } else {
            root_instance
                .fields
                .insert(field_name.to_string(), new_value);
        }
        drop(root_instance);
        refresh_alarms_after_write(ctx, &root_instance_arc, field_name, Some(&path[start_index - 1]))?;

        if is_global_section {
            let key = format!("{}.{}", root_name, &path[1]);
            ctx.global_sections
                .lock()
                .unwrap()
                .insert(key.clone(), Arc::clone(&root_instance_arc));
            if ctx.vars.contains_key(&path[1]) {
                ctx.insert_global_var(
                    path[1].clone(),
                    Value::Template(Arc::clone(&root_instance_arc)),
                );
            }
        } else {
            ctx.insert_global_var(
                root_name.clone(),
                Value::Template(Arc::clone(&root_instance_arc)),
            );
            for (section_name, section_def) in &ctx.global_section_names {
                for (instance_name, _, _) in &section_def.instances {
                    if instance_name == root_name {
                        let key = format!("{}.{}", section_name, instance_name);
                        ctx.global_sections
                            .lock()
                            .unwrap()
                            .insert(key, Arc::clone(&root_instance_arc));
                        break;
                    }
                }
            }
        }
        return Ok(());
    }
    // Naviguer dans la chaîne et reconstruire avec la modification
    fn update_nested_for_assign(
        instance_arc: &Arc<Mutex<TemplateInstance>>,
        path: &[String],
        index: usize,
        field_name: &str,
        new_value: &Value,
        ctx: &Context,
        source_code: &str,
        byte_pos: usize,
    ) -> Result<Arc<Mutex<TemplateInstance>>, CompilerError> {
        if index >= path.len() {
            check_alarm_write(instance_arc, field_name, ctx, byte_pos)?;
        }
        let mut instance = instance_arc.lock().unwrap();
        if index >= path.len() {
            if matches!(new_value, Value::Null) {
                check_null_assignment(
                    field_name,
                    &instance.template_name,
                    ctx,
                    source_code,
                    byte_pos,
                )?;
                instance.fields.remove(field_name);
            } else {
                instance
                    .fields
                    .insert(field_name.to_string(), new_value.clone());
            }
            return Ok(Arc::clone(instance_arc));
        }
        let intermediate_field = &path[index];
        if let Some(Value::Template(nested_arc)) = instance.fields.get(intermediate_field) {
            let nested_arc = Arc::clone(nested_arc);
            drop(instance);
            update_nested_for_assign(
                &nested_arc,
                path,
                index + 1,
                field_name,
                new_value,
                ctx,
                source_code,
                byte_pos,
            )
        } else {
            if let Some(template_def) = ctx.templates.get(&instance.template_name) {
                if let Some(field_def) = template_def
                    .fields
                    .iter()
                    .find(|f| &f.name == intermediate_field)
                {
                    if matches!(field_def.field_type, crate::ast::FieldType::Template(_)) {
                        return Err(with_line(format!(
                            "L'attribut '{}' de l'instance de '{}' n'a pas été initialisé. Impossible d'accéder à ses champs.",
                            intermediate_field, instance.template_name
                        ), source_code, byte_pos));
                    }
                }
            }
            return Err(with_line(
                format!(
                    "Le champ '{}' n'existe pas ou n'est pas une instance de template",
                    intermediate_field
                ),
                source_code,
                byte_pos,
            ));
        }
    }
    let target = update_nested_for_assign(
        &root_instance_arc,
        &path[start_index..],
        0,
        field_name,
        &new_value,
        ctx,
        &ctx.source_code,
        byte_pos,
    )?;

    // Notifier l'observer avec le chemin complet
    let full_path = if is_global_section {
        // Pour les sections globales, le chemin commence par l'instance (path[1])
        let mut parts = vec![path[1].clone()];
        parts.extend_from_slice(&path[start_index..]);
        parts.push(field_name.to_string());
        parts.join(".")
    } else {
        // Pour les instances normales, le chemin commence par la variable (path[0])
        let mut parts = path.to_vec();
        parts.push(field_name.to_string());
        parts.join(".")
    };
    let instance_path = full_path.rsplit_once('.').map(|(path, _)| path);
    refresh_alarms_after_write(ctx, &target, field_name, instance_path)?;
    ctx.notify_var_change(full_path, &new_value, None);

    // Étape 3: Sauvegarder la racine modifiée
    if is_global_section {
        let key = format!("{}.{}", root_name, &path[1]);
        ctx.global_sections
            .lock()
            .unwrap()
            .insert(key.clone(), Arc::clone(&root_instance_arc));
        if ctx.vars.contains_key(&path[1]) {
            ctx.insert_global_var_silent(
                path[1].clone(),
                Value::Template(Arc::clone(&root_instance_arc)),
            );
        }
    } else {
        // The write already updated the shared instance in its original scope.
        for (section_name, section_def) in &ctx.global_section_names {
            for (instance_name, _, _) in &section_def.instances {
                if instance_name == root_name {
                    let key = format!("{}.{}", section_name, instance_name);
                    ctx.global_sections
                        .lock()
                        .unwrap()
                        .insert(key, Arc::clone(&root_instance_arc));
                    break;
                }
            }
        }
    }
    Ok(())
}

// Fonction auxiliaire pour collecter tous les champs hérités d'un template
pub fn collect_inherited_fields(
    template_name: &str,
    ctx: &mut Context,
) -> Result<HashMap<String, Value>, CompilerError> {
    let template_def = ctx
        .templates
        .get(template_name)
        .ok_or_else(|| {
            CompilerError::runtime(format!("Template parent '{}' non défini", template_name), 0)
        })?
        .clone();

    let mut fields = HashMap::new();

    // Hériter récursivement des champs du parent
    if let Some(parent_name) = &template_def.parent {
        let parent_fields = collect_inherited_fields(&parent_name, ctx)?;
        fields.extend(parent_fields);
    }

    // Ajouter les champs du template actuel
    for field_def in &template_def.fields {
        if let Some(default_expr) = crate::runtime::builtin_measurements::field_default_expr(field_def) {
            let value = eval_expression(&default_expr, ctx)?;
            fields.insert(field_def.name.clone(), value);
        }
    }

    Ok(fields)
}

// Fonction pour collecter et évaluer les alarmes hérités
pub fn collect_inherited_alarms(
    template_name: &str,
    ctx: &Context,
    instance_fields: &HashMap<String, Value>,
) -> Result<HashMap<String, Value>, CompilerError> {
    evaluate_alarms(
        template_name,
        ctx,
        instance_fields,
        None,
        &mut HashSet::new(),
    )
}

fn alarm_depends_on(expr: &Expr, path: &[String]) -> bool {
    use Expr::*;
    let depends = |expr| alarm_depends_on(expr, path);
    match expr {
        Identifier(name) => name == &path[0],
        FieldAccess(parent, _) => {
            if let Some(access) = expression_access_path(expr) {
                if !access.contains('[') {
                    return access
                        .split('.')
                        .zip(path)
                        .all(|(read, written)| read == written);
                }
            }
            depends(parent)
        }
        Add(a, b)
        | Sub(a, b)
        | Mul(a, b)
        | Div(a, b)
        | Less(a, b)
        | Greater(a, b)
        | LessEqual(a, b)
        | GreaterEqual(a, b)
        | Equal(a, b)
        | NotEqual(a, b)
        | And(a, b)
        | Or(a, b)
        | Index(a, b) => depends(a) || depends(b),
        Not(value) | Spawn(value) | Join(value) => depends(value),
        FunctionCall(_, args) | ListLiteral(args) => args.iter().any(depends),
        MethodCall(receiver, _, args) => depends(receiver) || args.iter().any(depends),
        NewTemplate(_, fields) => fields.iter().any(|(_, value)| depends(value)),
        MapLiteral(entries) => entries
            .iter()
            .any(|(key, value)| depends(key) || depends(value)),
        Integer(_) | Float(_) | String(_) | Boolean(_) | Null => false,
    }
}

#[derive(Default)]
pub(crate) struct AlarmRegistry {
    owners: HashMap<usize, Weak<Mutex<TemplateInstance>>>,
    revision: u64,
}

pub(crate) fn register_alarm_owner(ctx: &Context, instance: &Arc<Mutex<TemplateInstance>>) {
    let template_name = instance.lock().unwrap().template_name.clone();
    let mut definition = ctx.templates.get(&template_name);
    while let Some(template) = definition {
        if !template.alarms.is_empty() {
            let mut registry = ctx.alarm_registry.lock().unwrap();
            registry.owners.retain(|_, owner| owner.strong_count() != 0);
            registry
                .owners
                .insert(Arc::as_ptr(instance) as usize, Arc::downgrade(instance));
            return;
        }
        definition = template
            .parent
            .as_ref()
            .and_then(|name| ctx.templates.get(name));
    }
}

// Retrouve les chemins entre le propriétaire d’une alarme et l’objet modifié,
// y compris si l’écriture passe par un alias ou une autre portée.
fn paths_to_alarm_dependency(
    value: &Value,
    target: &Arc<Mutex<TemplateInstance>>,
    field: &str,
    path: &mut Vec<String>,
    seen: &mut HashSet<usize>,
    paths: &mut Vec<Vec<String>>,
) {
    let identity = match value {
        Value::Template(instance) => Arc::as_ptr(instance) as usize,
        Value::List(list) => Arc::as_ptr(list) as usize,
        Value::Map(map) => Arc::as_ptr(map) as usize,
        _ => return,
    };
    if let Value::Template(instance) = value {
        if Arc::ptr_eq(instance, target) {
            let mut dependency = path.clone();
            dependency.push(field.to_string());
            paths.push(dependency);
        }
    }
    if !seen.insert(identity) {
        return;
    }
    match value {
        Value::Template(instance) => {
            let fields = instance.lock().unwrap().fields.clone();
            for (name, value) in fields {
                path.push(name);
                paths_to_alarm_dependency(&value, target, field, path, seen, paths);
                path.pop();
            }
        }
        Value::List(list) => {
            let values = list.lock().unwrap().clone();
            for value in values {
                paths_to_alarm_dependency(&value, target, field, path, seen, paths);
            }
        }
        Value::Map(map) => {
            let values = map.lock().unwrap().clone();
            for value in values.into_values() {
                paths_to_alarm_dependency(&value, target, field, path, seen, paths);
            }
        }
        _ => {}
    }
    seen.remove(&identity);
}

pub fn refresh_alarms_after_write(
    ctx: &Context,
    target: &Arc<Mutex<TemplateInstance>>,
    field: &str,
    instance_path: Option<&str>,
) -> Result<(), CompilerError> {
    let owners = {
        let mut registry = ctx.alarm_registry.lock().unwrap();
        registry.revision = registry.revision.wrapping_add(1);
        registry
            .owners
            .values()
            .filter_map(Weak::upgrade)
            .collect::<Vec<_>>()
    };
    let mut first_error = None;
    for owner in owners {
        loop {
            let revision = ctx.alarm_registry.lock().unwrap().revision;
            let mut dependencies = Vec::new();
            paths_to_alarm_dependency(
                &Value::Template(Arc::clone(&owner)),
                target,
                field,
                &mut Vec::new(),
                &mut HashSet::new(),
                &mut dependencies,
            );
            if dependencies.is_empty() {
                break;
            }
            let (template_name, fields) = {
                let owner = owner.lock().unwrap();
                (owner.template_name.clone(), owner.fields.clone())
            };
            let updates = evaluate_alarms(
                &template_name,
                ctx,
                &fields,
                Some(&dependencies),
                &mut HashSet::new(),
            );
            let changes = {
                let registry = ctx.alarm_registry.lock().unwrap();
                if registry.revision != revision {
                    continue;
                }
                let mut owner = owner.lock().unwrap();
                let mut changes = Vec::new();
                let updates = match updates {
                    Ok(updates) => updates,
                    Err(error) => {
                        first_error.get_or_insert(error);
                        break;
                    }
                };
                for (name, value) in updates {
                    if matches!((owner.fields.get(&name), &value), (Some(Value::Integer(old)), Value::Integer(new)) if old == new)
                    {
                        continue;
                    }
                    let old = crate::runtime::alarm::apply(&mut owner.fields, &name, &value);
                    let indexed_value = owner.fields[&name].clone();
                    changes.push((name, value, old, indexed_value));
                }
                drop(owner);
                for (_, _, _, value) in &changes {
                    ctx.refresh_alarm_catalog(value);
                }
                changes
            };
            if !changes.is_empty() && ctx.websocket_observer.is_some() {
                let mut prefixes = HashSet::new();
                if Arc::ptr_eq(&owner, target) {
                    prefixes.extend(instance_path.map(str::to_string));
                }
                for (name, value) in &ctx.vars {
                    if matches!(value, Value::Template(root) if Arc::ptr_eq(root, &owner)) {
                        prefixes.insert(name.clone());
                    }
                }
                for (name, value, old, indexed) in &changes {
                    let mut paths = ctx.alarm_variable_paths(indexed).into_iter().collect::<HashSet<_>>();
                    paths.extend(prefixes.iter().map(|prefix| format!("{prefix}.{name}")));
                    for path in paths {
                        ctx.notify_runtime_value_change(path, value, old.as_ref());
                    }
                }
            }
            break;
        }
    }
    ctx.refresh_alarm_catalog_field(target, field);
    first_error.map_or(Ok(()), Err)
}

fn evaluate_alarms(
    template_name: &str,
    ctx: &Context,
    instance_fields: &HashMap<String, Value>,
    changed: Option<&[Vec<String>]>,
    declared: &mut HashSet<String>,
) -> Result<HashMap<String, Value>, CompilerError> {
    let template_def = ctx.templates.get(template_name).ok_or_else(|| {
        CompilerError::runtime(format!("Template parent '{}' non défini", template_name), 0)
    })?;

    let mut alarms = HashMap::new();

    let affected = template_def
        .alarms
        .iter()
        .filter(|alarm| {
            declared.insert(alarm.name.clone())
                && changed.is_none_or(|paths| {
                    paths
                        .iter()
                        .any(|path| alarm_depends_on(&alarm.condition, path))
                })
        })
        .collect::<Vec<_>>();

    // Hériter récursivement des alarmes du parent
    if let Some(parent_name) = &template_def.parent {
        let parent_alarms = evaluate_alarms(&parent_name, ctx, instance_fields, changed, declared)?;
        alarms.extend(parent_alarms);
    }

    // Évaluer les alarmes du template actuel
    if !affected.is_empty() {
        let mut alarm_ctx = Context {
            vars: instance_fields.clone(),
            local_vars: HashMap::new(),
            var_scopes: Vec::new(),
            templates: ctx.templates.clone(),
            functions: ctx.functions.clone(),
            native_functions: Arc::clone(&ctx.native_functions),
            builtin_methods: Arc::clone(&ctx.builtin_methods),
            builtin_types: Arc::clone(&ctx.builtin_types),
            statescheduler_registry: Arc::clone(&ctx.statescheduler_registry),
            global_sections: ctx.global_sections.clone(),
            alarm_catalog: ctx.alarm_catalog.clone(),
            alarm_registry: ctx.alarm_registry.clone(),
            global_section_names: ctx.global_section_names.clone(),
            source_code: ctx.source_code.clone(),
            project_errors: Vec::new(),
            editor_drafts: HashMap::new(),
            spawn_tasks: ctx.spawn_tasks.clone(),
            next_task_id: ctx.next_task_id.clone(),
            current_byte_pos: ctx.current_byte_pos,
            execution_deadline: ctx.execution_deadline,
            execution_timeout: ctx.execution_timeout,
            unbounded_execution: ctx.unbounded_execution,
            intervals: Arc::clone(&ctx.intervals),
            websocket_observer: ctx.websocket_observer.clone(),
            reload_generation: ctx.reload_generation.clone(),
            output: Arc::clone(&ctx.output),
            rights_config: ctx.rights_config.clone(),
            users_config: ctx.users_config.clone(),
        };

        for alarm in affected {
            let result = eval_expr(&alarm.condition, &mut alarm_ctx).map_err(|e| {
                CompilerError::runtime(
                    format!(
                        "Erreur lors de l'évaluation de l'alarme '{}': {}",
                        alarm.name,
                        e.message()
                    ),
                    0,
                )
            })?;

            let active = match result {
                Value::Integer(value) => value != 0,
                Value::Boolean(value) => value,
                _ => return Err(CompilerError::runtime(format!("L’alarme '{}' doit retourner une valeur booléenne", alarm.name), 0)),
            };
            if let Some(value) = crate::runtime::alarm::update(alarm, active, instance_fields.get(&alarm.name)) {
                alarms.insert(alarm.name.clone(), value);
            }
        }
    }

    Ok(alarms)
}

// Fonction auxiliaire pour obtenir le type d'un champ dans la hiérarchie
#[allow(dead_code)]
fn get_field_type_in_hierarchy(
    field_name: &str,
    template_name: &str,
    ctx: &Context,
) -> Option<FieldType> {
    if let Some(template_def) = ctx.templates.get(template_name) {
        // Chercher dans le template actuel
        for field in &template_def.fields {
            if field.name == field_name {
                return Some(field.field_type.clone());
            }
        }
        // Chercher dans le parent
        if let Some(parent_name) = &template_def.parent {
            return get_field_type_in_hierarchy(field_name, parent_name, ctx);
        }
    }
    None
}

// Fonction auxiliaire pour trouver une méthode dans la hiérarchie de templates
#[allow(dead_code)]
fn find_method_in_hierarchy(
    method_name: &str,
    template_name: &str,
    ctx: &Context,
) -> Option<crate::ast::FunctionDef> {
    if let Some(template_def) = ctx.templates.get(template_name) {
        // Chercher dans les méthodes du template actuel
        for method in &template_def.methods {
            if method.name == method_name {
                return Some(method.clone());
            }
        }
        // Chercher dans le parent
        if let Some(parent_name) = &template_def.parent {
            return find_method_in_hierarchy(method_name, parent_name, ctx);
        }
    }
    None
}

/// Interrompt l'exécution si son échéance est dépassée (boucle infinie…).
fn check_deadline(ctx: &Context) -> Result<(), CompilerError> {
    match ctx.execution_deadline {
        Some(deadline) if std::time::Instant::now() >= deadline => Err(CompilerError::runtime(
            format!(
                "Exécution interrompue : durée maximale de {} s dépassée (boucle sans fin ?)",
                ctx.execution_timeout.as_secs()
            ),
            0,
        )),
        _ => Ok(()),
    }
}

fn call_user_function(
    func_def: &crate::ast::FunctionDef,
    args: &[Expr],
    ctx: &mut Context,
) -> Result<Value, CompilerError> {
    // L'analyse sémantique a déjà vérifié le nombre d'arguments

    // Évaluer les arguments
    let mut arg_values = Vec::new();
    for arg in args {
        arg_values.push(eval_expression(arg, ctx)?);
    }

    // Créer un nouveau scope pour cet appel de fonction
    ctx.push_scope();

    // Lier les paramètres aux valeurs dans le nouveau scope
    for (param, value) in func_def.params.iter().zip(arg_values.iter()) {
        ctx.set_var(param.0.clone(), value.clone());
    }

    // Exécuter le corps de la fonction, puis restaurer le scope précédent même
    // en cas d'erreur : sinon ses variables locales masqueraient les globales.
    let result = execute_function_body(&func_def.body, ctx);
    ctx.pop_scope();

    Ok(result?.unwrap_or(Value::Void))
}

const MAX_PENDING_SPAWN_HANDLES: usize = 1024;
static IS_SPAWN_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(64);

fn execute_is<T>(
    ctx: &mut Context,
    execute: impl FnOnce(&mut Context) -> Result<T, CompilerError>,
) -> Result<T, CompilerError> {
    let previous_deadline = ctx.execution_deadline;
    let scope_depth = ctx.var_scopes.len();
    if previous_deadline.is_none() && !ctx.unbounded_execution {
        ctx.execution_deadline = Some(std::time::Instant::now() + ctx.execution_timeout);
    }

    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        check_deadline(ctx)?;
        execute(ctx)
    }));
    ctx.execution_deadline = previous_deadline;
    while ctx.var_scopes.len() > scope_depth {
        ctx.pop_scope();
    }

    result.unwrap_or_else(|panic| {
        let message = crate::supervision::panic_message(panic.as_ref());
        Err(CompilerError::runtime(
            format!("Exécution IS interrompue : {message}"),
            0,
        ))
    })
}

/// Point d’entrée pour les appels externes et les expressions d’initialisation.
pub fn eval_expr(expr: &Expr, ctx: &mut Context) -> Result<Value, CompilerError> {
    execute_is(ctx, |ctx| eval_expression(expr, ctx))
}

fn eval_expression(expr: &Expr, ctx: &mut Context) -> Result<Value, CompilerError> {
    match expr {
        Expr::Integer(n) => Ok(Value::Integer(*n)),
        Expr::Float(f) => Ok(Value::Float(*f)),
        Expr::String(s) => Ok(Value::String(s.clone())),
        Expr::Boolean(b) => Ok(Value::Boolean(*b)),
        Expr::Null => Ok(Value::Null),
        Expr::Identifier(id) => {
            let line = get_line_number(&ctx.source_code, ctx.current_byte_pos);
            if let Some(val) = ctx.get_var(id) {
                return Ok(val.clone());
            }
            // Fallback : si self existe et possède ce champ, retourner le champ du template
            if let Some(Value::Template(self_arc)) = ctx.get_var("self") {
                let self_instance = self_arc.lock().unwrap();
                if let Some(val) = self_instance.fields.get(id) {
                    return Ok(val.clone());
                }
            }
            return Err(CompilerError::runtime(
                format!("Variable '{}' non initialisée", id),
                line,
            ));
        }
        Expr::Add(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;

            // Gestion de la concaténation de strings
            match (&lv, &rv) {
                (Value::String(ls), Value::String(rs)) => {
                    Ok(Value::String(format!("{}{}", ls, rs)))
                }
                (Value::String(ls), Value::Integer(ri)) => {
                    Ok(Value::String(format!("{}{}", ls, ri)))
                }
                (Value::String(ls), Value::Float(rf)) => Ok(Value::String(format!("{}{}", ls, rf))),
                (Value::String(ls), Value::Boolean(rb)) => {
                    Ok(Value::String(format!("{}{}", ls, rb)))
                }
                (Value::Integer(li), Value::String(rs)) => {
                    Ok(Value::String(format!("{}{}", li, rs)))
                }
                (Value::Float(lf), Value::String(rs)) => Ok(Value::String(format!("{}{}", lf, rs))),
                (Value::Boolean(lb), Value::String(rs)) => {
                    Ok(Value::String(format!("{}{}", lb, rs)))
                }
                _ => add_numbers(&lv, &rv, ctx),
            }
        }
        Expr::Sub(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            sub_numbers(&lv, &rv, ctx)
        }
        Expr::Mul(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            mul_numbers(&lv, &rv, ctx)
        }
        Expr::Div(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            div_numbers(&lv, &rv, ctx)
        }
        Expr::Less(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            compare_numbers(&lv, &rv, |a, b| a < b, ctx)
        }
        Expr::Greater(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            compare_numbers(&lv, &rv, |a, b| a > b, ctx)
        }
        Expr::LessEqual(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            compare_numbers(&lv, &rv, |a, b| a <= b, ctx)
        }
        Expr::GreaterEqual(l, r) => {
            let lv = eval_expression(l, ctx)?;
            let rv = eval_expression(r, ctx)?;
            compare_numbers(&lv, &rv, |a, b| a >= b, ctx)
        }
        Expr::Equal(l, r) => {
            // L'analyse sémantique a déjà validé les types compatibles
            match (eval_expression(l, ctx)?, eval_expression(r, ctx)?) {
                (Value::Integer(lv), Value::Integer(rv)) => Ok(Value::Boolean(lv == rv)),
                (Value::Float(lv), Value::Float(rv)) => Ok(Value::Boolean(lv == rv)),
                (Value::Integer(lv), Value::Float(rv)) => Ok(Value::Boolean(lv as f64 == rv)),
                (Value::Float(lv), Value::Integer(rv)) => Ok(Value::Boolean(lv == rv as f64)),
                (Value::String(lv), Value::String(rv)) => Ok(Value::Boolean(lv == rv)),
                (Value::Boolean(lv), Value::Boolean(rv)) => Ok(Value::Boolean(lv == rv)),
                // Comparaison avec null
                (Value::Null, Value::Null) => Ok(Value::Boolean(true)),
                (Value::Null, _) | (_, Value::Null) => Ok(Value::Boolean(false)),
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (Equal)"
                        .to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::NotEqual(l, r) => {
            // L'analyse sémantique a déjà validé les types compatibles
            match (eval_expression(l, ctx)?, eval_expression(r, ctx)?) {
                (Value::Integer(lv), Value::Integer(rv)) => Ok(Value::Boolean(lv != rv)),
                (Value::Float(lv), Value::Float(rv)) => Ok(Value::Boolean(lv != rv)),
                (Value::Integer(lv), Value::Float(rv)) => Ok(Value::Boolean(lv as f64 != rv)),
                (Value::Float(lv), Value::Integer(rv)) => Ok(Value::Boolean(lv != rv as f64)),
                (Value::String(lv), Value::String(rv)) => Ok(Value::Boolean(lv != rv)),
                (Value::Boolean(lv), Value::Boolean(rv)) => Ok(Value::Boolean(lv != rv)),
                // Comparaison avec null
                (Value::Null, Value::Null) => Ok(Value::Boolean(false)),
                (Value::Null, _) | (_, Value::Null) => Ok(Value::Boolean(true)),
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (NotEqual)"
                        .to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::Not(e) => {
            // L'analyse sémantique a déjà validé que l'opérande est booléenne
            let v = eval_expression(e, ctx)?;
            match v {
                Value::Boolean(b) => Ok(Value::Boolean(!b)),
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (Not)".to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::And(l, r) => {
            // L'analyse sémantique a déjà validé que les opérandes sont booléennes
            let lv = eval_expression(l, ctx)?;
            match lv {
                Value::Boolean(false) => Ok(Value::Boolean(false)),
                Value::Boolean(true) => {
                    let rv = eval_expression(r, ctx)?;
                    match rv {
                        Value::Boolean(b) => Ok(Value::Boolean(b)),
                        _ => unreachable!(
                            "Type validation should have been done in semantic analysis"
                        ),
                    }
                }
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (And)".to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::Or(l, r) => {
            // L'analyse sémantique a déjà validé que les opérandes sont booléennes
            let lv = eval_expression(l, ctx)?;
            match lv {
                Value::Boolean(true) => Ok(Value::Boolean(true)),
                Value::Boolean(false) => {
                    let rv = eval_expression(r, ctx)?;
                    match rv {
                        Value::Boolean(b) => Ok(Value::Boolean(b)),
                        _ => unreachable!(
                            "Type validation should have been done in semantic analysis"
                        ),
                    }
                }
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (Or)".to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::NewTemplate(template_name, field_inits) => {
            if template_name == crate::runtime::alarm::TYPE {
                return Err(with_line(crate::runtime::alarm::READ_ONLY.into(), &ctx.source_code, ctx.current_byte_pos));
            }
            if crate::runtime::system_communications::is_managed_type(template_name) {
                return Err(with_line("Ce type intégré est créé automatiquement".into(), &ctx.source_code, ctx.current_byte_pos));
            }
            // Vérifier si c'est un type builtin
            let is_builtin = ctx.builtin_methods.is_builtin_type(template_name);

            if is_builtin {
                // Créer une instance builtin via la factory (utiliser un nom temporaire)
                let builtin_value = ctx
                    .builtin_methods
                    .create_instance(template_name, "")
                    .ok_or_else(|| {
                        CompilerError::runtime(
                            format!("Type builtin '{}' non enregistré", template_name),
                            0,
                        )
                    })?;

                // Appliquer les valeurs fournies pour les champs builtin
                for (field_name, field_expr) in field_inits {
                    let value = eval_expression(field_expr, ctx)?;

                    // Utiliser le setter du champ builtin
                    if let Some(field_def) =
                        ctx.builtin_methods.get_field(template_name, field_name)
                    {
                        if let Some(setter) = &field_def.setter {
                            setter(&builtin_value, value)
                                .map_err(|e| CompilerError::runtime(e, 0))?;
                        }
                    }
                }

                return Ok(builtin_value);
            }

            let template_def = ctx
                .templates
                .get(template_name)
                .ok_or_else(|| {
                    CompilerError::runtime(format!("Template '{}' non défini", template_name), 0)
                })?
                .clone();

            let mut fields = HashMap::new();

            // Hériter des champs du template parent (récursivement)
            if let Some(parent_name) = &template_def.parent {
                let parent_fields = collect_inherited_fields(parent_name, ctx)?;
                fields.extend(parent_fields);
            }

            // Initialiser avec les valeurs par défaut du template actuel
            for field_def in &template_def.fields {
                if let Some(default_expr) = crate::runtime::builtin_measurements::field_default_expr(field_def) {
                    let value = eval_expression(&default_expr, ctx)?;
                    // Les types ont déjà été vérifiés par l'analyseur sémantique
                    fields.insert(field_def.name.clone(), value);
                }
            }

            // Appliquer les valeurs fournies
            for (field_name, field_expr) in field_inits {
                let value = eval_expression(field_expr, ctx)?;
                // L'analyse sémantique a déjà vérifié que le champ existe et que les types sont corrects
                fields.insert(field_name.clone(), value);
            }

            // Initialiser les attributs d'alarmes (incluant ceux hérités)
            let inherited_alarms = collect_inherited_alarms(template_name, ctx, &fields)?;
            fields.extend(inherited_alarms);

            let instance = Arc::new(Mutex::new(TemplateInstance {
                template_name: template_name.clone(),
                fields,
                builtin_data: None,
            }));
            register_alarm_owner(ctx, &instance);
            Ok(Value::Template(instance))
        }
        Expr::FieldAccess(obj_expr, field_name) => {
            // Gérer le cas spécial des sections globales
            if let Expr::Identifier(section_name) = obj_expr.as_ref() {
                // Vérifier si c'est une section globale
                if ctx.global_section_names.contains_key(section_name) {
                    // Accéder à l'instance dans la section globale
                    let key = format!("{}.{}", section_name, field_name);
                    if let Some(instance) = ctx.global_sections.lock().unwrap().get(&key) {
                        return Ok(Value::Template(instance.clone()));
                    } else {
                        return Err(with_line(
                            format!(
                                "L'instance '{}' n'existe pas dans la section globale '{}'",
                                field_name, section_name
                            ),
                            &ctx.source_code,
                            ctx.current_byte_pos,
                        ));
                    }
                }
            }

            // Cas normal : accès à un champ d'une instance
            match eval_expression(obj_expr, ctx)? {
                Value::Template(inst_arc) => {
                    let template_name = {
                        let inst = inst_arc.lock().unwrap();
                        inst.template_name.clone()
                    };

                    // Vérifier si c'est un template builtin qui a ce champ
                    if ctx.builtin_methods.is_builtin_type(&template_name) && ctx.builtin_methods.has_field(&template_name, field_name) {
                        let template_value = Value::Template(inst_arc.clone());
                        if let Some(field_def) = ctx.builtin_methods.get_field(&template_name, field_name) {
                            return (field_def.getter)(&template_value)
                                .map_err(|e| with_line(e, &ctx.source_code, ctx.current_byte_pos));
                        }
                    }

                    // Template normal
                    let inst = inst_arc.lock().unwrap();
                    if let Some(value) = inst.fields.get(field_name) {
                        Ok(value.clone())
                    } else {
                        // Vérifier si c'est un attribut qui existe mais n'est pas initialisé
                        if let Some(template_def) = ctx.templates.get(&inst.template_name) {
                            if let Some(field_def) = template_def.fields.iter().find(|f| &f.name == field_name) {
                                // Si c'est un attribut de type template non initialisé, retourner null
                                if matches!(field_def.field_type, crate::ast::FieldType::Template(_)) {
                                    return Ok(Value::Null);
                                }
                                // Pour les types natifs, c'est une erreur
                                return Err(with_line(
                                    format!("L'attribut '{}' de l'instance de '{}' n'a pas été initialisé. Il doit être initialisé avant d'être lu.",
                                        field_name, inst.template_name),
                                    &ctx.source_code,
                                    ctx.current_byte_pos
                                ));
                            }
                        }
                        return Err(with_line(
                            format!("Le champ '{}' n'existe pas dans l'instance de '{}'", field_name, inst.template_name),
                            &ctx.source_code,
                            ctx.current_byte_pos
                        ))
                    }
                }
                Value::Integer(_) => Err(with_line("Impossible d'accéder à un champ sur un nombre".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::Float(_) => Err(with_line("Impossible d'accéder à un champ sur un nombre".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::String(_) => Err(with_line("Impossible d'accéder à un champ sur une chaîne".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::Boolean(_) => Err(with_line("Impossible d'accéder à un champ sur un booléen".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::List(_) => Err(with_line("Impossible d'accéder à un champ sur une liste".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::Map(_) => {
                    let path = expression_access_path(obj_expr)
                        .unwrap_or_else(|| "l'expression précédente".to_string());
                    let hint = expected_template_at_path(ctx, &path)
                        .map(|template| format!(
                            " Le type déclaré est '{template}' : initialisez cette référence avec une instance de ce template ou une autre instance existante, pas avec '{{}}."
                        ))
                        .unwrap_or_else(|| " Vérifiez l'initialisation de l'attribut intermédiaire : '{{}}' crée une map, pas une instance de template.".to_string());
                    Err(with_line(
                        format!(
                            "Impossible d'accéder au champ '{field_name}' via '{path}' : cette valeur est une map, pas une instance de template.{hint}"
                        ),
                        &ctx.source_code,
                        ctx.current_byte_pos,
                    ))
                }
                Value::Range(_) => Err(with_line("Impossible d'accéder à un champ sur un range".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::SpawnHandle(_) => Err(with_line("Impossible d'accéder à un champ sur un handle spawn".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::Null => Err(with_line("Impossible d'accéder à un champ sur null. Vérifiez que l'attribut est initialisé avant d'accéder à ses champs.".to_string(), &ctx.source_code, ctx.current_byte_pos)),
                Value::Void => Err(with_line("Impossible d'accéder à un champ sur void".to_string(), &ctx.source_code, ctx.current_byte_pos)),
            }
        }
        Expr::MethodCall(obj_expr, method_name, args) => {
            // Évaluer l'objet pour déterminer son type
            let obj_value = eval_expression(obj_expr, ctx)?;

            // Dispatcher selon le type
            match &obj_value {
                Value::Template(inst_arc) => {
                    let template_name = {
                        let inst = inst_arc.lock().unwrap();
                        inst.template_name.clone()
                    };
                    // Vérifier si c'est un template builtin qui a cette méthode
                    if ctx.builtin_methods.is_builtin_type(&template_name)
                        && ctx.builtin_methods.has_method(&template_name, method_name)
                    {
                        call_builtin_method(obj_value, &template_name, method_name, args, ctx)
                    } else {
                        // Méthode définie dans le langage (existant)
                        call_nested_method(obj_expr, method_name, args, ctx)
                    }
                }
                _ => {
                    // Autres types - utiliser la fonction générique existante
                    call_nested_method(obj_expr, method_name, args, ctx)
                }
            }
        }
        Expr::FunctionCall(func_name, args) => {
            // Vérifier d'abord si c'est une fonction native
            if let Some(native_fn) = ctx.native_functions.get(func_name.as_str()) {
                // Cloner le type de fonction pour éviter les problèmes de borrow
                let func_type = native_fn.func.clone();

                // Évaluer les arguments
                let mut arg_values = Vec::new();
                for arg in args {
                    arg_values.push(eval_expression(arg, ctx)?);
                }

                // Appeler la fonction selon son type
                match func_type {
                    crate::runtime::native_functions::NativeFunctionType::Simple(func) => {
                        return func(&arg_values).map_err(|e| CompilerError::runtime(e, 0));
                    }
                    crate::runtime::native_functions::NativeFunctionType::ContextAware(func) => {
                        return func(&arg_values, ctx).map_err(|e| CompilerError::runtime(e, 0));
                    }
                }
            }

            // Sinon, chercher une fonction définie par l'utilisateur
            let func_def = ctx
                .functions
                .get(func_name)
                .ok_or_else(|| {
                    CompilerError::runtime(format!("Fonction '{}' non définie", func_name), 0)
                })?
                .clone();

            check_deadline(ctx)?;
            call_user_function(&func_def, args, ctx)
        }
        Expr::Spawn(expr) => {
            // L'analyse sémantique a déjà vérifié que c'est un appel de fonction
            match expr.as_ref() {
                Expr::FunctionCall(func_name, args) => {
                    if ctx.spawn_tasks.lock().unwrap().len() >= MAX_PENDING_SPAWN_HANDLES {
                        return Err(CompilerError::runtime(
                            "Trop de tâches IS enregistrées dans ce contexte".into(),
                            0,
                        ));
                    }
                    let slot = IS_SPAWN_SLOTS.try_acquire().map_err(|_| {
                        CompilerError::runtime("Trop de tâches IS en cours".into(), 0)
                    })?;

                    // Cloner les données nécessaires pour le thread
                    let func_name = func_name.clone();
                    let func_def = ctx.functions.get(&func_name)
                        .ok_or_else(|| CompilerError::runtime(format!("Fonction '{}' non définie", func_name), 0))?
                        .clone();

                    // Évaluer les arguments maintenant (dans le thread principal)
                    let mut arg_values = Vec::new();
                    for arg in args {
                        arg_values.push(eval_expression(arg, ctx)?);
                    }

                    // Cloner les données nécessaires du contexte
                    let templates = ctx.templates.clone();
                    let functions = ctx.functions.clone();
                    let native_functions = Arc::clone(&ctx.native_functions);
                    let global_sections = ctx.global_sections.clone(); // Arc<Mutex<>> - partagé par référence
                    let global_section_names = ctx.global_section_names.clone();
                    let alarm_catalog = ctx.alarm_catalog.clone();
                    let alarm_registry = ctx.alarm_registry.clone();
                    let source_code = ctx.source_code.clone();
                    let websocket_observer = ctx.websocket_observer.clone();
                    let output = Arc::clone(&ctx.output);
                    let rights_config = ctx.rights_config.clone();
                    let users_config = ctx.users_config.clone();

                    // Générer un ID unique pour cette tâche
                    let task_id = {
                        let mut next_id = ctx.next_task_id.lock().unwrap();
                        let id = *next_id;
                        *next_id += 1;
                        id
                    };

                    // Spawner un thread pour exécuter la fonction
                    let builtin_methods = Arc::clone(&ctx.builtin_methods);
                    let statescheduler_registry = Arc::clone(&ctx.statescheduler_registry);
                    let builtin_types = Arc::clone(&ctx.builtin_types);
                    let execution_timeout = ctx.execution_timeout;
                    let handle = std::thread::Builder::new().spawn(move || {
                        let _slot = slot;
                        // Créer un nouveau contexte pour ce thread
                        let mut thread_ctx = Context {
                            vars: std::collections::HashMap::new(),
                            local_vars: std::collections::HashMap::new(),
                            var_scopes: Vec::new(),
                            templates,
                            functions,
                            native_functions,
                            builtin_methods,
                            builtin_types,
                            statescheduler_registry,
                            global_sections, // Partagé - pas copié
                            global_section_names,
                            alarm_catalog,
                            alarm_registry,
                            source_code,
                            project_errors: Vec::new(),
                            editor_drafts: HashMap::new(),
                            spawn_tasks: Arc::new(Mutex::new(HashMap::new())),
                            next_task_id: Arc::new(Mutex::new(0)),
                            current_byte_pos: 0,
                            // Une tâche spawn peut tourner indéfiniment : elle a son
                            // propre contexte. C'est `join` qui borne l'attente.
                            execution_deadline: None,
                            execution_timeout,
                            unbounded_execution: true,
                            intervals: Arc::new(Mutex::new(Vec::new())),
                            websocket_observer,
                            reload_generation: Arc::new(std::sync::atomic::AtomicU64::new(0)),
                            output,
                            rights_config: rights_config.clone(),
                            users_config: users_config.clone(),
                        };

                        // Lier les paramètres
                        for (param, value) in func_def.params.iter().zip(arg_values.iter()) {
                            thread_ctx.insert_global_var_silent(param.0.clone(), value.clone());
                        }

                        execute_is(&mut thread_ctx, |ctx| {
                            Ok(execute_function_body(&func_def.body, ctx)?.unwrap_or(Value::Void))
                        })
                    }).map_err(|error| {
                        CompilerError::runtime(
                            format!("Impossible de démarrer la tâche IS : {error}"),
                            0,
                        )
                    })?;

                    // Stocker le handle
                    {
                        let mut tasks = ctx.spawn_tasks.lock().unwrap();
                        tasks.insert(task_id, crate::context::SpawnTask {
                            handle,
                            updated_instance: None,
                        });
                    }

                    // Retourner un handle avec l'ID
                    Ok(Value::SpawnHandle(task_id))
                }
                _ => Err(crate::error::CompilerError::runtime(
                    "L'analyse sémantique aurait dû valider que spawn s'applique à un appel de fonction.".to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::Join(expr) => {
            // Évaluer l'expression pour obtenir le handle
            let handle_value = eval_expression(expr, ctx)?;

            match handle_value {
                Value::SpawnHandle(task_id) => {
                    // Attendre la fin de la tâche sans dépasser l'échéance de
                    // l'appelant : il tient le verrou du contexte partagé. La
                    // tâche continue de tourner et pourra être rejointe plus tard.
                    let deadline = ctx.execution_deadline.or_else(|| {
                        (!ctx.unbounded_execution)
                            .then(|| std::time::Instant::now() + ctx.execution_timeout)
                    });
                    loop {
                        let finished = {
                            let tasks = ctx.spawn_tasks.lock().unwrap();
                            let task = tasks.get(&task_id).ok_or_else(|| {
                                CompilerError::runtime(
                                    format!("Handle de tâche spawn {} introuvable", task_id),
                                    0,
                                )
                            })?;
                            task.handle.is_finished()
                        };
                        if finished {
                            break;
                        }
                        if deadline.is_some_and(|deadline| std::time::Instant::now() >= deadline) {
                            return Err(CompilerError::runtime(
                                format!(
                                    "join interrompu : la tâche spawn {} n'est pas terminée après {} s ; elle continue en arrière-plan",
                                    task_id,
                                    ctx.execution_timeout.as_secs()
                                ),
                                0,
                            ));
                        }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    let task = ctx
                        .spawn_tasks
                        .lock()
                        .unwrap()
                        .remove(&task_id)
                        .expect("tâche spawn vérifiée ci-dessus");

                    // Attendre que le thread se termine et récupérer le résultat
                    match task.handle.join() {
                        Ok(result) => result,
                        Err(_) => Err(CompilerError::runtime(
                            "Le thread spawn a paniqué".to_string(),
                            0,
                        )),
                    }
                }
                _ => Err(crate::error::CompilerError::runtime(
                    "Semantic analysis should have validated join is applied to spawn handle"
                        .to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
        Expr::ListLiteral(elements) => {
            // Évaluer tous les éléments de la liste
            let mut values = Vec::new();
            for elem in elements {
                values.push(eval_expression(elem, ctx)?);
            }
            Ok(Value::List(std::sync::Arc::new(crate::lock::Mutex::new(
                values,
            ))))
        }
        Expr::MapLiteral(entries) => {
            // Évaluer toutes les paires clé-valeur de la map
            let mut map = std::collections::HashMap::new();
            for (key_expr, value_expr) in entries {
                let key_val = eval_expression(key_expr, ctx)?;
                let value_val = eval_expression(value_expr, ctx)?;

                // Convertir la valeur en MapKey
                let map_key = match key_val {
                    Value::String(s) => MapKey::String(s),
                    Value::Integer(i) => MapKey::Integer(i),
                    _ => {
                        return Err(with_line(
                            "Les clés d'une map doivent être de type string ou int".to_string(),
                            &ctx.source_code,
                            ctx.current_byte_pos,
                        ))
                    }
                };

                map.insert(map_key, value_val);
            }
            Ok(Value::Map(std::sync::Arc::new(crate::lock::Mutex::new(map))))
        }
        Expr::Index(obj_expr, index_expr) => {
            // L'analyse sémantique a déjà validé les types
            let obj = eval_expression(obj_expr, ctx)?;
            let index = eval_expression(index_expr, ctx)?;

            match (obj, index) {
                (Value::List(list_rc), Value::Integer(idx)) => {
                    let idx_usize = idx as usize;
                    let list = list_rc.lock().unwrap();
                    if idx_usize >= list.len() {
                        Err(with_line(
                            format!(
                                "Index {} hors limites pour une liste de taille {}",
                                idx,
                                list.len()
                            ),
                            &ctx.source_code,
                            ctx.current_byte_pos,
                        ))
                    } else {
                        Ok(list[idx_usize].clone())
                    }
                }
                (Value::Map(map_rc), Value::String(key)) => {
                    let map = map_rc.lock().unwrap();
                    let map_key = MapKey::String(key);
                    Ok(map.get(&map_key).cloned().unwrap_or(Value::Null))
                }
                (Value::Map(map_rc), Value::Integer(key)) => {
                    let map = map_rc.lock().unwrap();
                    let map_key = MapKey::Integer(key);
                    Ok(map.get(&map_key).cloned().unwrap_or(Value::Null))
                }
                _ => Err(crate::error::CompilerError::runtime(
                    "Type validation should have been done in semantic analysis (Index)"
                        .to_string(),
                    ctx.current_byte_pos,
                )),
            }
        }
    }
}

/// Appelle une méthode builtin sur un type natif (StateScheduler, etc.)
fn call_builtin_method(
    obj_value: Value,
    type_name: &str,
    method_name: &str,
    args: &[Expr],
    ctx: &mut Context,
) -> Result<Value, CompilerError> {
    // Récupérer la méthode depuis le registre
    let method_func = {
        let method = ctx
            .builtin_methods
            .get_method(type_name, method_name)
            .ok_or_else(|| {
                let line = get_line_number(&ctx.source_code, ctx.current_byte_pos);
                CompilerError::runtime(
                    format!(
                        "Méthode '{}' inconnue pour le type {}",
                        method_name, type_name
                    ),
                    line,
                )
            })?;
        method.func
    };

    // Construire les arguments: [self, arg1, arg2, ...]
    let mut eval_args = vec![obj_value];
    for arg in args {
        eval_args.push(eval_expression(arg, ctx)?);
    }

    // Appeler la méthode
    method_func(&eval_args, ctx).map_err(|e| {
        let line = get_line_number(&ctx.source_code, ctx.current_byte_pos);
        CompilerError::runtime(e, line)
    })
}

pub fn execute_function_body(
    statements: &[Statement],
    ctx: &mut Context,
) -> Result<Option<Value>, CompilerError> {
    check_deadline(ctx)?;
    for stmt in statements {
        check_deadline(ctx)?;
        match stmt {
            Statement::Return(expr, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let value = eval_expression(expr, ctx)?;
                return Ok(Some(value));
            }
            Statement::Var(name, expr, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let value = eval_expression(expr, ctx)?;
                ctx.set_var(name.clone(), value);
            }
            Statement::Assign(name, expr, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let value = eval_expression(expr, ctx)?;
                // Si la variable existe dans le contexte global et est un template, interdire l'affectation directe
                if let Some(Value::Template(_)) = ctx.vars.get(name) {
                    return Err(with_line(
                        format!("Affectation directe interdite sur une instance de template '{}'. Utilisez une affectation de champ (ex: {}.x = ...) pour modifier un champ.", name, name),
                        &ctx.source_code,
                        *byte_pos,
                    ));
                }
                // Sinon, comportement normal
                let mut did_assign_to_self_field = false;
                if let Some(Value::Template(self_arc)) = ctx.get_var("self") {
                    let self_ptr = Arc::as_ptr(&self_arc);
                    let mut self_instance = self_arc.lock().unwrap();
                    let template_name = &self_instance.template_name;
                    if let Some(template_def) = ctx.templates.get(template_name) {
                        if get_field_type_in_hierarchy(name, &template_def.name, ctx).is_some() {
                            let old_value = self_instance.fields.get(name).cloned();
                            self_instance.fields.insert(name.clone(), value.clone());
                            drop(self_instance); // Libérer le lock avant la notification
                            did_assign_to_self_field = true;

                            // Trouver le nom global de cette instance pour la notification
                            let global_name = ctx
                                .vars
                                .iter()
                                .find(|(_, v)| {
                                    if let Value::Template(arc) = v {
                                        Arc::as_ptr(arc) == self_ptr
                                    } else {
                                        false
                                    }
                                })
                                .map(|(k, _)| k.clone());

                            refresh_alarms_after_write(ctx, self_arc, name, global_name.as_deref())?;
                            if let Some(var_name) = global_name {
                                let path = format!("{}.{}", var_name, name);
                                ctx.notify_var_change(path, &value, old_value.as_ref());
                            }
                        }
                    }
                }
                if !did_assign_to_self_field {
                    ctx.set_var(name.clone(), value);
                }
            }
            Statement::FieldAssign(obj_expr, field_name, value_expr, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let new_value = eval_expression(value_expr, ctx)?;
                assign_nested_field(obj_expr, field_name, new_value, ctx, *byte_pos)?;
            }
            Statement::Expr(expr, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let value = eval_expression(expr, ctx)?;
                if let (Expr::Spawn(_), Value::SpawnHandle(task_id)) = (expr, value) {
                    ctx.spawn_tasks.lock().unwrap().remove(&task_id);
                }
            }
            Statement::If(cond, then_block, else_block, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                if let Ok(cond_value) = eval_expression(cond, ctx) {
                    let is_true = match cond_value {
                        Value::Boolean(b) => b,
                        Value::Integer(n) => n != 0,
                        Value::Float(f) => f != 0.0,
                        _ => false,
                    };
                    let block = if is_true { then_block } else { else_block };
                    if let Some(value) = execute_function_body(block, ctx)? {
                        return Ok(Some(value));
                    }
                }
            }
            Statement::While(cond, body, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                loop {
                    check_deadline(ctx)?;
                    let condition = eval_expression(cond, ctx);
                    check_deadline(ctx)?;
                    match condition {
                        Ok(Value::Boolean(b)) if !b => break,
                        Ok(Value::Integer(n)) if n == 0 => break,
                        Ok(Value::Float(f)) if f == 0.0 => break,
                        Ok(Value::Boolean(_)) | Ok(Value::Integer(_)) | Ok(Value::Float(_)) => {
                            if let Some(value) = execute_function_body(body, ctx)? {
                                return Ok(Some(value));
                            }
                        }
                        _ => break,
                    }
                }
            }
            Statement::Foreach(var_key, var_value_opt, collection, body, byte_pos) => {
                ctx.current_byte_pos = *byte_pos;
                let collection_value = eval_expression(collection, ctx)?;

                match collection_value {
                    Value::List(list_rc) => {
                        // Itérer sur une liste: var_key contient l'élément
                        let list = list_rc.lock().unwrap();
                        for elem in list.iter() {
                            ctx.insert_global_var_silent(var_key.clone(), elem.clone());
                            if let Some(value) = execute_function_body(body, ctx)? {
                                return Ok(Some(value));
                            }
                        }
                    }
                    Value::Range(range) => {
                        // Itérer sur un range: calcul à la demande, O(1) en mémoire
                        let mut index = 0;
                        while let Some(value) = range.get(index) {
                            ctx.insert_global_var_silent(var_key.clone(), Value::Integer(value));
                            if let Some(ret_value) = execute_function_body(body, ctx)? {
                                return Ok(Some(ret_value));
                            }
                            index += 1;
                        }
                    }
                    Value::Map(map_rc) => {
                        // Itérer sur une map: var_key = clé, var_value_opt = valeur
                        let map = map_rc.lock().unwrap();
                        for (key, value) in map.iter() {
                            // Convertir MapKey en Value
                            let key_value = match key {
                                crate::ast::MapKey::String(s) => Value::String(s.clone()),
                                crate::ast::MapKey::Integer(i) => Value::Integer(*i),
                            };
                            ctx.insert_global_var_silent(var_key.clone(), key_value);
                            if let Some(var_value) = var_value_opt {
                                ctx.insert_global_var_silent(var_value.clone(), value.clone());
                            }
                            if let Some(ret_value) = execute_function_body(body, ctx)? {
                                return Ok(Some(ret_value));
                            }
                        }
                    }
                    _ => {
                        let line = get_line_number(&ctx.source_code, *byte_pos);
                        return Err(CompilerError::runtime(
                            format!("foreach nécessite une liste, un range ou une map"),
                            line,
                        ));
                    }
                }
            }
            Statement::TemplateDef(_) | Statement::FunctionDef(_) | Statement::GlobalSection(_) => {
                // Ces déclarations ne peuvent pas apparaître dans un corps de fonction
                // mais on les ignore silencieusement (la grammaire les interdit déjà)
            }
        }
    }
    Ok(None)
}
