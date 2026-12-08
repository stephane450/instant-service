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
//! Types en lecture seule et installation de la section système.

use crate::ast::{
    FieldMetadata, FieldType, GlobalSection, TemplateDef, TemplateField, TemplateInstance, Value,
};
use crate::context::Context;
use std::{collections::HashMap, sync::Arc};
use crate::lock::Mutex;

pub const ROOT_TYPE: &str = "SystemCommunications";
pub const COMMUNICATION_TYPE: &str = "Communication";
/// Indique si le type appartient aux objets gérés exclusivement par le système.
pub fn is_managed_type(name: &str) -> bool {
    matches!(name, ROOT_TYPE | COMMUNICATION_TYPE)
}
/// Protège les noms de la section système et de son instance automatique.
pub fn is_reserved_name(name: &str) -> bool {
    matches!(name, "system" | "communications")
}
pub const READ_ONLY: &str = "Les communications système sont en lecture seule";

fn template(name: &str, fields: Vec<TemplateField>) -> TemplateDef {
    TemplateDef {
        name: name.into(),
        parent: None,
        fields,
        methods: vec![],
        alarms: vec![],
        locked: true,
        byte_pos: 0,
        version: None,
    }
}
pub(super) fn field(name: &str, field_type: FieldType) -> TemplateField {
    TemplateField {
        name: name.into(),
        field_type,
        default_value: None,
        metadata: FieldMetadata::new().with_published(),
        byte_pos: 0,
    }
}
/// Installe les types, la section `system` et l’instance vide `communications`.
/// Cette structure existe même si aucune connexion n’est configurée.
pub fn install(ctx: &mut Context) {
    let fields = [
        ("connection_id", FieldType::String),
        ("name", FieldType::String),
        ("protocol", FieldType::String),
        ("enabled", FieldType::Boolean),
        ("state", FieldType::String),
        ("errors", FieldType::String),
        ("diagnostic_code", FieldType::String),
        ("last_success", FieldType::String),
        ("point_count", FieldType::Integer),
        ("error_count", FieldType::Integer),
    ]
    .into_iter()
    .map(|(name, ty)| field(name, ty))
    .collect();
    ctx.templates.insert(
        COMMUNICATION_TYPE.into(),
        template(COMMUNICATION_TYPE, fields),
    );
    ctx.templates
        .insert(ROOT_TYPE.into(), template(ROOT_TYPE, vec![]));
    let root = Arc::new(Mutex::new(TemplateInstance {
        template_name: ROOT_TYPE.into(),
        fields: HashMap::new(),
        builtin_data: None,
    }));
    ctx.vars
        .insert("communications".into(), Value::Template(root.clone()));
    ctx.global_sections
        .lock()
        .unwrap()
        .insert("system.communications".into(), root);
    ctx.global_section_names.insert(
        "system".into(),
        GlobalSection {
            name: "system".into(),
            instances: vec![("communications".into(), ROOT_TYPE.into(), vec![])],
            byte_pos: 0,
            version: None,
        },
    );
}
