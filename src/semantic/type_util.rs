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
// Helpers pour la gestion des types

use crate::ast::FieldType;

/// Formate un type optionnel pour les messages d'erreur
pub fn format_type(typ: &Option<FieldType>) -> String {
    match typ {
        Some(t) => format_field_type(t),
        None => "inconnu".to_string(),
    }
}

/// Formate un FieldType sans exposer les détails d'implémentation Rust
pub fn format_field_type(field_type: &FieldType) -> String {
    match field_type {
        FieldType::Integer => "int".to_string(),
        FieldType::Float => "float".to_string(),
        FieldType::String => "string".to_string(),
        FieldType::Boolean => "bool".to_string(),
        FieldType::List(elem_type) => format!("list<{}>", format_field_type(elem_type)),
        FieldType::Map(key_type, value_type) => {
            format!(
                "map<{}, {}>",
                format_field_type(key_type),
                format_field_type(value_type)
            )
        }
        FieldType::Template(name) => name.clone(),
        FieldType::Range => "range".to_string(),
        FieldType::Void => "void".to_string(),
    }
}
