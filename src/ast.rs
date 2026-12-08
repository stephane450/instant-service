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
use std::collections::HashMap;
use std::sync::Arc;
use crate::lock::Mutex;

/// Données natives pour templates builtins
#[derive(Debug, Clone)]
pub enum BuiltinData {
    StateScheduler(Arc<Mutex<crate::statescheduler::statescheduler::StateScheduler>>),
    Holidays(Arc<Mutex<crate::statescheduler::holidays::Holidays>>),
}

/// Trait pour les éléments de l'AST qui ont une position dans le code source
pub trait HasBytePos {
    fn byte_pos(&self) -> usize;
}

#[derive(Debug, Clone, PartialEq)]
// Type de champ (int, float, bool, string, template, list, map, void)
pub enum FieldType {
    Integer,
    Float,
    String,
    Boolean,
    List(Box<FieldType>),                // Type liste avec type des éléments
    Map(Box<FieldType>, Box<FieldType>), // Map avec (type_clé, type_valeur)
    Template(String),                    // Nouveau: type template avec le nom du template
    Range,                               // Type pour les ranges (itérables comme en Python)
    Void,                                // Type pour les fonctions sans retour (procédures)
}

/// Clé pour les maps (uniquement String ou Integer)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MapKey {
    String(String),
    Integer(i64),
}

/// Métadonnées associées à un champ de template
#[derive(Debug, Clone, PartialEq)]
pub struct FieldMetadata {
    pub published: bool,
    pub historized: Option<crate::historian::types::Historization>,
}

impl FieldMetadata {
    pub fn new() -> Self {
        Self {
            published: false,
            historized: None,
        }
    }

    pub fn with_published(mut self) -> Self {
        self.published = true;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
    Null,
    Identifier(String),
    Add(Box<Expr>, Box<Expr>),
    Sub(Box<Expr>, Box<Expr>),
    Mul(Box<Expr>, Box<Expr>),
    Div(Box<Expr>, Box<Expr>),
    Less(Box<Expr>, Box<Expr>),
    Greater(Box<Expr>, Box<Expr>),
    LessEqual(Box<Expr>, Box<Expr>),
    GreaterEqual(Box<Expr>, Box<Expr>),
    Equal(Box<Expr>, Box<Expr>),
    NotEqual(Box<Expr>, Box<Expr>),
    And(Box<Expr>, Box<Expr>),
    Or(Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    NewTemplate(String, Vec<(String, Expr)>),
    FieldAccess(Box<Expr>, String),
    MethodCall(Box<Expr>, String, Vec<Expr>),
    FunctionCall(String, Vec<Expr>),
    Spawn(Box<Expr>),              // spawn function_call
    Join(Box<Expr>),               // join handle
    ListLiteral(Vec<Expr>),        // [elem1, elem2, ...]
    MapLiteral(Vec<(Expr, Expr)>), // {key1: val1, key2: val2, ...}
    Index(Box<Expr>, Box<Expr>),   // structure[index]
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateField {
    pub name: String,
    pub field_type: FieldType,
    pub default_value: Option<Expr>,
    pub metadata: FieldMetadata,
    pub byte_pos: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateAlarm {
    pub name: String,
    pub condition: Expr,
    pub properties: Vec<(String, Expr)>,
}

/// Métadonnées d'une version archivée, créée uniquement par une action explicite de commit
/// (jamais par un hot reload ordinaire) — voir docs/internals/versioning.md.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionMeta {
    pub version: u64,
    pub timestamp: String, // ISO 8601
    pub comment: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TemplateDef {
    pub name: String,
    pub parent: Option<String>,
    pub fields: Vec<TemplateField>,
    pub methods: Vec<FunctionDef>,
    pub alarms: Vec<TemplateAlarm>,
    pub locked: bool,
    pub byte_pos: usize,
    pub version: Option<VersionMeta>,
}

#[derive(Debug)]
pub struct TemplateInstance {
    pub template_name: String,
    pub fields: HashMap<String, Value>,
    pub builtin_data: Option<BuiltinData>, // Données natives pour templates builtins
}

impl Clone for TemplateInstance {
    fn clone(&self) -> Self {
        TemplateInstance {
            template_name: self.template_name.clone(),
            fields: self.fields.clone(),
            builtin_data: self.builtin_data.clone(),
        }
    }
}

/// Range iterable avec calcul à la demande (O(1) en mémoire)
#[derive(Debug, Clone)]
pub struct RangeIterator {
    pub start: i64,
    pub stop: i64,
    pub step: i64,
}

impl RangeIterator {
    pub fn new(start: i64, stop: i64, step: i64) -> Self {
        Self { start, stop, step }
    }

    /// Calcule le n-ième élément du range (O(1))
    pub fn get(&self, index: usize) -> Option<i64> {
        let current = self.start + (index as i64) * self.step;
        if self.step > 0 {
            if current < self.stop {
                Some(current)
            } else {
                None
            }
        } else {
            if current > self.stop {
                Some(current)
            } else {
                None
            }
        }
    }

    /// Retourne le nombre d'éléments dans le range (O(1))
    pub fn len(&self) -> usize {
        if self.step > 0 {
            if self.stop <= self.start {
                0
            } else {
                ((self.stop - self.start + self.step - 1) / self.step) as usize
            }
        } else {
            if self.stop >= self.start {
                0
            } else {
                ((self.start - self.stop - self.step - 1) / (-self.step)) as usize
            }
        }
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Integer(i64),
    Float(f64),
    String(String),
    Boolean(bool),
    Template(Arc<Mutex<TemplateInstance>>),
    SpawnHandle(usize),                      // ID unique pour le handle de thread
    List(Arc<Mutex<Vec<Value>>>),            // Liste de valeurs avec partage mutable thread-safe
    Map(Arc<Mutex<HashMap<MapKey, Value>>>), // Map avec clés string ou int et valeurs de tout type
    Range(RangeIterator),                    // Range itérable avec calcul à la demande
    Null,                                    // Valeur null pour les attributs non initialisés
    Void,                                    // Type de retour void pour les fonctions
}

#[derive(Debug, Clone, PartialEq)]
pub struct FunctionDef {
    pub name: String,
    pub params: Vec<(String, FieldType)>, // (nom, type) pour chaque paramètre
    pub return_type: FieldType,           // Type de retour (Void pour les procédures)
    pub body: Vec<Statement>,
    pub locked: bool,
    pub byte_pos: usize,
    pub version: Option<VersionMeta>, // None pour les méthodes de template (non versionnées individuellement)
}

#[derive(Debug, Clone, PartialEq)]
pub struct GlobalSection {
    pub name: String,
    pub instances: Vec<(String, String, Vec<(String, Expr)>)>, // (instance_name, template_name, field_inits)
    pub byte_pos: usize,
    pub version: Option<VersionMeta>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    Var(String, Expr, usize),                        // nom, expression, ligne
    Assign(String, Expr, usize),                     // nom, expression, ligne
    FieldAssign(Box<Expr>, String, Expr, usize),     // objet, champ, valeur, ligne
    Expr(Expr, usize),                               // expression, ligne
    If(Expr, Vec<Statement>, Vec<Statement>, usize), // condition, then, else, ligne
    While(Expr, Vec<Statement>, usize),              // condition, corps, ligne
    Foreach(String, Option<String>, Expr, Vec<Statement>, usize), // var_key, var_value_opt, collection, corps, ligne
    TemplateDef(TemplateDef),
    FunctionDef(FunctionDef),
    GlobalSection(GlobalSection),
    Return(Expr, usize), // expression, ligne
}

// Implémentations du trait HasBytePos

impl HasBytePos for TemplateDef {
    fn byte_pos(&self) -> usize {
        self.byte_pos
    }
}

impl HasBytePos for FunctionDef {
    fn byte_pos(&self) -> usize {
        self.byte_pos
    }
}

impl HasBytePos for GlobalSection {
    fn byte_pos(&self) -> usize {
        self.byte_pos
    }
}

impl HasBytePos for TemplateField {
    fn byte_pos(&self) -> usize {
        self.byte_pos
    }
}

impl HasBytePos for Statement {
    fn byte_pos(&self) -> usize {
        match self {
            Statement::Var(_, _, pos) => *pos,
            Statement::Assign(_, _, pos) => *pos,
            Statement::FieldAssign(_, _, _, pos) => *pos,
            Statement::Expr(_, pos) => *pos,
            Statement::If(_, _, _, pos) => *pos,
            Statement::While(_, _, pos) => *pos,
            Statement::Foreach(_, _, _, _, pos) => *pos,
            Statement::Return(_, pos) => *pos,
            Statement::TemplateDef(def) => def.byte_pos,
            Statement::FunctionDef(def) => def.byte_pos,
            Statement::GlobalSection(section) => section.byte_pos,
        }
    }
}
