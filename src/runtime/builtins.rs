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

use crate::ast::{FieldType, Value};
use crate::context::Context;
use std::collections::HashMap;

pub mod holidays;
pub mod statescheduler;

pub type BuiltinMethodImpl = fn(&[Value], &mut Context) -> Result<Value, String>;
pub type BuiltinFactory = fn(&str) -> Value; // Prend instance_name, retourne Value

pub struct BuiltinMethod {
    pub func: BuiltinMethodImpl,
    #[allow(dead_code)]
    pub params: Vec<FieldType>,
    #[allow(dead_code)]
    pub return_type: FieldType,
}

/// Définition d'un champ builtin avec getter et setter optionnels
pub struct BuiltinField {
    pub field_type: FieldType,
    pub getter: fn(&Value) -> Result<Value, String>,
    pub setter: Option<fn(&Value, Value) -> Result<(), String>>,
}

pub struct BuiltinTypeRegistry {
    pub(crate) methods: HashMap<String, HashMap<String, BuiltinMethod>>,
    pub(crate) fields: HashMap<String, HashMap<String, BuiltinField>>,
    pub(crate) factories: HashMap<String, BuiltinFactory>, // Factory pour créer des instances
}

impl BuiltinTypeRegistry {
    /// Retourne la liste des types builtin enregistrés
    pub fn list_types(&self) -> Vec<String> {
        self.factories.keys().cloned().collect()
    }
    pub fn new() -> Self {
        let mut registry = Self {
            methods: HashMap::new(),
            fields: HashMap::new(),
            factories: HashMap::new(),
        };

        // Enregistrer les builtins via les modules
        statescheduler::register_statescheduler_factory(&mut registry);
        statescheduler::register_statescheduler_methods(&mut registry);
        statescheduler::register_statescheduler_fields(&mut registry);

        holidays::register_holidays_factory(&mut registry);
        holidays::register_holidays_methods(&mut registry);

        registry
    }

    pub fn get_method(&self, type_name: &str, method_name: &str) -> Option<&BuiltinMethod> {
        self.methods.get(type_name)?.get(method_name)
    }

    pub fn has_method(&self, type_name: &str, method_name: &str) -> bool {
        self.get_method(type_name, method_name).is_some()
    }

    /// Retourne toutes les méthodes d'un type builtin
    pub fn get_methods(&self, type_name: &str) -> Vec<(&String, &BuiltinMethod)> {
        self.methods
            .get(type_name)
            .map(|methods| methods.iter().collect())
            .unwrap_or_else(Vec::new)
    }

    pub fn get_field(&self, type_name: &str, field_name: &str) -> Option<&BuiltinField> {
        self.fields.get(type_name)?.get(field_name)
    }

    pub fn has_field(&self, type_name: &str, field_name: &str) -> bool {
        self.get_field(type_name, field_name).is_some()
    }

    /// Vérifie si un type est un type builtin
    pub fn is_builtin_type(&self, type_name: &str) -> bool {
        self.factories.contains_key(type_name)
    }

    /// Crée une nouvelle instance d'un type builtin
    pub fn create_instance(&self, type_name: &str, instance_name: &str) -> Option<Value> {
        self.factories
            .get(type_name)
            .map(|factory| factory(instance_name))
    }
}
