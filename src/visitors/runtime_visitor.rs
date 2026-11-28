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

use crate::ast::*;
use crate::visitors::visitor::*;

fn format_version_annotation(v: &VersionMeta) -> String {
    match &v.comment {
        Some(c) => format!("@version({}, \"{}\", \"{}\")\n", v.version, v.timestamp, c),
        None => format!("@version({}, \"{}\")\n", v.version, v.timestamp),
    }
}

fn format_field_type(field_type: &FieldType) -> String {
    match field_type {
        FieldType::Integer => "int".to_string(),
        FieldType::Float => "float".to_string(),
        FieldType::String => "string".to_string(),
        FieldType::Boolean => "bool".to_string(),
        FieldType::List(inner) => format!("list<{}>", format_field_type(inner)),
        FieldType::Map(key, value) => format!(
            "map<{}, {}>",
            format_field_type(key),
            format_field_type(value)
        ),
        FieldType::Template(name) => format!("{}", name),
        FieldType::Range => "range".to_string(),
        FieldType::Void => "void".to_string(),
    }
}

/// RuntimeVisitor: parcourt l'AST et régénère le code source
pub struct RuntimeVisitor {
    pub output: String,
    indent_level: usize,
}

impl RuntimeVisitor {
    pub fn new() -> Self {
        RuntimeVisitor {
            output: String::new(),
            indent_level: 0,
        }
    }

    pub fn get_output(&self) -> &str {
        &self.output
    }

    fn indent(&self) -> String {
        "    ".repeat(self.indent_level)
    }
}

impl ExprVisitor<()> for RuntimeVisitor {
    fn visit_integer(&mut self, value: i64) {
        self.output.push_str(&value.to_string());
    }
    fn visit_float(&mut self, value: f64) {
        self.output.push_str(&value.to_string());
    }
    fn visit_string(&mut self, value: &str) {
        self.output.push('"');
        self.output.push_str(value);
        self.output.push('"');
    }
    fn visit_boolean(&mut self, value: bool) {
        self.output.push_str(if value { "true" } else { "false" });
    }
    fn visit_null(&mut self) {
        self.output.push_str("null");
    }
    fn visit_identifier(&mut self, name: &str) {
        self.output.push_str(name);
    }
    fn visit_add(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" + ");
        right.accept(self);
    }
    fn visit_sub(&mut self, left: &Expr, right: &Expr) {
        if matches!(left, Expr::Integer(0)) {
            self.output.push('-');
            let needs_parentheses = match right {
                Expr::Integer(value) => *value < 0,
                Expr::Float(value) => value.is_sign_negative(),
                Expr::Identifier(_)
                | Expr::FieldAccess(_, _)
                | Expr::MethodCall(_, _, _)
                | Expr::FunctionCall(_, _)
                | Expr::Index(_, _) => false,
                _ => true,
            };
            if needs_parentheses {
                self.output.push('(');
            }
            right.accept(self);
            if needs_parentheses {
                self.output.push(')');
            }
            return;
        }
        left.accept(self);
        self.output.push_str(" - ");
        right.accept(self);
    }
    fn visit_mul(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" * ");
        right.accept(self);
    }
    fn visit_div(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" / ");
        right.accept(self);
    }
    fn visit_less(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" < ");
        right.accept(self);
    }
    fn visit_greater(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" > ");
        right.accept(self);
    }
    fn visit_less_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" <= ");
        right.accept(self);
    }
    fn visit_greater_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" >= ");
        right.accept(self);
    }
    fn visit_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" == ");
        right.accept(self);
    }
    fn visit_not_equal(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" != ");
        right.accept(self);
    }
    fn visit_and(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" && ");
        right.accept(self);
    }
    fn visit_or(&mut self, left: &Expr, right: &Expr) {
        left.accept(self);
        self.output.push_str(" || ");
        right.accept(self);
    }
    fn visit_not(&mut self, expr: &Expr) {
        self.output.push('!');
        expr.accept(self);
    }
    fn visit_new_template(&mut self, template_name: &str, fields: &[(String, Expr)]) {
        self.output.push_str(&format!("new {} {{", template_name));
        if fields.is_empty() {
            self.output.push('}');
            return;
        }

        self.output.push('\n');
        self.indent_level += 1;
        for (i, (name, expr)) in fields.iter().enumerate() {
            self.output.push_str(&self.indent());
            self.output.push_str(name);
            self.output.push_str(": ");
            expr.accept(self);
            if i < fields.len() - 1 {
                self.output.push(',');
            }
            self.output.push('\n');
        }
        self.indent_level -= 1;
        self.output.push_str(&self.indent());
        self.output.push('}');
    }
    fn visit_field_access(&mut self, object: &Expr, field_name: &str) {
        object.accept(self);
        self.output.push('.');
        self.output.push_str(field_name);
    }
    fn visit_method_call(&mut self, object: &Expr, method_name: &str, args: &[Expr]) {
        object.accept(self);
        self.output.push('.');
        self.output.push_str(method_name);
        self.output.push('(');
        for (i, arg) in args.iter().enumerate() {
            arg.accept(self);
            if i < args.len() - 1 {
                self.output.push_str(", ");
            }
        }
        self.output.push(')');
    }
    fn visit_function_call(&mut self, function_name: &str, args: &[Expr]) {
        self.output.push_str(function_name);
        self.output.push('(');
        for (i, arg) in args.iter().enumerate() {
            arg.accept(self);
            if i < args.len() - 1 {
                self.output.push_str(", ");
            }
        }
        self.output.push(')');
    }
    fn visit_spawn(&mut self, expr: &Expr) {
        self.output.push_str("spawn(");
        expr.accept(self);
        self.output.push(')');
    }
    fn visit_join(&mut self, expr: &Expr) {
        self.output.push_str("join(");
        expr.accept(self);
        self.output.push(')');
    }
    fn visit_list_literal(&mut self, elements: &[Expr]) {
        if elements.is_empty() {
            self.output.push_str("[]");
            return;
        }

        self.output.push_str("[\n");
        self.indent_level += 1;
        for (i, elem) in elements.iter().enumerate() {
            self.output.push_str(&self.indent());
            elem.accept(self);
            if i < elements.len() - 1 {
                self.output.push(',');
            }
            self.output.push('\n');
        }
        self.indent_level -= 1;
        self.output.push_str(&self.indent());
        self.output.push(']');
    }
    fn visit_map_literal(&mut self, entries: &[(Expr, Expr)]) {
        if entries.is_empty() {
            self.output.push_str("{}");
            return;
        }

        self.output.push_str("{\n");
        self.indent_level += 1;
        for (i, (key, value)) in entries.iter().enumerate() {
            self.output.push_str(&self.indent());
            key.accept(self);
            self.output.push_str(": ");
            value.accept(self);
            if i < entries.len() - 1 {
                self.output.push(',');
            }
            self.output.push('\n');
        }
        self.indent_level -= 1;
        self.output.push_str(&self.indent());
        self.output.push('}');
    }
    fn visit_index(&mut self, object: &Expr, index: &Expr) {
        object.accept(self);
        self.output.push('[');
        index.accept(self);
        self.output.push(']');
    }
}

impl StatementVisitor<()> for RuntimeVisitor {
    fn visit_var(&mut self, name: &str, expr: &Expr, _byte_pos: usize) {
        self.output
            .push_str(&format!("{}var {} = ", self.indent(), name));
        expr.accept(self);
        self.output.push_str(";\n");
    }
    fn visit_assign(&mut self, name: &str, expr: &Expr, _byte_pos: usize) {
        self.output
            .push_str(&format!("{}{} = ", self.indent(), name));
        expr.accept(self);
        self.output.push_str(";\n");
    }
    fn visit_field_assign(
        &mut self,
        object: &Expr,
        field_name: &str,
        value: &Expr,
        _byte_pos: usize,
    ) {
        self.output.push_str(&self.indent());
        object.accept(self);
        self.output.push('.');
        self.output.push_str(field_name);
        self.output.push_str(" = ");
        value.accept(self);
        self.output.push_str(";\n");
    }
    fn visit_expr(&mut self, expr: &Expr, _byte_pos: usize) {
        self.output.push_str(&self.indent());
        expr.accept(self);
        self.output.push_str(";\n");
    }
    fn visit_if(
        &mut self,
        condition: &Expr,
        then_block: &[Statement],
        else_block: &[Statement],
        _byte_pos: usize,
    ) {
        self.output.push_str(&format!("{}if (", self.indent()));
        condition.accept(self);
        self.output.push_str(") {\n");
        self.indent_level += 1;
        for stmt in then_block {
            stmt.accept(self);
        }
        self.indent_level -= 1;
        self.output.push_str(&format!("{}}}\n", self.indent()));
        if !else_block.is_empty() {
            self.output.push_str(&format!("{}else {{\n", self.indent()));
            self.indent_level += 1;
            for stmt in else_block {
                stmt.accept(self);
            }
            self.indent_level -= 1;
            self.output.push_str(&format!("{}}}\n", self.indent()));
        }
    }
    fn visit_while(&mut self, condition: &Expr, body: &[Statement], _byte_pos: usize) {
        self.output.push_str(&format!("{}while (", self.indent()));
        condition.accept(self);
        self.output.push_str(") {\n");
        self.indent_level += 1;
        for stmt in body {
            stmt.accept(self);
        }
        self.indent_level -= 1;
        self.output.push_str(&format!("{}}}\n", self.indent()));
    }
    fn visit_foreach(
        &mut self,
        var_key: &str,
        var_value_opt: &Option<String>,
        collection: &Expr,
        body: &[Statement],
        _byte_pos: usize,
    ) {
        self.output.push_str(&format!("{}foreach (", self.indent()));
        self.output.push_str(var_key);
        if let Some(var_value) = var_value_opt {
            self.output.push_str(", ");
            self.output.push_str(var_value);
        }
        self.output.push_str(" in ");
        collection.accept(self);
        self.output.push_str(") {\n");
        self.indent_level += 1;
        for stmt in body {
            stmt.accept(self);
        }
        self.indent_level -= 1;
        self.output.push_str(&format!("{}}}\n", self.indent()));
    }
    fn visit_template_def(&mut self, template_def: &TemplateDef) {
        if let Some(v) = &template_def.version {
            self.output.push_str(&format_version_annotation(v));
        }
        if template_def.locked {
            self.output.push_str("locked ");
        }
        self.output
            .push_str(&format!("template {}", template_def.name));
        if let Some(parent) = &template_def.parent {
            self.output.push_str(&format!(" extends {}", parent));
        }
        self.output.push_str(" {\n");
        self.indent_level += 1;
        for field in &template_def.fields {
            self.output.push_str(&self.indent());
            self.output.push_str("attribute ");
            if field.metadata.published {
                self.output.push_str("published ");
            }
            if let Some(history) = &field.metadata.historized {
                self.output.push_str(&history.declaration());
                self.output.push(' ');
            }
            self.output.push_str(&format!(
                "{}: {}",
                field.name,
                format_field_type(&field.field_type)
            ));
            if let Some(default) = &field.default_value {
                self.output.push_str(" = ");
                default.accept(self);
            }
            self.output.push_str(";\n");
        }
        for method in &template_def.methods {
            self.visit_function_def(method);
        }
        for alarm in &template_def.alarms {
            self.output
                .push_str(&format!("{}alarm {}", self.indent(), alarm.name));
            if !alarm.properties.is_empty() {
                self.output.push('(');
                for (index, (name, value)) in alarm.properties.iter().enumerate() {
                    if index > 0 { self.output.push_str(", "); }
                    self.output.push_str(&format!("{name}: "));
                    value.accept(self);
                }
                self.output.push(')');
            }
            self.output.push_str(" when ");
            alarm.condition.accept(self);
            self.output.push_str(";\n");
        }
        self.indent_level -= 1;
        self.output.push_str(&format!("{}}}\n", self.indent()));
    }
    fn visit_function_def(&mut self, function_def: &FunctionDef) {
        if let Some(v) = &function_def.version {
            self.output.push_str(&format_version_annotation(v));
        }
        self.output.push_str(&self.indent());
        if function_def.locked {
            self.output.push_str("locked ");
        }
        self.output
            .push_str(&format!("function {}(", function_def.name));
        for (i, (param_name, param_type)) in function_def.params.iter().enumerate() {
            self.output.push_str(&format!(
                "{}: {}",
                param_name,
                format_field_type(param_type)
            ));
            if i < function_def.params.len() - 1 {
                self.output.push_str(", ");
            }
        }
        self.output.push_str(&format!(
            ") : {} {{\n",
            format_field_type(&function_def.return_type)
        ));
        self.indent_level += 1;
        for stmt in &function_def.body {
            stmt.accept(self);
        }
        self.indent_level -= 1;
        self.output.push_str(&format!("{}}}\n", self.indent()));
    }
    fn visit_global_section(&mut self, global_section: &GlobalSection) {
        if let Some(v) = &global_section.version {
            self.output.push_str(&format_version_annotation(v));
        }
        self.output
            .push_str(&format!("global {} {{\n", global_section.name));
        for (instance_name, template_name, field_inits) in &global_section.instances {
            self.output
                .push_str(&format!("    {}: {} {{\n", instance_name, template_name));
            self.indent_level += 2;
            for (i, (field_name, expr)) in field_inits.iter().enumerate() {
                self.output.push_str(&self.indent());
                self.output.push_str(field_name);
                self.output.push_str(": ");
                expr.accept(self);
                if i < field_inits.len() - 1 {
                    self.output.push(',');
                }
                self.output.push('\n');
            }
            self.indent_level -= 2;
            self.output.push_str("    };\n");
        }
        self.output.push_str("}\n");
    }
    fn visit_return(&mut self, expr: &Expr, _byte_pos: usize) {
        self.output.push_str(&self.indent());
        self.output.push_str("return ");
        expr.accept(self);
        self.output.push_str(";\n");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expression_source(expression: &Expr) -> String {
        let mut visitor = RuntimeVisitor::new();
        expression.accept(&mut visitor);
        visitor.output
    }

    #[test]
    fn historization_policy_is_preserved_by_runtime_visitor() {
        let source = r#"template Probe {
            attribute historized note: string = "";
            attribute historized(change, 0.5) pressure: IoFloat;
            attribute published historized(every 60s) value: IoInt;
            attribute historized(every 10s or change 2%) charge: int = 0;
        }"#;
        let parsed = crate::validation::parse_code(source).unwrap();
        let mut visitor = RuntimeVisitor::new();
        for statement in &parsed {
            statement.accept(&mut visitor);
        }
        let rewritten = crate::validation::parse_code(visitor.get_output()).unwrap();
        let ([Statement::TemplateDef(original)], [Statement::TemplateDef(regenerated)]) =
            (parsed.as_slice(), rewritten.as_slice()) else { panic!("Template attendu"); };
        for (before, after) in original.fields.iter().zip(&regenerated.fields) {
            assert_eq!(before.metadata, after.metadata);
        }

        for policy in ["(every 0s)", "(every 10m)", "(other, 0.5)", "(change, -1)"] {
            let source = format!("template Probe {{ attribute historized{policy} value: int; }}");
            assert!(crate::validation::parse_code(&source).is_err(), "{source}");
        }
        for field in ["historized value: list<int>", "historized(change, 5) value: IoBool"] {
            let source = format!("template Probe {{ attribute {field}; }}");
            let ast = crate::validation::parse_code(&source).unwrap();
            let context = crate::context::Context::with_source(source);
            assert!(crate::validation::validate_code(&context, &ast).is_err());
        }
    }

    #[test]
    fn runtime_visitor_serializes_legacy_negative_numbers_as_signed_unary() {
        for (operand, expected) in [
            (Expr::Integer(42), "-42"),
            (Expr::Float(2.5), "-2.5"),
            (Expr::Integer(-2), "-(-2)"),
            (Expr::Float(-2.5), "-(-2.5)"),
        ] {
            let expression = Expr::Sub(Box::new(Expr::Integer(0)), Box::new(operand));
            assert_eq!(expression_source(&expression), expected);
        }
    }

    #[test]
    fn runtime_visitor_keeps_nonzero_subtractions_and_float_zero_subtractions() {
        let integer = Expr::Sub(Box::new(Expr::Integer(3)), Box::new(Expr::Integer(2)));
        assert_eq!(expression_source(&integer), "3 - 2");
        let float = Expr::Sub(Box::new(Expr::Float(0.0)), Box::new(Expr::Integer(2)));
        assert_eq!(expression_source(&float), "0 - 2");
    }

    #[test]
    fn runtime_visitor_indents_template_methods_and_nested_statements() {
        let source = "template Pump {
            attribute published connected: bool = true;
            function test(): bool {
                if (!connected) { return false; }
                return true;
            }
            alarm offline when !connected;
        }
        function standalone(): bool { return true; }";
        let mut visitor = RuntimeVisitor::new();
        for statement in crate::validation::parse_code(source).unwrap() {
            statement.accept(&mut visitor);
        }
        assert_eq!(
            visitor.get_output(),
            concat!(
                "template Pump {\n",
                "    attribute published connected: bool = true;\n",
                "    function test() : bool {\n",
                "        if (!connected) {\n",
                "            return false;\n",
                "        }\n",
                "        return true;\n",
                "    }\n",
                "    alarm offline when !connected;\n",
                "}\n",
                "function standalone() : bool {\n",
                "    return true;\n",
                "}\n",
            )
        );
        crate::validation::parse_code(visitor.get_output()).unwrap();
    }

    #[test]
    fn runtime_visitor_signed_unary_source_roundtrips() {
        for (source, expected) in [
            ("function negative(): int { return -42; }", "return -42;"),
            (
                "function negative(): float { return -2.5; }",
                "return -2.5;",
            ),
            (
                "function negative(value: int): int { return -value; }",
                "return -value;",
            ),
            (
                "function negative(value: int): int { return -(value + 1); }",
                "return -(value + 1);",
            ),
            (
                "function negative(value: int): int { return -(-value); }",
                "return -(-value);",
            ),
            (
                "function negative(value: int): int { return value - (-2); }",
                "return value - -2;",
            ),
        ] {
            let statements = crate::validation::parse_code(source).unwrap();
            let mut visitor = RuntimeVisitor::new();
            for statement in &statements {
                statement.accept(&mut visitor);
            }
            assert!(visitor.output.contains(expected), "{}", visitor.output);
            let reparsed = crate::validation::parse_code(&visitor.output).unwrap();
            let mut roundtrip = RuntimeVisitor::new();
            for statement in &reparsed {
                statement.accept(&mut roundtrip);
            }
            assert_eq!(roundtrip.output, visitor.output);
        }
    }
}
