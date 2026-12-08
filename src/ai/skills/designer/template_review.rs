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

//! Orchestre la revue conjointe d’un template IS et de son faceplate.
//! Conserve la proposition dans la conversation et confie la confirmation au service de publication.

use crate::{
    ai::{
        agent::{engine::Engine, session::AssistantSession},
        skills::{
            designer::{prompt as designer, DesignerProposal},
            is_model::{self, EditTarget, Proposal},
        },
    },
    context::Context,
    editor::{
        bindings::binding_paths,
        graphics, model,
        publication::{
            bindings, check_bindings, check_model_baseline, current_faceplate, template_ast,
            Publication,
        },
        service::{conflict, invalid, ServiceError},
    },
};
use serde_json::{json, Value};
use std::ops::ControlFlow;
use crate::lock::Mutex;
use uuid::Uuid;

pub(crate) struct Pending {
    id: Uuid,
    publication: Publication,
}

pub(crate) enum ProposalError {
    Publication(ServiceError),
    Provider(String),
}

impl From<ServiceError> for ProposalError {
    fn from(error: ServiceError) -> Self {
        Self::Publication(error)
    }
}

/// Prépare le brouillon IS puis vérifie la proposition graphique sur son interface publiée.
pub(crate) async fn prepare(
    has_right: impl Fn(&str) -> bool,
    context: &Mutex<Context>,
    engine: &Engine<'_>,
    session: &mut AssistantSession,
    instruction: &str,
    library: Option<&Value>,
    mut project: Value,
    previous_id: Option<Uuid>,
) -> Result<DesignerProposal, ProposalError> {
    let previous = previous_id
        .map(|id| {
            session
                .combined
                .as_ref()
                .filter(|pending| {
                    pending.id == id
                        && !pending.publication.deployment_done
                        && !pending.publication.applied
                })
                .map(|pending| &pending.publication)
                .ok_or_else(|| conflict("Cette proposition ne peut plus être retouchée."))
        })
        .transpose()?;
    let id = previous
        .map(|pending| pending.before.id.as_str())
        .or_else(|| library.and_then(|value| value["activeFaceplate"]["id"].as_str()))
        .ok_or_else(|| invalid("Ouvrez le faceplate à dépanner."))?;
    let before = current_faceplate(id)?;
    let source = graphics::read_faceplate_source(&before)?;
    if previous.is_some_and(|pending| pending.before != before || pending.source != source) {
        return Err(conflict("Le faceplate ou son graphique a changé depuis la revue.").into());
    }
    let name = before.template.as_str();
    let (baseline_code, prompt) = {
        let ctx = context.lock().unwrap();
        check_model_baseline(&ctx, name)?;
        let snapshot = ctx.snapshot();
        let baseline = model::source(&ctx, "template", name).ok();
        let target = baseline
            .as_ref()
            .map(|code| EditTarget::template(name.to_owned(), code.clone()));
        if let Some(target) = &target {
            target.validate(&snapshot).map_err(invalid)?;
        }
        let mut diagnostics = bindings(&ctx, &before, &source);
        if binding_paths(&source, Some(&before)).is_empty() {
            diagnostics.push("Le graphique n’a aucune liaison aux attributs de l’instance. Identifie les attributs qui portent les états demandés, puis publie uniquement ceux que le Viewer doit lire.".into());
        }
        if previous.is_some_and(|pending| pending.baseline_code != baseline) {
            return Err(conflict("Le template a changé depuis la revue.").into());
        }
        let mut request = format!(
            "{instruction}\nTravaille uniquement sur le template IS {name}. Préserve les champs, méthodes et comportements existants. Corrige notamment les champs utilisés par l'écran qui doivent être published. Si le template est déjà correct, reproduis son code sans changement.\nFaceplate JSON : {}\nGraphique source JSON : {source}\nDiagnostics de publication : {}",
            json!(before),
            json!(diagnostics),
        );
        if let Some(pending) = previous {
            request.push_str(&format!(
                "\n{}\nTemplate de la proposition en attente (chaîne JSON) : {}",
                crate::ai::skills::REVISION_INSTRUCTIONS,
                json!(pending.code)
            ));
        }
        let prompt = is_model::proposal_prompt(
            &request,
            &session.conversation.history(&has_right),
            &snapshot,
            &ctx.editor_metadata(),
            target.as_ref(),
        );
        (baseline, prompt)
    };
    let model_reply =
        engine
            .run(
                prompt,
                "instantservice_editor_proposal",
                is_model::proposal_schema(),
                None,
                |response, _| {
                    ControlFlow::Break(response.map_err(ProposalError::Provider).and_then(
                        |response| {
                            is_model::decode_proposal(&response, None)
                                .map_err(|error| invalid(error).into())
                        },
                    ))
                },
            )
            .await?;
    let (code, model_summary) = match model_reply {
        Proposal::Code(code, summary) => (code, summary),
        Proposal::Clarification(message) => return Ok(DesignerProposal::clarification(message)),
        Proposal::Invalid { diagnostic, .. } => return Err(invalid(diagnostic).into()),
    };
    let (ast, definition) = template_ast(&code, name)?;
    let preview = {
        let ctx = context.lock().unwrap();
        if model::source(&ctx, "template", name).ok() != baseline_code {
            return Err(conflict("Le template a changé pendant la préparation.").into());
        }
        model::referenced_removal_error(&ctx, &ast, Some("template"), Some(name))
            .map_or(Ok(()), |error| Err(invalid(error)))?;
        crate::validation::validate_code(&ctx, &ast).map_err(|error| invalid(error.to_string()))?;
        let mut preview = Context::with_source(String::new());
        preview.templates.clone_from(&ctx.templates);
        preview.templates.insert(name.to_owned(), definition);
        preview
    };
    let mut metadata = preview.editor_metadata();
    if let Some(template) = metadata
        .templates
        .iter_mut()
        .find(|template| template.name == name)
    {
        template
            .fields
            .retain(|field| Context::is_published_field(&preview.templates, name, &field.name));
        project["modelDraft"] = json!({ "template": name, "publishedInterface": template });
    } else {
        project["modelDraft"] = json!({ "template": name });
    }
    if let Some(pending) = previous {
        project["pendingProposal"] = json!({
            "code": pending.view.as_ref().unwrap_or(&pending.source).to_string(),
            "faceplate": pending.after,
        });
    }
    let catalog = json!({
        "opened": format!("faceplate:{id}"),
        "activeFaceplate": before,
    });
    let graphic_instruction = format!(
        "{instruction}\nVérifie que les états demandés sont réellement reliés à l’instance. Si le graphique est statique, ajoute une liaison graphique avec this.champ ou une liaison d’état vers des états existants ou proposés. Un attribut publié ne change pas le rendu sans liaison."
    );
    let mut reply = designer::propose_view(
        engine,
        &graphic_instruction,
        &session.conversation.history(&has_right),
        &project,
        Some(&source),
        Some(&catalog),
        None,
    )
    .await
    .map_err(|error| match error {
        designer::DesignerProposalError::Provider(error) => ProposalError::Provider(error),
        designer::DesignerProposalError::InvalidView(reason) => invalid(reason).into(),
    })?;
    let Some(after) = reply.complete_faceplate_review(&before) else {
        return Ok(reply);
    };
    let view = reply.view();
    if view
        .as_ref()
        .is_some_and(|view| view["name"] != before.symbol_name.as_str())
    {
        return Err(
            invalid("La proposition graphique doit conserver le nom du graphique source.").into(),
        );
    }
    let graphic = view.as_ref().unwrap_or(&source);
    if binding_paths(graphic, Some(&after)).is_empty() {
        return Err(invalid("Le graphique proposé ne relie encore aucun état ou propriété à l’instance du template.").into());
    }
    check_bindings(&preview, &after, graphic)?;
    let publication = Publication {
        baseline_code,
        code,
        before,
        after,
        source,
        view,
        deployment_done: false,
        applied: false,
    };
    let id = Uuid::new_v4();
    let summary = [model_summary, reply.summary.take()]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n\n");
    reply.summary = crate::ai::agent::conversation::proposal_summary(&summary);
    reply.combined = Some(json!({
        "id": id, "template": publication.before.template, "beforeCode": publication.baseline_code,
        "code": publication.code, "beforeView": publication.source, "beforeFaceplate": publication.before,
    }));
    session.combined = Some(Pending { id, publication });
    Ok(reply)
}

/// Confirme la revue et mémorise les nouvelles instances après le premier déploiement.
pub(crate) fn apply(
    context: &Mutex<Context>,
    session: &mut AssistantSession,
    id: Uuid,
) -> Result<String, ServiceError> {
    let pending = session
        .combined
        .as_mut()
        .filter(|pending| pending.id == id)
        .ok_or_else(|| conflict("Cette revue n'est plus disponible."))?;
    let publication = &mut pending.publication;
    let id = publication.before.id.clone();
    if !publication.applied {
        let mut ctx = context.lock().unwrap();
        let already_deployed = publication.deployment_done;
        let paths_before = super::context::instance_paths(&ctx);
        let result = publication.apply(&mut ctx);
        if publication.deployment_done && !already_deployed {
            session.designer.record_deployment(&paths_before, &ctx);
        }
        result?;
    }
    Ok(id)
}
