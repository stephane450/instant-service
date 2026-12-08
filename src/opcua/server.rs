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
use std::sync::Arc;
use crate::lock::Mutex;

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
    /// Une instance verrouillée trop longtemps a été omise : reconstruire au cycle suivant.
    incomplete: bool,
    /// Durée de verrou au-delà de laquelle la dernière valeur passe en Uncertain.
    uncertain_after: std::time::Duration,
}

/// Temps maximal consacré à attendre les verrous d'instance lors d'une construction.
const BUILD_LOCK_BUDGET: std::time::Duration = std::time::Duration::from_millis(500);
/// Attente maximale d'une écriture cliente sur un verrou tenu (script en cours).
const WRITE_LOCK_BUDGET: std::time::Duration = std::time::Duration::from_millis(250);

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
        let uncertain_after = config.uncertain_after();
        println!("  Valeur Uncertain après {} s de verrou", uncertain_after.as_secs());
        tokio::spawn(async move {
            const NAME: &str = "OPC UA (espace d'adressage)";
            let pause = tokio::time::Duration::from_millis(500);
            // Une construction abandonnée (verrou du contexte anormalement long) est rejouée.
            let mut state = loop {
                let build = || initial_build(&as_arc, ns_index, &ctx_arc, uncertain_after);
                if let Some(state) = crate::supervision::guarded(NAME, build) {
                    break state;
                }
                tokio::time::sleep(pause).await;
            };
            println!(
                "[OPC UA] {} nœud(s) créé(s) avec getter/setter",
                state.node_ids.len()
            );
            loop {
                tokio::time::sleep(pause).await;
                crate::supervision::guarded(NAME, || {
                    reconcile_structure(&as_arc, ns_index, &ctx_arc, &mut state)
                });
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
    uncertain_after: std::time::Duration,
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
        uncertain_after,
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
    if current_gen == state.last_generation && !state.incomplete {
        return;
    }

    if state.incomplete {
        println!("[OPC UA] Construction incomplète, nouvelle tentative...");
    } else {
        println!(
            "[OPC UA] Hot reload (gen {} → {}), reconstruction...",
            state.last_generation, current_gen
        );
    }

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

    *state = build_with_callbacks(
        address_space,
        ns,
        &new_sections,
        new_gen,
        new_gen_arc,
        &templates,
        state.uncertain_after,
    );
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
/// Le getter ne bloque jamais : si un verrou est pris (ex. évaluateur en cours),
/// il resert la dernière valeur lue, en Uncertain au-delà de `uncertain_after`.
fn build_with_callbacks(
    address_space: &Arc<OpcuaRwLock<AddressSpace>>,
    ns: u16,
    global_sections: &Arc<Mutex<std::collections::HashMap<String, Arc<Mutex<TemplateInstance>>>>>,
    generation: u64,
    generation_arc: Arc<std::sync::atomic::AtomicU64>,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
    uncertain_after: std::time::Duration,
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
        deadline: std::time::Instant,
    ) -> Result<(), crate::lock::Busy> {
        if depth > 32 {
            return Ok(());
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
                let nested = crate::lock::lock_until(nested, deadline)?;
                collect_fields(&nested, &path, fields, templates, read_only, depth + 1, deadline)?;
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
        Ok(())
    }

    /// Valeur initiale d'un champ natif ; le getter relira la valeur réelle.
    fn native_initial_value(
        instance: &TemplateInstance,
        name: &str,
        deadline: std::time::Instant,
    ) -> Result<crate::ast::Value, crate::lock::Busy> {
        loop {
            match Context::try_published_native_value(instance, name) {
                Ok(value) => {
                    return Ok(value.unwrap_or_else(|| {
                        if name == "current_state" {
                            crate::ast::Value::Integer(-1)
                        } else {
                            crate::ast::Value::String(String::new())
                        }
                    }))
                }
                Err(busy) if std::time::Instant::now() >= deadline => return Err(busy),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(2)),
            }
        }
    }

    // Les attentes de verrou de toute la construction partagent la même échéance.
    let deadline = std::time::Instant::now() + BUILD_LOCK_BUDGET;
    let mut incomplete = false;
    let field_descs: Vec<FieldDesc> = {
        let Ok(sections_map) = crate::lock::lock_until(global_sections, deadline) else {
            eprintln!("[OPC UA] Sections globales verrouillées, construction reportée");
            return TaskState {
                node_ids: Vec::new(),
                last_generation: generation,
                generation_arc,
                global_sections: global_sections.clone(),
                incomplete: true,
                uncertain_after,
            };
        };
        let mut descs = Vec::new();
        for (full_key, inst_arc) in sections_map.iter() {
            let parts: Vec<&str> = full_key.splitn(2, '.').collect();
            if parts.len() != 2 {
                continue;
            }
            let (sec, inst) = (parts[0].to_string(), parts[1].to_string());
            let collected = crate::lock::lock_until(inst_arc, deadline).and_then(|inst_lock| {
                let mut fields = Vec::new();
                collect_fields(&inst_lock, "", &mut fields, templates, false, 0, deadline)?;
                let mut natives = Vec::new();
                for &name in Context::published_native_fields(&inst_lock) {
                    natives.push((name, native_initial_value(&inst_lock, name, deadline)?));
                }
                Ok((fields, natives))
            });
            let Ok((fields, natives)) = collected else {
                // Instance omise plutôt que bloquer : elle sera ajoutée au cycle suivant.
                eprintln!("[OPC UA] Instance {full_key} verrouillée, ajout reporté");
                incomplete = true;
                continue;
            };
            {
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
                for (name, value) in natives {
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

        // Getter — accède à global_sections sans tenir le Mutex Context.
        // Un verrou occupé ne produit jamais de valeur vide : la dernière valeur
        // lue est resservie, puis marquée Uncertain si l'attente se prolonge.
        let g_sections = global_sections.clone();
        let g_full_key = field.full_key.clone();
        let g_field_name = field.field_name.clone();
        let getter_templates = templates.clone();
        let getter_generation = generation_arc.clone();
        let mut last = LastValue::new(
            format!("{}.{}", field.full_key, field.field_name),
            field.initial_value.clone(),
            uncertain_after,
        );
        let getter = AttrFnGetter::new_boxed(move |_nid, _ts, attr_id, _range, _enc, _age| {
            if attr_id != AttributeId::Value {
                return Ok(None);
            }
            if getter_generation.load(Ordering::Acquire) != generation {
                // Reconstruction en cours : ces nœuds seront remplacés sous peu.
                return Ok(Some(last.value.clone()));
            }
            Ok(Some(match read_live_value(&g_sections, &g_full_key, &g_field_name, &getter_templates) {
                Ok(variant) => last.fresh(variant),
                Err(crate::lock::Busy) => last.busy(),
            }))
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
            // Une écriture attend brièvement un verrou tenu par un script plutôt
            // que d'échouer sur une contention de quelques microsecondes.
            let deadline = std::time::Instant::now() + WRITE_LOCK_BUDGET;
            let busy = |_| StatusCode::BadResourceUnavailable;
            let sections = crate::lock::lock_until(&s_sections, deadline).map_err(busy)?;
            let inst_arc = match sections.get(&s_full_key) {
                Some(a) => a.clone(),
                None => return Err(StatusCode::BadNodeIdUnknown),
            };
            drop(sections);
            // Une écriture qui n'a pas pu être appliquée est signalée au client,
            // au lieu d'être perdue en silence.
            let mut inst = crate::lock::lock_until(&inst_arc, deadline).map_err(busy)?;
            write_field_path(&mut inst, &s_field_name, &variant, &setter_templates, deadline)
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
        incomplete,
        uncertain_after,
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

/// Dernière valeur lue d'une variable, resservie quand un verrou est occupé.
/// Au-delà de `uncertain_after` d'attente, elle est publiée en
/// `UncertainLastUsableValue` : un client ne doit pas prendre pour fraîche une
/// valeur qu'on ne peut plus relire.
struct LastValue {
    label: String,
    value: DataValue,
    busy_since: Option<std::time::Instant>,
    uncertain_after: std::time::Duration,
}

impl LastValue {
    fn new(label: String, initial: Variant, uncertain_after: std::time::Duration) -> Self {
        Self {
            label,
            value: DataValue::new_now(initial),
            busy_since: None,
            uncertain_after,
        }
    }

    fn fresh(&mut self, variant: Variant) -> DataValue {
        if let Some(since) = self.busy_since.take() {
            let waited = since.elapsed();
            if waited >= self.uncertain_after {
                println!(
                    "[OPC UA] {} : verrou libéré après {:.1} s, valeur de nouveau Good",
                    self.label,
                    waited.as_secs_f64()
                );
            }
        }
        self.value = DataValue::new_now(variant);
        self.value.clone()
    }

    fn busy(&mut self) -> DataValue {
        let since = *self.busy_since.get_or_insert_with(std::time::Instant::now);
        if since.elapsed() >= self.uncertain_after && self.value.status != Some(StatusCode::UncertainLastUsableValue) {
            eprintln!(
                "[OPC UA] {} : verrou occupé depuis plus de {} s, dernière valeur publiée en Uncertain",
                self.label,
                self.uncertain_after.as_secs()
            );
            self.value.status = Some(StatusCode::UncertainLastUsableValue);
        }
        self.value.clone()
    }
}

/// Lit la valeur courante d'un champ publié sans jamais bloquer.
/// `Err(Busy)` signale un verrou occupé ; un champ absent donne `Variant::Empty`.
fn read_live_value(
    sections: &Mutex<std::collections::HashMap<String, Arc<Mutex<TemplateInstance>>>>,
    full_key: &str,
    field: &str,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
) -> Result<Variant, crate::lock::Busy> {
    let inst_arc = {
        let sections = crate::lock::try_lock(sections)?;
        // Instance absente : rechargement en cours, la reconstruction suit.
        sections.get(full_key).cloned().ok_or(crate::lock::Busy)?
    }; // libérer la map avant de verrouiller l'instance
    let inst = crate::lock::try_lock(&inst_arc)?;
    Ok(read_published_field_path(&inst, field, templates)?.unwrap_or(Variant::Empty))
}

fn read_published_field_path(
    instance: &TemplateInstance,
    path: &str,
    templates: &std::collections::HashMap<String, crate::ast::TemplateDef>,
) -> Result<Option<Variant>, crate::lock::Busy> {
    use crate::ast::Value;
    let (field, child) = path.split_once('.').map_or((path, None), |(field, child)| (field, Some(child)));
    if !Context::is_published_field(templates, &instance.template_name, field) {
        return Ok(None);
    }
    if let Some(rest) = child {
        let Some(Value::Template(nested)) = instance.fields.get(field) else { return Ok(None) };
        let nested = crate::lock::try_lock(nested)?;
        return read_published_field_path(&nested, rest, templates);
    }
    Ok(match instance.fields.get(path) {
        Some(value @ (Value::List(_) | Value::Map(_))) => published_collection_variant(templates, value),
        Some(value @ (Value::Integer(_) | Value::Float(_) | Value::Boolean(_) | Value::String(_))) => Some(published_scalar_variant(instance, path, value)),
        Some(_) => None,
        None => Context::try_published_native_value(instance, path)?.as_ref().map(value_to_variant),
    })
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
    deadline: std::time::Instant,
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
            let mut nested = crate::lock::lock_until(nested, deadline)
                .map_err(|_| StatusCode::BadResourceUnavailable)?;
            return write_field_path(&mut nested, rest, value, templates, deadline);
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
