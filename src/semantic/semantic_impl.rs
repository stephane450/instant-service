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
use crate::ast::{Expr, FieldType, HasBytePos, Statement, Value};
use crate::context::Context;
use crate::error::{get_line_number, CompilerError, SemanticError};
use crate::semantic::type_util::{format_field_type, format_type};
use std::collections::{HashMap, HashSet};

fn with_definition_context(mut error: SemanticError, context: String) -> SemanticError {
    match &mut error {
        CompilerError::Semantic(info) | CompilerError::Runtime(info) => {
            info.message = format!("{} : {}", context, info.message);
        }
    }
    error
}

#[cfg(test)]
mod diagnostic_context_tests {
    use crate::context::Context;

    #[test]
    fn undefined_variable_identifies_section_instance_and_field() {
        let source = "template Motor {} template Pump { attribute motor: Motor; } global faceplate_demo { pump: Pump { motor: motor_demo }; }";
        let mut context = Context::with_source(source.to_string());
        let ast = crate::validation::parse_code(source).unwrap();
        let error = crate::validation::load_code_full(&mut context, &ast).unwrap_err();
        let message = error.to_string();
        assert!(message.contains("Section globale 'faceplate_demo'"));
        assert!(message.contains("instance 'pump'"));
        assert!(message.contains("champ 'motor'"));
        assert!(message.contains("Variable 'motor_demo' non définie"));
    }

    #[test]
    fn undefined_variable_identifies_function_and_preserves_line() {
        let source = "function calculate() {\n    println(missing);\n}";
        let mut context = Context::with_source(source.to_string());
        let ast = crate::validation::parse_code(source).unwrap();
        let error = crate::validation::load_code_full(&mut context, &ast).unwrap_err();
        assert!(error.message().contains("Fonction 'calculate'"));
        assert!(error.message().contains("Variable 'missing' non définie"));
        assert_eq!(error.line(), 2);
    }

    #[test]
    fn undefined_variable_identifies_template_and_method() {
        let source = "template Motor { function start() { println(missing); } }";
        let mut context = Context::with_source(source.to_string());
        let ast = crate::validation::parse_code(source).unwrap();
        let error = crate::validation::load_code_full(&mut context, &ast).unwrap_err();
        assert!(error
            .message()
            .contains("Template 'Motor', méthode 'start'"));
        assert!(error.message().contains("Variable 'missing' non définie"));
    }
}

/// Valide sémantiquement un programme avant son exécution
pub fn validate_semantics(statements: &[Statement], ctx: &Context) -> Result<(), SemanticError> {
    // D'abord, vérifier qu'il n'y a pas de sections globales ou d'instances en double
    check_global_sections_uniqueness(statements, ctx)?;
    check_global_functions_uniqueness(statements, ctx)?;
    check_templates_uniqueness(statements, ctx)?;

    let mut validator = SemanticValidator::new(ctx);
    for stmt in statements {
        // Vérifie unicité des méthodes pour chaque template
        if let Statement::TemplateDef(template_def) = stmt {
            check_template_methods_uniqueness(template_def, ctx)?;
        }
        validator.validate_statement(stmt)?;
    }
    Ok(())
}

/// Vérifie qu'il n'y a pas de redéfinition de méthodes dans un template
fn check_template_methods_uniqueness(
    template_def: &crate::ast::TemplateDef,
    ctx: &Context,
) -> Result<(), SemanticError> {
    let mut method_names = std::collections::HashMap::new();
    for method in &template_def.methods {
        // Vérifie redéfinition dans le template courant
        if let Some(first_pos) = method_names.get(&method.name) {
            let line_num = get_line_number(&ctx.source_code, method.byte_pos);
            let first_line = get_line_number(&ctx.source_code, *first_pos);
            return Err(CompilerError::semantic(
                format!(
                    "La méthode '{}' est redéfinie dans le template '{}' (première déclaration ligne {})",
                    method.name, template_def.name, first_line
                ),
                line_num
            ));
        }
        // Vérifie masquage/interdiction overload sur les parents
        let mut parent = template_def
            .parent
            .as_ref()
            .and_then(|p| ctx.templates.get(p));
        while let Some(parent_def) = parent {
            if parent_def.methods.iter().any(|m| m.name == method.name) {
                let line_num = get_line_number(&ctx.source_code, method.byte_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "La méthode '{}' du template '{}' masque ou redéfinit une méthode du parent '{}'",
                        method.name, template_def.name, parent_def.name
                    ),
                    line_num
                ));
            }
            parent = parent_def
                .parent
                .as_ref()
                .and_then(|p| ctx.templates.get(p));
        }
        method_names.insert(method.name.clone(), method.byte_pos);
    }
    Ok(())
}

/// Vérifie qu'il n'y a pas de redéfinition de fonctions globales
fn check_global_functions_uniqueness(
    statements: &[Statement],
    ctx: &Context,
) -> Result<(), SemanticError> {
    let mut function_names = std::collections::HashMap::new();
    for stmt in statements {
        if let Statement::FunctionDef(func_def) = stmt {
            if let Some(first_pos) = function_names.get(&func_def.name) {
                let line_num = get_line_number(&ctx.source_code, func_def.byte_pos);
                let first_line = get_line_number(&ctx.source_code, *first_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "La fonction '{}' est redéfinie (première déclaration ligne {})",
                        func_def.name, first_line
                    ),
                    line_num,
                ));
            }
            function_names.insert(func_def.name.clone(), func_def.byte_pos);
        }
    }
    Ok(())
}

/// Vérifie qu'il n'y a pas de templates avec des noms dupliqués ou conflits avec les builtins
fn check_templates_uniqueness(
    statements: &[Statement],
    ctx: &Context,
) -> Result<(), SemanticError> {
    let mut template_names = std::collections::HashMap::new();
    for stmt in statements {
        if let Statement::TemplateDef(template_def) = stmt {
            // Vérifier que le nom n'est pas un type builtin
            if ctx.builtin_methods.is_builtin_type(&template_def.name)
                || crate::runtime::builtin_measurements::is_io_template(&template_def.name)
                || template_def.name == crate::runtime::alarm::TYPE
            {
                let line = get_line_number(&ctx.source_code, template_def.byte_pos());
                return Err(CompilerError::semantic(
                    format!(
                        "Le nom '{}' est réservé pour un type builtin et ne peut pas être utilisé comme nom de template",
                        template_def.name
                    ),
                    line
                ));
            }

            // Vérifier qu'il n'est pas déjà défini
            if let Some(first_pos) = template_names.get(&template_def.name) {
                let line_num = get_line_number(&ctx.source_code, template_def.byte_pos());
                let first_line = get_line_number(&ctx.source_code, *first_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "Le template '{}' est redéfini (première déclaration ligne {})",
                        template_def.name, first_line
                    ),
                    line_num,
                ));
            }
            template_names.insert(template_def.name.clone(), template_def.byte_pos());
        }
    }
    Ok(())
}

/// Vérifie si un nom de type correspond à un type primitif
fn is_primitive_type_name(type_name: &str) -> bool {
    matches!(
        type_name,
        "int" | "float" | "string" | "bool" | "void" | "list" | "map" | "range"
    )
}

/// Vérifie qu'il n'y a pas de sections globales ou d'instances avec des noms dupliqués
fn check_global_sections_uniqueness(
    statements: &[Statement],
    ctx: &Context,
) -> Result<(), SemanticError> {
    let mut section_names = HashMap::new();
    let mut instance_names = HashMap::new();

    // Collecter les noms des sections qui vont être redéfinies dans le nouvel AST
    let mut redefined_sections = HashSet::new();
    for stmt in statements {
        if let Statement::GlobalSection(global_section) = stmt {
            redefined_sections.insert(global_section.name.clone());
        }
    }

    // Pré-remplir avec les instances déjà présentes dans le contexte
    // SAUF celles des sections qui vont être redéfinies
    for (section_name, global_section) in &ctx.global_section_names {
        if !redefined_sections.contains(section_name) {
            for (instance_name, _template_name, _field_inits) in &global_section.instances {
                // Utiliser byte_pos 0 pour les instances existantes
                instance_names.insert(instance_name.clone(), (section_name.clone(), 0));
            }
        }
    }

    for stmt in statements {
        if let Statement::GlobalSection(global_section) = stmt {
            // Vérifier que le nom de la section n'existe pas déjà
            if let Some(first_pos) = section_names.get(&global_section.name) {
                let line_num = get_line_number(&ctx.source_code, global_section.byte_pos());
                let first_line = get_line_number(&ctx.source_code, *first_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "La section globale '{}' est déclarée plusieurs fois (première déclaration ligne {})",
                        global_section.name, first_line
                    ),
                    line_num
                ));
            }
            section_names.insert(global_section.name.clone(), global_section.byte_pos());

            // Vérifier qu'il n'y a pas de déclarations multiples dans la même section globale
            let mut local_instance_names = HashSet::new();
            for (instance_name, template_name, field_inits) in &global_section.instances {
                if !local_instance_names.insert(instance_name) {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    return Err(CompilerError::semantic(
                        format!(
                            "L'instance '{}' est déclarée plusieurs fois dans la section globale '{}'",
                            instance_name, global_section.name
                        ),
                        line
                    ));
                }

                // Vérifier que le template existe (ou que c'est un type builtin)
                if !ctx.builtin_methods.is_builtin_type(template_name)
                    && !ctx.templates.contains_key(template_name)
                {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    return Err(CompilerError::semantic(
                        format!(
                            "Template '{}' non trouvé pour l'instance '{}' dans la section globale '{}'",
                            template_name, instance_name, global_section.name
                        ),
                        line
                    ));
                }

                // Vérifier que ce n'est pas un type primitif
                if is_primitive_type_name(template_name) {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    return Err(CompilerError::semantic(
                        format!(
                            "Les sections globales ne peuvent contenir que des instances de templates. Le type primitif '{}' n'est pas autorisé pour l'instance '{}' dans la section '{}'",
                            template_name, instance_name, global_section.name
                        ),
                        line
                    ));
                }

                // Valider les expressions d'initialisation de champs
                for (field_name, field_expr) in field_inits {
                    // Valider l'expression
                    let mut temp_validator = SemanticValidator {
                        ctx,
                        current_byte_pos: global_section.byte_pos(),
                        expected_return_type: None,
                        local_types: HashMap::new(),
                        local_vars: HashSet::new(),
                    };
                    temp_validator.validate_expr(field_expr).map_err(|error| {
                        with_definition_context(
                            error,
                            format!(
                                "Section globale '{}', instance '{}', champ '{}'",
                                global_section.name, instance_name, field_name
                            ),
                        )
                    })?;

                    // Vérifier que le champ existe
                    if ctx.builtin_methods.is_builtin_type(template_name) {
                        if !ctx.builtin_methods.has_field(template_name, field_name) {
                            let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                            return Err(CompilerError::semantic(
                                format!(
                                    "Le champ '{}' n'existe pas dans StateScheduler",
                                    field_name
                                ),
                                line,
                            ));
                        }
                    } else if let Some(template_def) = ctx.templates.get(template_name) {
                        let field_exists =
                            template_def.fields.iter().any(|f| &f.name == field_name);
                        if !field_exists {
                            let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                            return Err(CompilerError::semantic(
                                format!(
                                    "Le champ '{}' n'existe pas dans le template '{}'",
                                    field_name, template_name
                                ),
                                line,
                            ));
                        }
                    }
                }
            }

            // Vérifier que les noms des instances sont uniques à travers toutes les sections
            for (instance_name, _template_name, _field_inits) in &global_section.instances {
                if let Some((first_section, first_pos)) = instance_names.get(instance_name) {
                    let line_num = get_line_number(&ctx.source_code, global_section.byte_pos());
                    let first_line = get_line_number(&ctx.source_code, *first_pos);
                    return Err(CompilerError::semantic(
                        format!(
                            "L'instance globale '{}' est déclarée plusieurs fois (première déclaration dans la section '{}' ligne {}). Les noms d'instances doivent être uniques à travers toutes les sections globales.",
                            instance_name, first_section, first_line
                        ),
                        line_num
                    ));
                }
                instance_names.insert(
                    instance_name.clone(),
                    (global_section.name.clone(), global_section.byte_pos()),
                );
            }
        }
    }

    Ok(())
}

struct SemanticValidator<'a> {
    ctx: &'a Context,
    local_vars: HashSet<String>,
    local_types: HashMap<String, FieldType>, // Types des variables locales
    current_byte_pos: usize,                 // Position actuelle pour le reporting d'erreur
    expected_return_type: Option<FieldType>, // Type de retour attendu pour la fonction actuelle
}

impl<'a> SemanticValidator<'a> {
    fn new(ctx: &'a Context) -> Self {
        Self {
            ctx,
            local_vars: HashSet::new(),
            local_types: HashMap::new(),
            current_byte_pos: 0,
            expected_return_type: None,
        }
    }

    fn validate_statement(&mut self, stmt: &Statement) -> Result<(), SemanticError> {
        match stmt {
            Statement::Var(name, _, pos) | Statement::Assign(name, _, pos) if crate::runtime::system_communications::is_reserved_name(name) => {
                return Err(CompilerError::semantic(crate::runtime::system_communications::READ_ONLY.into(), get_line_number(&self.ctx.source_code, *pos)));
            }
            Statement::Var(name, expr, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(expr)?;
                // Enregistrer le type de la variable si possible
                if let Some(typ) = self.infer_type(expr) {
                    self.local_types.insert(name.clone(), typ);
                }
                self.local_vars.insert(name.clone());
            }
            Statement::Assign(name, expr, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(expr)?;
                // Vérifier que la variable existe (soit locale, soit globale)
                if !self.local_vars.contains(name) && !self.ctx.vars.contains_key(name) {
                    let line = get_line_number(&self.ctx.source_code, *byte_pos);
                    return Err(CompilerError::semantic(
                        format!("Variable '{}' non définie", name),
                        line,
                    ));
                }
                // Vérifier le type si connu
                if let Some(typ) = self.local_types.get(name) {
                    self.check_type(expr, typ, &format!("Assignation à la variable '{}'", name))?;
                } else if let Some(value) = self.ctx.vars.get(name) {
                    match value {
                        Value::Integer(_) => self.check_type(
                            expr,
                            &FieldType::Integer,
                            &format!("Assignation à la variable '{}'", name),
                        )?,
                        Value::Float(_) => self.check_type(
                            expr,
                            &FieldType::Float,
                            &format!("Assignation à la variable '{}'", name),
                        )?,
                        Value::String(_) => self.check_type(
                            expr,
                            &FieldType::String,
                            &format!("Assignation à la variable '{}'", name),
                        )?,
                        Value::Boolean(_) => self.check_type(
                            expr,
                            &FieldType::Boolean,
                            &format!("Assignation à la variable '{}'", name),
                        )?,
                        _ => {}
                    }
                }
            }
            Statement::FieldAssign(obj_expr, field_name, value_expr, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(obj_expr)?;
                self.validate_expr(value_expr)?;

                // Récupérer le template de l'objet cible (en traversant les FieldAccess imbriqués)
                if let Some(FieldType::Template(name)) = self.infer_type(obj_expr) {
                    if crate::runtime::system_communications::is_managed_type(&name) {
                        return Err(CompilerError::semantic(crate::runtime::system_communications::READ_ONLY.into(), get_line_number(&self.ctx.source_code, *byte_pos)));
                    }
                }
                let target_template_name = self.get_target_template(obj_expr)?;

                // Vérifier le type du champ si on a trouvé le template
                if let Some(template_name) = target_template_name {
                    if let Some(template_def) = self.ctx.templates.get(&template_name) {
                        // Chercher le type du champ dans le template
                        let field_def = template_def
                            .fields
                            .iter()
                            .find(|f| &f.name == field_name)
                            .or_else(|| {
                                // Chercher dans le parent si nécessaire
                                if let Some(parent_name) = &template_def.parent {
                                    if let Some(parent_def) = self.ctx.templates.get(parent_name) {
                                        parent_def.fields.iter().find(|f| &f.name == field_name)
                                    } else {
                                        None
                                    }
                                } else {
                                    None
                                }
                            });

                        if let Some(field) = field_def {
                            // Vérifier le type de la valeur
                            self.check_type(
                                value_expr,
                                &field.field_type,
                                &format!("Assignation au champ '{}'", field_name),
                            )?;
                        }
                    }
                }
            }
            Statement::Expr(expr, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(expr)?;
            }
            Statement::If(cond, then_block, else_block, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(cond)?;

                // Vérifier que la condition est de type booléen
                if let Some(cond_type) = self.infer_type(cond) {
                    if !matches!(cond_type, FieldType::Boolean) {
                        let line = get_line_number(&self.ctx.source_code, *byte_pos);
                        return Err(CompilerError::semantic(
                            format!(
                                "La condition if doit être de type bool, mais est de type {}",
                                format_field_type(&cond_type)
                            ),
                            line,
                        ));
                    }
                }

                for stmt in then_block {
                    self.validate_statement(stmt)?;
                }
                for stmt in else_block {
                    self.validate_statement(stmt)?;
                }
            }
            Statement::While(cond, body, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(cond)?;

                // Vérifier que la condition est de type booléen
                if let Some(cond_type) = self.infer_type(cond) {
                    if !matches!(cond_type, FieldType::Boolean) {
                        let line = get_line_number(&self.ctx.source_code, *byte_pos);
                        return Err(CompilerError::semantic(
                            format!(
                                "La condition while doit être de type bool, mais est de type {}",
                                format_field_type(&cond_type)
                            ),
                            line,
                        ));
                    }
                }

                for stmt in body {
                    self.validate_statement(stmt)?;
                }
            }
            Statement::Foreach(var_key, var_value_opt, collection, body, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(collection)?;

                // Vérifier que la collection est une liste, un range ou une map
                if let Some(collection_type) = self.infer_type(collection) {
                    match &collection_type {
                        FieldType::List(elem_type) => {
                            // Pour une liste, var_key contient l'élément
                            // var_value_opt doit être None
                            if var_value_opt.is_some() {
                                let line = get_line_number(&self.ctx.source_code, *byte_pos);
                                return Err(CompilerError::semantic(
                                    "foreach sur une liste n'accepte qu'une seule variable"
                                        .to_string(),
                                    line,
                                ));
                            }
                            // Enregistrer le type de la variable d'itération
                            self.local_vars.insert(var_key.clone());
                            self.local_types
                                .insert(var_key.clone(), (**elem_type).clone());
                        }
                        FieldType::Range => {
                            // Pour un range, var_key contient l'entier
                            // var_value_opt doit être None
                            if var_value_opt.is_some() {
                                let line = get_line_number(&self.ctx.source_code, *byte_pos);
                                return Err(CompilerError::semantic(
                                    "foreach sur un range n'accepte qu'une seule variable"
                                        .to_string(),
                                    line,
                                ));
                            }
                            // Enregistrer le type de la variable d'itération (entier)
                            self.local_vars.insert(var_key.clone());
                            self.local_types.insert(var_key.clone(), FieldType::Integer);
                        }
                        FieldType::Map(key_type, value_type) => {
                            // Pour une map, var_key = clé, var_value_opt = valeur
                            self.local_vars.insert(var_key.clone());
                            self.local_types
                                .insert(var_key.clone(), (**key_type).clone());
                            if let Some(var_value) = var_value_opt {
                                self.local_vars.insert(var_value.clone());
                                self.local_types
                                    .insert(var_value.clone(), (**value_type).clone());
                            }
                        }
                        _ => {
                            let line = get_line_number(&self.ctx.source_code, *byte_pos);
                            return Err(CompilerError::semantic(
                                format!("foreach nécessite une liste, un range ou une map, mais reçoit {}",
                                    format_field_type(&collection_type)),
                                line
                            ));
                        }
                    }
                }

                // Valider le corps
                for stmt in body {
                    self.validate_statement(stmt)?;
                }
            }
            Statement::Return(expr, byte_pos) => {
                self.current_byte_pos = *byte_pos;
                self.validate_expr(expr)?;

                // Valider que le type de retour correspond au type déclaré
                if let Some(expected_type) = &self.expected_return_type {
                    let return_type = self.infer_type(expr);

                    match return_type {
                        Some(actual_type) => {
                            if !self.types_compatible(&actual_type, expected_type) {
                                let line = get_line_number(&self.ctx.source_code, *byte_pos);
                                return Err(CompilerError::semantic(
                                    format!(
                                        "Type de retour incompatible : attendu {}, mais obtenu {}",
                                        format_field_type(expected_type),
                                        format_field_type(&actual_type)
                                    ),
                                    line,
                                ));
                            }
                        }
                        None => {
                            let line = get_line_number(&self.ctx.source_code, *byte_pos);
                            return Err(CompilerError::semantic(
                                format!(
                                    "Impossible d'inférer le type de retour (type attendu: {})",
                                    format_field_type(expected_type)
                                ),
                                line,
                            ));
                        }
                    }
                }
            }
            Statement::FunctionDef(func_def) => {
                // Valider le corps de la fonction avec ses paramètres
                let mut func_validator = SemanticValidator::new(self.ctx);
                func_validator.expected_return_type = Some(func_def.return_type.clone());
                for (param_name, param_type) in &func_def.params {
                    if crate::runtime::system_communications::is_reserved_name(param_name) {
                        return Err(CompilerError::semantic("Nom réservé à une section intégrée".into(), get_line_number(&self.ctx.source_code, func_def.byte_pos)));
                    }
                    func_validator.local_vars.insert(param_name.clone());
                    func_validator
                        .local_types
                        .insert(param_name.clone(), param_type.clone());
                }
                for stmt in &func_def.body {
                    func_validator.validate_statement(stmt).map_err(|error| {
                        with_definition_context(error, format!("Fonction '{}'", func_def.name))
                    })?;
                }
            }
            Statement::TemplateDef(template_def) => {
                // Vérifier qu'il n'y a pas de doublons dans les noms d'attributs
                let mut field_names = HashSet::new();
                for field in &template_def.fields {
                    if !field_names.insert(&field.name) {
                        let line = get_line_number(&self.ctx.source_code, template_def.byte_pos());
                        return Err(CompilerError::semantic(
                            format!(
                                "L'attribut '{}' est déclarée plusieurs fois dans le template '{}'",
                                field.name, template_def.name
                            ),
                            line,
                        ));
                    }
                }

                for field in &template_def.fields {
                    if let Some(history) = &field.metadata.historized {
                        let numerical = matches!(field.field_type, FieldType::Integer | FieldType::Float)
                            || matches!(&field.field_type, FieldType::Template(name) if matches!(name.as_str(), "IoInt" | "IoFloat"));
                        let supported = numerical
                            || matches!(field.field_type, FieldType::Boolean | FieldType::String)
                            || matches!(&field.field_type, FieldType::Template(name) if matches!(name.as_str(), "IoBool" | "IoString"));
                        if !supported || (history.deadband.is_some() && !numerical) {
                            let message = if supported {
                                "un seuil exige un type num\u{00e9}rique"
                            } else {
                                "l'historisation exige un attribut scalaire ou un type IO"
                            };
                            return Err(CompilerError::semantic(
                                format!("Attribut '{}.{}' : {message}", template_def.name, field.name),
                                get_line_number(&self.ctx.source_code, field.byte_pos),
                            ));
                        }
                    }
                    if let Some(default) = crate::runtime::builtin_measurements::field_default_expr(field) {
                        self.current_byte_pos = field.byte_pos;
                        let context = format!(
                            "Template '{}', valeur par d\u{00e9}faut de l'attribut '{}'",
                            template_def.name, field.name
                        );
                        self.validate_expr(&default)
                            .map_err(|error| with_definition_context(error, context.clone()))?;
                        self.check_default_type(&default, &field.field_type, &context)?;
                    }
                }

                // Vérifier qu'il n'y a pas de doublons dans les noms d'alarmes
                let mut alarm_names = HashSet::new();
                for alarm in &template_def.alarms {
                    let mut keys = HashSet::new();
                    for (key, value) in &alarm.properties {
                        if !crate::runtime::alarm::CONFIG_KEYS.contains(&key.as_str()) || !keys.insert(key) {
                            return Err(CompilerError::semantic(format!("Propriété d’alarme inconnue ou répétée : {key}"), get_line_number(&self.ctx.source_code, template_def.byte_pos())));
                        }
                        let valid_type = match (key.as_str(), value) {
                            ("priority", Expr::Integer(_)) => true,
                            ("priority", _) => false,
                            (_, Expr::String(_)) => true,
                            _ => false,
                        };
                        if !valid_type {
                            let expected = if key == "priority" { "int" } else { "string" };
                            return Err(CompilerError::semantic(
                                format!("La propriété d'alarme '{key}' doit être de type {expected}"),
                                get_line_number(&self.ctx.source_code, template_def.byte_pos()),
                            ));
                        }
                    }
                    if !alarm_names.insert(&alarm.name) {
                        let line = get_line_number(&self.ctx.source_code, template_def.byte_pos());
                        return Err(CompilerError::semantic(
                            format!(
                                "L'alarme '{}' est défini plusieurs fois dans le template '{}'",
                                alarm.name, template_def.name
                            ),
                            line,
                        ));
                    }

                    // Vérifier que l'alarme ne masque pas un attribut
                    if field_names.contains(&alarm.name) {
                        let line = get_line_number(&self.ctx.source_code, template_def.byte_pos());
                        return Err(CompilerError::semantic(
                            format!(
                                "L'alarme '{}' masque un attribut du même nom dans le template '{}'",
                                alarm.name, template_def.name
                            ),
                            line
                        ));
                    }
                }

                // Vérifier que le parent existe si déclaré
                if let Some(parent_name) = &template_def.parent {
                    if !self.ctx.templates.contains_key(parent_name) {
                        let line = get_line_number(&self.ctx.source_code, template_def.byte_pos());
                        return Err(CompilerError::semantic(
                            format!(
                                "Template parent '{}' non trouvé pour le template '{}'",
                                parent_name, template_def.name
                            ),
                            line,
                        ));
                    }
                }

                // Vérifier que les champs du template enfant ne masquent pas ceux du parent
                if let Some(parent_name) = &template_def.parent {
                    if let Some(parent_def) = self.ctx.templates.get(parent_name) {
                        for child_field in &template_def.fields {
                            for parent_field in &parent_def.fields {
                                if child_field.name == parent_field.name {
                                    let line = get_line_number(
                                        &self.ctx.source_code,
                                        template_def.byte_pos(),
                                    );
                                    return Err(CompilerError::semantic(
                                        format!(
                                            "Le champ '{}' dans le template '{}' masque le champ du même nom dans le template parent '{}'",
                                            child_field.name, template_def.name, parent_name
                                        ),
                                        line
                                    ));
                                }
                            }
                        }
                    }
                }

                // Valider les méthodes du template
                for method in &template_def.methods {
                    let mut method_validator = SemanticValidator::new(self.ctx);

                    let mut parent = template_def.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                    while let Some(parent_def) = parent {
                        for field in &parent_def.fields {
                            method_validator.local_vars.insert(field.name.clone());
                            method_validator
                                .local_types
                                .entry(field.name.clone()).or_insert(field.field_type.clone());
                        }
                        for alarm in &parent_def.alarms {
                            method_validator.local_vars.insert(alarm.name.clone());
                            method_validator
                                .local_types
                                .entry(alarm.name.clone()).or_insert_with(|| FieldType::Template(crate::runtime::alarm::TYPE.into()));
                        }
                        parent = parent_def.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                    }

                    // Ajouter les champs du template comme variables locales avec leurs types
                    for field in &template_def.fields {
                        method_validator.local_vars.insert(field.name.clone());
                        method_validator
                            .local_types
                            .insert(field.name.clone(), field.field_type.clone());
                    }
                    // Ajouter les alarmes comme variables locales (type booléen)
                    for alarm in &template_def.alarms {
                        method_validator.local_vars.insert(alarm.name.clone());
                        method_validator
                            .local_types
                            .insert(alarm.name.clone(), FieldType::Template(crate::runtime::alarm::TYPE.into()));
                    }
                    // Ajouter les paramètres de la méthode avec leurs types
                    for (param_name, param_type) in &method.params {
                        method_validator.local_vars.insert(param_name.clone());
                        method_validator
                            .local_types
                            .insert(param_name.clone(), param_type.clone());
                    }
                    for stmt in &method.body {
                        method_validator.validate_statement(stmt).map_err(|error| {
                            with_definition_context(
                                error,
                                format!(
                                    "Template '{}', méthode '{}'",
                                    template_def.name, method.name
                                ),
                            )
                        })?;
                    }
                }

                // Valider que les alarmes retournent bien des booléens
                for alarm in &template_def.alarms {
                    let mut alarm_validator = SemanticValidator::new(self.ctx);

                    let mut parent = template_def.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                    while let Some(parent_def) = parent {
                        for field in &parent_def.fields {
                            alarm_validator.local_vars.insert(field.name.clone());
                            alarm_validator
                                .local_types
                                .entry(field.name.clone()).or_insert(field.field_type.clone());
                        }
                        parent = parent_def.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                    }

                    // Ajouter les champs du template comme variables locales
                    for field in &template_def.fields {
                        alarm_validator.local_vars.insert(field.name.clone());
                        alarm_validator
                            .local_types
                            .insert(field.name.clone(), field.field_type.clone());
                    }

                    // Valider l'expression de l'alarme
                    alarm_validator
                        .validate_expr(&alarm.condition)
                        .map_err(|error| {
                            with_definition_context(
                                error,
                                format!(
                                    "Template '{}', alarme '{}'",
                                    template_def.name, alarm.name
                                ),
                            )
                        })?;

                    // Vérifier que le type de retour est booléen
                    if let Some(alarm_type) = alarm_validator.infer_type(&alarm.condition) {
                        if !matches!(alarm_type, FieldType::Boolean) {
                            let line =
                                get_line_number(&self.ctx.source_code, template_def.byte_pos());
                            return Err(CompilerError::semantic(
                                format!(
                                    "L'alarme '{}' doit retourner une valeur booléenne, mais retourne {}",
                                    alarm.name, format_field_type(&alarm_type)
                                ),
                                line
                            ));
                        }
                    }
                }
            }
            Statement::GlobalSection(_) => {
                // Déjà validé lors de la création
            }
        }
        Ok(())
    }

    fn validate_expr(&mut self, expr: &Expr) -> Result<(), SemanticError> {
        match expr {
            Expr::Integer(_) | Expr::Float(_) | Expr::String(_) | Expr::Boolean(_) | Expr::Null => {
                Ok(())
            }
            Expr::Identifier(name) => {
                // Vérifier que l'identifiant existe (variable locale, globale, ou section globale)
                if !self.local_vars.contains(name)
                    && !self.ctx.vars.contains_key(name)
                    && !self.ctx.global_section_names.contains_key(name)
                {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        format!("Variable '{}' non définie", name),
                        line,
                    ));
                }
                Ok(())
            }
            Expr::Add(l, r) => {
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // Validation des types pour l'addition
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);

                // Addition supporte: int+int, float+float, int+float, float+int, string+any, any+string
                match (&left_type, &right_type) {
                    (Some(FieldType::Integer), Some(FieldType::Integer))
                    | (Some(FieldType::Float), Some(FieldType::Float))
                    | (Some(FieldType::Integer), Some(FieldType::Float))
                    | (Some(FieldType::Float), Some(FieldType::Integer))
                    | (Some(FieldType::String), _)
                    | (_, Some(FieldType::String)) => Ok(()),
                    (Some(lt), Some(rt)) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            format!(
                                "L'addition entre {} et {} n'est pas supportée",
                                format_field_type(lt),
                                format_field_type(rt)
                            ),
                            line,
                        ))
                    }
                    _ => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            "Impossible d'inférer les types pour l'addition".to_string(),
                            line,
                        ))
                    }
                }
            }
            Expr::Sub(l, r) | Expr::Mul(l, r) | Expr::Div(l, r) => {
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // Validation des types pour soustraction/multiplication/division
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);

                // Ces opérations supportent uniquement: int, float
                match (&left_type, &right_type) {
                    (Some(FieldType::Integer), Some(FieldType::Integer))
                    | (Some(FieldType::Float), Some(FieldType::Float))
                    | (Some(FieldType::Integer), Some(FieldType::Float))
                    | (Some(FieldType::Float), Some(FieldType::Integer)) => Ok(()),
                    (Some(lt), Some(rt)) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        let op_name = match expr {
                            Expr::Sub(_, _) => "soustraction",
                            Expr::Mul(_, _) => "multiplication",
                            Expr::Div(_, _) => "division",
                            _ => "opération",
                        };
                        Err(CompilerError::semantic(
                            format!(
                                "La {} entre {} et {} n'est pas supportée",
                                op_name,
                                format_field_type(lt),
                                format_field_type(rt)
                            ),
                            line,
                        ))
                    }
                    _ => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            "Impossible d'inférer les types pour l'opération arithmétique"
                                .to_string(),
                            line,
                        ))
                    }
                }
            }
            Expr::Less(l, r)
            | Expr::Greater(l, r)
            | Expr::LessEqual(l, r)
            | Expr::GreaterEqual(l, r) => {
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // Validation des types pour comparaisons numériques
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);

                match (&left_type, &right_type) {
                    (Some(FieldType::Integer), Some(FieldType::Integer))
                    | (Some(FieldType::Float), Some(FieldType::Float))
                    | (Some(FieldType::Integer), Some(FieldType::Float))
                    | (Some(FieldType::Float), Some(FieldType::Integer)) => Ok(()),
                    (Some(lt), Some(rt)) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            format!(
                                "La comparaison entre {} et {} n'est pas supportée",
                                format_field_type(lt),
                                format_field_type(rt)
                            ),
                            line,
                        ))
                    }
                    _ => Ok(()),
                }
            }
            Expr::Equal(l, r) => {
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // L'égalité supporte: int, float, string, bool, null
                // Validation: les deux côtés doivent être comparables
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);

                // Autoriser la comparaison avec null
                if left_type.is_none() || right_type.is_none() {
                    return Ok(());
                }

                match (&left_type, &right_type) {
                    (Some(FieldType::Integer), Some(FieldType::Integer))
                    | (Some(FieldType::Float), Some(FieldType::Float))
                    | (Some(FieldType::Integer), Some(FieldType::Float))
                    | (Some(FieldType::Float), Some(FieldType::Integer))
                    | (Some(FieldType::String), Some(FieldType::String))
                    | (Some(FieldType::Boolean), Some(FieldType::Boolean)) => Ok(()),
                    (Some(lt), Some(rt)) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            format!(
                                "Comparaison impossible entre {} et {}",
                                format_field_type(lt),
                                format_field_type(rt)
                            ),
                            line,
                        ))
                    }
                    _ => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            "Impossible d'inférer les types pour la comparaison".to_string(),
                            line,
                        ))
                    }
                }
            }
            Expr::NotEqual(l, r) => {
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // L'inégalité supporte les mêmes types que l'égalité: int, float, string, bool, null
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);

                // Autoriser la comparaison avec null
                if left_type.is_none() || right_type.is_none() {
                    return Ok(());
                }

                match (&left_type, &right_type) {
                    (Some(FieldType::Integer), Some(FieldType::Integer))
                    | (Some(FieldType::Float), Some(FieldType::Float))
                    | (Some(FieldType::Integer), Some(FieldType::Float))
                    | (Some(FieldType::Float), Some(FieldType::Integer))
                    | (Some(FieldType::String), Some(FieldType::String))
                    | (Some(FieldType::Boolean), Some(FieldType::Boolean)) => Ok(()),
                    (Some(lt), Some(rt)) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            format!(
                                "Comparaison impossible entre {} et {}",
                                format_field_type(lt),
                                format_field_type(rt)
                            ),
                            line,
                        ))
                    }
                    _ => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        Err(CompilerError::semantic(
                            "Impossible d'inférer les types pour la comparaison".to_string(),
                            line,
                        ))
                    }
                }
            }
            Expr::And(l, r) | Expr::Or(l, r) => {
                // Valider les sous-expressions
                self.validate_expr(l)?;
                self.validate_expr(r)?;

                // Vérifier que les opérandes sont des expressions booléennes
                if !self.is_boolean_expr(l) {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    let op_name = if matches!(expr, Expr::And(_, _)) {
                        "&&"
                    } else {
                        "||"
                    };
                    return Err(CompilerError::semantic(
                        format!("L'opérateur '{}' nécessite une expression booléenne à gauche, mais a reçu une expression non-booléenne", op_name),
                        line
                    ));
                }
                if !self.is_boolean_expr(r) {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    let op_name = if matches!(expr, Expr::And(_, _)) {
                        "&&"
                    } else {
                        "||"
                    };
                    return Err(CompilerError::semantic(
                        format!("L'opérateur '{}' nécessite une expression booléenne à droite, mais a reçu une expression non-booléenne", op_name),
                        line
                    ));
                }
                Ok(())
            }
            Expr::Not(e) => {
                // Valider la sous-expression
                self.validate_expr(e)?;

                // Vérifier que l'opérande est une expression booléenne
                if !self.is_boolean_expr(e) {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        "L'opérateur '!' nécessite une expression booléenne".to_string(),
                        line,
                    ));
                }
                Ok(())
            }
            Expr::Spawn(expr) => {
                // spawn ne peut être appliqué qu'à un appel de fonction
                if !matches!(expr.as_ref(), Expr::FunctionCall(_, _)) {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        "spawn ne peut être appliqué qu'à un appel de fonction".to_string(),
                        line,
                    ));
                }
                // Valider l'expression interne
                self.validate_expr(expr)?;
                Ok(())
            }
            Expr::Join(expr) => {
                // Valider l'expression interne
                self.validate_expr(expr)?;
                // Note: on ne peut pas vérifier statiquement que c'est un SpawnHandle
                // car c'est une valeur runtime, mais on peut au moins vérifier que
                // l'expression a du sens
                Ok(())
            }
            Expr::FunctionCall(func_name, args) => {
                // Utiliser la fonction helper pour trouver la fonction
                if let Some((params, _return_type, is_native)) = self.find_function_info(func_name)
                {
                    // Vérifier le nombre d'arguments pour les fonctions utilisateur uniquement
                    if !is_native {
                        if args.len() != params.len() {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!(
                                    "La fonction '{}' attend {} argument(s), mais {} fourni(s)",
                                    func_name,
                                    params.len(),
                                    args.len()
                                ),
                                line,
                            ));
                        }

                        // Vérifier la compatibilité des types des arguments
                        for (i, (arg_expr, (_, expected_type))) in
                            args.iter().zip(params.iter()).enumerate()
                        {
                            if let Some(arg_type) = self.infer_type(arg_expr) {
                                if !self.types_compatible(&arg_type, expected_type) {
                                    let line = get_line_number(
                                        &self.ctx.source_code,
                                        self.current_byte_pos,
                                    );
                                    return Err(CompilerError::semantic(
                                        format!("L'argument {} de la fonction '{}' attend un type {}, mais reçoit {}",
                                            i + 1, func_name, format_field_type(expected_type), format_field_type(&arg_type)),
                                        line
                                    ));
                                }
                            }
                        }
                    } else {
                        // Pour les fonctions natives, faire une validation spécifique pour les génériques
                        self.validate_native_generic_call(func_name, args)?;
                    }
                } else {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        format!("Fonction '{}' non définie", func_name),
                        line,
                    ));
                }

                // Valider les arguments
                for arg in args {
                    self.validate_expr(arg)?;
                }
                Ok(())
            }
            Expr::MethodCall(obj_expr, method_name, args) => {
                self.validate_expr(obj_expr)?;

                // Utiliser la fonction helper pour trouver la méthode
                if let Some(method_def) = self.find_method_def(obj_expr, method_name) {
                    // Vérifier le nombre d'arguments
                    if args.len() != method_def.params.len() {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!(
                                "La méthode '{}' attend {} argument(s), mais {} ont été fournis.",
                                method_name,
                                method_def.params.len(),
                                args.len()
                            ),
                            line,
                        ));
                    }
                    // Vérifier le type des arguments
                    for (i, arg) in args.iter().enumerate() {
                        self.validate_expr(arg)?;
                        let arg_type = self.infer_type(arg);
                        let param_type = &method_def.params[i].1;
                        if let Some(arg_type) = arg_type {
                            if !self.types_compatible(&arg_type, param_type) {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    format!("Type incorrect pour l'argument {} de la méthode '{}': attendu {}, trouvé {}.", i+1, method_name, format_field_type(param_type), format_field_type(&arg_type)), line
                                ));
                            }
                        } else {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!("Impossible d'inférer le type de l'argument {} pour la méthode '{}'.", i+1, method_name), line
                            ));
                        }
                    }
                }
                Ok(())
            }
            Expr::FieldAccess(obj_expr, field_name) => {
                self.validate_expr(obj_expr)?;

                // Essayer de déterminer le type de l'objet pour vérifier si le champ existe
                if let Expr::Identifier(var_name) = obj_expr.as_ref() {
                    if let Some(section) = self.ctx.global_section_names.get(var_name) {
                        if section
                            .instances
                            .iter()
                            .any(|(name, _, _)| name == field_name)
                        {
                            return Ok(());
                        }
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!(
                                "Instance '{}' non définie dans la section '{}'",
                                field_name, var_name
                            ),
                            line,
                        ));
                    }
                    // Vérifier si c'est une section globale et accès à une instance de cette section
                    let mut found_instance = false;
                    for (_section_name, section) in &self.ctx.global_section_names {
                        for (instance_name, template_name, _fields) in &section.instances {
                            if instance_name == var_name {
                                found_instance = true;
                                // Vérifier que le champ existe dans le template
                                if let Some(template_def) = self.ctx.templates.get(template_name) {
                                    let mut current = Some(template_def);
                                    let mut member_exists = false;
                                    while let Some(definition) = current {
                                        if definition.fields.iter().any(|field| field.name == *field_name)
                                            || definition.alarms.iter().any(|alarm| alarm.name == *field_name)
                                        {
                                            member_exists = true;
                                            break;
                                        }
                                        current = definition.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                                    }
                                    if !member_exists {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!(
                                                "Champ '{}' non défini dans le template '{}'",
                                                field_name, template_name
                                            ),
                                            line,
                                        ));
                                    }
                                }
                            }
                        }
                    }
                    if !found_instance {
                        // Vérifier si c'est une variable locale
                        // Si c'est le cas, on accepte l'accès au champ (sera validé au runtime)
                        if !self.local_vars.contains(var_name) {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!("L'instance '{}' n'existe pas dans les sections globales ni dans les variables locales", var_name), line
                            ));
                        }
                    }
                }
                Ok(())
            }
            Expr::NewTemplate(template_name, fields) => {
                if crate::runtime::system_communications::is_managed_type(template_name) {
                    return Err(CompilerError::semantic("Ce type intégré est créé automatiquement".into(), get_line_number(&self.ctx.source_code, self.current_byte_pos)));
                }
                // Vérifier que le template existe (ou que c'est un type builtin)
                let is_builtin = self.ctx.builtin_methods.is_builtin_type(template_name);
                if !is_builtin && !self.ctx.templates.contains_key(template_name) {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        format!("Template '{}' non défini", template_name),
                        line,
                    ));
                }

                // Récupérer la définition du template (si c'est un template non-builtin)
                let _template_def = if !is_builtin {
                    Some(self.ctx.templates.get(template_name).unwrap().clone())
                } else {
                    None
                };

                // Valider les expressions des champs ET vérifier les types
                for (field_name, expr) in fields {
                    self.validate_expr(expr)?;

                    // Pour les types builtin, vérifier que le champ existe dans le registre
                    if is_builtin {
                        let has_field = self
                            .ctx
                            .builtin_methods
                            .has_field(template_name, field_name);
                        if !has_field {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!(
                                    "Le champ '{}' n'existe pas dans le type builtin '{}'",
                                    field_name, template_name
                                ),
                                line,
                            ));
                        }

                        // Vérifier le type du champ builtin
                        if let Some(field_def) = self
                            .ctx
                            .builtin_methods
                            .get_field(template_name, field_name)
                        {
                            if let Some(expr_type) = self.infer_type(expr) {
                                if !self.types_compatible(&expr_type, &field_def.field_type) {
                                    let line = get_line_number(
                                        &self.ctx.source_code,
                                        self.current_byte_pos,
                                    );
                                    return Err(CompilerError::semantic(
                                        format!(
                                            "Le champ '{}' attend un type {} mais reçoit {}",
                                            field_name,
                                            format_field_type(&field_def.field_type),
                                            format_type(&Some(expr_type))
                                        ),
                                        line,
                                    ));
                                }
                            }
                        }
                        continue;
                    }

                    // Pour les templates non-builtin, vérifier que le champ existe dans le template ou ses parents
                    let field_def = self.find_field_in_hierarchy(field_name, template_name);
                    if field_def.is_none() {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!(
                                "Le champ '{}' n'existe pas dans le template '{}' ni ses parents",
                                field_name, template_name
                            ),
                            line,
                        ));
                    }

                    // Vérifier le type du champ
                    if let Some(field_def) = field_def {
                        // Inférer le type de l'expression
                        if let Some(expr_type) = self.infer_type(expr) {
                            // Vérifier la compatibilité des types
                            if !self.types_compatible(&expr_type, &field_def.field_type) {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    format!(
                                        "Le champ '{}' attend un type {} mais reçoit {}",
                                        field_name,
                                        format_field_type(&field_def.field_type),
                                        format_type(&Some(expr_type))
                                    ),
                                    line,
                                ));
                            }
                        }

                        // Vérification spéciale pour les listes
                        if let (Expr::ListLiteral(elements), FieldType::List(expected_elem_type)) =
                            (expr, &field_def.field_type)
                        {
                            // Vérifier que tous les éléments de la liste sont du bon type
                            for elem in elements {
                                if let Some(elem_type) = self.infer_type(elem) {
                                    if !self.types_compatible(&elem_type, &**expected_elem_type) {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!("Le champ '{}' attend une liste de {} mais contient un élément de type {}",
                                                field_name, format_type(&Some(expected_elem_type.as_ref().clone())), format_type(&Some(elem_type))),
                                            line
                                        ));
                                    }
                                }
                            }
                        }

                        // Vérification spéciale pour les maps
                        if let (
                            Expr::MapLiteral(entries),
                            FieldType::Map(expected_key_type, expected_value_type),
                        ) = (expr, &field_def.field_type)
                        {
                            // Vérifier que toutes les clés et valeurs de la map sont du bon type
                            for (key_expr, value_expr) in entries {
                                if let Some(key_type) = self.infer_type(key_expr) {
                                    if !self.types_compatible(&key_type, &**expected_key_type) {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!("Le champ '{}' attend une map avec des clés de type {} mais contient une clé de type {}",
                                                field_name, format_type(&Some(expected_key_type.as_ref().clone())), format_type(&Some(key_type))),
                                            line
                                        ));
                                    }
                                }
                                if let Some(value_type) = self.infer_type(value_expr) {
                                    if !self.types_compatible(&value_type, &**expected_value_type) {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!("Le champ '{}' attend une map avec des valeurs de type {} mais contient une valeur de type {}",
                                                field_name, format_type(&Some(expected_value_type.as_ref().clone())), format_type(&Some(value_type))),
                                            line
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            }
            Expr::ListLiteral(elements) => {
                // Valider tous les éléments de la liste
                for elem in elements {
                    self.validate_expr(elem)?;
                }

                // Vérifier que tous les éléments ont le même type
                if !elements.is_empty() {
                    let first_type = self.infer_type(&elements[0]);
                    for (i, elem) in elements.iter().enumerate().skip(1) {
                        let elem_type = self.infer_type(elem);
                        if first_type != elem_type {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!(
                                    "Les éléments d'une liste doivent tous avoir le même type. Élément 0 a le type {}, mais l'élément {} a le type {}",
                                    format_type(&first_type),
                                    i,
                                    format_type(&elem_type)
                                ),
                                line
                            ));
                        }
                    }
                }

                Ok(())
            }
            Expr::Index(obj_expr, index_expr) => {
                // Valider l'objet et l'index
                self.validate_expr(obj_expr)?;
                self.validate_expr(index_expr)?;

                // Vérifier le type de l'objet et de l'index
                let obj_type = self.infer_type(obj_expr);
                let index_type = self.infer_type(index_expr);

                match obj_type {
                    Some(FieldType::List(_)) => {
                        // Pour une liste, l'index doit être un entier
                        if let Some(idx_type) = index_type {
                            if !matches!(idx_type, FieldType::Integer) {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    format!(
                                        "L'index d'une liste doit être un entier, pas {}",
                                        format_field_type(&idx_type)
                                    ),
                                    line,
                                ));
                            }
                        }
                    }
                    Some(FieldType::Map(key_type, _)) => {
                        // Pour une map, l'index doit correspondre au type de clé déclaré
                        if let Some(idx_type) = index_type {
                            if !self.types_compatible(&idx_type, &key_type) {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    format!(
                                        "L'index d'une map<{}, ...> doit être de type {}, pas {}",
                                        format_field_type(&key_type),
                                        format_field_type(&key_type),
                                        format_field_type(&idx_type)
                                    ),
                                    line,
                                ));
                            }
                            // Vérifier que le type de clé est valide (string ou int)
                            if !matches!(key_type.as_ref(), FieldType::String | FieldType::Integer)
                            {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    format!(
                                        "Les clés d'une map doivent être de type string ou int"
                                    ),
                                    line,
                                ));
                            }
                        }
                    }
                    Some(other_type) => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!("L'indexation ne peut être appliquée qu'à des listes ou des maps, pas à {}", 
                                format_field_type(&other_type)),
                            line
                        ));
                    }
                    None => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            "Impossible d'inférer le type pour l'indexation".to_string(),
                            line,
                        ));
                    }
                }

                Ok(())
            }
            Expr::MapLiteral(entries) => {
                // Valider toutes les clés et valeurs de la map
                if entries.is_empty() {
                    return Ok(());
                }

                // Valider toutes les expressions
                for (key_expr, value_expr) in entries {
                    self.validate_expr(key_expr)?;
                    self.validate_expr(value_expr)?;
                }

                // Vérifier l'homogénéité des types de clés
                let first_key_type = self.infer_type(&entries[0].0);
                for (i, (key_expr, _)) in entries.iter().enumerate().skip(1) {
                    let key_type = self.infer_type(key_expr);
                    if key_type != first_key_type {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!("Les clés d'une map doivent toutes avoir le même type. Clé 0 a le type {}, mais la clé {} a le type {}",
                                format_type(&first_key_type), i, format_type(&key_type)),
                            line
                        ));
                    }
                }

                // Vérifier que les clés sont de type string ou int
                if let Some(key_type) = first_key_type {
                    match key_type {
                        FieldType::String | FieldType::Integer => {}
                        _ => {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                format!(
                                    "Les clés d'une map doivent être de type string ou int, pas {}",
                                    format_type(&Some(key_type))
                                ),
                                line,
                            ));
                        }
                    }
                }

                // Vérifier l'homogénéité des types de valeurs
                let first_value_type = self.infer_type(&entries[0].1);
                for (i, (_, value_expr)) in entries.iter().enumerate().skip(1) {
                    let value_type = self.infer_type(value_expr);
                    if value_type != first_value_type {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!("Les valeurs d'une map doivent toutes avoir le même type. Valeur 0 a le type {}, mais la valeur {} a le type {}",
                                format_type(&first_value_type), i, format_type(&value_type)),
                            line
                        ));
                    }
                }

                Ok(())
            }
        }
    }

    /// Infère le type d'une expression
    fn infer_type(&self, expr: &Expr) -> Option<FieldType> {
        match expr {
            Expr::Integer(_) => Some(FieldType::Integer),
            Expr::Float(_) => Some(FieldType::Float),
            Expr::String(_) => Some(FieldType::String),
            Expr::Boolean(_) => Some(FieldType::Boolean),
            Expr::Null => None, // null n'a pas de type spécifique
            Expr::Identifier(name) => {
                // Chercher dans les variables locales typées
                if let Some(typ) = self.local_types.get(name) {
                    return Some(typ.clone());
                }
                // Chercher dans le contexte global
                if let Some(value) = self.ctx.vars.get(name) {
                    match value {
                        Value::Null => {
                            // Pourrait être un placeholder pour une instance globale
                            // Chercher dans les sections globales
                            for (_section_name, global_section) in &self.ctx.global_section_names {
                                for (instance_name, template_name, _) in &global_section.instances {
                                    if instance_name == name {
                                        return Some(FieldType::Template(template_name.clone()));
                                    }
                                }
                            }
                            None
                        }
                        Value::Integer(_) => Some(FieldType::Integer),
                        Value::Float(_) => Some(FieldType::Float),
                        Value::String(_) => Some(FieldType::String),
                        Value::Boolean(_) => Some(FieldType::Boolean),
                        Value::Template(instance) => Some(FieldType::Template(
                            instance.lock().unwrap().template_name.clone(),
                        )),
                        Value::SpawnHandle(_) => None, // Pas de type défini pour les handles
                        Value::List(_) => None, // Pas de type défini pour les listes (polymorphes)
                        Value::Map(_) => None,  // Pas de type défini pour les maps (polymorphes)
                        Value::Range(_) => Some(FieldType::Range),
                        Value::Void => None,
                    }
                } else {
                    // Pas trouvé dans ctx.vars, chercher dans les sections globales directement
                    for (_section_name, global_section) in &self.ctx.global_section_names {
                        for (instance_name, template_name, _) in &global_section.instances {
                            if instance_name == name {
                                return Some(FieldType::Template(template_name.clone()));
                            }
                        }
                    }
                    None
                }
            }
            Expr::Add(l, r) => {
                // Addition : soit arithmétique, soit concaténation de strings
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);
                match (left_type, right_type) {
                    (Some(FieldType::String), _) | (_, Some(FieldType::String)) => {
                        Some(FieldType::String)
                    }
                    (Some(FieldType::Float), _) | (_, Some(FieldType::Float)) => {
                        Some(FieldType::Float)
                    }
                    (Some(FieldType::Integer), Some(FieldType::Integer)) => {
                        Some(FieldType::Integer)
                    }
                    _ => None,
                }
            }
            Expr::Sub(l, r) | Expr::Mul(l, r) | Expr::Div(l, r) => {
                // Opérations arithmétiques : si un opérande est float, le résultat est float
                let left_type = self.infer_type(l);
                let right_type = self.infer_type(r);
                match (left_type, right_type) {
                    (Some(FieldType::Float), _) | (_, Some(FieldType::Float)) => {
                        Some(FieldType::Float)
                    }
                    (Some(FieldType::Integer), Some(FieldType::Integer)) => {
                        Some(FieldType::Integer)
                    }
                    _ => None,
                }
            }
            Expr::Less(_, _)
            | Expr::Greater(_, _)
            | Expr::LessEqual(_, _)
            | Expr::GreaterEqual(_, _)
            | Expr::Equal(_, _)
            | Expr::NotEqual(_, _)
            | Expr::And(_, _)
            | Expr::Or(_, _)
            | Expr::Not(_) => {
                // Les comparaisons et opérateurs logiques retournent toujours un booléen
                Some(FieldType::Boolean)
            }
            Expr::FunctionCall(func_name, _args) => {
                // Gestion spéciale pour les fonctions génériques sur les listes
                // Utiliser la fonction helper pour inférer le type de retour
                self.find_function_info(func_name)
                    .map(|(_, return_type, _)| return_type)
            }
            Expr::MethodCall(obj_expr, method_name, _) => {
                // Utiliser la fonction helper pour trouver la méthode et inférer son type de retour
                if let Some(method) = self.find_method_def(obj_expr, method_name) {
                    return Some(method.return_type.clone());
                }

                // Vérifier les méthodes builtin
                if let Some(obj_type) = self.infer_type(obj_expr) {
                    if let FieldType::Template(template_name) = obj_type {
                        if self.ctx.builtin_methods.is_builtin_type(&template_name) {
                            if let Some(builtin_method) = self
                                .ctx
                                .builtin_methods
                                .get_method(&template_name, method_name)
                            {
                                return Some(builtin_method.return_type.clone());
                            }
                        }
                    }
                }
                None
            }
            Expr::FieldAccess(obj_expr, field_name) => {
                if let Expr::Identifier(section_name) = obj_expr.as_ref() {
                    if let Some(section) = self.ctx.global_section_names.get(section_name) {
                        return section
                            .instances
                            .iter()
                            .find(|(name, _, _)| name == field_name)
                            .map(|(_, template_name, _)| {
                                FieldType::Template(template_name.clone())
                            });
                    }
                }
                let Some(FieldType::Template(template_name)) = self.infer_type(obj_expr) else {
                    return None;
                };
                self.find_field_in_hierarchy(field_name, &template_name)
                    .map(|field| field.field_type.clone())
                    .or_else(|| {
                        let mut definition = self.ctx.templates.get(&template_name);
                        while let Some(template) = definition {
                            if template.alarms.iter().any(|alarm| alarm.name == *field_name) {
                                return Some(FieldType::Template(crate::runtime::alarm::TYPE.into()));
                            }
                            definition = template.parent.as_ref().and_then(|name| self.ctx.templates.get(name));
                        }
                        None
                    })
            }
            Expr::NewTemplate(template_name, _) => {
                // Retourner le type template
                Some(FieldType::Template(template_name.clone()))
            }
            Expr::Spawn(expr) => {
                // spawn retourne le type de retour de la fonction spawned
                if let Expr::FunctionCall(func_name, _) = expr.as_ref() {
                    self.find_function_info(func_name)
                        .map(|(_, return_type, _)| return_type)
                } else {
                    None
                }
            }
            Expr::Join(expr) => {
                // join retourne le type du résultat de la fonction spawn
                match expr.as_ref() {
                    Expr::Identifier(var_name) => {
                        // Chercher le type de la variable qui contient le handle
                        self.local_types.get(var_name).cloned()
                    }
                    Expr::Spawn(inner_expr) => {
                        // Si c'est directement un spawn, inférer le type de retour de la fonction
                        if let Expr::FunctionCall(func_name, _) = inner_expr.as_ref() {
                            self.find_function_info(func_name)
                                .map(|(_, return_type, _)| return_type)
                        } else {
                            None
                        }
                    }
                    _ => None,
                }
            }
            Expr::ListLiteral(elements) => {
                // Inférer le type de la liste à partir du premier élément
                if elements.is_empty() {
                    // Liste vide: type inconnu
                    None
                } else {
                    // Utiliser le type du premier élément
                    if let Some(first_type) = self.infer_type(&elements[0]) {
                        Some(FieldType::List(Box::new(first_type)))
                    } else {
                        None
                    }
                }
            }
            Expr::MapLiteral(entries) => {
                // Inférer le type de la map à partir de la première entrée
                if entries.is_empty() {
                    // Map vide: type inconnu
                    None
                } else {
                    // Utiliser le type de la première clé et de la première valeur
                    let (key_expr, value_expr) = &entries[0];
                    let key_type = self.infer_type(key_expr)?;
                    let value_type = self.infer_type(value_expr)?;
                    Some(FieldType::Map(Box::new(key_type), Box::new(value_type)))
                }
            }
            Expr::Index(collection, _) => match self.infer_type(collection)? {
                FieldType::List(element_type) => Some(*element_type),
                FieldType::Map(_, value_type) => Some(*value_type),
                _ => None,
            },
        }
    }

    fn check_default_type(
        &self,
        expr: &Expr,
        expected: &FieldType,
        context: &str,
    ) -> Result<(), SemanticError> {
        match (expr, expected) {
            (Expr::ListLiteral(elements), FieldType::List(element_type)) => {
                for element in elements {
                    self.check_default_type(element, element_type, context)?;
                }
                return Ok(());
            }
            (Expr::MapLiteral(entries), FieldType::Map(key_type, value_type)) => {
                for (key, value) in entries {
                    self.check_default_type(key, key_type, context)?;
                    self.check_default_type(value, value_type, context)?;
                }
                return Ok(());
            }
            (Expr::ListLiteral(_), _) | (Expr::MapLiteral(_), _) => {
                let actual = if matches!(expr, Expr::ListLiteral(_)) { "list" } else { "map" };
                return Err(CompilerError::semantic(
                    format!("{context}: type incompatible, attendu {} mais obtenu {actual}", format_field_type(expected)),
                    get_line_number(&self.ctx.source_code, self.current_byte_pos),
                ));
            }
            _ => {}
        }
        self.check_type(expr, expected, context)
    }

    /// Vérifie la compatibilité de types entre une expression et un type attendu
    fn check_type(
        &self,
        expr: &Expr,
        expected_type: &FieldType,
        context: &str,
    ) -> Result<(), SemanticError> {
        if let Some(actual_type) = self.infer_type(expr) {
            // Vérification de compatibilité avec conversion implicite int→float
            let compatible = self.types_compatible(&actual_type, expected_type);

            if !compatible {
                let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "{}: type incompatible, attendu {} mais obtenu {}",
                        context,
                        format_field_type(expected_type),
                        format_field_type(&actual_type)
                    ),
                    line,
                ));
            }
        }
        Ok(())
    }

    /// Vérifie si deux types sont compatibles
    fn types_compatible(&self, actual_type: &FieldType, expected_type: &FieldType) -> bool {
        match (expected_type, actual_type) {
            // Types identiques: toujours OK
            (a, b) if a == b => true,
            // int→float: OK (conversion implicite)
            (FieldType::Float, FieldType::Integer) => true,
            // Listes: vérifier que les types d'éléments sont compatibles
            (FieldType::List(expected_elem), FieldType::List(actual_elem)) => {
                self.types_compatible(actual_elem, expected_elem)
            }
            // Autres cas: incompatibles
            _ => false,
        }
    }

    /// Récupère le nom du template de l'objet cible en traversant les FieldAccess imbriqués
    /// Par exemple: section1.r.top -> retourne le template de 'r.top'
    fn get_target_template(&self, obj_expr: &Expr) -> Result<Option<String>, SemanticError> {
        match obj_expr {
            // Cas simple: p (variable)
            Expr::Identifier(var_name) => {
                if let Some(Value::Template(instance)) = self.ctx.vars.get(var_name) {
                    Ok(Some(instance.lock().unwrap().template_name.clone()))
                } else {
                    Ok(None)
                }
            }
            // Cas imbriqué: obj.field
            Expr::FieldAccess(inner_obj, field_name) => {
                // Récupérer le template de l'objet parent
                let parent_template = self.get_target_template(inner_obj)?;

                if let Some(parent_tmpl_name) = parent_template {
                    // Trouver le type du champ dans le template parent
                    if let Some(template_def) = self.ctx.templates.get(&parent_tmpl_name) {
                        if let Some(field) =
                            template_def.fields.iter().find(|f| &f.name == field_name)
                        {
                            if let FieldType::Template(field_template_name) = &field.field_type {
                                return Ok(Some(field_template_name.clone()));
                            }
                        }
                    }
                }

                // Cas spécial: section1.p où section1 est une section globale
                if let Expr::Identifier(section_name) = inner_obj.as_ref() {
                    if let Some(global_section) = self.ctx.global_section_names.get(section_name) {
                        // Trouver le template de l'instance
                        if let Some((_, tmpl_name, _)) = global_section
                            .instances
                            .iter()
                            .find(|(name, _, _)| name == field_name)
                        {
                            return Ok(Some(tmpl_name.clone()));
                        }
                    }
                }

                Ok(None)
            }
            _ => Ok(None),
        }
    }

    /// Vérifie si une expression produit une valeur booléenne
    fn is_boolean_expr(&self, expr: &Expr) -> bool {
        match expr {
            // Littéraux booléens
            Expr::Boolean(_) => true,

            // Opérateurs de comparaison produisent des booléens
            Expr::Less(_, _)
            | Expr::Greater(_, _)
            | Expr::LessEqual(_, _)
            | Expr::GreaterEqual(_, _)
            | Expr::Equal(_, _)
            | Expr::NotEqual(_, _) => true,

            // Opérateurs booléens (récursif)
            Expr::And(l, r) | Expr::Or(l, r) => self.is_boolean_expr(l) && self.is_boolean_expr(r),

            // Opérateur unaire NOT
            Expr::Not(e) => self.is_boolean_expr(e),

            // Identifier: vérifier le type dans local_types ou ctx
            Expr::Identifier(name) => {
                if let Some(typ) = self.local_types.get(name) {
                    matches!(typ, FieldType::Boolean)
                } else if let Some(value) = self.ctx.vars.get(name) {
                    matches!(value, Value::Boolean(_))
                } else {
                    false
                }
            }

            // Accès aux champs: vérifier le type du champ
            Expr::FieldAccess(obj, field_name) => {
                // Essayer d'inférer le type du champ
                if let Some(obj_type) = self.infer_type(obj) {
                    if let FieldType::Template(template_name) = obj_type {
                        if let Some(template_def) = self.ctx.templates.get(&template_name) {
                            if let Some(field) =
                                template_def.fields.iter().find(|f| &f.name == field_name)
                            {
                                return matches!(field.field_type, FieldType::Boolean);
                            }
                        }
                    }
                }
                false
            }

            // Appels de fonction: vérifier le type de retour
            Expr::FunctionCall(func_name, _) => self
                .find_function_info(func_name)
                .map(|(_, return_type, _)| matches!(return_type, FieldType::Boolean))
                .unwrap_or(false),

            // Appels de méthode: vérifier le type de retour
            Expr::MethodCall(obj_expr, method_name, _) => {
                // D'abord essayer de trouver une méthode de template custom
                if let Some(method) = self.find_method_def(obj_expr, method_name) {
                    return matches!(method.return_type, FieldType::Boolean);
                }

                // Ensuite vérifier les méthodes builtin
                if let Some(obj_type) = self.infer_type(obj_expr) {
                    if let FieldType::Template(template_name) = obj_type {
                        if self.ctx.builtin_methods.is_builtin_type(&template_name) {
                            if let Some(builtin_method) = self
                                .ctx
                                .builtin_methods
                                .get_method(&template_name, method_name)
                            {
                                return matches!(builtin_method.return_type, FieldType::Boolean);
                            }
                        }
                    }
                }
                false
            }

            // Autres expressions ne produisent pas de booléens
            _ => false,
        }
    }

    /// Trouve la définition d'une méthode en cherchant dans le template et ses parents
    fn find_method_def(
        &self,
        obj_expr: &Expr,
        method_name: &str,
    ) -> Option<crate::ast::FunctionDef> {
        // Déterminer le nom du template de l'objet
        let template_name_opt = match obj_expr {
            Expr::Identifier(var_name) => {
                // Vérifier d'abord dans les types locaux
                if let Some(local_type) = self.local_types.get(var_name) {
                    if let FieldType::Template(template_name) = local_type {
                        Some(template_name.clone())
                    } else {
                        None
                    }
                } else if let Some(Value::Template(instance)) = self.ctx.vars.get(var_name) {
                    Some(instance.lock().unwrap().template_name.clone())
                } else {
                    None
                }
            }
            Expr::FieldAccess(inner_obj, field_name) => {
                if let Expr::Identifier(section_name) = inner_obj.as_ref() {
                    if let Some(global_section) = self.ctx.global_section_names.get(section_name) {
                        global_section
                            .instances
                            .iter()
                            .find(|(instance_name, _, _)| instance_name == field_name)
                            .map(|(_, template_name, _)| template_name.clone())
                    } else {
                        None
                    }
                } else {
                    None
                }
            }
            _ => None,
        };

        // Chercher la méthode dans le template et ses parents
        if let Some(template_name) = template_name_opt {
            if let Some(template_def) = self.ctx.templates.get(&template_name) {
                // Chercher dans le template actuel
                if let Some(method) = template_def.methods.iter().find(|m| m.name == method_name) {
                    return Some(method.clone());
                }
                // Chercher dans le parent
                if let Some(parent_name) = &template_def.parent {
                    if let Some(parent_def) = self.ctx.templates.get(parent_name) {
                        if let Some(method) =
                            parent_def.methods.iter().find(|m| m.name == method_name)
                        {
                            return Some(method.clone());
                        }
                    }
                }
            }
        }
        None
    }

    /// Trouve la définition d'une fonction (utilisateur ou native)
    /// Retourne (params, return_type, is_native)
    fn find_function_info(
        &self,
        func_name: &str,
    ) -> Option<(Vec<(String, FieldType)>, FieldType, bool)> {
        if let Some(func_def) = self.ctx.functions.get(func_name) {
            Some((func_def.params.clone(), func_def.return_type.clone(), false))
        } else if let Some(native_func) = self.ctx.native_functions.get(func_name) {
            // Les fonctions natives n'ont pas de liste de paramètres typés dans NativeFunction
            // On retourne juste le type de retour
            Some((vec![], native_func.return_type.clone(), true))
        } else {
            None
        }
    }

    /// Valide les arguments des fonctions natives génériques
    /// Utilise une validation contextuelle basée sur les types inférés
    fn validate_native_generic_call(
        &self,
        func_name: &str,
        args: &[Expr],
    ) -> Result<(), SemanticError> {
        // Cas spécial pour range qui accepte 1, 2 ou 3 arguments entiers
        if func_name == "range" {
            if args.is_empty() || args.len() > 3 {
                let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                return Err(CompilerError::semantic(
                    format!(
                        "range() attend 1, 2 ou 3 arguments, {} fourni(s)",
                        args.len()
                    ),
                    line,
                ));
            }
            // Vérifier que tous les arguments sont des entiers
            for (i, arg) in args.iter().enumerate() {
                if let Some(arg_type) = self.infer_type(arg) {
                    if !matches!(arg_type, FieldType::Integer) {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            format!("L'argument {} de range() doit être un entier", i + 1),
                            line,
                        ));
                    }
                }
            }
            return Ok(());
        }

        // Cas spécial pour get() qui accepte Range ou List comme premier argument
        if func_name == "get" {
            if args.len() != 2 {
                let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                return Err(CompilerError::semantic(
                    format!("get() attend 2 arguments, {} fourni(s)", args.len()),
                    line,
                ));
            }
            // Vérifier que le premier argument est Range ou List
            if let Some(arg_type) = self.infer_type(&args[0]) {
                match arg_type {
                    FieldType::Range | FieldType::List(_) => {
                        // OK, vérifier que le second argument est un entier
                        if let Some(index_type) = self.infer_type(&args[1]) {
                            if !matches!(index_type, FieldType::Integer) {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    "L'argument 2 de get() doit être un entier".to_string(),
                                    line,
                                ));
                            }
                        }
                    }
                    _ => {
                        let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                        return Err(CompilerError::semantic(
                            "L'argument 1 de get() doit être un range ou une liste".to_string(),
                            line,
                        ));
                    }
                }
            }
            return Ok(());
        }

        // Cas spécial pour add() qui accepte 2 ou 3 arguments (liste ou map)
        if func_name == "add" {
            match args.len() {
                2 => {
                    // add(liste, element)
                    if let Some(arg_type) = self.infer_type(&args[0]) {
                        if !matches!(arg_type, FieldType::List(_)) {
                            let line =
                                get_line_number(&self.ctx.source_code, self.current_byte_pos);
                            return Err(CompilerError::semantic(
                                "add() avec 2 arguments nécessite une liste comme premier argument"
                                    .to_string(),
                                line,
                            ));
                        }
                    }
                }
                3 => {
                    // add(map, key, value)
                    if let Some(arg_type) = self.infer_type(&args[0]) {
                        match arg_type {
                            FieldType::Map(ref key_type, ref value_type) => {
                                // Valider la clé (argument 1)
                                if let Some(key_arg_type) = self.infer_type(&args[1]) {
                                    if !self.types_compatible(&key_arg_type, key_type) {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!("L'argument 2 de add() doit être de type {} pour correspondre aux clés de la map",
                                                format_field_type(key_type)),
                                            line
                                        ));
                                    }
                                }
                                // Valider la valeur (argument 2)
                                if let Some(value_arg_type) = self.infer_type(&args[2]) {
                                    if !self.types_compatible(&value_arg_type, value_type) {
                                        let line = get_line_number(
                                            &self.ctx.source_code,
                                            self.current_byte_pos,
                                        );
                                        return Err(CompilerError::semantic(
                                            format!("L'argument 3 de add() doit être de type {} pour correspondre aux valeurs de la map",
                                                format_field_type(value_type)),
                                            line
                                        ));
                                    }
                                }
                            }
                            _ => {
                                let line =
                                    get_line_number(&self.ctx.source_code, self.current_byte_pos);
                                return Err(CompilerError::semantic(
                                    "add() avec 3 arguments nécessite une map comme premier argument".to_string(),
                                    line
                                ));
                            }
                        }
                    }
                }
                _ => {
                    let line = get_line_number(&self.ctx.source_code, self.current_byte_pos);
                    return Err(CompilerError::semantic(
                        format!("add() attend 2 arguments (liste, element) ou 3 arguments (map, key, value), {} fourni(s)", args.len()),
                        line
                    ));
                }
            }
            return Ok(());
        }

        // Récupérer la signature de la fonction native
        if let Some(native_func) = self.ctx.native_functions.get(func_name) {
            let params = &native_func.params;

            // Valider chaque argument
            for (i, (param_type, arg_expr)) in params.iter().zip(args.iter()).enumerate() {
                let arg_type = self.infer_type(arg_expr);

                match param_type {
                    FieldType::List(_expected_elem_type) => {
                        // Pour List<T>, vérifier que l'argument est une liste avec le bon type d'élément
                        if let Some(ref actual_type) = arg_type {
                            match actual_type {
                                FieldType::List(ref actual_elem_type) => {
                                    // Si la signature attend List<Integer> mais c'est générique,
                                    // utiliser le type réel de la liste pour valider les autres arguments
                                    if i == 0 && args.len() > i + 1 {
                                        // C'est le premier argument (la liste), utiliser son type pour valider le suivant
                                        if let Some(next_arg_type) = self.infer_type(&args[i + 1]) {
                                            // Vérifier que le prochain argument est compatible avec le type d'élément
                                            let expected = if func_name == "removeat" {
                                                &FieldType::Integer
                                            } else {
                                                actual_elem_type.as_ref()
                                            };
                                            if !self.types_compatible(&next_arg_type, expected) {
                                                let line = get_line_number(
                                                    &self.ctx.source_code,
                                                    self.current_byte_pos,
                                                );
                                                return Err(CompilerError::semantic(
                                                    format!("L'argument {} de '{}' doit être de type {} pour correspondre à la liste {}",
                                                        i + 2, func_name, format_field_type(expected), format_field_type(actual_type)),
                                                    line
                                                ));
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    let line = get_line_number(
                                        &self.ctx.source_code,
                                        self.current_byte_pos,
                                    );
                                    return Err(CompilerError::semantic(
                                        format!(
                                            "L'argument {} de '{}' doit être une liste",
                                            i + 1,
                                            func_name
                                        ),
                                        line,
                                    ));
                                }
                            }
                        }
                    }
                    FieldType::Map(_expected_key_type, _expected_value_type) => {
                        // Pour Map<K,V>, valider que les arguments suivants correspondent aux types de clé et valeur
                        if let Some(ref actual_type) = arg_type {
                            match actual_type {
                                FieldType::Map(ref actual_key_type, ref actual_value_type) => {
                                    // Si c'est le premier argument (la map), valider les arguments suivants
                                    if i == 0 {
                                        // Valider la clé (argument i+1) si elle existe
                                        if args.len() > i + 1 {
                                            if let Some(key_arg_type) =
                                                self.infer_type(&args[i + 1])
                                            {
                                                if !self.types_compatible(
                                                    &key_arg_type,
                                                    actual_key_type,
                                                ) {
                                                    let line = get_line_number(
                                                        &self.ctx.source_code,
                                                        self.current_byte_pos,
                                                    );
                                                    return Err(CompilerError::semantic(
                                                        format!("L'argument {} de '{}' doit être de type {} pour correspondre aux clés de la map {}",
                                                            i + 2, func_name, format_field_type(actual_key_type), format_field_type(actual_type)),
                                                        line
                                                    ));
                                                }
                                            }
                                        }
                                        // Valider la valeur (argument i+2) si elle existe
                                        if args.len() > i + 2 {
                                            if let Some(value_arg_type) =
                                                self.infer_type(&args[i + 2])
                                            {
                                                if !self.types_compatible(
                                                    &value_arg_type,
                                                    actual_value_type,
                                                ) {
                                                    let line = get_line_number(
                                                        &self.ctx.source_code,
                                                        self.current_byte_pos,
                                                    );
                                                    return Err(CompilerError::semantic(
                                                        format!("L'argument {} de '{}' doit être de type {} pour correspondre aux valeurs de la map {}",
                                                            i + 3, func_name, format_field_type(actual_value_type), format_field_type(actual_type)),
                                                        line
                                                    ));
                                                }
                                            }
                                        }
                                    }
                                }
                                _ => {
                                    let line = get_line_number(
                                        &self.ctx.source_code,
                                        self.current_byte_pos,
                                    );
                                    return Err(CompilerError::semantic(
                                        format!(
                                            "L'argument {} de '{}' doit être une map",
                                            i + 1,
                                            func_name
                                        ),
                                        line,
                                    ));
                                }
                            }
                        }
                    }
                    _ => {
                        // Types non-génériques: pas de validation stricte pour l'instant
                        // (certaines fonctions natives comme str() acceptent plusieurs types)
                    }
                }
            }
        }
        Ok(())
    }

    /// Trouve un champ dans la hiérarchie de templates
    fn find_field_in_hierarchy(
        &self,
        field_name: &str,
        template_name: &str,
    ) -> Option<crate::ast::TemplateField> {
        if let Some(template_def) = self.ctx.templates.get(template_name) {
            // Chercher dans le template actuel
            if let Some(field) = template_def.fields.iter().find(|f| &f.name == field_name) {
                return Some(field.clone());
            }
            // Chercher dans le parent
            if let Some(parent_name) = &template_def.parent {
                return self.find_field_in_hierarchy(field_name, parent_name);
            }
        }
        None
    }
}
