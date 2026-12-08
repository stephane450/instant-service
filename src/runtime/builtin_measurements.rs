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
//! Templates builtin de mesures terrain, avec qualité et horodatages Unix en microsecondes.

use std::collections::HashMap;
use std::sync::Arc;
use crate::lock::Mutex;

use crate::acquisition::model::{FieldValue, IoType};
use crate::ast::{
    Expr, FieldMetadata, FieldType, TemplateDef, TemplateField, TemplateInstance, Value,
};

/// Qualité valide d’une mesure effectivement reçue.
pub const QUALITY_GOOD: i64 = 0;
/// Dernière valeur conservée mais non valide après une erreur de lecture/communication.
pub const QUALITY_BAD: i64 = 1;

pub fn register_io_templates() -> HashMap<String, TemplateDef> {
    [
        (IoType::Int, Expr::Integer(0)),
        (IoType::Float, Expr::Float(0.0)),
        (IoType::String, Expr::String(String::new())),
        (IoType::Bool, Expr::Boolean(false)),
    ]
    .into_iter()
    .map(|(io_type, default)| {
        let field = |name: &str, field_type, default| TemplateField {
            name: name.to_string(),
            field_type,
            default_value: Some(default),
            metadata: FieldMetadata::new().with_published(),
            byte_pos: 0,
        };
        let name = io_type.template_name().to_string();
        let template = TemplateDef {
            name: name.clone(),
            parent: None,
            fields: vec![
                field("data", io_type.to_field_type(), default),
                field("quality", FieldType::Integer, Expr::Integer(0)),
                field("emission_time", FieldType::Integer, Expr::Integer(0)),
                field("reception_time", FieldType::Integer, Expr::Integer(0)),
            ],
            methods: vec![],
            alarms: vec![],
            locked: true,
            byte_pos: 0,
            version: None,
        };
        (name, template)
    })
    .collect()
}

pub(crate) fn is_metadata_field(template_name: &str, field: &str) -> bool {
    is_io_template(template_name) && matches!(field, "quality" | "emission_time" | "reception_time")
}

pub fn is_io_template(name: &str) -> bool {
    matches!(name, "IoInt" | "IoFloat" | "IoString" | "IoBool")
}

pub fn default_io_field_expr(field_type: &FieldType) -> Option<Expr> {
    match field_type {
        FieldType::Template(name) if is_io_template(name) => {
            Some(Expr::NewTemplate(name.clone(), vec![]))
        }
        _ => None,
    }
}

/// Un initialiseur IO vide désigne une mesure avec ses champs par défaut.
pub fn field_default_expr(field: &TemplateField) -> Option<Expr> {
    let io_default = default_io_field_expr(&field.field_type);
    match &field.default_value {
        Some(Expr::MapLiteral(entries)) if entries.is_empty() && io_default.is_some() => io_default,
        Some(expr) => Some(expr.clone()),
        None => io_default,
    }
}

pub fn create_io_measurement(
    value: FieldValue,
    quality: i64,
    emission_time: i64,
    reception_time: i64,
) -> (String, Value) {
    let template_name = value.io_type().template_name().to_string();
    let data = match value {
        FieldValue::Integer(value) => Value::Integer(value),
        FieldValue::Float(value) => Value::Float(value),
        FieldValue::String(value) => Value::String(value),
        FieldValue::Boolean(value) => Value::Boolean(value),
    };
    let fields = HashMap::from([
        ("data".to_string(), data),
        ("quality".to_string(), Value::Integer(quality)),
        ("emission_time".to_string(), Value::Integer(emission_time)),
        ("reception_time".to_string(), Value::Integer(reception_time)),
    ]);
    let instance = TemplateInstance {
        template_name: template_name.clone(),
        fields,
        builtin_data: None,
    };
    (
        template_name,
        Value::Template(Arc::new(Mutex::new(instance))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::Context;

    #[test]
    fn nested_io_data_is_initialized_writable_and_reset_on_reload() {
        let code = r#"
            template Sensor {
                attribute count: IoInt = {};
                attribute temperature: IoFloat = {};
                attribute label: IoString = {};
                attribute enabled: IoBool = {};
            }
            global sensors { rack: Sensor; }
            function write() {
                sensors.rack.count.data = 42;
                sensors.rack.temperature.data = 12.5;
                sensors.rack.label.data = "ready";
                sensors.rack.enabled.data = true;
            }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        assert!(matches!(
            ctx.get_value_by_path("sensors.rack.count.data"),
            Some(Value::Integer(0))
        ));
        ctx.run_function("write").unwrap();
        for (name, expected) in [
            ("count", FieldValue::Integer(42)),
            ("temperature", FieldValue::Float(12.5)),
            ("label", FieldValue::String("ready".to_string())),
            ("enabled", FieldValue::Boolean(true)),
        ] {
            assert_eq!(
                FieldValue::try_from(
                    ctx.get_value_by_path(&format!("sensors.rack.{name}.data"))
                        .unwrap()
                )
                .unwrap(),
                expected
            );
        }
        let reload =
            crate::validation::parse_code("template Sensor { attribute count: IoInt = {}; }").unwrap();
        crate::runtime::loader::load_definitions(&reload, &mut ctx, false).unwrap();
        assert!(matches!(
            ctx.get_value_by_path("sensors.rack.count.data"),
            Some(Value::Integer(0))
        ));
    }

    #[test]
    fn io_templates_have_typed_defaults_and_are_locked() {
        let ctx = Context::new();
        for (io_type, default) in [
            (IoType::Int, Expr::Integer(0)),
            (IoType::Float, Expr::Float(0.0)),
            (IoType::String, Expr::String(String::new())),
            (IoType::Bool, Expr::Boolean(false)),
        ] {
            let template = &ctx.templates[io_type.template_name()];
            assert!(template.locked);
            assert!(template.parent.is_none());
            assert!(template.methods.is_empty());
            assert!(template.alarms.is_empty());
            assert!(template.version.is_none());
            assert_eq!(template.fields.len(), 4);
            assert_eq!(template.fields[0].name, "data");
            assert_eq!(template.fields[0].field_type, io_type.to_field_type());
            assert_eq!(template.fields[0].default_value, Some(default));
            for (field, name) in
                template.fields[1..]
                    .iter()
                    .zip(["quality", "emission_time", "reception_time"])
            {
                assert_eq!(field.name, name);
                assert_eq!(field.field_type, FieldType::Integer);
                assert_eq!(field.default_value, Some(Expr::Integer(0)));
            }
        }
    }

    #[test]
    fn measurement_preserves_native_data_and_metadata() {
        for value in [
            FieldValue::Integer(42),
            FieldValue::Float(21.5),
            FieldValue::String("device".to_string()),
            FieldValue::Boolean(true),
        ] {
            let (name, measurement) = create_io_measurement(value.clone(), 2, 123, 456);
            assert_eq!(name, value.io_type().template_name());
            let Value::Template(instance) = measurement else {
                panic!("expected measurement template");
            };
            let instance = instance.lock().unwrap();
            assert_eq!(instance.template_name, name);
            assert_eq!(instance.fields.len(), 4);
            assert_eq!(
                FieldValue::try_from(instance.fields["data"].clone()).unwrap(),
                value
            );
            for (field, expected) in [
                ("quality", 2),
                ("emission_time", 123),
                ("reception_time", 456),
            ] {
                assert_eq!(
                    FieldValue::try_from(instance.fields[field].clone()).unwrap(),
                    FieldValue::Integer(expected)
                );
            }
        }
    }

    #[test]
    fn io_types_are_valid_in_globals_and_native_field_access() {
        let code = r#"
            global sensors {
                counter: IoInt;
                temperature: IoFloat;
                device_id: IoString;
                pump_status: IoBool;
            }
            function read_count(): int { return sensors.counter.data; }
            function read_temperature(): float { return sensors.temperature.data; }
            function read_device(): string { return sensors.device_id.data; }
            function read_status(): bool { return sensors.pump_status.data; }
            function check() {
                var count = sensors.counter.data;
                var temp = sensors.temperature.data;
                var id = sensors.device_id.data;
                var status = sensors.pump_status.data;
                var quality = sensors.temperature.quality;
                var ts = sensors.temperature.emission_time;
                var received = sensors.temperature.reception_time;
            }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        for (name, default) in [
            ("counter", Value::Integer(0)),
            ("temperature", Value::Float(0.0)),
            ("device_id", Value::String(String::new())),
            ("pump_status", Value::Boolean(false)),
        ] {
            assert_eq!(
                ctx.get_value_by_path(&format!("sensors.{name}.data"))
                    .map(|value| FieldValue::try_from(value).unwrap()),
                Some(FieldValue::try_from(default).unwrap())
            );
        }
        crate::runtime::evaluator::eval_expr(
            &Expr::FunctionCall("check".to_string(), vec![]),
            &mut ctx,
        )
        .unwrap();
    }

    #[test]
    fn external_io_metadata_is_visible_but_read_only() {
        let code = r#"
            template Sensor {
                attribute published temperature: IoFloat;
                attribute published counter: int = 0;
                attribute secret: int = 42;
            }
            global sensors {
                rack: Sensor;
                direct: IoBool;
            }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        let variables = ctx.bindable_variables();
        assert_eq!(
            serde_json::to_value(&variables)
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|variable| variable.get("io_type").map(|io_type| (
                    variable["path"].as_str().unwrap().to_string(),
                    io_type.as_str().unwrap().to_string()
                )))
                .collect::<Vec<_>>(),
            vec![
                ("direct.data".to_string(), "bool".to_string()),
                ("rack.temperature.data".to_string(), "float".to_string())
            ]
        );
        let measurements: Vec<_> = variables
            .iter()
            .filter(|variable| is_io_template(&variable.field_type))
            .map(|variable| (variable.path.as_str(), variable.field_type.as_str()))
            .collect();
        assert!(measurements.is_empty());
        assert_eq!(
            variables
                .iter()
                .map(|variable| variable.path.as_str())
                .collect::<Vec<_>>(),
            vec![
                "direct.data", "direct.emission_time", "direct.quality", "direct.reception_time",
                "rack.counter", "rack.temperature.data", "rack.temperature.emission_time",
                "rack.temperature.quality", "rack.temperature.reception_time",
            ]
        );
        assert_eq!(
            ctx.variable_values()
                .iter()
                .map(|value| value.path.clone())
                .collect::<Vec<_>>(),
            vec![
                "sensors.direct.data",
                "sensors.direct.emission_time",
                "sensors.direct.quality",
                "sensors.direct.reception_time",
                "sensors.rack.counter",
                "sensors.rack.temperature.data",
                "sensors.rack.temperature.emission_time",
                "sensors.rack.temperature.quality",
                "sensors.rack.temperature.reception_time",
            ]
        );
        for path in [
            "sensors.rack.secret",
            "sensors.direct",
            "sensors.rack.temperature",
        ] {
            assert!(ctx.validate_external_path(path).is_err(), "{path}");
            assert!(
                ctx.set_variable_value(path, serde_json::json!(1)).is_err(),
                "{path}"
            );
        }
        for instance in ["sensors.direct", "sensors.rack.temperature"] {
            for field in ["quality", "emission_time", "reception_time"] {
                let path = format!("{instance}.{field}");
                assert!(ctx.validate_external_path(&path).is_ok(), "{path}");
                assert!(matches!(ctx.get_value_by_path(&path), Some(Value::Integer(0))));
                assert!(ctx.set_variable_value(&path, serde_json::json!(1)).is_err(), "{path}");
                assert!(ctx.set_value_by_path(&path, serde_json::json!(1)).is_err(), "{path}");
            }
        }
        assert!(ctx
            .validate_external_path("sensors.rack.temperature.data")
            .is_ok());
        ctx.set_variable_value("sensors.rack.temperature.data", serde_json::json!(12.5))
            .unwrap();
        assert!(matches!(
            ctx.get_value_by_path("sensors.rack.temperature.data"),
            Some(Value::Float(12.5))
        ));
        assert!(variables
            .iter()
            .any(|variable| variable.path == "rack.counter"));
        assert!(variables
            .iter()
            .any(|variable| variable.path == "rack.temperature.data"));
    }

    #[test]
    fn io_templates_cannot_be_redefined() {
        for name in ["IoInt", "IoFloat", "IoString", "IoBool"] {
            let mut ctx = Context::new();
            let ast = crate::validation::parse_code(&format!(
                "template {name} {{ attribute data: int = 99; }}"
            ))
            .unwrap();
            assert!(crate::semantic::validate_semantics(&ast, &ctx).is_err());
            assert!(crate::runtime::loader::load_definitions(&ast, &mut ctx, false).is_err());
            assert!(crate::runtime::loader::load_definitions(&ast, &mut ctx, true).is_err());
            let definition = ctx.templates[name].clone();
            assert!(ctx.redefine_template(name.to_string(), definition).is_err());
        }
    }

    #[test]
    fn io_data_field_type_is_checked_semantically() {
        let code = r#"
            global sensors { temperature: IoFloat; }
            function invalid(): string { return sensors.temperature.data; }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        assert!(crate::validation::load_code_full(&mut ctx, &ast).is_err());
    }

    #[test]
    fn qualified_paths_are_normalized_once_for_type_validation() {
        let code = r#"
            global sensors { channels: IoFloat; }
            global channels { status: IoBool; }
        "#;
        let mut ctx = Context::with_source(code.to_string());
        let ast = crate::validation::parse_code(code).unwrap();
        crate::validation::load_code_full(&mut ctx, &ast).unwrap();
        assert!(ctx
            .set_value_by_path("sensors.channels.data", serde_json::json!("invalid"))
            .is_err());
        assert!(ctx
            .set_value_by_path("sensors.channels.data", serde_json::json!(21.5))
            .is_ok());
        assert_eq!(
            FieldValue::try_from(ctx.get_value_by_path("sensors.channels.data").unwrap()).unwrap(),
            FieldValue::Float(21.5)
        );
    }

    #[test]
    fn evaluator_notifications_do_not_lock_template_values() {
        let mut ctx = Context::new();
        let observer = crate::rest::websocket::observer::ContextObserver::new(8);
        let mut receiver = observer.subscribe();
        ctx.set_websocket_observer(observer);
        let instance = Arc::new(Mutex::new(TemplateInstance {
            template_name: "Node".to_string(),
            fields: HashMap::new(),
            builtin_data: None,
        }));
        let _guard = instance.lock().unwrap();
        ctx.notify_var_change(
            "node.next".to_string(),
            &Value::Template(Arc::clone(&instance)),
            None,
        );
        let changes = receiver.try_recv().unwrap();
        assert_eq!(changes[0].path, "node.next");
        assert_eq!(changes[0].value, serde_json::json!("<template>"));
    }
}
