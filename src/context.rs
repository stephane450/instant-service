use serde::Serialize;
#[derive(Serialize)]
pub struct ContextSnapshot {
    pub templates: Vec<TemplateInfo>,
    pub global_instances: Vec<GlobalInstanceInfo>,
    pub global_sections: Vec<GlobalSectionInfo>,
    pub functions: Vec<FunctionInfo>,
    pub errors: Vec<String>,
}

#[derive(Serialize)]
pub struct GlobalSectionInfo {
    pub name: String,
    pub instances: Vec<GlobalInstanceInfo>,
    pub version: Option<u64>,
    pub is_builtin: bool,
}

#[derive(Serialize)]
pub struct BindableVariable {
    pub path: String,
    pub field_type: String,
    pub instance: String,
    pub field: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub io_type: Option<crate::acquisition::IoType>,
}

#[derive(Serialize)]
pub struct VariableValue {
    pub path: String,
    pub value: serde_json::Value,
    pub field_type: String,
}

/// Propriété d'une instance pour la vue graphique d'une section globale (table + palette).
/// `kind` vaut "native" (valeur directement éditable) ou "reference" (pointe vers une autre
/// instance globale du template `target_template`, ex. StateScheduler.holidays -> Holidays).
#[derive(Serialize)]
pub struct InstanceProperty {
    pub name: String,
    pub kind: String,
    pub field_type: String,
    pub value: serde_json::Value,
    pub target_template: Option<String>,
    pub settable: bool,
}

#[derive(Serialize)]
pub struct TemplateInfo {
    pub name: String,
    pub is_builtin: bool,
    pub locked: bool,
    pub version: Option<u64>,
}

#[derive(Serialize)]
pub struct GlobalInstanceInfo {
    pub name: String,
    pub template: String,
    // Ajoutez ici d'autres champs utiles (ex: état, description...)
}

#[derive(Serialize)]
pub struct FunctionInfo {
    pub name: String,
    pub is_builtin: bool,
    pub locked: bool,
    pub version: Option<u64>,
}

// Métadonnées pour l'éditeur Monaco
#[derive(Serialize)]
pub struct EditorMetadata {
    pub builtins: Vec<BuiltinFunctionInfo>,
    pub templates: Vec<TemplateDetailInfo>,
}

#[derive(Serialize)]
pub struct BuiltinFunctionInfo {
    pub name: String,
    pub params: Vec<String>,
    pub return_type: String,
}

#[derive(Serialize)]
pub struct TemplateDetailInfo {
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alarms: Vec<String>,
    pub is_builtin: bool,
    pub fields: Vec<TemplateFieldInfo>,
    pub methods: Vec<MethodInfo>,
}

#[derive(Serialize)]
pub struct TemplateFieldInfo {
    pub name: String,
    pub field_type: String,
}

#[derive(Serialize)]
pub struct MethodInfo {
    pub name: String,
    pub params: Vec<String>,
    pub return_type: String,
}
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
use crate::ast::{
    FunctionDef, GlobalSection, MapKey, Statement, TemplateDef, TemplateInstance, Value,
};
use crate::runtime::builtins::BuiltinTypeRegistry;
use crate::runtime::native_functions::NativeFunction;
use crate::semantic::type_util::format_field_type;
use crate::statescheduler::statescheduler::StateScheduler;

use crate::ast::BuiltinData;
use crate::ast::FieldType;
use crate::error::CompilerError;
use std::collections::HashMap;
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use crate::lock::Mutex;
use std::thread::JoinHandle;

// Fonction helper pour convertir FieldType en string
fn field_type_to_string(ft: &FieldType) -> String {
    match ft {
        FieldType::Integer => "int".to_string(),
        FieldType::Float => "float".to_string(),
        FieldType::String => "string".to_string(),
        FieldType::Boolean => "bool".to_string(),
        FieldType::Void => "void".to_string(),
        FieldType::Range => "range".to_string(),
        FieldType::List(inner) => format!("list<{}>", field_type_to_string(inner)),
        FieldType::Map(k, v) => format!(
            "map<{}, {}>",
            field_type_to_string(k),
            field_type_to_string(v)
        ),
        FieldType::Template(name) => name.clone(),
    }
}

pub struct SpawnTask {
    pub handle: JoinHandle<Result<Value, CompilerError>>,
    #[allow(dead_code)]
    pub updated_instance: Option<Arc<Mutex<TemplateInstance>>>, // Instance partagée pour les méthodes
}

pub struct Context {
    pub vars: HashMap<String, Value>, // Variables globales et sections globales
    pub local_vars: HashMap<String, Value>, // Variables locales du scope courant
    pub var_scopes: Vec<HashMap<String, Value>>, // Stack de scopes locaux pour les appels de fonctions
    pub templates: HashMap<String, TemplateDef>,
    pub functions: HashMap<String, FunctionDef>,
    pub native_functions: Arc<HashMap<String, NativeFunction>>,
    pub builtin_methods: Arc<BuiltinTypeRegistry>, // Méthodes pour types builtins
    pub builtin_types: Arc<Vec<String>>, // Types builtins disponibles (synchronisé avec la factory)
    pub statescheduler_registry: Arc<Mutex<HashMap<String, Arc<Mutex<StateScheduler>>>>>, // Registre pour API REST
    pub global_sections: Arc<Mutex<HashMap<String, Arc<Mutex<TemplateInstance>>>>>, // Partagé entre threads
    pub global_section_names: HashMap<String, GlobalSection>,
    pub(crate) alarm_catalog: Arc<Mutex<crate::runtime::alarm::AlarmCatalog>>,
    pub(crate) alarm_registry: Arc<Mutex<crate::runtime::evaluator::AlarmRegistry>>,
    pub source_code: String,
    pub project_errors: Vec<String>,
    pub editor_drafts: HashMap<(String, String), String>,
    pub spawn_tasks: Arc<Mutex<HashMap<usize, SpawnTask>>>,
    pub next_task_id: Arc<Mutex<usize>>,
    pub current_byte_pos: usize, // Position courante pour le reporting d'erreur
    /// Échéance de l'exécution en cours, fixée par l'appel de fonction le plus
    /// externe : une exécution ne garde jamais le contexte indéfiniment.
    pub execution_deadline: Option<std::time::Instant>,
    /// Délai configuré pour une exécution IS sur le contexte partagé.
    pub execution_timeout: std::time::Duration,
    /// Vrai dans une tâche `spawn` : elle tourne sans durée maximale, car elle ne
    /// tient pas le verrou du contexte partagé.
    pub unbounded_execution: bool,
    pub intervals: Arc<Mutex<Vec<(String, u64)>>>, // Intervalles enregistrés (nom_fonction, intervalle_ms)
    pub websocket_observer: Option<crate::rest::websocket::observer::ContextObserver>, // Observer WebSocket pour changements de variables
    /// Compteur de génération : incrémenté à chaque hot reload de structure.
    /// Partagé avec la tâche OPC UA pour détecter les changements sans polling.
    pub reload_generation: Arc<AtomicU64>,
    /// Sink utilisé par print/println : stdout par défaut, redirigeable (ex: fichier pour les golden tests)
    pub output: Arc<Mutex<Box<dyn Write + Send>>>,
    /// Droits/profils du projet courant (chargés depuis project/security/rights_config.json
    /// par `startup::load_project_context`, vide par défaut sinon)
    pub rights_config: crate::rights::RightsConfig,
    /// Utilisateurs du projet courant (chargés depuis project/security/users.json
    /// par `startup::load_project_context`, vide par défaut sinon)
    pub users_config: crate::rights::users::UsersConfig,
}

impl Context {
    /// Retourne un snapshot sérialisable du contexte (templates, instances globales, fonctions)
    pub fn snapshot(&self) -> ContextSnapshot {
        // Templates (user + builtins non redéfinis)
        let mut templates: Vec<TemplateInfo> = self
            .templates
            .iter()
            .map(|(name, def)| TemplateInfo {
                name: name.clone(),
                is_builtin: name == crate::runtime::alarm::TYPE || crate::runtime::system_communications::is_managed_type(name),
                locked: def.locked,
                version: def.version.as_ref().map(|v| v.version),
            })
            .collect();

        // Ajoute les types builtins manquants
        let existing: std::collections::HashSet<_> = self.templates.keys().cloned().collect();
        for builtin in self.builtin_types.iter() {
            if !existing.contains(builtin) {
                templates.push(TemplateInfo {
                    name: builtin.clone(),
                    is_builtin: true,
                    locked: false,
                    version: None,
                });
            }
        }

        // Instances globales (liste plate pour compatibilité)
        let global_instances = self
            .global_sections
            .lock()
            .unwrap()
            .iter()
            .map(|(name, inst_arc)| {
                let inst = inst_arc.lock().unwrap();
                GlobalInstanceInfo {
                    name: name.clone(),
                    template: inst.template_name.clone(),
                }
            })
            .collect();

        // Sections globales (structure arborescente)
        let mut global_sections_list = Vec::new();
        for (section_name, global_section) in self.global_section_names.iter() {
            let mut section_instances = Vec::new();
            for (inst_name, _tpl_name, _) in &global_section.instances {
                // La clé dans global_sections est préfixée par le nom de la section
                let full_key = format!("{}.{}", section_name, inst_name);
                if let Some(inst_arc) = self.global_sections.lock().unwrap().get(&full_key) {
                    let inst = inst_arc.lock().unwrap();
                    section_instances.push(GlobalInstanceInfo {
                        name: inst_name.clone(),
                        template: inst.template_name.clone(),
                    });
                }
            }
            global_sections_list.push(GlobalSectionInfo {
                name: section_name.clone(),
                is_builtin: section_name == "system",
                instances: section_instances,
                version: global_section.version.as_ref().map(|v| v.version),
            });
        }

        // Fonctions globales
        let mut functions: Vec<FunctionInfo> = self
            .functions
            .iter()
            .map(|(name, def)| FunctionInfo {
                name: name.clone(),
                is_builtin: false,
                locked: def.locked,
                version: def.version.as_ref().map(|v| v.version),
            })
            .collect();
        // Fonctions natives (builtins)
        for (name, _) in self.native_functions.iter() {
            functions.push(FunctionInfo {
                name: name.clone(),
                is_builtin: true,
                locked: false,
                version: None,
            });
        }
        // Tri pour affichage cohérent (optionnel)
        functions.sort_by(|a, b| a.name.cmp(&b.name));

        ContextSnapshot {
            templates,
            global_instances,
            global_sections: global_sections_list,
            functions,
            errors: self.project_errors.clone(),
        }
    }

    /// Retourne les métadonnées détaillées pour l'éditeur (builtins + templates avec champs/méthodes)
    pub fn editor_metadata(&self) -> EditorMetadata {
        // Fonctions builtin
        let builtins: Vec<BuiltinFunctionInfo> = self
            .native_functions
            .iter()
            .map(|(name, nf)| BuiltinFunctionInfo {
                name: name.clone(),
                params: nf.params.iter().map(|t| field_type_to_string(t)).collect(),
                return_type: field_type_to_string(&nf.return_type),
            })
            .collect();

        // Templates avec leurs champs et méthodes
        let mut templates: Vec<TemplateDetailInfo> = Vec::new();

        // Templates définis par l'utilisateur
        for (name, tdef) in &self.templates {
            let fields: Vec<TemplateFieldInfo> = tdef
                .fields
                .iter()
                .map(|f| TemplateFieldInfo {
                    name: f.name.clone(),
                    field_type: field_type_to_string(&f.field_type),
                })
                .collect();

            let methods: Vec<MethodInfo> = tdef
                .methods
                .iter()
                .map(|m| MethodInfo {
                    name: m.name.clone(),
                    params: m
                        .params
                        .iter()
                        .map(|(_, t)| field_type_to_string(t))
                        .collect(),
                    return_type: field_type_to_string(&m.return_type),
                })
                .collect();

            templates.push(TemplateDetailInfo {
                name: name.clone(),
                parent: tdef.parent.clone(),
                alarms: tdef.alarms.iter().map(|alarm| alarm.name.clone()).collect(),
                is_builtin: name == crate::runtime::alarm::TYPE || crate::runtime::system_communications::is_managed_type(name),
                fields,
                methods,
            });
        }

        // Templates builtin (types primitifs + StateScheduler, Holidays, etc.)
        for builtin_name in self.builtin_types.iter() {
            if !self.templates.contains_key(builtin_name) {
                // Récupérer les méthodes builtin pour ce type
                let methods: Vec<MethodInfo> = self
                    .builtin_methods
                    .get_methods(builtin_name)
                    .iter()
                    .map(
                        |(method_name, method_def): &(
                            &String,
                            &crate::runtime::builtins::BuiltinMethod,
                        )| {
                            MethodInfo {
                                name: method_name.to_string(),
                                params: method_def
                                    .params
                                    .iter()
                                    .map(|t| field_type_to_string(t))
                                    .collect(),
                                return_type: field_type_to_string(&method_def.return_type),
                            }
                        },
                    )
                    .collect();

                templates.push(TemplateDetailInfo {
                    name: builtin_name.clone(),
                    parent: None,
                    alarms: vec![],
                    is_builtin: true,
                    fields: vec![], // Les types builtin n'ont pas de champs accessibles en code
                    methods,
                });
            }
        }

        EditorMetadata {
            builtins,
            templates,
        }
    }

    /// Retourne toutes les variables bindables (instances globales + leurs champs)
    pub fn bindable_variables(&self) -> Vec<BindableVariable> {
        let mut variables = Vec::new();
        let global_sections = self.global_sections.lock().unwrap();

        for (full_key, inst_arc) in global_sections.iter() {
            let inst = inst_arc.lock().unwrap();
            let template_name = &inst.template_name;

            // Extraire le nom de l'instance sans le préfixe de section
            // Les clés sont au format "section_name.instance_name"
            let instance_name = if let Some(pos) = full_key.rfind('.') {
                &full_key[pos + 1..] // Prendre tout après le dernier '.'
            } else {
                full_key // Si pas de '.', utiliser la clé complète (cas edge)
            };

            for &field in Self::published_native_fields(&inst) {
                variables.push(BindableVariable {
                    path: format!("{instance_name}.{field}"),
                    instance: instance_name.into(),
                    field: field.into(),
                    field_type: if field == "current_state" { "int" } else { "string" }.into(),
                    io_type: None,
                });
            }

            // Chercher le template pour obtenir ses champs
            if let Some(template_def) = self.templates.get(template_name) {
                // Parcourir récursivement les champs pour ne garder que les types natifs
                self.collect_bindable_fields(
                    &mut variables,
                    instance_name,
                    instance_name,
                    template_def,
                );
            }
        }

        drop(global_sections);
        for (instance, path, name, field_type, _) in self.alarm_properties(false) {
            variables.push(BindableVariable { path, instance, field: name.into(), field_type: field_type_to_string(&field_type), io_type: None });
        }

        // Supprimer les doublons et trier
        variables.sort_by(|a, b| a.path.cmp(&b.path));
        variables.dedup_by(|a, b| a.path == b.path);

        variables
    }

    /// Dérive les séries historisées des instances globales, y compris leurs objets imbriqués.
    pub(crate) fn historized_subscriptions(&self) -> Vec<crate::historian::types::SubscriptionConfig> {
        use crate::historian::types::SubscriptionConfig;

        fn collect(
            context: &Context,
            instance: &Arc<Mutex<TemplateInstance>>,
            path: &str,
            ancestors: &mut std::collections::HashSet<usize>,
            subscriptions: &mut Vec<SubscriptionConfig>,
        ) {
            let identity = Arc::as_ptr(instance) as usize;
            if !ancestors.insert(identity) {
                return;
            }

            let instance = instance.lock().unwrap().clone();
            if let Some(template) = context.templates.get(&instance.template_name) {
                for field in context.external_field_definitions(template) {
                    let field_path = format!("{path}.{}", field.name);
                    if let Some(history) = &field.metadata.historized {
                        subscriptions.push(SubscriptionConfig {
                            path: field_path,
                            mode: history.mode.clone(),
                            deadband: history.deadband.clone(),
                            enabled: true,
                        });
                    } else if let Some(Value::Template(child)) = instance.fields.get(&field.name) {
                        collect(context, child, &field_path, ancestors, subscriptions);
                    }
                }
            }
            ancestors.remove(&identity);
        }

        let globals = self.global_sections.lock().unwrap().clone();
        let mut subscriptions = Vec::new();
        for (key, instance) in globals {
            // Les noms d'instance sont uniques et les séries existantes utilisent déjà ce chemin court.
            let path = key.split_once('.').map_or(key.as_str(), |(_, name)| name);
            collect(self, &instance, path, &mut Default::default(), &mut subscriptions);
        }
        subscriptions
    }

    pub(crate) fn external_field_definitions<'a>(&'a self, template: &'a TemplateDef) -> Vec<&'a crate::ast::TemplateField> {
        let mut fields = Vec::new();
        let mut names = std::collections::HashSet::new();
        let mut current = Some(template);
        while let Some(definition) = current {
            fields.extend(definition.fields.iter().filter(|field| names.insert(field.name.as_str())));
            current = definition.parent.as_ref().and_then(|name| self.templates.get(name));
        }
        fields
    }

    /// Fonction récursive pour collecter les champs bindables de type natif
    fn collect_bindable_fields(
        &self,
        variables: &mut Vec<BindableVariable>,
        instance_name: &str,
        current_path: &str,
        template_def: &TemplateDef,
    ) {
        for field in self.external_field_definitions(template_def) {
            if !Self::is_published_field(&self.templates, &template_def.name, &field.name) {
                continue;
            }
            let field_path = format!("{}.{}", current_path, field.name);

            match &field.field_type {
                // Seuls les types primitifs sont directement bindables
                FieldType::Integer | FieldType::Float | FieldType::String | FieldType::Boolean => {
                    variables.push(BindableVariable {
                        path: field_path,
                        field_type: field_type_to_string(&field.field_type),
                        instance: instance_name.to_string(),
                        field: field.name.clone(),
                        io_type: [
                            crate::acquisition::IoType::Int,
                            crate::acquisition::IoType::Float,
                            crate::acquisition::IoType::String,
                            crate::acquisition::IoType::Bool,
                        ]
                        .into_iter()
                        .find(|io_type| field.name == "data" && io_type.template_name() == template_def.name),
                    });
                }
                // Listes et Maps : non bindables directement, on les ignore
                FieldType::List(_) | FieldType::Map(_, _) => {
                    // On ne peut pas binder directement une collection
                }
                // Range et Void : non bindables
                FieldType::Range | FieldType::Void => {
                    // Ces types ne sont pas bindables
                }
                // Template : on descend récursivement pour trouver les champs primitifs
                FieldType::Template(template_name) => {
                    if let Some(nested_template) = self.templates.get(template_name) {
                        self.collect_bindable_fields(
                            variables,
                            instance_name,
                            &field_path,
                            nested_template,
                        );
                    }
                }
            }
        }
    }

    /// Vérifie si un type est natif primitif (directement bindable)
    fn is_native_type(&self, field_type: &FieldType) -> bool {
        matches!(
            field_type,
            FieldType::Integer | FieldType::Float | FieldType::String | FieldType::Boolean
        )
    }

    /// Trouve l'Arc d'une instance globale par son nom court, ou par "section.nom", quelle que
    /// soit la section (utilisé par la vue graphique pour résoudre une propriété de référence).
    fn find_instance_arc_by_name(&self, name: &str) -> Option<Arc<Mutex<TemplateInstance>>> {
        let global_sections = self.global_sections.lock().unwrap();
        if let Some(arc) = global_sections.get(name) {
            return Some(arc.clone());
        }
        let suffix = format!(".{}", name);
        for (key, arc) in global_sections.iter() {
            if key.ends_with(&suffix) {
                return Some(arc.clone());
            }
        }
        None
    }

    /// Résout une instance par section+nom, comme `set_variable_value`.
    fn resolve_instance(
        &self,
        section: &str,
        name: &str,
    ) -> Result<Arc<Mutex<TemplateInstance>>, String> {
        let full_key = format!("{}.{}", section, name);
        self.find_instance_arc_by_name(&full_key)
            .or_else(|| self.find_instance_arc_by_name(name))
            .ok_or_else(|| format!("Instance '{}.{}' introuvable", section, name))
    }

    /// Nom d'affichage d'une instance référencée par une propriété de type Template(...) :
    /// via le nom porté par les données builtin (ex. `Holidays.name`), sinon par correspondance
    /// d'Arc avec les instances des sections globales (templates utilisateur).
    fn display_name_for_reference(&self, value: &Value) -> Option<String> {
        if let Value::Template(inst_arc) = value {
            {
                let inst = inst_arc.lock().unwrap();
                if let Some(BuiltinData::Holidays(h)) = &inst.builtin_data {
                    let h = h.lock().unwrap();
                    return if h.name.is_empty() {
                        None
                    } else {
                        Some(h.name.clone())
                    };
                }
            }
            let global_sections = self.global_sections.lock().unwrap();
            for (key, arc) in global_sections.iter() {
                if Arc::ptr_eq(arc, inst_arc) {
                    return Some(key.rsplit('.').next().unwrap_or(key).to_string());
                }
            }
        }
        None
    }

    /// Liste unifiée des propriétés (natives + références) d'une instance, pour la vue table
    /// d'une section globale. Couvre à la fois les templates utilisateur et les types builtin
    /// (ex. le champ `holidays` d'un `StateScheduler`, qui référence une instance `Holidays`).
    pub fn instance_properties(
        &self,
        section: &str,
        name: &str,
    ) -> Result<Vec<InstanceProperty>, String> {
        let inst_arc = self.resolve_instance(section, name)?;
        let template_name = inst_arc.lock().unwrap().template_name.clone();
        let mut props = Vec::new();

        if let Some(template_def) = self.templates.get(&template_name) {
            // Verrou local à cette branche : ne doit surtout pas rester posé pendant l'appel
            // aux getters builtin ci-dessous, qui reverrouillent eux-mêmes `inst_arc`
            // (crate::lock::Mutex n'est pas réentrant -> interblocage sinon).
            let inst = inst_arc.lock().unwrap();
            for field in &template_def.fields {
                let current = inst.fields.get(&field.name);
                match &field.field_type {
                    FieldType::Integer
                    | FieldType::Float
                    | FieldType::String
                    | FieldType::Boolean => {
                        props.push(InstanceProperty {
                            name: field.name.clone(),
                            kind: "native".to_string(),
                            field_type: field_type_to_string(&field.field_type),
                            value: current
                                .and_then(|v| self.value_to_json(v))
                                .unwrap_or(serde_json::Value::Null),
                            target_template: None,
                            settable: !crate::runtime::system_communications::is_managed_type(&template_name),
                        });
                    }
                    FieldType::Template(target) => {
                        let display = current.and_then(|v| self.display_name_for_reference(v));
                        props.push(InstanceProperty {
                            name: field.name.clone(),
                            kind: "reference".to_string(),
                            field_type: target.clone(),
                            value: display
                                .map(serde_json::Value::String)
                                .unwrap_or(serde_json::Value::Null),
                            target_template: Some(target.clone()),
                            settable: !crate::runtime::system_communications::is_managed_type(&template_name),
                        });
                    }
                    _ => {}
                }
            }
        } else if let Some(fields_map) = self.builtin_methods.fields.get(&template_name) {
            let self_value = Value::Template(inst_arc.clone());
            for (field_name, builtin_field) in fields_map.iter() {
                let current = (builtin_field.getter)(&self_value).ok();
                match &builtin_field.field_type {
                    FieldType::Integer
                    | FieldType::Float
                    | FieldType::String
                    | FieldType::Boolean => {
                        props.push(InstanceProperty {
                            name: field_name.clone(),
                            kind: "native".to_string(),
                            field_type: field_type_to_string(&builtin_field.field_type),
                            value: current
                                .as_ref()
                                .and_then(|v| self.value_to_json(v))
                                .unwrap_or(serde_json::Value::Null),
                            target_template: None,
                            settable: builtin_field.setter.is_some(),
                        });
                    }
                    FieldType::Template(target) => {
                        let display = current
                            .as_ref()
                            .and_then(|v| self.display_name_for_reference(v));
                        props.push(InstanceProperty {
                            name: field_name.clone(),
                            kind: "reference".to_string(),
                            field_type: target.clone(),
                            value: display
                                .map(serde_json::Value::String)
                                .unwrap_or(serde_json::Value::Null),
                            target_template: Some(target.clone()),
                            settable: builtin_field.setter.is_some(),
                        });
                    }
                    _ => {}
                }
            }
        }

        props.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(props)
    }

    /// Modifie une propriété d'instance pour la vue table d'une section globale. `value` est soit
    /// une valeur JSON native (kind "native"), soit le nom global d'une instance à référencer
    /// (kind "reference", ex. donner le nom d'une instance `Holidays` au champ `holidays` d'un
    /// `StateScheduler`). Régénère et retourne le code source de la section avec les
    /// changements demandés appliqués (ajout/suppression d'instances, champs), **sans rien
    /// appliquer au contexte en cours ni au disque** : la validation/l'application se fait
    /// ensuite exactement comme pour du code tapé dans Monaco, via le même bouton "Exécuter"
    /// (POST /api/run). `add_instances` : (nom, template) ; `remove_instances` : noms ;
    /// `changes` : (nom d'instance, nom de champ, nouvelle valeur JSON). Si `section` ne
    /// correspond à aucune section existante, part d'une section vide sous ce nom (création
    /// graphique d'une nouvelle section depuis la vue table).
    pub fn preview_section_with_changes(
        &self,
        section: &str,
        add_instances: &[(String, String)],
        remove_instances: &[String],
        changes: &[(String, String, serde_json::Value)],
    ) -> Result<String, String> {
        if section == "system" { return Err(crate::runtime::system_communications::READ_ONLY.into()); }
        let mut global_section = self
            .global_section_names
            .get(section)
            .cloned()
            .unwrap_or_else(|| GlobalSection {
                name: section.to_string(),
                instances: Vec::new(),
                byte_pos: 0,
                version: None,
            });

        if !remove_instances.is_empty() {
            global_section
                .instances
                .retain(|(name, _, _)| !remove_instances.iter().any(|r| r == name));
        }

        for (name, template) in add_instances {
            if global_section.instances.iter().any(|(n, _, _)| n == name) {
                return Err(format!(
                    "Une instance '{}' existe déjà dans cette section",
                    name
                ));
            }
            if !self.templates.contains_key(template)
                && !self.builtin_methods.is_builtin_type(template)
            {
                return Err(format!("Template '{}' introuvable", template));
            }
            global_section
                .instances
                .push((name.clone(), template.clone(), vec![]));
        }

        for (instance_name, field, value) in changes {
            let (_, template_name, field_inits) = global_section
                .instances
                .iter_mut()
                .find(|(n, _, _)| n == instance_name)
                .ok_or_else(|| {
                    format!(
                        "Instance '{}' non trouvée dans la section '{}'",
                        instance_name, section
                    )
                })?;
            let template_name = template_name.clone();

            let new_expr = self.build_field_expr(&template_name, field, value)?;
            if let Some(existing) = field_inits.iter_mut().find(|(n, _)| n == field) {
                existing.1 = new_expr;
            } else {
                field_inits.push((field.clone(), new_expr));
            }
        }

        use crate::visitors::runtime_visitor::RuntimeVisitor;
        use crate::visitors::visitor::StatementVisitor;
        let mut visitor = RuntimeVisitor::new();
        visitor.visit_global_section(&global_section);
        Ok(visitor.get_output().to_string())
    }

    /// Construit l'`Expr` à utiliser dans le field_init régénéré pour un champ donné, en
    /// fonction de son `FieldType` réel (template utilisateur ou type builtin) : une chaîne
    /// nom d'instance globale pour les références (`Expr::Identifier`), sinon un littéral natif.
    fn build_field_expr(
        &self,
        template_name: &str,
        field: &str,
        value: &serde_json::Value,
    ) -> Result<crate::ast::Expr, String> {
        use crate::ast::Expr;

        let field_type = if let Some(template_def) = self.templates.get(template_name) {
            template_def
                .fields
                .iter()
                .find(|f| f.name == field)
                .map(|f| f.field_type.clone())
                .ok_or_else(|| {
                    format!(
                        "Champ '{}' inconnu sur le template '{}'",
                        field, template_name
                    )
                })?
        } else if let Some(builtin_field) = self
            .builtin_methods
            .fields
            .get(template_name)
            .and_then(|m| m.get(field))
        {
            builtin_field.field_type.clone()
        } else {
            return Err(format!("Template '{}' introuvable", template_name));
        };

        match field_type {
            FieldType::Template(target_type) => {
                self.resolve_reference_target(&target_type, value)?; // valide existence + type
                let target_name = value.as_str().unwrap(); // déjà validé par resolve_reference_target
                Ok(Expr::Identifier(target_name.to_string()))
            }
            FieldType::Integer => value
                .as_i64()
                .map(Expr::Integer)
                .ok_or_else(|| "Valeur entière attendue".to_string()),
            FieldType::Float => value
                .as_f64()
                .map(Expr::Float)
                .ok_or_else(|| "Valeur décimale attendue".to_string()),
            FieldType::String => value
                .as_str()
                .map(|s| Expr::String(s.to_string()))
                .ok_or_else(|| "Valeur texte attendue".to_string()),
            FieldType::Boolean => value
                .as_bool()
                .map(Expr::Boolean)
                .ok_or_else(|| "Valeur booléenne attendue".to_string()),
            _ => Err(format!("Type de champ non pris en charge pour '{}'", field)),
        }
    }

    /// Résout la valeur JSON (nom d'instance globale) d'une propriété de référence vers l'Arc de
    /// l'instance ciblée, en vérifiant que son template correspond bien au type attendu.
    fn resolve_reference_target(
        &self,
        expected_template: &str,
        value: &serde_json::Value,
    ) -> Result<Arc<Mutex<TemplateInstance>>, String> {
        let target_name = value
            .as_str()
            .ok_or_else(|| "La valeur attendue est le nom d'une instance globale".to_string())?;
        let target_arc = self
            .find_instance_arc_by_name(target_name)
            .ok_or_else(|| format!("Instance '{}' introuvable", target_name))?;
        let target_template = target_arc.lock().unwrap().template_name.clone();
        if target_template != expected_template {
            return Err(format!(
                "'{}' est une instance de '{}', pas de '{}'",
                target_name, target_template, expected_template
            ));
        }
        Ok(target_arc)
    }

    /// Retourne les valeurs actuelles de toutes les variables bindables
    pub fn variable_values(&self) -> Vec<VariableValue> {
        let mut values = Vec::new();
        let global_sections = self.global_sections.lock().unwrap();

        for (instance_name, inst_arc) in global_sections.iter() {
            let inst = inst_arc.lock().unwrap();
            let template_name = &inst.template_name;

            for &field in Self::published_native_fields(&inst) {
                if let Some(value) = Self::published_native_value(&inst, field).and_then(|value| self.value_to_json(&value)) {
                    values.push(VariableValue {
                        path: format!("{instance_name}.{field}"),
                        field_type: if field == "current_state" { "int" } else { "string" }.into(),
                        value,
                    });
                }
            }

            // Chercher le template pour obtenir ses champs
            if let Some(template_def) = self.templates.get(template_name) {
                self.collect_variable_values(&mut values, if instance_name == "system.communications" { "communications" } else { instance_name }, &inst, template_def);
            }
        }

        drop(global_sections);
        for (_, path, _, field_type, value) in self.alarm_properties(true).into_iter().chain(self.alarm_properties(false)) {
            if let Some(value) = self.value_to_json(&value) {
                values.push(VariableValue { path, value, field_type: field_type_to_string(&field_type) });
            }
        }

        // Trier par path pour un affichage cohérent
        values.sort_by(|a, b| a.path.cmp(&b.path));
        values.dedup_by(|a, b| a.path == b.path);

        values
    }

    fn visit_global_templates(
        &self,
        qualified: bool,
        visit: &mut impl FnMut(&str, &str, &Arc<Mutex<TemplateInstance>>, &TemplateInstance),
    ) {
        fn walk(
            templates: &HashMap<String, TemplateDef>,
            instance: &Arc<Mutex<TemplateInstance>>,
            root: &str,
            path: &str,
            ancestors: &mut std::collections::HashSet<usize>,
            visit: &mut impl FnMut(&str, &str, &Arc<Mutex<TemplateInstance>>, &TemplateInstance),
        ) {
            let identity = Arc::as_ptr(instance) as usize;
            if !ancestors.insert(identity) {
                return;
            }
            let data = instance.lock().unwrap().clone();
            visit(root, path, instance, &data);
            for (name, value) in data.fields {
                if let Value::Template(child) = value {
                    if Context::is_published_field(templates, &data.template_name, &name) {
                        walk(templates, &child, root, &format!("{path}.{name}"), ancestors, visit);
                    }
                }
            }
            ancestors.remove(&identity);
        }
        let globals = self.global_sections.lock().unwrap().clone();
        for (key, instance) in globals {
            let root = key.rsplit('.').next().unwrap_or(&key);
            let path = if qualified { &key } else { root };
            walk(&self.templates, &instance, root, path, &mut Default::default(), visit);
        }
    }

    fn alarm_properties(&self, qualified: bool) -> Vec<(String, String, &'static str, FieldType, Value)> {
        let mut properties = Vec::new();
        self.visit_global_templates(qualified, &mut |root, path, _, data| {
            if data.template_name == crate::runtime::alarm::TYPE {
                for (name, field_type) in crate::runtime::alarm::PROPERTIES {
                    if let Some(value) = data.fields.get(*name) {
                        properties.push((root.into(), format!("{path}.{name}"), *name, field_type.clone(), value.clone()));
                    }
                }
            }
        });
        properties
    }

    pub(crate) fn alarm_variable_paths(&self, value: &Value) -> Vec<String> {
        let catalog = self.alarm_catalog.lock().unwrap();
        catalog.paths_for(value)
            // Les liaisons de variables existantes utilisent les chemins de templates séparés par des points.
            .filter(|path| path.len() >= 3 && path.iter().all(|part| {
                !part.starts_with(|c: char| c.is_ascii_digit()) && !part.contains(':')
            }))
            .flat_map(|path| [path.join("."), path[1..].join(".")])
            .collect()
    }

    /// Modifie la valeur d'une variable bindable par son chemin
    /// Retourne Ok(()) si succès, Err(String) si échec
    pub fn set_variable_value(
        &mut self,
        path: &str,
        json_value: serde_json::Value,
    ) -> Result<(), String> {
        self.validate_writable_path(path)?;
        // Parser le chemin (ex: "monitoring.temperature" ou "section.monitoring.temperature")
        let parts: Vec<&str> = path.split('.').collect();
        if parts.is_empty() {
            return Err("Chemin vide".to_string());
        }

        let global_sections = self.global_sections.lock().unwrap();

        // Essayer de trouver l'instance en parcourant toutes les clés
        // Les clés sont au format "section.instance" ou juste "instance"
        let mut found = false;
        let mut matching_key: Option<String> = None;
        let mut field_path_start = 1; // Par défaut, les champs commencent après parts[0]

        // D'abord essayer avec parts[0] comme nom d'instance complet
        if global_sections.contains_key(parts[0]) {
            matching_key = Some(parts[0].to_string());
            field_path_start = 1;
            found = true;
        }

        // Sinon, essayer avec "parts[0].parts[1]" comme clé complète
        if !found && parts.len() >= 2 {
            let potential_key = format!("{}.{}", parts[0], parts[1]);
            if global_sections.contains_key(&potential_key) {
                matching_key = Some(potential_key);
                field_path_start = 2;
                found = true;
            }
        }

        // Si toujours pas trouvé, chercher dans toutes les clés qui se terminent par ".parts[0]"
        if !found {
            for key in global_sections.keys() {
                if key.ends_with(&format!(".{}", parts[0])) || key == parts[0] {
                    matching_key = Some(key.clone());
                    field_path_start = 1;
                    found = true;
                    break;
                }
            }
        }

        if !found {
            return Err(format!("Instance '{}' non trouvée", parts[0]));
        }

        let key = matching_key.unwrap();
        let inst_arc = Arc::clone(global_sections.get(&key).unwrap());
        drop(global_sections);
        self.validate_external_fields(Value::Template(inst_arc.clone()), &parts[field_path_start..])?;

        // Convertir JSON en Value
        let value = self.json_to_value(&json_value)?;

        let fields = &parts[field_path_start..];
        let (field, parents) = fields.split_last().ok_or_else(|| "Chemin vide".to_string())?;
        let target = Self::set_nested_value(&inst_arc, fields, value)?;
        let prefix = std::iter::once(key.as_str()).chain(parents.iter().copied()).collect::<Vec<_>>().join(".");
        crate::runtime::evaluator::refresh_alarms_after_write(self, &target, field, Some(&prefix))
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    /// Checks an external path without restricting internal DSL field access.
    pub(crate) fn is_published_field(
        templates: &HashMap<String, TemplateDef>,
        template_name: &str,
        field_name: &str,
    ) -> bool {
        if matches!(template_name, "StateScheduler" | "Holidays" | "Alarm")
            || crate::runtime::system_communications::is_managed_type(template_name)
        {
            return true;
        }
        let mut template = templates.get(template_name);
        while let Some(definition) = template {
            if let Some(field) = definition.fields.iter().find(|field| field.name == field_name) {
                return field.metadata.published;
            }
            if definition.alarms.iter().any(|alarm| alarm.name == field_name) {
                return true;
            }
            template = definition.parent.as_ref().and_then(|name| templates.get(name));
        }
        false
    }

    pub fn validate_external_path(&self, path: &str) -> Result<(), String> {
        let path = self.instance_path(path).ok_or("Instance inconnue")?;
        let (root, fields) = path.split_once('.').ok_or("Attribut requis")?;
        let value = self.vars.get(root).cloned().ok_or("Instance inconnue")?;
        self.validate_external_fields(value, &fields.split('.').collect::<Vec<_>>())
    }

    fn validate_external_fields(&self, mut value: Value, fields: &[&str]) -> Result<(), String> {
        let error = || "Variable introuvable ou non publiee".to_string();
        let (field, parents) = fields.split_last().ok_or_else(error)?;
        for name in parents {
            let Value::Template(instance) = value else { return Err(error()); };
            let instance = instance.lock().unwrap();
            if !Self::is_published_field(&self.templates, &instance.template_name, name) {
                return Err(error());
            }
            value = instance.fields.get(*name).cloned().ok_or_else(error)?;
        }
        let Value::Template(instance) = value else { return Err(error()); };
        let instance = instance.lock().unwrap();
        if Self::is_published_field(&self.templates, &instance.template_name, field)
            && (instance.fields.get(*field).is_some_and(|value| !matches!(value, Value::Template(_)))
                || Self::published_native_fields(&instance).contains(field))
        {
            return Ok(());
        }
        Err(error())
    }

    pub(crate) fn published_native_fields(instance: &TemplateInstance) -> &'static [&'static str] {
        match &instance.builtin_data {
            Some(BuiltinData::StateScheduler(_)) => &["description", "current_state", "current_state_name"],
            Some(BuiltinData::Holidays(_)) => &["name"],
            None => &[],
        }
    }

    pub(crate) fn published_native_value(instance: &TemplateInstance, field: &str) -> Option<Value> {
        Self::try_published_native_value(instance, field).ok().flatten()
    }

    /// Variante qui distingue un verrou occupé (`Err`) d'un champ absent (`Ok(None)`).
    pub(crate) fn try_published_native_value(
        instance: &TemplateInstance,
        field: &str,
    ) -> Result<Option<Value>, crate::lock::Busy> {
        Ok(match &instance.builtin_data {
            Some(BuiltinData::StateScheduler(scheduler)) => {
                if !matches!(field, "description" | "current_state" | "current_state_name") {
                    return Ok(None);
                }
                let scheduler = crate::lock::try_lock(scheduler)?;
                match field {
                    "description" => Some(Value::String(scheduler.get_description().unwrap_or("").into())),
                    "current_state" => Some(Value::Integer(scheduler.get_current_state().unwrap_or(-1).into())),
                    _ => {
                        let state = scheduler.get_current_state().unwrap_or(-1);
                        Some(Value::String(scheduler.get_state_def(state)
                            .map(|definition| definition.name.clone()).unwrap_or_default()))
                    }
                }
            }
            Some(BuiltinData::Holidays(holidays)) if field == "name" => {
                Some(Value::String(crate::lock::try_lock(holidays)?.name.clone()))
            }
            _ => None,
        })
    }

    fn validate_writable_path(&self, path: &str) -> Result<(), String> {
        let path = self.instance_path(path).ok_or_else(|| "Instance inconnue".to_string())?;
        let mut parts = path.split('.');
        let mut current = parts.next().and_then(|name| self.vars.get(name)).cloned();
        loop {
            let Some(Value::Template(instance)) = current else { return Ok(()); };
            let instance = instance.lock().unwrap();
            if instance.template_name == crate::runtime::alarm::TYPE {
                return Err(crate::runtime::alarm::READ_ONLY.into());
            }
            if crate::runtime::system_communications::is_managed_type(&instance.template_name) {
                return Err(crate::runtime::system_communications::READ_ONLY.into());
            }
            let Some(field) = parts.next() else { return Ok(()); };
            if crate::runtime::builtin_measurements::is_metadata_field(&instance.template_name, field) {
                return Err("Les metadonnees IO sont en lecture seule".into());
            }
            current = instance.fields.get(field).cloned();
        }
    }

    /// Helper récursif pour affecter une valeur dans une structure imbriquée
    fn set_nested_value(
        instance: &Arc<Mutex<TemplateInstance>>,
        path: &[&str],
        value: Value,
    ) -> Result<Arc<Mutex<TemplateInstance>>, String> {
        let (field, remaining) = path.split_first().ok_or_else(|| "Chemin vide".to_string())?;
        let mut data = instance.lock().unwrap();
        if remaining.is_empty() {
            data.fields.insert((*field).to_string(), value);
            return Ok(Arc::clone(instance));
        }
        let child = match data.fields.get(*field) {
            Some(Value::Template(child)) => Arc::clone(child),
            Some(_) => return Err(format!("Le champ '{field}' n'est pas une instance de template")),
            None => return Err(format!("Champ '{field}' non trouvé")),
        };
        drop(data);
        Self::set_nested_value(&child, remaining, value)
    }

    /// Convertit serde_json::Value en ast::Value
    fn json_to_value(&self, json_value: &serde_json::Value) -> Result<crate::ast::Value, String> {
        match json_value {
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    Ok(crate::ast::Value::Integer(i))
                } else if let Some(f) = n.as_f64() {
                    Ok(crate::ast::Value::Float(f))
                } else {
                    Err("Nombre invalide".to_string())
                }
            }
            serde_json::Value::String(s) => Ok(crate::ast::Value::String(s.clone())),
            serde_json::Value::Bool(b) => Ok(crate::ast::Value::Boolean(*b)),
            serde_json::Value::Null => Err("Valeur null non supportée".to_string()),
            _ => Err("Type JSON non supporté (objet ou array)".to_string()),
        }
    }

    /// Fonction récursive pour collecter les valeurs des champs bindables
    fn collect_variable_values(
        &self,
        values: &mut Vec<VariableValue>,
        instance_name: &str,
        instance: &crate::ast::TemplateInstance,
        template_def: &TemplateDef,
    ) {
        for field in self.external_field_definitions(template_def) {
            if !Self::is_published_field(&self.templates, &template_def.name, &field.name) {
                continue;
            }
            if let Some(value) = instance.fields.get(&field.name) {
                let field_path = format!("{}.{}", instance_name, field.name);

                match &field.field_type {
                    // Seuls les types primitifs
                    FieldType::Integer
                    | FieldType::Float
                    | FieldType::String
                    | FieldType::Boolean => {
                        if let Some(json_value) = self.value_to_json(value) {
                            values.push(VariableValue {
                                path: field_path,
                                value: json_value,
                                field_type: field_type_to_string(&field.field_type),
                            });
                        }
                    }
                    // Template : descendre récursivement
                    FieldType::Template(nested_template_name) => {
                        if let crate::ast::Value::Template(nested_inst_arc) = value {
                            let nested_inst = nested_inst_arc.lock().unwrap();
                            if let Some(nested_template_def) =
                                self.templates.get(nested_template_name)
                            {
                                self.collect_variable_values_nested(
                                    values,
                                    instance_name,
                                    &field_path,
                                    &nested_inst,
                                    nested_template_def,
                                );
                            }
                        }
                    }
                    _ => {} // Ignorer les autres types
                }
            }
        }
    }

    /// Version pour les templates imbriqués
    fn collect_variable_values_nested(
        &self,
        values: &mut Vec<VariableValue>,
        root_instance_name: &str,
        current_path: &str,
        instance: &crate::ast::TemplateInstance,
        template_def: &TemplateDef,
    ) {
        for field in self.external_field_definitions(template_def) {
            if !Self::is_published_field(&self.templates, &template_def.name, &field.name) {
                continue;
            }
            if let Some(value) = instance.fields.get(&field.name) {
                let field_path = format!("{}.{}", current_path, field.name);

                match &field.field_type {
                    FieldType::Integer
                    | FieldType::Float
                    | FieldType::String
                    | FieldType::Boolean => {
                        if let Some(json_value) = self.value_to_json(value) {
                            values.push(VariableValue {
                                path: field_path,
                                value: json_value,
                                field_type: field_type_to_string(&field.field_type),
                            });
                        }
                    }
                    FieldType::Template(nested_template_name) => {
                        if let crate::ast::Value::Template(nested_inst_arc) = value {
                            let nested_inst = nested_inst_arc.lock().unwrap();
                            if let Some(nested_template_def) =
                                self.templates.get(nested_template_name)
                            {
                                self.collect_variable_values_nested(
                                    values,
                                    root_instance_name,
                                    &field_path,
                                    &nested_inst,
                                    nested_template_def,
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Convertit Value en serde_json::Value
    fn value_to_json(&self, value: &crate::ast::Value) -> Option<serde_json::Value> {
        match value {
            crate::ast::Value::Integer(i) => Some(serde_json::Value::Number((*i).into())),
            crate::ast::Value::Float(f) => {
                serde_json::Number::from_f64(*f).map(serde_json::Value::Number)
            }
            crate::ast::Value::String(s) => Some(serde_json::Value::String(s.clone())),
            crate::ast::Value::Boolean(b) => Some(serde_json::Value::Bool(*b)),
            _ => None,
        }
    }

    pub fn new() -> Self {
        Self::with_source(String::new())
    }

    pub fn with_source(source: String) -> Self {
        let builtin_methods = Arc::new(BuiltinTypeRegistry::new());
        let mut builtin_names = builtin_methods.list_types();
        builtin_names.extend(["SystemCommunications".into(), "Communication".into(), crate::runtime::alarm::TYPE.into()]);
        let builtin_types = Arc::new(builtin_names);
        let mut context = Self {
            vars: HashMap::new(),       // Globales + sections globales
            local_vars: HashMap::new(), // Variables locales
            var_scopes: Vec::new(),
            templates: crate::runtime::builtin_measurements::register_io_templates(),
            functions: HashMap::new(),
            native_functions: Arc::new(crate::runtime::native_functions::register_builtins()),
            builtin_methods: builtin_methods.clone(),
            builtin_types: builtin_types.clone(),
            statescheduler_registry: Arc::new(Mutex::new(HashMap::new())),
            global_sections: Arc::new(Mutex::new(HashMap::new())),
            alarm_catalog: Default::default(),
            alarm_registry: Default::default(),
            global_section_names: HashMap::new(),
            source_code: source,
            project_errors: Vec::new(),
            editor_drafts: HashMap::new(),
            spawn_tasks: Arc::new(Mutex::new(HashMap::new())),
            next_task_id: Arc::new(Mutex::new(0)),
            current_byte_pos: 0,
            execution_deadline: None,
            execution_timeout: std::time::Duration::from_secs(
                crate::rest::config::default_execution_timeout_secs().get().into(),
            ),
            unbounded_execution: false,
            intervals: Arc::new(Mutex::new(Vec::new())),
            websocket_observer: None,
            reload_generation: Arc::new(AtomicU64::new(0)),
            output: Arc::new(Mutex::new(Box::new(io::stdout()))),
            rights_config: crate::rights::RightsConfig::default(),
            users_config: crate::rights::users::UsersConfig::default(),
        };
        context.templates.insert(crate::runtime::alarm::TYPE.into(), crate::runtime::alarm::definition());
        crate::runtime::system_communications::install(&mut context);
        context
    }

    /// Définit l'observer WebSocket pour notifier les changements de variables
    pub fn set_websocket_observer(
        &mut self,
        observer: crate::rest::websocket::observer::ContextObserver,
    ) {
        self.websocket_observer = Some(observer);
    }

    /// Redirige la sortie de print/println vers un writer personnalisé (ex: fichier pour les golden tests)
    pub fn set_output(&mut self, writer: Box<dyn Write + Send>) {
        self.output = Arc::new(Mutex::new(writer));
    }

    /// Convertit une Value en serde_json::Value pour la sérialisation WebSocket
    pub(crate) fn published_value_to_json(
        templates: &HashMap<String, TemplateDef>,
        value: &crate::ast::Value,
        depth: usize,
    ) -> Result<serde_json::Value, String> {
        if depth > 64 {
            return Err("Collection trop profonde pour la sérialisation runtime".to_string());
        }

        use crate::ast::Value;
        Ok(match value {
            Value::Integer(value) => serde_json::json!(value),
            Value::Float(value) => serde_json::Number::from_f64(*value)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            Value::String(value) => serde_json::json!(value),
            Value::Boolean(value) => serde_json::json!(value),
            Value::Null | Value::Void => serde_json::Value::Null,
            Value::List(values) => {
                let values = values
                    .try_lock()
                    .map_err(|_| "Impossible de verrouiller la liste runtime".to_string())?
                    .clone();
                serde_json::Value::Array(
                    values
                        .iter()
                        .map(|value| Self::published_value_to_json(templates, value, depth + 1))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            Value::Map(values) => {
                let values = values
                    .try_lock()
                    .map_err(|_| "Impossible de verrouiller la map runtime".to_string())?
                    .clone();
                let mut object = serde_json::Map::new();
                for (key, value) in values {
                    let key = match key {
                        crate::ast::MapKey::String(key) => key,
                        crate::ast::MapKey::Integer(key) => key.to_string(),
                    };
                    object.insert(key, Self::published_value_to_json(templates, &value, depth + 1)?);
                }
                serde_json::Value::Object(object)
            }
            Value::Template(instance) => {
                let instance = instance.try_lock().map_err(|error| error.to_string())?;
                let fields = instance.fields.iter()
                    .filter(|(name, _)| Self::is_published_field(templates, &instance.template_name, name))
                    .map(|(name, value)| (name.clone(), value.clone()))
                    .collect::<Vec<_>>();
                drop(instance);
                let mut object = serde_json::Map::new();
                for (name, value) in fields {
                    object.insert(name, Self::published_value_to_json(templates, &value, depth + 1)?);
                }
                serde_json::Value::Object(object)
            }
            Value::SpawnHandle(id) => serde_json::json!({ "spawn_handle": id }),
            Value::Range(_) => serde_json::json!("<range>"),
        })
    }

    pub fn value_to_json_ws(&self, value: &Value) -> serde_json::Value {
        match value {
            Value::Integer(n) => serde_json::json!(n),
            Value::Float(f) => serde_json::json!(f),
            Value::String(s) => serde_json::json!(s),
            Value::Boolean(b) => serde_json::json!(b),
            Value::Null => serde_json::Value::Null,
            Value::Void => serde_json::json!("void"),
            Value::List(list) => {
                let list = list.lock().unwrap();
                serde_json::json!(list
                    .iter()
                    .map(|v| self.value_to_json_ws(v))
                    .collect::<Vec<_>>())
            }
            Value::Map(map) => {
                let map = map.lock().unwrap();
                let obj: serde_json::Map<String, serde_json::Value> = map
                    .iter()
                    .map(|(k, v)| {
                        let key_str = match k {
                            crate::ast::MapKey::String(s) => s.clone(),
                            crate::ast::MapKey::Integer(i) => i.to_string(),
                        };
                        (key_str, self.value_to_json_ws(v))
                    })
                    .collect();
                serde_json::Value::Object(obj)
            }
            Value::Template(instance) => {
                if let Ok(instance) = instance.try_lock() {
                    if instance.template_name == crate::runtime::alarm::TYPE {
                        return serde_json::Value::Object(instance.fields.iter()
                            .map(|(name, value)| (name.clone(), self.value_to_json_ws(value)))
                            .collect());
                    }
                }
                serde_json::json!("<template>")
            }
            Value::SpawnHandle(id) => serde_json::json!({"spawn_handle": id}),
            Value::Range(_) => serde_json::json!("<range>"),
        }
    }

    pub(crate) fn sync_alarm_catalog(&self) {
        let declared = self.global_section_names.iter()
            .flat_map(|(section, definition)| definition.instances.iter()
                .map(move |(name, _, _)| (section.as_str(), name.as_str())))
            .collect::<std::collections::HashSet<_>>();
        let mut catalog = self.alarm_catalog.lock().unwrap();
        let delta = catalog.sync(&self.global_sections.lock().unwrap(), |key| {
            key.split_once('.').is_some_and(|path| declared.contains(&path))
        });
        if let Some(event) = catalog.event(delta) {
            self.notify_alarm_catalog(&catalog, event);
        }
    }

    pub(crate) fn refresh_alarm_catalog(&self, value: &Value) {
        let mut catalog = self.alarm_catalog.lock().unwrap();
        let delta = catalog.refresh(&self.global_sections.lock().unwrap(), value);
        if let Some(event) = catalog.event(delta) {
            self.notify_alarm_catalog(&catalog, event);
        }
    }

    pub(crate) fn refresh_alarm_catalog_field(&self, target: &Arc<Mutex<TemplateInstance>>, field: &str) {
        let mut catalog = self.alarm_catalog.lock().unwrap();
        let delta = catalog.refresh_field(&self.global_sections.lock().unwrap(), target, field);
        if let Some(event) = catalog.event(delta) {
            self.notify_alarm_catalog(&catalog, event);
        }
    }

    pub(crate) fn notify_alarm_catalog(
        &self,
        catalog: &crate::runtime::alarm::AlarmCatalog,
        event: crate::runtime::alarm::CatalogEvent,
    ) {
        let Some(observer) = self.websocket_observer.clone() else { return };
        match catalog.writer() {
            Ok(Some(writer)) => writer.after_commit(move || observer.notify_alarms(event)),
            Ok(None) => observer.notify_alarms(event),
            Err(_) => {}
        }
    }

    /// Notifie l'observer WebSocket d'un changement de variable
    pub fn notify_var_change(&self, path: String, new_value: &Value, old_value: Option<&Value>) {
        if let Some(ref observer) = self.websocket_observer {
            let serialize = |value: &Value| match value {
                Value::List(_) | Value::Map(_) => Self::published_value_to_json(&self.templates, value, 0).ok(),
                _ => Some(self.value_to_json_ws(value)),
            };
            let Some(new_json) = serialize(new_value) else { return };
            let old_json = old_value.and_then(serialize);
            observer.notify_change(path, new_json, old_json);
        }
    }

    /// Notifie les mesures après libération des verrous du setter, jamais depuis l'évaluateur.
    pub(crate) fn notify_runtime_value_change(
        &self,
        path: String,
        new_value: &Value,
        old_value: Option<&Value>,
    ) {
        if let (Some(observer), Value::Template(instance)) = (&self.websocket_observer, new_value) {
            let instance = instance.lock().unwrap();
            if crate::runtime::builtin_measurements::is_io_template(&instance.template_name)
                || instance.template_name == crate::runtime::alarm::TYPE {
                let fields = instance.fields.clone();
                drop(instance);
                let old_fields = match old_value {
                    Some(Value::Template(old)) => Some(old.lock().unwrap().fields.clone()),
                    _ => None,
                };
                let to_json = |fields: &HashMap<String, Value>| {
                    let fields: serde_json::Map<String, serde_json::Value> = fields
                        .iter()
                        .map(|(name, value)| (name.clone(), self.value_to_json_ws(value)))
                        .collect();
                    serde_json::Value::Object(fields)
                };
                observer.notify_change(
                    path.clone(),
                    to_json(&fields),
                    old_fields.as_ref().map(to_json),
                );
                for (name, value) in fields {
                    self.notify_var_change(
                        format!("{}.{}", path, name),
                        &value,
                        old_fields.as_ref().and_then(|fields| fields.get(&name)),
                    );
                }
                return;
            }
        }
        self.notify_var_change(path, new_value, old_value);
    }

    /// Insère une variable globale et notifie l'observer
    pub fn insert_global_var(&mut self, name: String, value: Value) {
        let old_value = self.vars.get(&name).cloned();
        self.vars.insert(name.clone(), value.clone());
        self.notify_var_change(name, &value, old_value.as_ref());
    }

    /// Insère une variable globale SANS notification (pour initialisations internes)
    pub fn insert_global_var_silent(&mut self, name: String, value: Value) {
        self.vars.insert(name, value);
    }

    /// Insère une variable locale SANS notification (variables de scope, paramètres)
    pub fn insert_local_var(&mut self, name: String, value: Value) {
        self.local_vars.insert(name, value);
    }

    /// Résout le préfixe optionnel d'une section globale vers son instance.
    fn instance_path<'a>(&self, path: &'a str) -> Option<&'a str> {
        if let Some((root, rest)) = path.split_once('.') {
            if let Some(section) = self.global_section_names.get(root) {
                let instance_name = rest.split('.').next()?;
                return section
                    .instances
                    .iter()
                    .any(|(name, _, _)| name == instance_name)
                    .then_some(rest);
            }
        }
        Some(path)
    }

    /// Récupère une valeur par path (ex: "blinker.counter")
    pub fn get_value_by_path(&self, path: &str) -> Option<Value> {
        let path = self.instance_path(path)?;
        let parts: Vec<&str> = path.split('.').collect();
        if parts.is_empty() {
            return None;
        }

        // Récupérer la variable racine
        let root_value = self.vars.get(parts[0])?;

        // Si pas de champs, retourner directement
        if parts.len() == 1 {
            return Some(root_value.clone());
        }

        // Naviguer dans les champs
        let mut current = root_value.clone();
        for field_name in &parts[1..] {
            match current {
                Value::Template(arc) => {
                    let instance = arc.lock().unwrap();
                    current = instance.fields.get(*field_name).cloned()
                        .or_else(|| Self::published_native_value(&instance, field_name))?;
                }
                _ => return None,
            }
        }

        Some(current)
    }

    /// Retourne une collection dont tous les attributs du chemin sont publiés.
    pub fn get_published_collection_by_path(&self, path: &str) -> Option<Value> {
        self.validate_external_path(path).ok()?;
        let value = self.get_value_by_path(path)?;
        matches!(value, Value::List(_) | Value::Map(_)).then_some(value)
    }

    /// Liste les chemins de listes/maps annotées `published` sur les instances globales.
    pub fn published_collection_paths(&self) -> Vec<String> {
        let global_sections = self.global_sections.lock().unwrap();
        let mut paths = Vec::new();

        for (full_key, instance_arc) in global_sections.iter() {
            let instance = instance_arc.lock().unwrap();
            let instance_name = full_key.rsplit('.').next().unwrap_or(full_key);
            self.collect_published_collection_paths(
                &mut paths,
                instance_name,
                &instance.template_name,
                &mut std::collections::HashSet::new(),
            );
        }

        paths.sort();
        paths.dedup();
        paths
    }

    fn collect_published_collection_paths(
        &self,
        paths: &mut Vec<String>,
        current_path: &str,
        template_name: &str,
        active_templates: &mut std::collections::HashSet<String>,
    ) {
        if !active_templates.insert(template_name.to_string()) {
            return;
        }

        if let Some(template) = self.templates.get(template_name) {
            for field in self.external_field_definitions(template) {
                if !Self::is_published_field(&self.templates, template_name, &field.name) {
                    continue;
                }
                let field_path = format!("{}.{}", current_path, field.name);
                match &field.field_type {
                    FieldType::List(_) | FieldType::Map(_, _) => {
                        paths.push(field_path);
                    }
                    FieldType::Template(nested_name) => self.collect_published_collection_paths(
                        paths,
                        &field_path,
                        nested_name,
                        active_templates,
                    ),
                    _ => {}
                }
            }

        }

        active_templates.remove(template_name);
    }

    /// Récupère le type attendu d'un champ à partir d'un chemin (ex: "blinker.counter")
    fn get_field_type(&self, path: &str) -> Option<FieldType> {
        let parts: Vec<&str> = path.split('.').collect();
        if parts.is_empty() {
            return None;
        }

        // Récupérer l'instance racine
        let root_name = parts[0];
        let root_value = self.vars.get(root_name)?;

        let Value::Template(arc) = root_value else {
            return None;
        };

        let instance = arc.lock().unwrap();
        let mut current_template_name = instance.template_name.clone();

        // Si seulement le nom de la variable, retourner le type du template
        if parts.len() == 1 {
            return Some(FieldType::Template(current_template_name));
        }

        // Naviguer dans les champs pour trouver le type final
        for (i, field_name) in parts[1..].iter().enumerate() {
            let template_def = self.templates.get(&current_template_name)?;
            let field = template_def.fields.iter().find(|f| &f.name == field_name)?;

            // Si c'est le dernier champ, retourner son type
            if i == parts.len() - 2 {
                return Some(field.field_type.clone());
            }

            // Sinon, descendre dans le template imbriqué
            match &field.field_type {
                FieldType::Template(nested_template) => {
                    current_template_name = nested_template.clone();
                }
                _ => return None, // Le champ n'est pas un template, impossible de continuer
            }
        }

        None
    }

    /// Extrait le type d'une Value runtime
    fn value_to_field_type(&self, value: &Value) -> FieldType {
        match value {
            Value::Integer(_) => FieldType::Integer,
            Value::Float(_) => FieldType::Float,
            Value::String(_) => FieldType::String,
            Value::Boolean(_) => FieldType::Boolean,
            Value::Template(arc) => {
                let instance = arc.lock().unwrap();
                FieldType::Template(instance.template_name.clone())
            }
            Value::List(arc) => {
                let vec = arc.lock().unwrap();
                if let Some(first) = vec.first() {
                    FieldType::List(Box::new(self.value_to_field_type(first)))
                } else {
                    // Liste vide, on ne peut pas déduire le type
                    FieldType::List(Box::new(FieldType::Void))
                }
            }
            Value::Map(arc) => {
                let map = arc.lock().unwrap();
                if let Some((key, val)) = map.iter().next() {
                    let key_type = match key {
                        MapKey::String(_) => FieldType::String,
                        MapKey::Integer(_) => FieldType::Integer,
                    };
                    let val_type = self.value_to_field_type(val);
                    FieldType::Map(Box::new(key_type), Box::new(val_type))
                } else {
                    // Map vide, on ne peut pas déduire les types
                    FieldType::Map(Box::new(FieldType::Void), Box::new(FieldType::Void))
                }
            }
            Value::Range(_) => FieldType::Range,
            Value::Null | Value::Void | Value::SpawnHandle(_) => FieldType::Void,
        }
    }

    /// Vérifie si une Value est compatible avec un type attendu
    /// Utilise la même logique que l'analyse sémantique (types_compatible)
    fn check_value_type_compatible(&self, value: &Value, expected_type: &FieldType) -> bool {
        let actual_type = self.value_to_field_type(value);

        match (expected_type, &actual_type) {
            // Types identiques: toujours OK
            (a, b) if a == b => true,
            // int→float: OK (conversion implicite)
            (FieldType::Float, FieldType::Integer) => true,
            // Listes: vérifier que les types d'éléments sont compatibles
            (FieldType::List(expected_elem), FieldType::List(actual_elem)) => {
                self.check_field_types_compatible(actual_elem, expected_elem)
            }
            // Maps: vérifier que les types de clés et valeurs sont compatibles
            (FieldType::Map(exp_key, exp_val), FieldType::Map(act_key, act_val)) => {
                self.check_field_types_compatible(act_key, exp_key)
                    && self.check_field_types_compatible(act_val, exp_val)
            }
            // Templates: vérifier l'héritage (un enfant peut être assigné à un parent)
            (FieldType::Template(expected_tmpl), FieldType::Template(actual_tmpl)) => {
                self.is_template_compatible(actual_tmpl, expected_tmpl)
            }
            // Autres cas: incompatibles
            _ => false,
        }
    }

    /// Vérifie si deux FieldType sont compatibles (helper pour les types récursifs)
    fn check_field_types_compatible(&self, actual: &FieldType, expected: &FieldType) -> bool {
        match (expected, actual) {
            (a, b) if a == b => true,
            (FieldType::Float, FieldType::Integer) => true,
            (FieldType::List(exp_elem), FieldType::List(act_elem)) => {
                self.check_field_types_compatible(act_elem, exp_elem)
            }
            (FieldType::Map(exp_key, exp_val), FieldType::Map(act_key, act_val)) => {
                self.check_field_types_compatible(act_key, exp_key)
                    && self.check_field_types_compatible(act_val, exp_val)
            }
            (FieldType::Template(exp_tmpl), FieldType::Template(act_tmpl)) => {
                self.is_template_compatible(act_tmpl, exp_tmpl)
            }
            _ => false,
        }
    }

    /// Vérifie si un template est compatible avec un autre (héritage)
    fn is_template_compatible(&self, actual_template: &str, expected_template: &str) -> bool {
        if actual_template == expected_template {
            return true;
        }

        // Vérifier l'héritage: actual peut être un enfant de expected
        if let Some(template_def) = self.templates.get(actual_template) {
            if let Some(parent) = &template_def.parent {
                return self.is_template_compatible(parent, expected_template);
            }
        }

        false
    }

    /// Définit une valeur à un chemin donné (ex: "monitoring.temperature" ou "pump.enabled")
    pub fn set_value_by_path(
        &mut self,
        path: &str,
        value: serde_json::Value,
    ) -> Result<(), crate::error::CompilerError> {
        let converted_value = self
            .json_to_value(&value)
            .map_err(|e| crate::error::CompilerError::runtime(e, 0))?;
        self.set_runtime_value_by_path(path, converted_value)
    }

    /// Affecte une valeur runtime en conservant les contrôles de type et notifications.
    pub fn set_runtime_value_by_path(
        &mut self,
        path: &str,
        converted_value: Value,
    ) -> Result<(), crate::error::CompilerError> {
        self.validate_writable_path(path).map_err(|e| crate::error::CompilerError::runtime(e, 0))?;
        let original_path = path;
        let path = self.instance_path(path).ok_or_else(|| {
            crate::error::CompilerError::runtime(
                format!("Instance globale introuvable pour '{}'", path),
                0,
            )
        })?;
        let parts: Vec<&str> = path.split('.').collect();
        if parts.is_empty() {
            return Err(crate::error::CompilerError::runtime(
                "Chemin vide".to_string(),
                0,
            ));
        }

        // Vérifier le type avant d'affecter
        if let Some(expected_type) = self.get_field_type(path) {
            if !self.check_value_type_compatible(&converted_value, &expected_type) {
                let actual_type = self.value_to_field_type(&converted_value);
                return Err(crate::error::CompilerError::runtime(
                    format!(
                        "Erreur de type pour '{}': attendu {} mais reçu {}",
                        path,
                        format_field_type(&expected_type),
                        format_field_type(&actual_type)
                    ),
                    0,
                ));
            }
        }

        // Si c'est une simple variable (pas de champs)
        if parts.len() == 1 {
            let old_value = self.vars.get(parts[0]).cloned();
            self.vars
                .insert(parts[0].to_string(), converted_value.clone());
            if let Value::Template(instance) = &converted_value {
                let mut sections = self.global_sections.lock().unwrap();
                for section in self.global_section_names.values() {
                    if section
                        .instances
                        .iter()
                        .any(|(name, _, _)| name == parts[0])
                    {
                        sections.insert(
                            format!("{}.{}", section.name, parts[0]),
                            Arc::clone(instance),
                        );
                    }
                }
            }
            self.sync_alarm_catalog();
            self.notify_runtime_value_change(
                path.to_string(),
                &converted_value,
                old_value.as_ref(),
            );
            if original_path != path {
                self.notify_runtime_value_change(
                    original_path.to_string(),
                    &converted_value,
                    old_value.as_ref(),
                );
            }
            return Ok(());
        }

        // Sinon, naviguer dans les champs et modifier
        let root_name = parts[0];

        // Vérifier que la variable racine existe et est un template
        let is_template = match self.vars.get(root_name) {
            Some(Value::Template(_)) => true,
            Some(_) => {
                return Err(crate::error::CompilerError::runtime(
                    format!("La variable '{}' n'est pas un template", root_name),
                    0,
                ))
            }
            None => {
                return Err(crate::error::CompilerError::runtime(
                    format!("Variable racine '{}' non trouvée", root_name),
                    0,
                ))
            }
        };

        if !is_template {
            return Err(crate::error::CompilerError::runtime(
                format!("La variable '{}' n'est pas un template", root_name),
                0,
            ));
        }

        // Naviguer dans les champs pour vérifier que le chemin est valide
        let field_path = &parts[1..parts.len() - 1];
        let final_field = parts[parts.len() - 1];

        // Relâcher chaque verrou avant de traverser le template suivant.
        let mut current_instance = match self.vars.get(root_name) {
            Some(Value::Template(arc)) => Arc::clone(arc),
            _ => unreachable!("La variable racine a déjà été vérifiée"),
        };

        for field_name in field_path {
            let next_instance = {
                let instance = current_instance.lock().unwrap();
                match instance.fields.get(*field_name) {
                    Some(Value::Template(arc)) => Arc::clone(arc),
                    Some(_) => {
                        return Err(crate::error::CompilerError::runtime(
                            format!("Le champ '{}' n'est pas un template", field_name),
                            0,
                        ));
                    }
                    None => {
                        return Err(crate::error::CompilerError::runtime(
                            format!("Champ '{}' non trouvé", field_name),
                            0,
                        ));
                    }
                }
            };
            current_instance = next_instance;
        }

        let old_value_for_notify = {
            let mut instance = current_instance.lock().unwrap();
            instance
                .fields
                .insert(final_field.to_string(), converted_value.clone())
        };
        let owner_path = path.rsplit_once('.').map(|(owner, _)| owner);
        crate::runtime::evaluator::refresh_alarms_after_write(
            self, &current_instance, final_field, owner_path,
        )?;
        self.notify_runtime_value_change(
            path.to_string(),
            &converted_value,
            old_value_for_notify.as_ref(),
        );
        if original_path != path {
            self.notify_runtime_value_change(
                original_path.to_string(),
                &converted_value,
                old_value_for_notify.as_ref(),
            );
        }
        Ok(())
    }

    /// Crée un nouveau scope pour un appel de fonction (sauvegarde les variables locales uniquement)
    pub fn push_scope(&mut self) {
        self.var_scopes.push(self.local_vars.clone());
        self.local_vars.clear();
    }

    /// Restaure le scope précédent après un appel de fonction
    pub fn pop_scope(&mut self) {
        if let Some(previous_locals) = self.var_scopes.pop() {
            self.local_vars = previous_locals;
        }
    }

    /// Recherche une variable : d'abord locales, puis scopes parents, puis globales
    pub fn get_var(&self, name: &str) -> Option<&Value> {
        if name == "communications" { return self.vars.get(name); }
        // 1. Chercher dans les variables locales du scope courant
        if let Some(value) = self.local_vars.get(name) {
            return Some(value);
        }

        // 2. Chercher dans les scopes parents (du plus récent au plus ancien)
        for scope in self.var_scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Some(value);
            }
        }

        // 3. Chercher dans les variables globales (incluant sections globales)
        self.vars.get(name)
    }

    /// Définit une variable dans le scope local courant
    pub fn set_var(&mut self, name: String, value: Value) {
        self.local_vars.insert(name, value);
    }

    /// Met à jour une variable existante (cherche dans locals puis globals)
    #[allow(dead_code)]
    pub fn update_var(&mut self, name: String, value: Value) -> Result<(), String> {
        // 1. Chercher dans local_vars
        if self.local_vars.contains_key(&name) {
            let old_value = self.local_vars.get(&name).cloned();
            self.local_vars.insert(name.clone(), value.clone());
            self.notify_var_change(name, &value, old_value.as_ref());
            return Ok(());
        }

        // 2. Chercher dans les scopes parents
        for scope in self.var_scopes.iter_mut().rev() {
            if scope.contains_key(&name) {
                let old_value = scope.get(&name).cloned();
                scope.insert(name.clone(), value.clone());
                self.notify_var_change(name, &value, old_value.as_ref());
                return Ok(());
            }
        }

        // 3. Mettre à jour dans vars (globales)
        if self.vars.contains_key(&name) {
            let old_value = self.vars.get(&name).cloned();
            self.vars.insert(name.clone(), value.clone());
            self.notify_var_change(name, &value, old_value.as_ref());
            return Ok(());
        }

        // L'analyse sémantique garantit que toute variable assignée existe
        unreachable!("Variable '{}' non trouvée pour mise à jour - l'analyse sémantique aurait dû détecter cette erreur", name)
    }

    /// Appelle une fonction globale définie dans le langage depuis Rust
    pub fn call_function(
        &mut self,
        function_name: &str,
        args: Vec<Value>,
    ) -> Result<Value, CompilerError> {
        use crate::ast::Expr;
        use crate::runtime::evaluator::eval_expr;

        // Convertir les arguments en expressions
        let arg_exprs: Vec<Expr> = args
            .into_iter()
            .map(|val| {
                match val {
                    Value::Integer(n) => Expr::Integer(n),
                    Value::Float(f) => Expr::Float(f),
                    Value::String(s) => Expr::String(s),
                    _ => Expr::Integer(0), // Fallback pour les types non supportés
                }
            })
            .collect();

        // Créer l'expression d'appel de fonction
        let call_expr = Expr::FunctionCall(function_name.to_string(), arg_exprs);

        // Évaluer l'appel
        eval_expr(&call_expr, self)
    }

    /// Exécute une fonction par son nom (utilisé notamment pour exécuter "main")
    pub fn run_function(&mut self, function_name: &str) -> Result<Value, CompilerError> {
        use crate::ast::Expr;
        use crate::runtime::evaluator::eval_expr;

        if !self.functions.contains_key(function_name) {
            return Err(CompilerError::runtime(
                format!("Fonction '{}' non trouvée", function_name),
                0,
            ));
        }

        let call_expr = Expr::FunctionCall(function_name.to_string(), vec![]);

        // Propager explicitement l'erreur retournée par eval_expr
        eval_expr(&call_expr, self)
    }

    /// Redéfinit ou crée une fonction à la volée
    /// Permet de modifier le code d'une fonction pendant l'exécution
    pub fn redefine_function(&mut self, name: String, function_def: FunctionDef) {
        // Ne pas écraser si la fonction existante est verrouillée
        if let Some(existing) = self.functions.get(&name) {
            if existing.locked {
                return;
            }
        }
        self.functions.insert(name, function_def);
    }

    /// Redéfinit ou crée un template à la volée
    /// Permet de modifier la définition d'un template pendant l'exécution
    /// Redéfinit ou crée un template à la volée
    /// Retourne une erreur si le nom correspond à un type builtin
    pub fn redefine_template(
        &mut self,
        name: String,
        template_def: TemplateDef,
    ) -> Result<(), String> {
        if self.builtin_types.contains(&name)
            || crate::runtime::builtin_measurements::is_io_template(&name)
        {
            return Err(format!(
                "Redéfinition interdite du type builtin '{}'.",
                name
            ));
        }
        self.templates.insert(name, template_def);
        Ok(())
    }
    /// Redéfinit une instance d'une section globale à la volée
    /// Permet de modifier une section globale existante ou d'en créer une nouvelle
    /// Synchronise également le registre des StateScheduler
    pub fn redefine_global_section(
        &mut self,
        name: String,
        global_section: GlobalSection,
        instance_name: &str,
        instance: TemplateInstance,
    ) {
        if name == "system" || crate::runtime::system_communications::is_reserved_name(instance_name) { return; }
        // Récupérer l'ancienne définition pour comparer les instances
        let old_instances = if let Some(old_section) = self.global_section_names.get(&name) {
            old_section
                .instances
                .iter()
                .map(|(inst_name, template_name, _)| (inst_name.clone(), template_name.clone()))
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        // Récupérer les nouvelles instances
        let new_instances = global_section
            .instances
            .iter()
            .map(|(inst_name, template_name, _)| (inst_name.clone(), template_name.clone()))
            .collect::<Vec<_>>();

        // Synchroniser le registre des StateScheduler
        {
            let mut registry = self.statescheduler_registry.lock().unwrap();

            // Supprimer les anciens StateScheduler qui ne sont plus dans la nouvelle définition
            for (old_inst_name, old_template_name) in &old_instances {
                if old_template_name == "StateScheduler" {
                    // Vérifier si cette instance existe toujours dans la nouvelle définition
                    let still_exists = new_instances
                        .iter()
                        .any(|(new_inst_name, _)| new_inst_name == old_inst_name);

                    if !still_exists {
                        registry.remove(old_inst_name);
                    }
                }
            }

            // Ajouter les nouveaux StateScheduler
            for (new_inst_name, new_template_name) in &new_instances {
                if new_template_name == "StateScheduler" {
                    // Vérifier si c'est une nouvelle instance
                    let is_new = !old_instances
                        .iter()
                        .any(|(old_inst_name, _)| old_inst_name == new_inst_name);

                    if is_new {
                        // Chercher le StateScheduler dans l'instance
                        if let Some(Value::Template(inst_arc)) = self.vars.get(new_inst_name) {
                            let inst = inst_arc.lock().unwrap();
                            if let Some(BuiltinData::StateScheduler(scheduler_arc)) =
                                &inst.builtin_data
                            {
                                registry.insert(new_inst_name.clone(), scheduler_arc.clone());
                            }
                        }
                    }
                }
            }
        }

        // Mettre à jour les métadonnées de la section globale
        self.global_section_names
            .insert(name.clone(), global_section);

        // Signaler le hot reload aux observateurs (OPC UA, etc.)
        self.reload_generation.fetch_add(1, Ordering::Release);

        // Mettre à jour l'instance partagée (clé "section.instance", cf. initialize_global_sections)
        let key = format!("{}.{}", name, instance_name);
        let mut sections = self.global_sections.lock().unwrap();
        sections.insert(key, Arc::new(Mutex::new(instance)));
        drop(sections);
        self.sync_alarm_catalog();
    }

    /// Supprime entièrement une section globale : ses instances, ses métadonnées et son
    /// fichier `project/global/<nom>.is`. Le contrôle des références est fait ici, au niveau
    /// métier, afin qu'aucun appelant (REST ou interne) ne puisse contourner cette protection.
    pub fn delete_global_section(&mut self, name: &str) -> Result<(), String> {
        if name == "system" { return Err(crate::runtime::system_communications::READ_ONLY.into()); }
        let existing = self
            .global_section_names
            .get(name)
            .ok_or_else(|| format!("Section globale '{}' non trouvée", name))?;

        let reference_index = crate::xref::ReferenceIndex::rebuild(self);
        let referenced_instances: Vec<String> = existing
            .instances
            .iter()
            .filter_map(|(instance_name, _, _)| {
                let symbol = crate::xref::SymbolId::GlobalInstance {
                    section: name.to_string(),
                    name: instance_name.clone(),
                };
                let referrers = reference_index.referrers_of(&symbol);
                (!referrers.is_empty())
                    .then(|| format!("{} ({} référence(s))", instance_name, referrers.len()))
            })
            .collect();

        if !referenced_instances.is_empty() {
            return Err(format!(
                "Suppression refusée : la section globale '{}' contient des instances encore référencées : {}. Supprimez ou corrigez ces références avant de réessayer.",
                name,
                referenced_instances.join(", ")
            ));
        }

        let existing = self.global_section_names.remove(name).unwrap();

        {
            let mut sections = self.global_sections.lock().unwrap();
            for (instance_name, _, _) in &existing.instances {
                sections.remove(&format!("{}.{}", name, instance_name));
                self.vars.remove(instance_name);
            }
        }

        {
            let mut registry = self.statescheduler_registry.lock().unwrap();
            for (instance_name, template_name, _) in &existing.instances {
                if template_name == "StateScheduler" {
                    registry.remove(instance_name);
                }
            }
        }

        self.reload_generation.fetch_add(1, Ordering::Release);

        self.sync_alarm_catalog();
        let global_dir = crate::startup::global_dir();
        let section_filepath = format!("{}/{}.is", global_dir, name);
        if std::path::Path::new(&section_filepath).exists() {
            std::fs::remove_file(&section_filepath)
                .map_err(|e| format!("Impossible de supprimer '{}': {}", section_filepath, e))?;
        }

        Ok(())
    }

    pub(crate) fn delete_template(&mut self, name: &str) -> Result<(), String> {
        self.delete_template_from(name, std::path::Path::new(&crate::startup::templates_dir()))
    }

    fn delete_template_from(&mut self, name: &str, directory: &std::path::Path) -> Result<(), String> {
        let template = self
            .templates
            .get(name)
            .ok_or_else(|| format!("Template '{}' introuvable.", name))?;
        if template.locked || crate::runtime::system_communications::is_managed_type(name) {
            return Err(format!("Template '{}' verrouillé.", name));
        }
        let impact = crate::xref::compute_impact(self, &[], Some("template"), Some(name));
        let referrers: std::collections::BTreeSet<_> = impact
            .iter()
            .flat_map(|entry| &entry.referrers)
            .map(|reference| crate::xref::describe_symbol(&reference.from))
            .collect();
        if !referrers.is_empty() {
            return Err(format!(
                "Impossible de supprimer le template '{}' : il est utilisé par {}.",
                name,
                referrers.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }

        let path = directory.join(format!("{name}.is"));
        let source = std::fs::read_to_string(&path).map_err(|error| {
            format!("Impossible de lire le fichier du template '{}': {}", path.display(), error)
        })?;
        let statements = crate::validation::parse_code(&source)?;
        if !matches!(&statements[..], [Statement::TemplateDef(def)] if def.name == name && !def.locked) {
            return Err(format!(
                "Le fichier '{}' doit contenir uniquement le template à supprimer.",
                path.display()
            ));
        }
        std::fs::remove_file(&path)
            .map_err(|error| format!("Impossible de supprimer '{}': {}", path.display(), error))?;
        self.templates.remove(name);
        self.editor_drafts.remove(&("template".to_owned(), name.to_owned()));
        self.reload_generation.fetch_add(1, Ordering::Release);
        self.sync_alarm_catalog();
        Ok(())
    }

    /// Vérifie l'existence d'éléments (fonctions, templates, sections globales)
    /// Utilisé pour prévisualiser les redéfinitions avant application
    pub fn check_existence(&self, names: &ExistenceQuery) -> ExistenceResult {
        ExistenceResult {
            functions: names
                .functions
                .iter()
                .map(|name| (name.clone(), self.functions.contains_key(name)))
                .collect(),
            templates: names
                .templates
                .iter()
                .map(|name| (name.clone(), self.templates.contains_key(name)))
                .collect(),
            global_sections: names
                .global_sections
                .iter()
                .map(|name| (name.clone(), self.global_section_names.contains_key(name)))
                .collect(),
        }
    }

    /// Sauvegarde le contexte complet :
    /// - Sauvegarde chaque section globale dans `project/global/<nom>.is`
    /// - Sauvegarde chaque template non-locked dans `project/templates/<nom>.is`
    /// - Sauvegarde chaque fonction non-locked dans `project/functions/<nom>.is`
    /// - Vide/nettoie le fichier `filepath` (project/context.is) ou écrit le reliquat éventuel
    /// IMPORTANT : Ne sauvegarde PAS les templates/fonctions locked (bibliothèques)
    pub fn save_to_file(&self, filepath: &str) -> Result<(), String> {
        use crate::visitors::runtime_visitor::RuntimeVisitor;
        use crate::visitors::visitor::StatementVisitor;
        use std::fs;
        use std::path::Path;

        // 1. Sauvegarde des sections globales séparées dans project/global/<nom>.is
        let global_dir = crate::startup::global_dir();
        fs::create_dir_all(&global_dir).map_err(|e| {
            format!(
                "Impossible de créer le dossier global '{}': {}",
                global_dir, e
            )
        })?;

        for (section_name, global_section) in &self.global_section_names {
            if section_name == "system" { continue; }
            let mut section_visitor = RuntimeVisitor::new();
            section_visitor.visit_global_section(global_section);
            let section_code = section_visitor.get_output().to_string();
            let section_filepath = format!("{}/{}.is", global_dir, section_name);
            fs::write(&section_filepath, section_code).map_err(|e| {
                format!(
                    "Impossible d'écrire la section globale '{}': {}",
                    section_filepath, e
                )
            })?;
        }

        // 2. Sauvegarde des templates séparés dans project/templates/<nom>.is (non-locked)
        let templates_dir = crate::startup::templates_dir();
        fs::create_dir_all(&templates_dir).map_err(|e| {
            format!(
                "Impossible de créer le dossier templates '{}': {}",
                templates_dir, e
            )
        })?;

        for (template_name, template_def) in &self.templates {
            if crate::runtime::system_communications::is_managed_type(template_name) { continue; }
            if !template_def.locked {
                let mut template_visitor = RuntimeVisitor::new();
                template_visitor.visit_template_def(template_def);
                let template_code = template_visitor.get_output().to_string();
                let template_filepath = format!("{}/{}.is", templates_dir, template_name);
                fs::write(&template_filepath, template_code).map_err(|e| {
                    format!(
                        "Impossible d'écrire le template '{}': {}",
                        template_filepath, e
                    )
                })?;
            }
        }

        // 3. Sauvegarde des fonctions séparées dans project/functions/<nom>.is (non-locked)
        let functions_dir = crate::startup::functions_dir();
        fs::create_dir_all(&functions_dir).map_err(|e| {
            format!(
                "Impossible de créer le dossier functions '{}': {}",
                functions_dir, e
            )
        })?;

        for (func_name, function_def) in &self.functions {
            if !function_def.locked {
                let mut func_visitor = RuntimeVisitor::new();
                func_visitor.visit_function_def(function_def);
                let func_code = func_visitor.get_output().to_string();
                let func_filepath = format!("{}/{}.is", functions_dir, func_name);
                fs::write(&func_filepath, func_code).map_err(|e| {
                    format!("Impossible d'écrire la fonction '{}': {}", func_filepath, e)
                })?;
            }
        }

        // 4. Mettre à jour le fichier principal (ex: context.is) qui devient vide
        if let Some(parent) = Path::new(filepath).parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Impossible de créer le dossier: {}", e))?;
        }

        fs::write(filepath, "")
            .map_err(|e| format!("Impossible d'écrire le fichier '{}': {}", filepath, e))
    }
}

/// Requête pour vérifier l'existence d'éléments dans le contexte
#[derive(Debug, Default)]
pub struct ExistenceQuery {
    pub functions: Vec<String>,
    pub templates: Vec<String>,
    pub global_sections: Vec<String>,
}

/// Résultat de la vérification d'existence
/// Pour chaque élément: (nom, existe_déjà)
#[derive(Debug)]
pub struct ExistenceResult {
    pub functions: Vec<(String, bool)>, // (nom, existe déjà)
    pub templates: Vec<(String, bool)>,
    pub global_sections: Vec<(String, bool)>,
}

#[cfg(test)]
mod nested_write_tests {
    use super::*;

    #[test]
    fn template_deletion_blocks_inheritance_and_removes_standalone_file() {
        let mut context = Context::new();
        for statement in crate::validation::parse_code("template Parent {} template Child extends Parent {}").unwrap() {
            if let Statement::TemplateDef(definition) = statement {
                context.templates.insert(definition.name.clone(), definition);
            }
        }
        let references = crate::xref::find_references(&context, &crate::xref::SymbolId::Template("Parent".into()));
        assert!(references.iter().any(|reference| reference.from == crate::xref::SymbolId::Template("Child".into())));

        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let directory = std::env::temp_dir().join(format!("instant-service-delete-template-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&directory).unwrap();
        let parent = directory.join("Parent.is");
        let child = directory.join("Child.is");
        std::fs::write(&parent, "template Parent {}").unwrap();
        std::fs::write(&child, "template Child extends Parent {}").unwrap();
        let error = context.delete_template_from("Parent", &directory).unwrap_err();
        assert!(error.contains("template 'Child'"));
        assert!(parent.is_file());
        context.delete_template_from("Child", &directory).unwrap();
        context.delete_template_from("Parent", &directory).unwrap();
        assert!(!child.exists() && !parent.exists());
        assert!(!context.templates.contains_key("Parent") && !context.templates.contains_key("Child"));
        std::fs::remove_dir(directory).unwrap();
    }

    fn template(fields: HashMap<String, Value>) -> Value {
        Value::Template(Arc::new(Mutex::new(TemplateInstance {
            template_name: "NestedWriteTest".to_string(),
            fields,
            builtin_data: None,
        })))
    }

    #[test]
    fn writes_deep_fields_and_rejects_invalid_intermediate_fields() {
        let leaf = template(HashMap::from([("value".to_string(), Value::Integer(1))]));
        let middle = template(HashMap::from([("leaf".to_string(), leaf.clone())]));
        let root = template(HashMap::from([("middle".to_string(), middle)]));
        let mut ctx = Context::new();
        ctx.vars.insert("root".to_string(), root);

        ctx.set_runtime_value_by_path("root.middle.leaf.value", Value::Integer(42))
            .unwrap();
        let Value::Template(leaf) = leaf else {
            unreachable!();
        };
        assert!(matches!(
            leaf.lock().unwrap().fields.get("value"),
            Some(Value::Integer(42))
        ));
        assert!(ctx
            .set_runtime_value_by_path("root.middle.missing.value", Value::Integer(2))
            .is_err());
        assert!(ctx
            .set_runtime_value_by_path("root.middle.leaf.value.child", Value::Integer(2))
            .is_err());
        assert!(matches!(
            leaf.lock().unwrap().fields.get("value"),
            Some(Value::Integer(42))
        ));
    }
}

#[cfg(test)]
mod delete_global_section_tests {
    use super::*;
    use crate::ast::Expr;

    #[test]
    fn refuses_to_delete_a_section_with_referenced_instances_without_mutating_context() {
        let mut ctx = Context::new();
        ctx.global_section_names.insert(
            "equipment".to_string(),
            GlobalSection {
                name: "equipment".to_string(),
                instances: vec![("pump".to_string(), "Pump".to_string(), vec![])],
                byte_pos: 0,
                version: None,
            },
        );
        ctx.global_section_names.insert(
            "controls".to_string(),
            GlobalSection {
                name: "controls".to_string(),
                instances: vec![(
                    "controller".to_string(),
                    "Controller".to_string(),
                    vec![("pump_ref".to_string(), Expr::Identifier("pump".to_string()))],
                )],
                byte_pos: 0,
                version: None,
            },
        );

        let error = ctx
            .delete_global_section("equipment")
            .expect_err("a section containing a referenced instance must not be deleted");

        assert!(error.contains("Suppression refusée"));
        assert!(error.contains("pump (1 référence(s))"));
        assert!(ctx.global_section_names.contains_key("equipment"));
        assert!(ctx.global_section_names.contains_key("controls"));
    }
}
