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

//! Orchestre les propositions graphiques du Designer et la création des faceplates.
//! Prépare les données accessibles au modèle, traite les revues et délègue
//! les opérations de bibliothèque aux services de l’éditeur.

use super::prompt::DesignerProposalError;
use super::{prompt as designer, template_review as combined, DesignerProposal, VisualReview};
use crate::{
    ai::agent::{conversation::Skill, engine::Engine, session::AssistantSession},
    context::Context,
    editor::{
        faceplates::FaceplateDefinition,
        graphics,
        service::{invalid, ErrorKind, ServiceError},
    },
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use crate::lock::Mutex;

#[derive(Deserialize, Serialize)]
pub(crate) struct ProposalRevision {
    pub(crate) code: String,
    faceplate: Option<crate::editor::faceplates::FaceplateDefinition>,
    combined_id: Option<uuid::Uuid>,
}

pub(crate) struct Request<'a> {
    pub instruction: &'a str,
    pub auto_action: bool,
    pub view: Option<&'a Value>,
    pub library: Option<&'a Value>,
    pub visual_review: Option<&'a VisualReview>,
    pub revision: Option<&'a ProposalRevision>,
    pub active_faceplate: Option<&'a str>,
}

pub(crate) enum ProposalError<E> {
    Authorization(E),
    Editor(ServiceError),
    Provider(String),
}

/// Conserve les erreurs de publication et de fournisseur lors d’une revue combinée.
fn combined_error<E>(error: combined::ProposalError) -> ProposalError<E> {
    match error {
        combined::ProposalError::Publication(error) => ProposalError::Editor(error),
        combined::ProposalError::Provider(message) => ProposalError::Provider(message),
    }
}

/// Génère une proposition ou une demande d’ouverture de la bibliothèque.
/// Une inspection du template peut déclencher une revue combinée après vérification des droits.
pub(crate) async fn propose<E>(
    ctx: &Mutex<Context>,
    engine: &Engine<'_>,
    session: &mut AssistantSession,
    request: Request<'_>,
    has_right: impl Fn(&str) -> bool,
    authorize_combined: impl Fn() -> Result<(), E>,
) -> Result<DesignerProposal, ProposalError<E>> {
    let mut project = {
        let context = ctx.lock().unwrap();
        let mut data = session.designer.model_context(&has_right, &context);
        if has_right("editor.view") {
            data["faceplateTemplates"] = json!(context
                .editor_metadata()
                .templates
                .into_iter()
                .filter(|template| !template.is_builtin)
                .map(|mut template| {
                    template.fields.retain(|field| {
                        Context::is_published_field(&context.templates, &template.name, &field.name)
                    });
                    template
                })
                .collect::<Vec<_>>());
        }
        data
    };
    project["activeFaceplate"] = json!(request.active_faceplate);
    if request.auto_action {
        project["inferAction"] = json!(true);
    }
    let visual_review = request
        .visual_review
        .map(|review| {
            review
                .image_base64()
                .map(|image| (review, image))
                .ok_or_else(|| {
                    ProposalError::Editor((
                        ErrorKind::BadRequest,
                        "Capture ou proposition visuelle invalide.".into(),
                    ))
                })
        })
        .transpose()?;
    if let Some(revision) = request.revision {
        project["pendingProposal"] = json!(revision);
    }
    let previous_combined = request.revision.and_then(|revision| revision.combined_id);
    let mut reply = if previous_combined.is_some() {
        authorize_combined().map_err(ProposalError::Authorization)?;
        combined::prepare(
            &has_right,
            ctx,
            engine,
            session,
            request.instruction,
            request.library,
            project.clone(),
            previous_combined,
        )
        .await
        .map_err(combined_error)?
    } else {
        designer::propose_view(
            engine,
            request.instruction,
            &session.conversation.history(&has_right),
            &project,
            request.view,
            request.library,
            visual_review,
        )
        .await
        .map_err(|error| match error {
            DesignerProposalError::Provider(message) => ProposalError::Provider(message),
            DesignerProposalError::InvalidView(reason) => ProposalError::Editor(invalid(reason)),
        })?
    };
    if reply.inspect_model {
        if project["pendingProposal"]["faceplate"].is_null() {
            if let Some(project) = project.as_object_mut() {
                project.remove("pendingProposal");
            }
        }
        authorize_combined().map_err(ProposalError::Authorization)?;
        reply = combined::prepare(
            &has_right,
            ctx,
            engine,
            session,
            request.instruction,
            request.library,
            project,
            None,
        )
        .await
        .map_err(combined_error)?;
    }
    if request.auto_action && reply.combined.is_none() {
        reply.identify_action(request.view, request.library);
    }
    let editing = !request.auto_action || reply.edits_active_target;
    let existing_source = if let Some(definition) = reply
        .faceplate
        .as_ref()
        .filter(|_| !editing || request.view.is_none())
    {
        graphics::read_project_view_by_name(&definition.symbol_name)
            .map_err(ProposalError::Editor)?
    } else {
        None
    };
    if reply.combined.is_none() {
        reply.check_faceplate_bindings(
            &ctx.lock().unwrap(),
            request.active_faceplate.filter(|_| editing),
            existing_source
                .as_ref()
                .or(request.view.filter(|_| editing)),
        );
    }
    if let Some((review, _)) = visual_review {
        session
            .conversation
            .revise_view(request.instruction, review.candidate(), &json!(&reply));
    } else if !reply.is_library_request() {
        if let Some(definition) = reply.faceplate.as_ref().filter(|_| reply.summary.is_none()) {
            reply.summary = Some(format!(
                "Proposition de faceplate {} pour le template {}, source {}.",
                definition.name, definition.template, definition.symbol_name
            ));
        }
        session
            .conversation
            .remember(Skill::Designer, request.instruction, json!(&reply));
    }
    Ok(reply)
}

/// Vérifie que le template utilisateur existe encore puis crée le faceplate et sa source.
/// Le contexte reste verrouillé pendant l’enregistrement de la définition.
pub(crate) fn create_faceplate(
    ctx: &Mutex<Context>,
    definition: &FaceplateDefinition,
    view: Option<Value>,
) -> Result<(), ServiceError> {
    let context = ctx.lock().unwrap();
    if !context
        .snapshot()
        .templates
        .iter()
        .any(|template| template.name == definition.template && !template.is_builtin)
    {
        return Err(invalid("Template utilisateur introuvable."));
    }
    graphics::create_assistant_faceplate(definition, view)
}
