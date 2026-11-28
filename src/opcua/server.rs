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
//! Serveur OPC UA
//!
//! Architecture getter/setter :
//! - Chaque variable OPC UA possède un **getter** (lu à la demande par les clients)
//!   et un **setter** (appelé quand un client écrit).
//! - Les getter/setter accèdent directement à `global_sections` (Arc<Mutex<...>>),
//!   qui est DISTINCT du Mutex principal de `Context`.
//! - Les getter/setter ne prennent pas le Mutex principal (`Context`).
//!   Le contrôle des droits, délégué au module `authentication`, le prend
//!   brièvement avant une écriture pour consulter les comptes et profils.
//! - La détection de hot reload (changement de `reload_generation`) prend aussi
//!   un verrou bref sur `Context` pour récupérer le nouvel Arc `global_sections`.

use super::authentication;
use super::server_config::OpcuaServerConfig;
use crate::ast::TemplateInstance;
use crate::context::Context;
use opcua::server::prelude::*;
use opcua::sync::RwLock as OpcuaRwLock;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------
// État interne de la tâche de réconciliation
// ---------------------------------------------------------------------------

/// État conservé par la tâche Tokio entre deux cycles de réconciliation.
struct TaskState {
    /// NodeIds créés par InstantService (à supprimer lors d'un hot reload).
    node_ids: Vec<NodeId>,
    /// Dernière génération observée (pour détecter les hot reloads).
    last_generation: u64,
    /// Arc vers le compteur de génération du Context courant.
    generation_arc: Arc<std::sync::atomic::AtomicU64>,
    /// Arc vers la map des sections du Context courant.
    global_sections: Arc<Mutex<std::collections::HashMap<String, Arc<Mutex<TemplateInstance>>>>>,
}

// ---------------------------------------------------------------------------
// Point d'entrée public
// ---------------------------------------------------------------------------

/// Démarre le serveur OPC UA.
pub async fn start_opcua_server(
    config: OpcuaServerConfig,
    context: Arc<Mutex<Context>>,
) -> Result<(), Box<dyn std::error::Error>> {
    if !config.enabled {
        println!("Serveur OPC UA désactivé");
        return Ok(());
    }

    println!("Démarrage du serveur OPC UA");
    println!("  Endpoint: {}", config.endpoint);
    println!("  Namespace: {}", config.namespace_uri);
    println!(
        "  Sécurité: {} / {}",
        config.security.mode, config.security.policy
    );

    // Parser l'endpoint pour extraire host et port
    let endpoint_parts: Vec<&str> = config.endpoint.split("://").collect();
    let addr_parts: Vec<&str> = if endpoint_parts.len() > 1 {
        endpoint_parts[1].split(':').collect()
    } else {
        config.endpoint.split(':').collect()
    };

    let bind_host = addr_parts.first().unwrap_or(&"0.0.0.0").to_string();
    let port: u16 = addr_parts
        .get(1)
        .and_then(|p| p.parse().ok())
        .unwrap_or(4840);

    let endpoint_host = if bind_host == "0.0.0.0" {
        "127.0.0.1"
    } else {
        &bind_host
    };
    let endpoint_url = format!("opc.tcp://{}:{}", endpoint_host, port);
    println!("  Bind sur: {}:{}", bind_host, port);
    println!("  Endpoint URL: {}", endpoint_url);

    let pki_path = crate::config_paths::adapt_relative_path_str("pki");
    let user_token_ids = authentication::user_token_ids(&config.security)?;
    let endpoint = build_endpoint_for_security(
        &config.security.mode,
        &config.security.policy,
        "/",
        &user_token_ids,
    );

    let mut server_builder = ServerBuilder::new()
        .application_name(&config.server_name)
        .application_uri("urn:InstantService")
        .host_and_port(&bind_host, port)
        .discovery_urls(vec![endpoint_url.clone()])
        .create_sample_keypair(true)
        .pki_dir(&pki_path)
        .discovery_server_url(None)
        .endpoints(vec![("default", endpoint)]);

    server_builder = authentication::configure_builder(server_builder, &config.security);

    if let Some(certificate_path) = &config.security.certificate_path {
        server_builder = server_builder.certificate_path(certificate_path.clone());
    }
    if let Some(private_key_path) = &config.security.private_key_path {
        server_builder = server_builder.private_key_path(private_key_path.clone());
    }

    let server = server_builder
        .server()
        .ok_or("Impossible de créer le serveur OPC UA")?;

    authentication::configure_authentication(&server, &context, config.security.anonymous_write);
    let address_space = server.address_space();

    let ns_index = {
        let mut as_lock = address_space.write();
        as_lock
            .register_namespace(&config.namespace_uri)
            .map_err(|e| format!("Erreur d'enregistrement du namespace: {:?}", e))?
    };
    println!("  Namespace enregistré avec l'index: {}", ns_index);

    let endpoint_display = endpoint_url.clone();

    // Lancer le serveur OPC UA dans un thread OS dédié.
    // NE PAS utiliser spawn_blocking : opcua::Server::run() crée son propre runtime Tokio.
    let server_handle = std::thread::spawn(move || server.run());

    tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;

    if server_handle.is_finished() {
        return Err("Le serveur OPC UA s'est arrêté immédiatement".into());
    }

    // Tâche Tokio : construction initiale des nœuds avec getter/setter + réconciliation hot reload
    if config.expose_all_variables {
        let ctx_arc = context.clone();
        let as_arc = address_space.clone();
        tokio::spawn(async move {
            let mut state = initial_build(&as_arc, ns_index, &ctx_arc);
            println!(
                "[OPC UA] {} nœud(s) créé(s) avec getter/setter",
                state.node_ids.len()
            );
            loop {
                tokio::time::sleep(tokio::time::Duration::from_millis(500)).await;
                reconcile_structure(&as_arc, ns_index, &ctx_arc, &mut state);
            }
        });
    }

    println!("[OK] Serveur OPC UA démarré: {}", endpoint_display);
    Ok(())
}

/// Construit l'endpoint OPC UA correspondant au mode/policy de sécurité configurés.
/// Retombe sur un endpoint sans sécurité ("None") si la combinaison n'est pas reconnue.
fn build_endpoint_for_security(
    mode: &str,
    policy: &str,
    path: &str,
    user_token_ids: &[String],
) -> ServerEndpoint {
    match (mode, policy) {
        ("Sign", "Basic128Rsa15") => ServerEndpoint::new_basic128rsa15_sign(path, user_token_ids),
        ("SignAndEncrypt", "Basic128Rsa15") => {
            ServerEndpoint::new_basic128rsa15_sign_encrypt(path, user_token_ids)
        }
        ("Sign", "Basic256") => ServerEndpoint::new_basic256_sign(path, user_token_ids),
        ("SignAndEncrypt", "Basic256") => {
            ServerEndpoint::new_basic256_sign_encrypt(path, user_token_ids)
        }
        ("Sign", "Basic256Sha256") => ServerEndpoint::new_basic256sha256_sign(path, user_token_ids),
        ("SignAndEncrypt", "Basic256Sha256") => {
            ServerEndpoint::new_basic256sha256_sign_encrypt(path, user_token_ids)
        }
        _ => ServerEndpoint::new_none(path, user_token_ids),
    }
}

// ---------------------------------------------------------------------------
// Construction initiale
// ---------------------------------------------------------------------------

fn initial_build(
    address_space: &Arc<OpcuaRwLock<AddressSpace>>,
    ns: u16,
    context: &Arc<Mutex<Context>>,
) -> TaskState {
    let (global_sections, generation_arc, templates) = {
        let ctx = context.lock().unwrap();
        (ctx.global_sections.clone(), ctx.reload_generation.clone(), ctx.templates.clone())
    };
    let generation = generation_arc.load(Ordering::Acquire);
    build_with_callbacks(
        address_space,
        ns,
        &global_sections,
        generation,
        generation_arc,
        &templates,
    )
}

// ---------------------------------------------------------------------------
// Réconciliation hot reload (détection via génération atomique)
// ---------------------------------------------------------------------------

/// Vérifie si le contexte a été rechargé.
/// Si oui, supprime les anciens nœuds et reconstruit avec de nouveaux getter/setter.
///
/// Le verrou `Context` n'est acquis que brièvement lorsqu'un changement est détecté.
/// En chemin nominal (pas de changement), aucun verrou n'est pris.
fn reconcile_structure(
    address_space: &Arc<OpcuaRwLock<AddressSpace>>,
    ns: u16,
    context: &Arc<Mutex<Context>>,
    state: &mut TaskState,
) {
    // Chemin rapide : lecture atomique, aucun verrou
    let current_gen = state.generation_arc.load(Ordering::Acquire);
    if current_gen == state.last_generation {
        return;
    }

    println!(
        "[OPC UA] Hot reload (gen {} → {}), reconstruction...",
        state.last_generation, current_gen
    );

    // Acquérir brièvement le verrou Context pour le nouvel Arc global_sections
    let (new_sections, new_gen_arc, templates) = match context.try_lock() {
        Ok(ctx) => (ctx.global_sections.clone(), ctx.reload_generation.clone(), ctx.templates.clone()),
        Err(_) => return, // Contexte occupé, réessai au prochain cycle
    };
    // Verrou Context libéré ici

    let new_gen = new_gen_arc.load(Ordering::Acquire);

    // Supprimer les anciens nœuds (aucun verrou tenu)
    {
        let mut as_lock = address_space.write();
        for node_id in state.node_ids.drain(..) {
            as_lock.delete(&node_id, true);
        }
    }

    *state = build_with_callbacks(address_space, ns, &new_sections, new_gen, new_gen_arc, &templates);
    println!(
        "[OPC UA] Reconstruction terminée ({} nœuds)",
        state.node_ids.len()
    );
}

// ---------------------------------------------------------------------------
// Création des nœuds avec getter/setter
// ---------------------------------------------------------------------------

/// Crée dans l'address space tous les dossiers et variables pour les sections
/// globales IS, en attachant un getter et un setter à chaque variable.
///
/// # Ordre des verrous — absence de deadlock
///
/// Phase 1 (collecte) : `global_sections.lock()` → itère → **libéré** avant Phase 2.
/// Phase 2 (écriture) : `address_space.write()` — aucun verrou sections tenu.
///
/// Le getter utilise `try_lock()` sur `global_sections` : si le verrou est pris
/// (ex. évaluateur en cours), il retourne `Ok(None)` sans bloquer.
fn build_with_callbacks(
    address_space: &Arc<OpcuaRwLock<AddressSpace>>,
    ns: u16,
    global_sections: &Arc<Mutex<std::collections::HashMap<String, Arc<Mutex<TemplateInstance>>>>>,
    generation: u64,
    generation_arc: Arc<std::sync::atomic::AtomicU64>,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
) -> TaskState {
    // ---- Phase 1 : collecter les descripteurs de champs (verrou sections bref) ----

    struct FieldDesc {
        section_name: String,
        inst_name: String,
        full_key: String, // "section.instance"
        field_name: String,
        initial_value: Variant,
        data_type: NodeId,
        read_only: bool,
    }

    fn collect_fields(
        instance: &TemplateInstance,
        prefix: &str,
        fields: &mut Vec<(String, Variant, NodeId, bool)>,
        templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
        read_only: bool,
        depth: usize,
    ) {
        if depth > 32 {
            return;
        }
        let read_only = read_only
            || crate::runtime::system_communications::is_managed_type(&instance.template_name)
            || instance.template_name == crate::runtime::alarm::TYPE;
        for (name, value) in &instance.fields {
            if !Context::is_published_field(templates, &instance.template_name, name) {
                continue;
            }
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}.{name}")
            };
            if let crate::ast::Value::Template(nested) = value {
                if let Ok(nested) = nested.try_lock() {
                    collect_fields(&nested, &path, fields, templates, read_only, depth + 1);
                }
            } else {
                match value {
                    crate::ast::Value::Integer(_) | crate::ast::Value::Float(_)
                    | crate::ast::Value::Boolean(_) | crate::ast::Value::String(_) => {
                        let metadata = crate::runtime::builtin_measurements::is_metadata_field(&instance.template_name, name);
                        let variant = published_scalar_variant(instance, name, value);
                        let data_type = if matches!(variant, Variant::Int64(_)) {
                            opcua::types::DataTypeId::Int64.into()
                        } else {
                            get_data_type_id(value)
                        };
                        fields.push((path, variant, data_type, read_only || metadata));
                    }
                    crate::ast::Value::List(_) | crate::ast::Value::Map(_) => {
                        let value = published_collection_variant(templates, value)
                            .unwrap_or(Variant::Empty);
                        fields.push((path, value, opcua::types::DataTypeId::String.into(), true));
                    }
                    _ => {}
                }
            }
        }
    }

    let field_descs: Vec<FieldDesc> = {
        let sections_map = global_sections.lock().unwrap();
        let mut descs = Vec::new();
        for (full_key, inst_arc) in sections_map.iter() {
            let parts: Vec<&str> = full_key.splitn(2, '.').collect();
            if parts.len() != 2 {
                continue;
            }
            let (sec, inst) = (parts[0].to_string(), parts[1].to_string());
            if let Ok(inst_lock) = inst_arc.try_lock() {
                let mut fields = Vec::new();
                collect_fields(&inst_lock, "", &mut fields, templates, false, 0);
                for (field_name, initial_value, data_type, read_only) in fields {
                    descs.push(FieldDesc {
                        section_name: sec.clone(),
                        inst_name: inst.clone(),
                        full_key: full_key.clone(),
                        field_name,
                        initial_value,
                        data_type,
                        read_only,
                    });
                }
                for &name in Context::published_native_fields(&inst_lock) {
                    let value = Context::published_native_value(&inst_lock, name).unwrap_or_else(|| {
                        if name == "current_state" {
                            crate::ast::Value::Integer(-1)
                        } else {
                            crate::ast::Value::String(String::new())
                        }
                    });
                    descs.push(FieldDesc {
                        section_name: sec.clone(),
                        inst_name: inst.clone(),
                        full_key: full_key.clone(),
                        read_only: true,
                        field_name: name.into(),
                        initial_value: value_to_variant(&value),
                        data_type: get_data_type_id(&value),
                    });
                }
            }
        }
        descs
    }; // verrou global_sections libéré ici

    // ---- Phase 2 : écrire dans l'address space (aucun verrou sections) ----

    let mut as_lock = address_space.write();
    let objects_folder_id = as_lock.objects_folder().node_id().clone();

    let mut node_ids: Vec<NodeId> = Vec::new();
    let mut created_sections: HashSet<String> = HashSet::new();
    let mut created_instances: HashSet<String> = HashSet::new();

    let templates = Arc::new(templates.clone());
    for field in field_descs {
        // Dossier section
        let section_node_id = NodeId::new(ns, format!("Section_{}", field.section_name));
        if created_sections.insert(field.section_name.clone()) {
            as_lock.add_folder_with_id(
                &section_node_id,
                &field.section_name,
                &field.section_name,
                &objects_folder_id,
            );
            node_ids.push(section_node_id.clone());
        }

        // Dossier instance
        let inst_key = format!("{}_{}", field.section_name, field.inst_name);
        let inst_node_id = NodeId::new(ns, inst_key.clone());
        if created_instances.insert(inst_key) {
            as_lock.add_folder_with_id(
                &inst_node_id,
                &field.inst_name,
                &field.inst_name,
                &section_node_id,
            );
            node_ids.push(inst_node_id.clone());
        }

        // Variable
        let var_node_id = NodeId::new(
            ns,
            format!(
                "{}_{}_{}",
                field.section_name,
                field.inst_name,
                field.field_name.replace('.', "_")
            ),
        );
        node_ids.push(var_node_id.clone());

        // Getter — accède à global_sections sans tenir le Mutex Context
        let g_sections = global_sections.clone();
        let g_full_key = field.full_key.clone();
        let g_field_name = field.field_name.clone();
        let getter_templates = templates.clone();
        let getter_generation = generation_arc.clone();
        let getter = AttrFnGetter::new_boxed(move |_nid, _ts, attr_id, _range, _enc, _age| {
            if attr_id != AttributeId::Value || getter_generation.load(Ordering::Acquire) != generation {
                return Ok(None);
            }
            let sections = match g_sections.try_lock() {
                Ok(s) => s,
                Err(_) => return Ok(None), // occupé → valeur absente ce cycle
            };
            let inst_arc = match sections.get(&g_full_key) {
                Some(a) => a.clone(),
                None => return Ok(None),
            };
            drop(sections); // libérer la map avant de locker l'instance
            let inst = match inst_arc.try_lock() {
                Ok(i) => i,
                Err(_) => return Ok(None),
            };
            let v = read_published_field_path(&inst, &g_field_name, &getter_templates)
                .unwrap_or(Variant::Empty);
            Ok(Some(DataValue::new_now(v)))
        });

        // Setter — écrit dans global_sections sans tenir le Mutex Context
        let s_sections = global_sections.clone();
        let s_full_key = field.full_key.clone();
        let s_field_name = field.field_name.clone();
        let setter_generation = generation_arc.clone();
        let setter_templates = templates.clone();
        let read_only = field.read_only;
        let setter = AttrFnSetter::new_boxed(move |_nid, attr_id, _range, data_value| {
            if attr_id != AttributeId::Value {
                return Err(StatusCode::BadAttributeIdInvalid);
            }
            if read_only || setter_generation.load(Ordering::Acquire) != generation {
                return Err(StatusCode::BadNotWritable);
            }
            let variant = match data_value.value {
                Some(v) => v,
                None => return Ok(()),
            };
            let sections = match s_sections.try_lock() {
                Ok(s) => s,
                Err(_) => return Err(StatusCode::BadResourceUnavailable),
            };
            let inst_arc = match sections.get(&s_full_key) {
                Some(a) => a.clone(),
                None => return Err(StatusCode::BadNodeIdUnknown),
            };
            drop(sections);
            if let Ok(mut inst) = inst_arc.try_lock() {
                write_field_path(&mut inst, &s_field_name, &variant, &setter_templates)?;
            }
            Ok(())
        });

        let mut parent_id = inst_node_id.clone();
        let segments: Vec<_> = field.field_name.split('.').collect();
        let mut folder_key = format!("{}_{}", field.section_name, field.inst_name);
        for segment in &segments[..segments.len() - 1] {
            folder_key.push('_');
            folder_key.push_str(segment);
            let folder_id = NodeId::new(ns, folder_key.clone());
            if created_instances.insert(folder_key.clone()) {
                as_lock.add_folder_with_id(&folder_id, *segment, *segment, &parent_id);
                node_ids.push(folder_id.clone());
            }
            parent_id = folder_id;
        }
        let name = *segments.last().unwrap();
        let builder = VariableBuilder::new(&var_node_id, name, name)
            .value(field.initial_value)
            .data_type(field.data_type);
        let builder = if field.read_only { builder } else { builder.writable() };
        let variable = builder
            .value_getter(getter)
            .value_setter(setter)
            .build();

        as_lock.add_variables(vec![variable], &parent_id);
    }

    TaskState {
        node_ids,
        last_generation: generation,
        generation_arc,
        global_sections: global_sections.clone(),
    }
}

// ---------------------------------------------------------------------------
// Champs virtuels des builtins
// ---------------------------------------------------------------------------

/// Retourne la valeur d'un champ virtuel issu de `builtin_data` d'une instance.
///
/// Ces champs ne sont pas stockés dans `fields` mais calculés à la demande :
/// - `StateScheduler` → `current_state` (Int32), `current_state_name` (String)
fn published_collection_variant(
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
    value: &crate::ast::Value,
) -> Option<Variant> {
    let json = Context::published_value_to_json(templates, value, 0).ok()?.to_string();
    Some(Variant::String(UAString::from(json.as_str())))
}

fn published_scalar_variant(
    instance: &TemplateInstance,
    field: &str,
    value: &crate::ast::Value,
) -> Variant {
    if matches!(field, "emission_time" | "reception_time")
        && crate::runtime::builtin_measurements::is_metadata_field(&instance.template_name, field)
    {
        if let crate::ast::Value::Integer(timestamp) = value {
            return Variant::Int64(*timestamp);
        }
    }
    value_to_variant(value)
}

fn read_published_field_path(
    instance: &TemplateInstance,
    path: &str,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
) -> Option<Variant> {
    use crate::ast::Value;
    let (field, child) = path.split_once('.').map_or((path, None), |(field, child)| (field, Some(child)));
    if !Context::is_published_field(templates, &instance.template_name, field) {
        return None;
    }
    if let Some(rest) = child {
        let Value::Template(nested) = instance.fields.get(field)? else { return None };
        let nested = nested.try_lock().ok()?;
        return read_published_field_path(&nested, rest, templates);
    }
    match instance.fields.get(path) {
        Some(value @ (Value::List(_) | Value::Map(_))) => published_collection_variant(templates, value),
        Some(value @ (Value::Integer(_) | Value::Float(_) | Value::Boolean(_) | Value::String(_))) => Some(published_scalar_variant(instance, path, value)),
        Some(_) => None,
        None => Context::published_native_value(instance, path).as_ref().map(value_to_variant),
    }
}

// ---------------------------------------------------------------------------
// Conversions de valeurs
// ---------------------------------------------------------------------------

/// IS `Value` → OPC UA `Variant`
fn read_field_path(instance: &TemplateInstance, path: &str) -> Option<Variant> {
    if let Some((head, rest)) = path.split_once('.') {
        if let crate::ast::Value::Template(nested) = instance.fields.get(head)? {
            let nested = nested.try_lock().ok()?;
            return read_field_path(&nested, rest);
        }
        None
    } else {
        instance.fields.get(path).map(value_to_variant)
    }
}

fn write_field_path(
    instance: &mut TemplateInstance,
    path: &str,
    value: &Variant,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
) -> Result<(), StatusCode> {
    if crate::runtime::system_communications::is_managed_type(&instance.template_name)
        || instance.template_name == crate::runtime::alarm::TYPE
        || crate::runtime::builtin_measurements::is_metadata_field(&instance.template_name, path)
    {
        return Err(StatusCode::BadNotWritable);
    }
    let (field, child) = path.split_once('.').map_or((path, None), |(field, child)| (field, Some(child)));
    if !Context::is_published_field(templates, &instance.template_name, field) {
        return Err(StatusCode::BadNotWritable);
    }
    if let Some(rest) = child {
        if let Some(crate::ast::Value::Template(nested)) = instance.fields.get(field) {
            let mut nested = nested
                .try_lock()
                .map_err(|_| StatusCode::BadResourceUnavailable)?;
            return write_field_path(&mut nested, rest, value, templates);
        }
        return Err(StatusCode::BadNodeIdUnknown);
    }
    let field = instance
        .fields
        .get_mut(path)
        .ok_or(StatusCode::BadNodeIdUnknown)?;
    *field = variant_to_is_value(value, field);
    Ok(())
}

fn value_to_variant(value: &crate::ast::Value) -> Variant {
    use crate::ast::Value;
    match value {
        Value::Integer(i) => Variant::Int32(*i as i32),
        Value::Float(f) => Variant::Double(*f),
        Value::Boolean(b) => Variant::Boolean(*b),
        Value::String(s) => Variant::String(UAString::from(s.as_str())),
        Value::Void => Variant::Empty,
        _ => Variant::String(UAString::from(format!("{:?}", value))),
    }
}

/// OPC UA `Variant` → IS `Value`
/// Si le type est inconnu ou incompatible, conserve la valeur existante.
fn variant_to_is_value(variant: &Variant, current: &crate::ast::Value) -> crate::ast::Value {
    use crate::ast::Value;
    match variant {
        Variant::Boolean(b) => Value::Boolean(*b),
        Variant::Int16(i) => Value::Integer(*i as i64),
        Variant::UInt16(i) => Value::Integer(*i as i64),
        Variant::Int32(i) => Value::Integer(*i as i64),
        Variant::UInt32(i) => Value::Integer(*i as i64),
        Variant::Int64(i) => Value::Integer(*i),
        Variant::UInt64(i) => Value::Integer(*i as i64),
        Variant::Float(f) => Value::Float(*f as f64),
        Variant::Double(f) => Value::Float(*f),
        Variant::String(s) => Value::String(s.to_string()),
        _ => current.clone(),
    }
}

/// IS `Value` → NodeId du type de données OPC UA
fn get_data_type_id(value: &crate::ast::Value) -> NodeId {
    use crate::ast::Value;
    use opcua::types::DataTypeId;
    match value {
        Value::Integer(_) => DataTypeId::Int32.into(),
        Value::Float(_) => DataTypeId::Double.into(),
        Value::Boolean(_) => DataTypeId::Boolean.into(),
        Value::String(_) => DataTypeId::String.into(),
        _ => DataTypeId::String.into(),
    }
}

#[cfg(test)]
#[path = "server_acquisition_tests.rs"]
mod acquisition_tests;
