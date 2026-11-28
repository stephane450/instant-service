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
//! Projection des connexions d’acquisition et maintien des références runtime.

use super::schema::{field, COMMUNICATION_TYPE, ROOT_TYPE};
use crate::acquisition::{model::ConnectionConfig, runtime::RuntimeReporter};
use crate::ast::{FieldType, TemplateInstance, Value};
use crate::context::Context;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Conserve les identifiants valides dans le langage et encode les autres en hexadécimal.
/// Le préfixe réservé évite les collisions ; la clé reste stable lors d’un renommage.
pub fn path_key(id: &str) -> String {
    let tokens: Vec<_> = crate::lexer::Lexer::new(id).collect();
    if !id.starts_with("_connection_") && tokens.len() == 1 {
        if let Ok((start, crate::lexer::Token::Identifier(_), end)) = &tokens[0] {
            if *start == 0 && *end == id.len() {
                return id.into();
            }
        }
    }
    format!(
        "_connection_{}",
        id.as_bytes()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    )
}

/// Ajoute une connexion ou actualise ses paramètres et son suivi d’état.
/// Réutilise l’instance existante pour conserver les références utilisateur,
/// puis notifie les liaisons et les observateurs de structure.
pub fn upsert(ctx: &mut Context, config: &ConnectionConfig, reporter: &RuntimeReporter) {
    let key = path_key(&config.id);
    let Value::Template(root) = ctx.vars.get("communications").unwrap() else {
        unreachable!()
    };
    let mut root = root.lock().unwrap();
    let instance = match root.fields.get(&key) {
        Some(Value::Template(instance)) => instance.clone(),
        _ => Arc::new(Mutex::new(TemplateInstance {
            template_name: COMMUNICATION_TYPE.into(),
            fields: HashMap::new(),
            builtin_data: None,
        })),
    };
    let old_fields = instance.lock().unwrap().fields.clone();
    {
        let mut instance = instance.lock().unwrap();
        instance
            .fields
            .insert("connection_id".into(), Value::String(config.id.clone()));
        instance
            .fields
            .insert("name".into(), Value::String(config.name.clone()));
        instance
            .fields
            .insert("protocol".into(), Value::String(config.protocol.clone()));
        instance
            .fields
            .insert("enabled".into(), Value::Boolean(config.enabled));
    }
    root.fields
        .insert(key.clone(), Value::Template(instance.clone()));
    drop(root);
    let definition = ctx.templates.get_mut(ROOT_TYPE).unwrap();
    if !definition.fields.iter().any(|f| f.name == key) {
        definition
            .fields
            .push(field(&key, FieldType::Template(COMMUNICATION_TYPE.into())));
        definition.fields.sort_by(|a, b| a.name.cmp(&b.name));
    }
    let new_fields = instance.lock().unwrap().fields.clone();
    for name in ["connection_id", "name", "protocol", "enabled"] {
        ctx.notify_var_change(
            format!("communications.{key}.{name}"),
            &new_fields[name],
            old_fields.get(name),
        );
    }
    ctx.reload_generation
        .fetch_add(1, std::sync::atomic::Ordering::Release);
    reporter.attach_projection(
        instance,
        format!("communications.{key}"),
        ctx.websocket_observer.clone(),
    );
}

/// Retire la connexion de l’instance et de son schéma de complétion.
/// Le gestionnaire doit d’abord arrêter et détacher son suivi d’état.
pub fn remove(ctx: &mut Context, id: &str) {
    let key = path_key(id);
    if let Some(Value::Template(root)) = ctx.vars.get("communications") {
        root.lock().unwrap().fields.remove(&key);
    }
    if let Some(definition) = ctx.templates.get_mut(ROOT_TYPE) {
        definition.fields.retain(|f| f.name != key);
    }
    ctx.reload_generation
        .fetch_add(1, std::sync::atomic::Ordering::Release);
}

/// Conserve les instances partagées avec les pilotes lors du remplacement du contexte.
/// Les états continuent ainsi d’être actualisés après un rechargement.
pub fn preserve(source: &Context, target: &mut Context) {
    for name in [ROOT_TYPE, COMMUNICATION_TYPE] {
        target
            .templates
            .insert(name.into(), source.templates[name].clone());
    }
    target.vars.insert(
        "communications".into(),
        source.vars["communications"].clone(),
    );
    let root = source.global_sections.lock().unwrap()["system.communications"].clone();
    target
        .global_sections
        .lock()
        .unwrap()
        .insert("system.communications".into(), root);
}

/// Charge le schéma des connexions avant la validation des scripts du projet.
/// Conserve les instances déjà suivies par les pilotes ; les nouvelles restent
/// arrêtées jusqu’au démarrage de l’acquisition.
pub fn load_configured(ctx: &mut Context) {
    use crate::acquisition::config::{AcquisitionConnections, AcquisitionMappings};
    let Ok(connections) = AcquisitionConnections::load(&AcquisitionConnections::path()) else {
        return;
    };
    let mappings = AcquisitionMappings::load_project(&connections).unwrap_or_default().mappings;
    for config in connections.connections {
        if ctx.templates[ROOT_TYPE]
            .fields
            .iter()
            .any(|f| f.name == path_key(&config.id))
        {
            continue;
        }
        let mappings: Vec<_> = mappings
            .iter()
            .filter(|m| m.connection_id == config.id)
            .cloned()
            .collect();
        let reporter = RuntimeReporter::for_connection(&config.id, &mappings, false);
        upsert(ctx, &config, &reporter);
    }
}
