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
use crate::ast::{HasBytePos, Statement, Value};
use crate::context::Context;
use crate::error::{get_line_number, CompilerError, RuntimeError};
use crate::runtime::evaluator::eval_expr;
use std::sync::Arc;
use crate::lock::Mutex;

/// Charge les définitions de templates et fonctions dans le contexte (sans initialiser les sections globales)
/// Si `override_locked` est vrai, les définitions verrouillées peuvent être écrasées (ex: relancement complet)
///
/// Le versionning n'est **jamais** géré ici : un hot reload ordinaire ne modifie jamais
/// `version` (préservé tel quel depuis la définition existante, ou tel que parsé depuis le
/// fichier lors du premier chargement). Seule une action explicite de commit
/// (`versioning::commit_version`, voir docs/internals/versioning.md) crée une nouvelle
/// version archivée.
pub fn load_definitions(
    statements: &[Statement],
    ctx: &mut Context,
    override_locked: bool,
) -> Result<(), RuntimeError> {
    for stmt in statements {
        let forbidden = match stmt {
            Statement::GlobalSection(section) => section.name == "system" || section.instances.iter().any(|(name, ty, _)| crate::runtime::system_communications::is_reserved_name(name) || crate::runtime::system_communications::is_managed_type(ty)),
            Statement::TemplateDef(def) => crate::runtime::system_communications::is_managed_type(&def.name) || def.parent.as_deref().is_some_and(crate::runtime::system_communications::is_managed_type),
            Statement::FunctionDef(def) => crate::runtime::system_communications::is_reserved_name(&def.name),
            _ => false,
        };
        if forbidden { return Err(CompilerError::runtime("La section système intégrée et les communications sont réservées".into(), 0)); }
    }
    for stmt in statements {
        match stmt {
            Statement::TemplateDef(template_def) => {
                load_template_definition(template_def, ctx, override_locked)?;
            }
            Statement::FunctionDef(func_def) => {
                // Vérifier si la fonction existante est verrouillée
                let existing = ctx.functions.get(&func_def.name).cloned();
                if !override_locked {
                    if let Some(existing) = &existing {
                        if existing.locked {
                            return Err(CompilerError::runtime(
                                format!(
                                    "Erreur : La fonction '{}' est définie dans une bibliothèque (locked) et ne peut pas être redéfinie.\nConseil : Modifiez le fichier IS de la bibliothèque ou choisissez un autre nom.",
                                    func_def.name
                                ),
                                0,
                            ));
                        }
                    }
                }
                let mut func_def = func_def.clone();
                if func_def.version.is_none() {
                    // Pas d'annotation dans le code soumis (cas normal d'un hot reload) :
                    // préserver l'étiquette existante, mais l'invalider si le contenu a
                    // divergué (voir docs/internals/versioning.md).
                    if let Some(existing) = &existing {
                        func_def.version = existing.version.clone();
                    }
                }
                if let Some(v) = func_def.version.clone() {
                    if !crate::versioning::function_still_matches_version(
                        &func_def.name,
                        &v,
                        &func_def,
                    ) {
                        func_def.version = None;
                    }
                }
                ctx.functions.insert(func_def.name.clone(), func_def);
            }
            Statement::GlobalSection(global_section) => {
                // Enregistrer le nom de la section globale (sans initialiser les instances)
                let existing = ctx.global_section_names.get(&global_section.name).cloned();
                let mut global_section = global_section.clone();
                if global_section.version.is_none() {
                    if let Some(existing) = &existing {
                        global_section.version = existing.version.clone();
                    }
                }
                if let Some(v) = global_section.version.clone() {
                    if !crate::versioning::global_section_still_matches_version(
                        &global_section.name,
                        &v,
                        &global_section,
                    ) {
                        global_section.version = None;
                    }
                }
                ctx.global_section_names
                    .insert(global_section.name.clone(), global_section.clone());

                // Enregistrer aussi les noms des instances comme variables pour la validation sémantique
                // (avec une valeur null comme placeholder)
                for (instance_name, _template_name, _field_inits) in &global_section.instances {
                    ctx.insert_global_var_silent(instance_name.clone(), Value::Null);
                }
            }
            _ => {} // Ignorer les autres statements
        }
    }
    remove_undeclared_global_instances(statements, ctx);
    Ok(())
}

fn remove_undeclared_global_instances(statements: &[Statement], ctx: &mut Context) {
    let updated_sections: std::collections::HashMap<_, std::collections::HashSet<_>> = statements
        .iter()
        .filter_map(|statement| match statement {
            Statement::GlobalSection(section) => Some((
                section.name.as_str(),
                section.instances.iter().map(|(name, _, _)| name.as_str()).collect(),
            )),
            _ => None,
        })
        .collect();
    if updated_sections.is_empty() {
        return;
    }

    let declared_names: std::collections::HashSet<_> = ctx
        .global_section_names
        .values()
        .flat_map(|section| section.instances.iter().map(|(name, _, _)| name.as_str()))
        .collect();

    ctx.global_sections.lock().unwrap().retain(|key, _| {
        let Some((section, name)) = key.split_once('.') else {
            return true;
        };
        let Some(instances) = updated_sections.get(section) else {
            return true;
        };
        if instances.contains(name) {
            return true;
        }
        // A declaration in another section may reuse the unqualified name.
        if !declared_names.contains(name) {
            ctx.vars.remove(name);
        }
        false
    });
}

/// Charge une définition de template (les validations sont faites en analyse sémantique)
fn load_template_definition(
    template_def: &crate::ast::TemplateDef,
    ctx: &mut Context,
    override_locked: bool,
) -> Result<(), RuntimeError> {
    if crate::runtime::builtin_measurements::is_io_template(&template_def.name)
        || template_def.name == crate::runtime::alarm::TYPE {
        return Err(CompilerError::runtime(
            format!(
                "Redéfinition interdite du type builtin '{}'.",
                template_def.name
            ),
            0,
        ));
    }
    let existing = ctx.templates.get(&template_def.name).cloned();
    let is_redefinition = existing.is_some();

    // Vérifier si le template existant est verrouillé
    if is_redefinition && !override_locked {
        if let Some(existing) = &existing {
            if existing.locked {
                return Err(CompilerError::runtime(
                    format!(
                        "Erreur : Le template '{}' est défini dans une bibliothèque (locked) et ne peut pas être redéfini.\nConseil : Modifiez le fichier IS de la bibliothèque ou choisissez un autre nom.",
                        template_def.name
                    ),
                    0,
                ));
            }
        }
    }
    let mut template_def = template_def.clone();
    if template_def.version.is_none() {
        // Pas d'annotation dans le code soumis (cas normal d'un hot reload) : préserver
        // l'étiquette existante, mais l'invalider si le contenu a divergé (ex: restauration
        // d'une autre version) — voir docs/internals/versioning.md.
        if let Some(existing) = &existing {
            template_def.version = existing.version.clone();
        }
    }
    if let Some(v) = template_def.version.clone() {
        if !crate::versioning::template_still_matches_version(&template_def.name, &v, &template_def)
        {
            template_def.version = None;
        }
    }
    ctx.templates
        .insert(template_def.name.clone(), template_def.clone());

    // En cas de redéfinition (hot reload), réinitialiser les instances existantes de ce template
    if is_redefinition {
        reinitialize_instances_for_template(&template_def.name, ctx)?;
    }

    Ok(())
}

/// Réinitialise toutes les instances existantes d'un template avec les nouvelles valeurs par défaut.
/// Appelé lors du hot reload d'une définition de template.
fn reinitialize_instances_for_template(
    template_name: &str,
    ctx: &mut Context,
) -> Result<(), RuntimeError> {
    use crate::runtime::evaluator::collect_inherited_fields;
    use std::collections::HashMap;

    let template_def = ctx.templates.get(template_name).unwrap().clone();

    let instances: Vec<_> = ctx.global_sections.lock().unwrap().values().cloned().collect();
    let instances: Vec<_> = instances.into_iter()
        .filter(|instance| instance.lock().unwrap().template_name == template_name)
        .collect();
    let mut replacements = Vec::with_capacity(instances.len());
    for instance in instances {
        // Construire la nouvelle map de champs avec les valeurs par défaut
        let mut new_fields: HashMap<String, Value> = HashMap::new();

        // Hériter des champs du parent si présent
        if let Some(parent_name) = &template_def.parent {
            let parent_fields = collect_inherited_fields(parent_name, ctx)?;
            new_fields.extend(parent_fields);
        }

        // Appliquer les valeurs par défaut déclarées dans le template
        for field_def in &template_def.fields {
            if let Some(default_expr) = crate::runtime::builtin_measurements::field_default_expr(field_def) {
                let value = eval_expr(&default_expr, ctx).map_err(|e| {
                    CompilerError::runtime(
                        format!(
                            "Erreur lors de la réinitialisation du champ '{}' du template '{}': {}",
                            field_def.name, template_name, e
                        ),
                        0,
                    )
                })?;
                new_fields.insert(field_def.name.clone(), value);
            }
        }
        let alarms = crate::runtime::evaluator::collect_inherited_alarms(template_name, ctx, &new_fields)?;
        new_fields.extend(alarms);
        replacements.push((instance, new_fields));
    }
    for (instance, fields) in replacements {
        instance.lock().unwrap().fields = fields;
        crate::runtime::evaluator::register_alarm_owner(ctx, &instance);
        ctx.refresh_alarm_catalog(&Value::Template(instance));
    }

    Ok(())
}

/// Initialise les sections globales
///
/// Deux passes, pour que l'ordre de déclaration des instances n'importe pas (ex. un
/// `StateScheduler` peut référencer un `Holidays` déclaré plus loin dans le fichier/la
/// section) : la passe 1 crée toutes les instances avec leurs seules valeurs par défaut,
/// la passe 2 applique `field_inits`/alarms une fois que toutes les instances existent
/// déjà (une référence croisée résolue trop tôt tomberait sur le placeholder `Value::Null`
/// posé par `load_definitions`).
pub fn initialize_global_sections(
    statements: &[Statement],
    ctx: &mut Context,
) -> Result<(), RuntimeError> {
    use crate::ast::TemplateInstance;
    use crate::runtime::evaluator::collect_inherited_fields;
    use std::collections::HashMap;

    let mut initialized_schedulers = HashMap::new();

    // Passe 1 : création de toutes les instances (builtin ou template utilisateur) avec
    // leurs valeurs par défaut uniquement. Ne pas réinsérer la section ici : load_definitions()
    // l'a déjà enregistrée avec sa version stampée (voir docs/internals/versioning.md).
    for stmt in statements {
        match stmt {
            Statement::TemplateDef(_) | Statement::FunctionDef(_) => {}
            Statement::GlobalSection(global_section) => {
                for (instance_name, template_name, _field_inits) in &global_section.instances {
                    if template_name == crate::runtime::alarm::TYPE {
                        return Err(CompilerError::runtime(crate::runtime::alarm::READ_ONLY.into(), get_line_number(&ctx.source_code, global_section.byte_pos())));
                    }
                    // Vérifier si c'est un type builtin
                    if ctx.builtin_methods.is_builtin_type(template_name) {
                        // Créer l'instance via la factory
                        let builtin_value = ctx
                            .builtin_methods
                            .create_instance(template_name, instance_name)
                            .ok_or_else(|| {
                                let line =
                                    get_line_number(&ctx.source_code, global_section.byte_pos());
                                CompilerError::runtime(
                                    format!(
                                        "Impossible de créer l'instance du type builtin '{}'",
                                        template_name
                                    ),
                                    line,
                                )
                            })?;

                        if let Value::Template(instance) = &builtin_value {
                            if let Some(crate::ast::BuiltinData::StateScheduler(scheduler)) =
                                &instance.lock().unwrap().builtin_data
                            {
                                initialized_schedulers
                                    .insert(instance_name.clone(), Arc::clone(scheduler));
                            }
                        }

                        // Stocker comme variable globale
                        ctx.insert_global_var_silent(instance_name.clone(), builtin_value.clone());
                        // Stocker l'instance dans la section globale si c'est Value::Template
                        if let Value::Template(inst_arc) = &builtin_value {
                            let key = format!("{}.{}", global_section.name, instance_name);
                            ctx.global_sections
                                .lock()
                                .unwrap()
                                .insert(key, Arc::clone(inst_arc));
                        }
                        continue;
                    }

                    // Le template existe (déjà vérifié dans l'analyse sémantique)
                    let template_def = ctx.templates.get(template_name).unwrap().clone();

                    let mut fields = HashMap::new();

                    // Hériter des champs du parent si présent
                    if let Some(parent_name) = &template_def.parent {
                        // L'existence du parent est garantie par l'analyse sémantique
                        let parent_fields = collect_inherited_fields(parent_name, ctx)?;
                        fields.extend(parent_fields);
                    }

                    // Initialiser avec les valeurs par défaut (les field_inits sont appliqués en passe 2)
                    for field_def in &template_def.fields {
                        if let Some(default_expr) = crate::runtime::builtin_measurements::field_default_expr(field_def) {
                            // Seules les erreurs runtime peuvent survenir ici (division par zéro, index hors limites, etc.)
                            // car les erreurs de typage et de syntaxe sont détectées en analyse sémantique
                            let value = eval_expr(&default_expr, ctx)
                                .map_err(|e| {
                                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                                    CompilerError::runtime(format!("Erreur lors de l'initialisation du champ '{}' pour l'instance '{}': {}", field_def.name, instance_name, e), line)
                                })?;
                            fields.insert(field_def.name.clone(), value);
                        }
                    }

                    let instance = Arc::new(Mutex::new(TemplateInstance {
                        template_name: template_name.clone(),
                        fields,
                        builtin_data: None, // Templates normaux n'ont pas de builtin_data
                    }));

                    // Stocker l'instance dans la section globale
                    let key = format!("{}.{}", global_section.name, instance_name);
                    ctx.global_sections
                        .lock()
                        .unwrap()
                        .insert(key, Arc::clone(&instance));

                    // Et aussi la rendre accessible comme variable globale via instance_name
                    ctx.insert_global_var_silent(instance_name.clone(), Value::Template(instance));
                }
            }
            _ => {
                // La grammaire garantit que seuls template, global et function peuvent apparaître au niveau du programme
                unreachable!("La grammaire interdit ce type de statement au niveau global")
            }
        }
    }

    // Passe 2 : toutes les instances existent désormais (avec leurs valeurs par défaut) ;
    // on peut appliquer field_inits (une identifiant y référençant une autre instance de la
    // section résout maintenant vers sa vraie valeur, plus vers le placeholder Value::Null)
    // puis les alarmes des templates utilisateur.
    for stmt in statements {
        let global_section = match stmt {
            Statement::GlobalSection(global_section) => global_section,
            _ => continue,
        };

        for (instance_name, template_name, field_inits) in &global_section.instances {
            if ctx.builtin_methods.is_builtin_type(template_name) {
                if field_inits.is_empty() {
                    continue;
                }
                let builtin_value = ctx.get_var(instance_name).cloned().ok_or_else(|| {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    CompilerError::runtime(
                        format!(
                            "Instance builtin '{}' introuvable après sa création",
                            instance_name
                        ),
                        line,
                    )
                })?;

                // Appliquer les field_inits
                for (field_name, field_expr) in field_inits {
                    let value = eval_expr(field_expr, ctx)
                        .map_err(|e| {
                            let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                            CompilerError::runtime(format!("Erreur lors de l'initialisation du champ '{}' pour l'instance '{}': {}", field_name, instance_name, e), line)
                        })?;

                    // Utiliser le setter du champ builtin
                    if let Some(field_def) =
                        ctx.builtin_methods.get_field(template_name, field_name)
                    {
                        if let Some(setter) = &field_def.setter {
                            setter(&builtin_value, value).map_err(|e| {
                                let line =
                                    get_line_number(&ctx.source_code, global_section.byte_pos());
                                CompilerError::runtime(
                                    format!(
                                        "Erreur lors de l'assignation du champ '{}': {}",
                                        field_name, e
                                    ),
                                    line,
                                )
                            })?;
                        }
                    }
                }
                continue;
            }

            // Récupérer l'instance créée en passe 1
            let inst_arc = match ctx.get_var(instance_name) {
                Some(Value::Template(inst_arc)) => inst_arc.clone(),
                _ => {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    return Err(CompilerError::runtime(
                        format!("Instance '{}' introuvable après sa création", instance_name),
                        line,
                    ));
                }
            };

            // Appliquer les field_inits fournis (remplacent les valeurs par défaut)
            for (field_name, field_expr) in field_inits {
                let value = eval_expr(field_expr, ctx)
                    .map_err(|e| {
                        let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                        CompilerError::runtime(format!("Erreur lors de l'initialisation du champ '{}' pour l'instance '{}': {}", field_name, instance_name, e), line)
                    })?;
                inst_arc
                    .lock()
                    .unwrap()
                    .fields
                    .insert(field_name.clone(), value);
            }

            let fields = inst_arc.lock().unwrap().fields.clone();
            let alarms = crate::runtime::evaluator::collect_inherited_alarms(template_name, ctx, &fields)
                .map_err(|error| {
                    let line = get_line_number(&ctx.source_code, global_section.byte_pos());
                    CompilerError::runtime(format!("Instance '{instance_name}' : {error}"), line)
                })?;
            inst_arc.lock().unwrap().fields.extend(alarms);
            crate::runtime::evaluator::register_alarm_owner(ctx, &inst_arc);
        }
    }

    let declared_schedulers: std::collections::HashSet<_> = ctx
        .global_section_names
        .values()
        .flat_map(|section| &section.instances)
        .filter(|(_, template, _)| template == "StateScheduler")
        .map(|(name, _, _)| name.as_str())
        .collect();
    {
        let mut registry = ctx.statescheduler_registry.lock().unwrap();
        registry.retain(|name, _| declared_schedulers.contains(name.as_str()));
        registry.extend(initialized_schedulers);
    }

    ctx.sync_alarm_catalog();
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::context::Context;
    use crate::validation::{parse_code, validate_and_load_code};

    #[test]
    fn redeploying_global_sections_reconciles_the_scheduler_registry() {
        let mut ctx = Context::new();
        let initial = parse_code(
            "global schedules { removed: StateScheduler; replaced: StateScheduler; kept: StateScheduler; moved: StateScheduler; }
             global other { untouched: StateScheduler; }",
        )
        .unwrap();
        validate_and_load_code(&mut ctx, &initial).unwrap();
        let (kept, untouched) = {
            let registry = ctx.statescheduler_registry.lock().unwrap();
            (registry["kept"].clone(), registry["untouched"].clone())
        };

        let update = parse_code(
            "template Device { attribute enabled: bool = true; }
             global schedules { replaced: Device; kept: StateScheduler; added: StateScheduler; }
             global destination { moved: StateScheduler; }",
        )
        .unwrap();
        validate_and_load_code(&mut ctx, &update).unwrap();

        assert!(!ctx.vars.contains_key("removed"));
        assert!(ctx.vars.contains_key("replaced"));
        assert!(ctx.vars.contains_key("moved"));
        {
            let sections = ctx.global_sections.lock().unwrap();
            assert!(!sections.contains_key("schedules.removed"));
            assert!(!sections.contains_key("schedules.moved"));
            assert!(sections.contains_key("schedules.replaced"));
            assert!(sections.contains_key("destination.moved"));
            assert!(sections.contains_key("other.untouched"));
        }

        let registry = ctx.statescheduler_registry.lock().unwrap();
        assert_eq!(registry.len(), 4);
        assert!(registry.contains_key("added"));
        assert!(!registry.contains_key("removed"));
        assert!(!registry.contains_key("replaced"));
        assert!(!std::sync::Arc::ptr_eq(&registry["kept"], &kept));
        assert!(std::sync::Arc::ptr_eq(&registry["untouched"], &untouched));
    }
}
