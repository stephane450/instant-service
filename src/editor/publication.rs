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

//! Publie une revue conjointe du template IS et du faceplate dans l’ordre requis.
//! Mémorise le déploiement pour reprendre la publication graphique après un échec partiel.

use super::{
    faceplates::{self, FaceplateDefinition},
    graphics, model,
    service::{conflict, invalid, ErrorKind, ServiceError},
};
use crate::{
    ast::{Statement, TemplateDef},
    context::Context,
};
#[cfg(test)]
use serde_json::json;
use serde_json::Value;

pub(crate) struct Publication {
    pub(crate) baseline_code: Option<String>,
    pub(crate) code: String,
    pub(crate) before: FaceplateDefinition,
    pub(crate) after: FaceplateDefinition,
    pub(crate) source: Value,
    pub(crate) view: Option<Value>,
    pub(crate) deployment_done: bool,
    pub(crate) applied: bool,
}

pub(crate) fn template_ast(
    code: &str,
    name: &str,
) -> Result<(Vec<Statement>, TemplateDef), ServiceError> {
    let ast = crate::validation::parse_code(code).map_err(invalid)?;
    let [Statement::TemplateDef(definition)] = ast.as_slice() else {
        return Err(invalid("La proposition doit contenir un seul template IS."));
    };
    if definition.name != name {
        return Err(invalid("La proposition doit conserver le nom du template."));
    }
    let definition = definition.clone();
    Ok((ast, definition))
}

pub(crate) fn bindings(
    ctx: &Context,
    definition: &FaceplateDefinition,
    view: &Value,
) -> Vec<String> {
    crate::editor::bindings::binding_warnings(ctx, &definition.template, view, Some(definition))
}

pub(crate) fn check_bindings(
    ctx: &Context,
    definition: &FaceplateDefinition,
    view: &Value,
) -> Result<(), ServiceError> {
    let warnings = bindings(ctx, definition, view);
    if warnings.is_empty() {
        Ok(())
    } else {
        Err(invalid(warnings.join("\n")))
    }
}

pub(crate) fn current_faceplate(id: &str) -> Result<FaceplateDefinition, ServiceError> {
    faceplates::get_faceplate(id)
        .map_err(|error| (ErrorKind::Internal, error))?
        .ok_or_else(|| (ErrorKind::NotFound, "Faceplate introuvable.".into()))
}

pub(crate) fn check_model_baseline(ctx: &Context, name: &str) -> Result<(), ServiceError> {
    if !ctx.project_errors.is_empty() {
        return Err(conflict(
            "Corrigez les erreurs du projet avant le déploiement de cette revue.",
        ));
    }
    if ctx
        .editor_drafts
        .contains_key(&("template".into(), name.into()))
    {
        return Err(conflict(
            "Le template a déjà un brouillon dans l’éditeur IS.",
        ));
    }
    Ok(())
}

fn apply_in_order<T>(
    context: &mut T,
    deployment_done: &mut bool,
    deploy: impl FnOnce(&mut T) -> Result<(), ServiceError>,
    apply_graphic: impl FnOnce(&mut T) -> Result<(), ServiceError>,
) -> Result<(), ServiceError> {
    if !*deployment_done {
        deploy(context)?;
        *deployment_done = true;
    }
    apply_graphic(context)
}

impl Publication {
    pub(crate) fn apply(&mut self, ctx: &mut Context) -> Result<(), ServiceError> {
        if self.applied {
            return Ok(());
        }
        let name = self.before.template.as_str();
        if current_faceplate(&self.before.id)? != self.before
            || graphics::read_faceplate_source(&self.before)? != self.source
        {
            return Err(conflict(
                "Le faceplate ou son graphique a changé depuis la revue.",
            ));
        }

        // Les deux étapes sont sérialisées par la session. Le contexte reste verrouillé
        // pendant le contrôle des bindings déployés et l'écriture graphique.
        let result = apply_in_order(
            ctx,
            &mut self.deployment_done,
            |ctx| {
                check_model_baseline(ctx, name)?;
                if model::source(ctx, "template", name).ok() != self.baseline_code {
                    return Err(conflict("Le template a changé depuis la revue."));
                }
                if self
                    .baseline_code
                    .as_deref()
                    .is_some_and(|code| code.trim() == self.code.trim())
                {
                    return Ok(());
                }
                let (ast, _) = template_ast(&self.code, name)?;
                if let Some(error) =
                    model::referenced_removal_error(ctx, &ast, Some("template"), Some(name))
                {
                    return Err(invalid(error));
                }
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    model::deploy_hot_reload(ctx, &ast)?;
                    let path = crate::config_paths::adapt_relative_path_str("project/context.is");
                    ctx.save_to_file(&path).map_err(|error| error.to_string())?;
                    Ok::<_, String>(())
                }));
                match run {
                    Ok(Ok(())) => Ok(()),
                    Ok(Err(error)) => Err(invalid(format!(
                        "Déploiement du template en échec : {error}"
                    ))),
                    Err(_) => Err(invalid(
                        "Erreur interne pendant le déploiement du template.",
                    )),
                }
            },
            |ctx| {
                let graphic = self.view.as_ref().unwrap_or(&self.source);
                check_bindings(ctx, &self.after, graphic)?;
                if let Some(view) = self.view.clone() {
                    graphics::update_reviewed_faceplate_source(
                        &self.before.id,
                        &self.after,
                        &self.before,
                        Some(&self.source),
                        view,
                    )
                } else {
                    faceplates::save_faceplate(&self.before.id, &self.after, Some(&self.before))
                }
            },
        );
        self.applied = result.is_ok();
        result.map_err(|(kind, error)| {
            if self.deployment_done {
                (
                    kind,
                    format!("Template traité. Faceplate non appliqué : {error}"),
                )
            } else {
                (kind, error)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_proposal_combined_validates_publication_against_is_draft() {
        let before = "template Disjoncteur { attribute Disjoncte: bool = false; }";
        let after = "template Disjoncteur { attribute published Disjoncte: bool = false; }";
        let mut ctx = Context::with_source(String::new());
        let faceplate = FaceplateDefinition {
            id: "disjoncteur".into(),
            name: "Disjoncteur".into(),
            template: "Disjoncteur".into(),
            symbol_name: "DisjoncteurSchema".into(),
            symbol_library: "project".into(),
            mappings: vec![],
            state_binding: Some(
                json!({"rules": [{"expression": "this.Disjoncte", "value": "defaut"}]}),
            ),
        };
        let view = json!({"name": "DisjoncteurSchema", "shapes": []});
        let (_, definition) = template_ast(before, "Disjoncteur").unwrap();
        ctx.templates.insert(definition.name.clone(), definition);
        assert!(check_bindings(&ctx, &faceplate, &view).is_err());
        let (_, definition) = template_ast(after, "Disjoncteur").unwrap();
        ctx.templates.insert(definition.name.clone(), definition);
        assert!(check_bindings(&ctx, &faceplate, &view).is_ok());
    }

    #[test]
    fn editor_proposal_combined_deployment_failure_keeps_faceplate_and_source_intact() {
        let directory = tempfile::tempdir().unwrap();
        let faceplate = directory.path().join("Disjoncteur.json");
        let source = directory.path().join("DisjoncteurSchema.json");
        std::fs::write(
            &faceplate,
            br#"{"stateBinding":{"expression":"this.defaut"}}"#,
        )
        .unwrap();
        std::fs::write(&source, br#"{"name":"DisjoncteurSchema","shapes":[]}"#).unwrap();
        let before = (
            std::fs::read(&faceplate).unwrap(),
            std::fs::read(&source).unwrap(),
        );
        let mut deployed = false;
        let failure = apply_in_order(
            &mut Context::with_source(String::new()),
            &mut deployed,
            |ctx| {
                let ast = crate::validation::parse_code(
                    "template Disjoncteur extends TemplateInexistant {}",
                )
                .unwrap();
                model::deploy_hot_reload(ctx, &ast).map_err(invalid)
            },
            |_| {
                std::fs::write(&faceplate, b"changed").unwrap();
                std::fs::write(&source, b"changed").unwrap();
                Ok(())
            },
        );
        assert!(failure.is_err());
        assert!(!deployed);
        assert_eq!(std::fs::read(&faceplate).unwrap(), before.0);
        assert_eq!(std::fs::read(&source).unwrap(), before.1);
    }

    #[test]
    fn editor_proposal_combined_retries_graphics_after_partial_failure() {
        let mut deployment_done = false;
        let mut deployment_count = 0;
        let failure = apply_in_order(
            &mut deployment_count,
            &mut deployment_done,
            |count| {
                *count += 1;
                Ok(())
            },
            |_| Err(conflict("publication failed")),
        );
        assert!(failure.is_err());
        assert!(deployment_done);

        let mut graphic_written = false;
        apply_in_order(
            &mut deployment_count,
            &mut deployment_done,
            |_| panic!("already deployed"),
            |_| {
                graphic_written = true;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(deployment_count, 1);
        assert!(graphic_written);
    }
}
