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

/// Trait pour le pattern Visitor sur les expressions
pub trait ExprVisitor<R> {
    fn visit_integer(&mut self, value: i64) -> R;
    fn visit_float(&mut self, value: f64) -> R;
    fn visit_string(&mut self, value: &str) -> R;
    fn visit_boolean(&mut self, value: bool) -> R;
    fn visit_null(&mut self) -> R;
    fn visit_identifier(&mut self, name: &str) -> R;
    fn visit_add(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_sub(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_mul(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_div(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_less(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_greater(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_less_equal(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_greater_equal(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_equal(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_not_equal(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_and(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_or(&mut self, left: &Expr, right: &Expr) -> R;
    fn visit_not(&mut self, expr: &Expr) -> R;
    fn visit_new_template(&mut self, template_name: &str, fields: &[(String, Expr)]) -> R;
    fn visit_field_access(&mut self, object: &Expr, field_name: &str) -> R;
    fn visit_method_call(&mut self, object: &Expr, method_name: &str, args: &[Expr]) -> R;
    fn visit_function_call(&mut self, function_name: &str, args: &[Expr]) -> R;
    fn visit_spawn(&mut self, expr: &Expr) -> R;
    fn visit_join(&mut self, expr: &Expr) -> R;
    fn visit_list_literal(&mut self, elements: &[Expr]) -> R;
    fn visit_map_literal(&mut self, entries: &[(Expr, Expr)]) -> R;
    fn visit_index(&mut self, object: &Expr, index: &Expr) -> R;
}

/// Trait pour le pattern Visitor sur les statements
pub trait StatementVisitor<R> {
    fn visit_var(&mut self, name: &str, expr: &Expr, byte_pos: usize) -> R;
    fn visit_assign(&mut self, name: &str, expr: &Expr, byte_pos: usize) -> R;
    fn visit_field_assign(
        &mut self,
        object: &Expr,
        field_name: &str,
        value: &Expr,
        byte_pos: usize,
    ) -> R;
    fn visit_expr(&mut self, expr: &Expr, byte_pos: usize) -> R;
    fn visit_if(
        &mut self,
        condition: &Expr,
        then_block: &[Statement],
        else_block: &[Statement],
        byte_pos: usize,
    ) -> R;
    fn visit_while(&mut self, condition: &Expr, body: &[Statement], byte_pos: usize) -> R;
    fn visit_foreach(
        &mut self,
        var_key: &str,
        var_value_opt: &Option<String>,
        collection: &Expr,
        body: &[Statement],
        byte_pos: usize,
    ) -> R;
    fn visit_template_def(&mut self, template_def: &TemplateDef) -> R;
    fn visit_function_def(&mut self, function_def: &FunctionDef) -> R;
    fn visit_global_section(&mut self, global_section: &GlobalSection) -> R;
    fn visit_return(&mut self, expr: &Expr, byte_pos: usize) -> R;
}

/// Extension pour Expr avec la méthode accept
pub trait ExprAcceptor {
    fn accept<R>(&self, visitor: &mut dyn ExprVisitor<R>) -> R;
}

impl ExprAcceptor for Expr {
    fn accept<R>(&self, visitor: &mut dyn ExprVisitor<R>) -> R {
        match self {
            Expr::Integer(n) => visitor.visit_integer(*n),
            Expr::Float(f) => visitor.visit_float(*f),
            Expr::String(s) => visitor.visit_string(s),
            Expr::Boolean(b) => visitor.visit_boolean(*b),
            Expr::Null => visitor.visit_null(),
            Expr::Identifier(name) => visitor.visit_identifier(name),
            Expr::Add(left, right) => visitor.visit_add(left, right),
            Expr::Sub(left, right) => visitor.visit_sub(left, right),
            Expr::Mul(left, right) => visitor.visit_mul(left, right),
            Expr::Div(left, right) => visitor.visit_div(left, right),
            Expr::Less(left, right) => visitor.visit_less(left, right),
            Expr::Greater(left, right) => visitor.visit_greater(left, right),
            Expr::LessEqual(left, right) => visitor.visit_less_equal(left, right),
            Expr::GreaterEqual(left, right) => visitor.visit_greater_equal(left, right),
            Expr::Equal(left, right) => visitor.visit_equal(left, right),
            Expr::NotEqual(left, right) => visitor.visit_not_equal(left, right),
            Expr::And(left, right) => visitor.visit_and(left, right),
            Expr::Or(left, right) => visitor.visit_or(left, right),
            Expr::Not(expr) => visitor.visit_not(expr),
            Expr::NewTemplate(name, fields) => visitor.visit_new_template(name, fields),
            Expr::FieldAccess(obj, field) => visitor.visit_field_access(obj, field),
            Expr::MethodCall(obj, method, args) => visitor.visit_method_call(obj, method, args),
            Expr::FunctionCall(func, args) => visitor.visit_function_call(func, args),
            Expr::Spawn(expr) => visitor.visit_spawn(expr),
            Expr::Join(expr) => visitor.visit_join(expr),
            Expr::ListLiteral(elements) => visitor.visit_list_literal(elements),
            Expr::MapLiteral(entries) => visitor.visit_map_literal(entries),
            Expr::Index(obj, index) => visitor.visit_index(obj, index),
        }
    }
}

/// Extension pour Statement avec la méthode accept
pub trait StatementAcceptor {
    fn accept<R>(&self, visitor: &mut dyn StatementVisitor<R>) -> R;
}

impl StatementAcceptor for Statement {
    fn accept<R>(&self, visitor: &mut dyn StatementVisitor<R>) -> R {
        match self {
            Statement::Var(name, expr, byte_pos) => visitor.visit_var(name, expr, *byte_pos),
            Statement::Assign(name, expr, byte_pos) => visitor.visit_assign(name, expr, *byte_pos),
            Statement::FieldAssign(obj, field, value, byte_pos) => {
                visitor.visit_field_assign(obj, field, value, *byte_pos)
            }
            Statement::Expr(expr, byte_pos) => visitor.visit_expr(expr, *byte_pos),
            Statement::If(cond, then_block, else_block, byte_pos) => {
                visitor.visit_if(cond, then_block, else_block, *byte_pos)
            }
            Statement::While(cond, body, byte_pos) => visitor.visit_while(cond, body, *byte_pos),
            Statement::Foreach(var_key, var_value_opt, collection, body, byte_pos) => {
                visitor.visit_foreach(var_key, var_value_opt, collection, body, *byte_pos)
            }
            Statement::TemplateDef(template_def) => visitor.visit_template_def(template_def),
            Statement::FunctionDef(function_def) => visitor.visit_function_def(function_def),
            Statement::GlobalSection(global_section) => {
                visitor.visit_global_section(global_section)
            }
            Statement::Return(expr, byte_pos) => visitor.visit_return(expr, *byte_pos),
        }
    }
}
