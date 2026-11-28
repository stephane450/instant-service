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
use crate::ast::{Expr, FunctionDef, GlobalSection, Statement, TemplateDef};
use crate::visitors::visitor::{ExprAcceptor, ExprVisitor, StatementAcceptor, StatementVisitor};

/// Visiteur de debug qui affiche la structure de l'AST
pub struct DebugVisitor {
    indent_level: usize,
}

impl DebugVisitor {
    pub fn new() -> Self {
        Self { indent_level: 0 }
    }

    fn indent(&self) -> String {
        "  ".repeat(self.indent_level)
    }

    fn print(&self, msg: &str) {
        println!("{}{}", self.indent(), msg);
    }

    fn enter(&mut self, node_name: &str) {
        self.print(&format!("→ {}", node_name));
        self.indent_level += 1;
    }

    fn exit(&mut self, node_name: &str) {
        self.indent_level -= 1;
        self.print(&format!("← {}", node_name));
    }

    /// Visite une liste de statements
    pub fn visit_statements(&mut self, statements: &[Statement]) {
        self.enter("Statements");
        for (i, stmt) in statements.iter().enumerate() {
            self.print(&format!("[{}]", i));
            stmt.accept(self);
        }
        self.exit("Statements");
    }

    /// Visite une expression
    #[allow(dead_code)]
    pub fn visit_expression(&mut self, expr: &Expr) {
        expr.accept(self);
    }
}

impl ExprVisitor<()> for DebugVisitor {
    fn visit_integer(&mut self, value: i64) {
        self.print(&format!("Integer({})", value));
    }

    fn visit_float(&mut self, value: f64) {
        self.print(&format!("Float({})", value));
    }

    fn visit_string(&mut self, value: &str) {
        self.print(&format!("String(\"{}\")", value));
    }

    fn visit_boolean(&mut self, value: bool) {
        self.print(&format!("Boolean({})", value));
    }

    fn visit_null(&mut self) {
        self.print("Null");
    }

    fn visit_identifier(&mut self, name: &str) {
        self.print(&format!("Identifier({})", name));
    }

    fn visit_add(&mut self, left: &Expr, right: &Expr) {
        self.enter("Add");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Add");
    }

    fn visit_sub(&mut self, left: &Expr, right: &Expr) {
        self.enter("Sub");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Sub");
    }

    fn visit_mul(&mut self, left: &Expr, right: &Expr) {
        self.enter("Mul");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Mul");
    }

    fn visit_div(&mut self, left: &Expr, right: &Expr) {
        self.enter("Div");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Div");
    }

    fn visit_less(&mut self, left: &Expr, right: &Expr) {
        self.enter("Less");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Less");
    }

    fn visit_greater(&mut self, left: &Expr, right: &Expr) {
        self.enter("Greater");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Greater");
    }

    fn visit_less_equal(&mut self, left: &Expr, right: &Expr) {
        self.enter("LessEqual");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("LessEqual");
    }

    fn visit_greater_equal(&mut self, left: &Expr, right: &Expr) {
        self.enter("GreaterEqual");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("GreaterEqual");
    }

    fn visit_equal(&mut self, left: &Expr, right: &Expr) {
        self.enter("Equal");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Equal");
    }

    fn visit_not_equal(&mut self, left: &Expr, right: &Expr) {
        self.enter("NotEqual");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("NotEqual");
    }

    fn visit_and(&mut self, left: &Expr, right: &Expr) {
        self.enter("And");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("And");
    }

    fn visit_or(&mut self, left: &Expr, right: &Expr) {
        self.enter("Or");
        self.print("left:");
        left.accept(self);
        self.print("right:");
        right.accept(self);
        self.exit("Or");
    }

    fn visit_not(&mut self, expr: &Expr) {
        self.enter("Not");
        expr.accept(self);
        self.exit("Not");
    }

    fn visit_new_template(&mut self, template_name: &str, fields: &[(String, Expr)]) {
        self.enter(&format!("NewTemplate({})", template_name));
        for (field_name, field_expr) in fields {
            self.print(&format!("field {}:", field_name));
            field_expr.accept(self);
        }
        self.exit("NewTemplate");
    }

    fn visit_field_access(&mut self, object: &Expr, field_name: &str) {
        self.enter(&format!("FieldAccess(.{})", field_name));
        self.print("object:");
        object.accept(self);
        self.exit("FieldAccess");
    }

    fn visit_method_call(&mut self, object: &Expr, method_name: &str, args: &[Expr]) {
        self.enter(&format!("MethodCall(.{}())", method_name));
        self.print("object:");
        object.accept(self);
        self.print(&format!("args[{}]:", args.len()));
        for (i, arg) in args.iter().enumerate() {
            self.print(&format!("[{}]", i));
            arg.accept(self);
        }
        self.exit("MethodCall");
    }

    fn visit_function_call(&mut self, function_name: &str, args: &[Expr]) {
        self.enter(&format!("FunctionCall({}())", function_name));
        self.print(&format!("args[{}]:", args.len()));
        for (i, arg) in args.iter().enumerate() {
            self.print(&format!("[{}]", i));
            arg.accept(self);
        }
        self.exit("FunctionCall");
    }

    fn visit_spawn(&mut self, expr: &Expr) {
        self.enter("Spawn");
        expr.accept(self);
        self.exit("Spawn");
    }

    fn visit_join(&mut self, expr: &Expr) {
        self.enter("Join");
        expr.accept(self);
        self.exit("Join");
    }

    fn visit_list_literal(&mut self, elements: &[Expr]) {
        self.enter(&format!("ListLiteral[{}]", elements.len()));
        for (i, elem) in elements.iter().enumerate() {
            self.print(&format!("[{}]", i));
            elem.accept(self);
        }
        self.exit("ListLiteral");
    }

    fn visit_map_literal(&mut self, entries: &[(Expr, Expr)]) {
        self.enter(&format!("MapLiteral({} entries)", entries.len()));
        for (i, (key, value)) in entries.iter().enumerate() {
            self.print(&format!("entry[{}] key:", i));
            key.accept(self);
            self.print(&format!("entry[{}] value:", i));
            value.accept(self);
        }
        self.exit("MapLiteral");
    }

    fn visit_index(&mut self, object: &Expr, index: &Expr) {
        self.enter("Index[]");
        self.print("object:");
        object.accept(self);
        self.print("index:");
        index.accept(self);
        self.exit("Index");
    }
}

impl StatementVisitor<()> for DebugVisitor {
    fn visit_var(&mut self, name: &str, expr: &Expr, byte_pos: usize) {
        self.enter(&format!("Var({}) @{}", name, byte_pos));
        self.print("value:");
        expr.accept(self);
        self.exit("Var");
    }

    fn visit_assign(&mut self, name: &str, expr: &Expr, byte_pos: usize) {
        self.enter(&format!("Assign({}) @{}", name, byte_pos));
        self.print("value:");
        expr.accept(self);
        self.exit("Assign");
    }

    fn visit_field_assign(
        &mut self,
        object: &Expr,
        field_name: &str,
        value: &Expr,
        byte_pos: usize,
    ) {
        self.enter(&format!("FieldAssign(.{}) @{}", field_name, byte_pos));
        self.print("object:");
        object.accept(self);
        self.print("value:");
        value.accept(self);
        self.exit("FieldAssign");
    }

    fn visit_expr(&mut self, expr: &Expr, byte_pos: usize) {
        self.enter(&format!("ExprStatement @{}", byte_pos));
        expr.accept(self);
        self.exit("ExprStatement");
    }

    fn visit_if(
        &mut self,
        condition: &Expr,
        then_block: &[Statement],
        else_block: &[Statement],
        byte_pos: usize,
    ) {
        self.enter(&format!("If @{}", byte_pos));
        self.print("condition:");
        condition.accept(self);
        self.print("then:");
        self.visit_statements(then_block);
        if !else_block.is_empty() {
            self.print("else:");
            self.visit_statements(else_block);
        }
        self.exit("If");
    }

    fn visit_while(&mut self, condition: &Expr, body: &[Statement], byte_pos: usize) {
        self.enter(&format!("While @{}", byte_pos));
        self.print("condition:");
        condition.accept(self);
        self.print("body:");
        self.visit_statements(body);
        self.exit("While");
    }

    fn visit_foreach(
        &mut self,
        var_key: &str,
        var_value_opt: &Option<String>,
        collection: &Expr,
        body: &[Statement],
        byte_pos: usize,
    ) {
        self.enter(&format!("Foreach @{}", byte_pos));
        if let Some(var_value) = var_value_opt {
            self.print(&format!("vars: {} , {}", var_key, var_value));
        } else {
            self.print(&format!("var: {}", var_key));
        }
        self.print("collection:");
        collection.accept(self);
        self.print("body:");
        self.visit_statements(body);
        self.exit("Foreach");
    }

    fn visit_template_def(&mut self, template_def: &TemplateDef) {
        self.enter(&format!(
            "TemplateDef({}) @{}",
            template_def.name, template_def.byte_pos
        ));
        if let Some(ref parent) = template_def.parent {
            self.print(&format!("extends: {}", parent));
        }
        self.print(&format!("fields: {}", template_def.fields.len()));
        for field in &template_def.fields {
            self.print(&format!("  - {} : {:?}", field.name, field.field_type));
        }
        self.print(&format!("methods: {}", template_def.methods.len()));
        for method in &template_def.methods {
            self.print(&format!("  - {}()", method.name));
        }
        self.print(&format!("alarms: {}", template_def.alarms.len()));
        self.exit("TemplateDef");
    }

    fn visit_function_def(&mut self, function_def: &FunctionDef) {
        self.enter(&format!(
            "FunctionDef({}) @{}",
            function_def.name, function_def.byte_pos
        ));
        self.print(&format!("params: {}", function_def.params.len()));
        for (param_name, param_type) in &function_def.params {
            self.print(&format!("  - {} : {:?}", param_name, param_type));
        }
        self.print(&format!("return_type: {:?}", function_def.return_type));
        self.print("body:");
        self.visit_statements(&function_def.body);
        self.exit("FunctionDef");
    }

    fn visit_global_section(&mut self, global_section: &GlobalSection) {
        self.enter(&format!(
            "GlobalSection({}) @{}",
            global_section.name, global_section.byte_pos
        ));
        self.print(&format!("instances: {}", global_section.instances.len()));
        for (instance_name, template_name, field_inits) in &global_section.instances {
            self.print(&format!(
                "  - {}: {} (fields: {})",
                instance_name,
                template_name,
                field_inits.len()
            ));
        }
        self.exit("GlobalSection");
    }

    fn visit_return(&mut self, expr: &Expr, byte_pos: usize) {
        self.enter(&format!("Return @{}", byte_pos));
        expr.accept(self);
        self.exit("Return");
    }
}

/// Fonction utilitaire pour afficher l'AST d'un programme
pub fn print_ast(statements: &[Statement]) {
    println!("=== AST DEBUG ===");
    let mut visitor = DebugVisitor::new();
    visitor.visit_statements(statements);
    println!("=================");
}
