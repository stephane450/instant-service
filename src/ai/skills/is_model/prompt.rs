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

//! Prépare et contrôle les propositions de code InstantService.
//!
//! Le prompt combine la référence du langage, le catalogue du projet,
//! l’historique et, pour une modification ciblée, le brouillon de l’éditeur.
//! La réponse est interprétée comme une clarification, une proposition de
//! déclarations complètes ou une proposition invalide avec un diagnostic.
//! Les contrôles de périmètre préservent les déclarations de la cible.
//!
//! # Limites
//!
//! Les gestionnaires REST utilisent les plafonds définis ici de 16 000
//! caractères pour ChatGPT et 2 000 pour Ollama. Le brouillon d’une cible
//! d’édition est limité à 48 Kio.

use crate::{
    ast::Statement,
    context::{ContextSnapshot, EditorMetadata},
};
use serde::{Deserialize, Serialize};

use super::reference;

const LANGUAGE_REFERENCE: &str = include_str!("../../../../docs/language/AI_REFERENCE.md");

pub(crate) const CHATGPT_INSTRUCTION_LIMIT: usize = 16_000;
pub(crate) const OLLAMA_INSTRUCTION_LIMIT: usize = 2_000;

/// Définit les champs de la réponse finale attendue de l’Éditeur IS.
pub(crate) fn proposal_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "required": ["code", "message", "summary"],
        "properties": {
            "code": { "type": "string" },
            "summary": { "type": "string" },
            "message": { "type": "string" }
        },
        "additionalProperties": false
    })
}

/// Ajoute au contrat de réponse les lectures intermédiaires demandées au serveur.
pub(crate) fn inspection_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "required": ["code", "message", "answer", "reads", "summary"],
        "properties": {
            "code": { "type": "string" },
            "summary": { "type": "string" },
            "message": { "type": "string" },
            "answer": { "type": "string" },
            "reads": {
                "type": "array",
                "items": {
                    "type": "object",
                    "required": ["operation", "kind", "name", "path", "offset"],
                    "properties": {
                        "operation": { "type": "string", "enum": ["source", "browse", "value"] },
                        "kind": { "type": "string", "enum": ["template", "function", "global", ""] },
                        "name": { "type": "string" },
                        "path": { "type": "array", "items": { "type": "string" } },
                        "offset": { "type": "integer" }
                    },
                    "additionalProperties": false
                }
            }
        },
        "additionalProperties": false
    })
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub(crate) enum EditKind {
    Template,
    Function,
    Global,
}

impl EditKind {
    /// Donne le libellé stable du type de déclaration pour le prompt.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Template => "template",
            Self::Function => "function",
            Self::Global => "global",
        }
    }
}

/// Extrait le type et le nom des déclarations éditables reconnues.
pub(crate) fn declaration(statement: &Statement) -> Option<(EditKind, &str)> {
    match statement {
        Statement::TemplateDef(item) => Some((EditKind::Template, &item.name)),
        Statement::FunctionDef(item) => Some((EditKind::Function, &item.name)),
        Statement::GlobalSection(item) => Some((EditKind::Global, &item.name)),
        _ => None,
    }
}

#[derive(Deserialize)]
pub(crate) struct EditTarget {
    kind: EditKind,
    name: String,
    code: String,
}

impl EditTarget {
    /// Construit une cible d’édition à partir du brouillon d’un template.
    pub(crate) fn template(name: String, code: String) -> Self {
        Self {
            kind: EditKind::Template,
            name,
            code,
        }
    }
    /// Vérifie que la cible décrit un élément utilisateur du contexte actif.
    pub(crate) fn validate(&self, snapshot: &ContextSnapshot) -> Result<(), &'static str> {
        if self.name.trim().is_empty() || self.code.trim().is_empty() || self.code.len() > 48 * 1024
        {
            return Err("Le code de l'élément est absent ou dépasse 48 Kio.");
        }
        let editable = match self.kind {
            EditKind::Template => snapshot
                .templates
                .iter()
                .any(|item| item.name == self.name && !item.is_builtin && !item.locked),
            EditKind::Function => snapshot
                .functions
                .iter()
                .any(|item| item.name == self.name && !item.is_builtin && !item.locked),
            EditKind::Global => snapshot
                .global_sections
                .iter()
                .any(|item| item.name == self.name && !item.is_builtin),
        };
        if !editable {
            return Err("L'élément sélectionné est absent du contexte ou verrouillé.");
        }
        Ok(())
    }

    /// Vérifie que les déclarations proposées conservent la cible et le périmètre du brouillon.
    fn matches(&self, declarations: &std::collections::HashSet<(EditKind, &str)>) -> bool {
        if !declarations.contains(&(self.kind, self.name.as_str())) {
            return false;
        }
        crate::validation::parse_code(&self.code).map_or(true, |original| {
            original.iter().all(|statement| {
                declaration(statement).is_some_and(|symbol| declarations.contains(&symbol))
            })
        })
    }

    /// Expose le brouillon associé à la cible d’édition.
    pub(crate) fn code(&self) -> &str {
        &self.code
    }

    /// Vérifie si l’enveloppe JSON contient une déclaration de la cible.
    pub(crate) fn is_in_response(&self, response: &str) -> bool {
        serde_json::from_str::<serde_json::Value>(response)
            .ok()
            .is_some_and(|value| value["code"].as_str().is_some_and(|code| self.is_in_code(code)))
    }

    /// Recherche la déclaration de la cible dans le code IS analysé.
    pub(crate) fn is_in_code(&self, code: &str) -> bool {
        crate::validation::parse_code(code).is_ok_and(|statements| {
            statements.iter().filter_map(declaration)
                .any(|symbol| symbol == (self.kind, self.name.as_str()))
        })
    }

    /// Décrit au modèle le périmètre autorisé et le brouillon de référence.
    pub(crate) fn prompt(&self) -> String {
        let kind = self.kind.as_str();
        format!(
            "Modifie l'élément {kind} {name} en conservant son type et son nom. Rends le brouillon \
             complet avec toutes ses déclarations de premier niveau. Conserve ses commentaires \
             et les lignes étrangères à la demande. Ajoute les autres déclarations complètes \
             à la fin du brouillon lorsque la demande nécessite de les créer ou de les modifier. \
             Brouillon actuel (chaîne JSON) : {code}\n",
            name = serde_json::json!(self.name),
            code = serde_json::json!(self.code),
        )
    }
}

/// Fournit le catalogue complet pour laisser le modèle choisir les objets pertinents.
pub(crate) fn proposal_prompt(
    instruction: &str,
    history: &[impl Serialize],
    snapshot: &ContextSnapshot,
    metadata: &EditorMetadata,
    target: Option<&EditTarget>,
) -> String {
    let mut sections: Vec<_> = snapshot
        .global_sections
        .iter()
        .map(|item| &item.name)
        .collect();
    sections.sort_unstable();
    let mut instances: Vec<_> = snapshot
        .global_instances
        .iter()
        .map(|item| (&item.name, &item.template))
        .collect();
    instances.sort_unstable();
    let mut functions: Vec<_> = snapshot.functions.iter().map(|item| &item.name).collect();
    functions.sort_unstable();

    format!(
        "Tu proposes du code InstantService. Réponds en JSON. Place dans code la proposition \
         complète sans Markdown. N'invente aucun membre ou objet du projet. Si une information \
         indispensable manque, laisse code vide et pose une question précise en français dans \
         message. Sinon laisse message vide. Si tu proposes du code, renseigne summary en deux ou trois phrases dans la langue de la demande. Décris les éléments ajoutés ou modifiés et l’effet attendu, sans répéter le code. Laisse summary vide pour une question, une réponse sans code ou une lecture intermédiaire.\n\n\
         Référence IS :\n{LANGUAGE_REFERENCE}\n{chapters}\n\n\
         Catalogue des templates et fonctions intégrées : {catalogue}\n\
         Sections existantes : {sections:?}\n\
         Instances existantes (chemin, template) : {instances:?}\n\
         Fonctions existantes : {functions:?}\n\n\
         Pour les types et fonctions intégrés, consulte les signatures et exemples de BUILTINS.md \
         dans la référence, puis vérifie les noms disponibles dans le catalogue du projet.\n\
         Rappel IS : une section commence par global Nom {{ ... }}. Un template commence par \
         template Nom {{ ... }}, contient des déclarations attribute, alarm ou function, et \
         réserve var au corps des fonctions. Les chaînes utilisent des guillemets doubles.\n\
         Historique des échanges (JSON, du plus ancien au plus récent) : {history}\n\
         Utilise cet historique pour interpréter la demande du jour. Pour une modification, \
         prends le brouillon courant ci-dessous comme source de vérité, même si une proposition \
         précédente contient un code différent.\n\
         Périmètre : {scope}\nDemande utilisateur (chaîne JSON) : {request}\n",
        history = serde_json::json!(history),
        chapters = reference::CHAPTERS,
        catalogue = serde_json::json!(metadata),
        request = serde_json::json!(instruction),
        scope = target.map_or_else(
            || "Rends des déclarations complètes. Tu peux créer de nouveaux éléments ou redéfinir les templates, fonctions et sections globales existants concernés par la demande. Conserve leur nom, leur type de déclaration et le code étranger à la demande. Préserve les éléments intégrés, réservés ou verrouillés.".into(),
            EditTarget::prompt,
        ),
    )
}

#[derive(Debug, PartialEq)]
pub(crate) enum Proposal {
    Code(String, Option<String>),
    Clarification(String),
    Invalid { code: String, diagnostic: String },
}

/// Lit la réponse du modèle et accepte uniquement des déclarations IS complètes.
pub(crate) fn decode_proposal(
    response: &str,
    target: Option<&EditTarget>,
) -> Result<Proposal, String> {
    #[derive(Deserialize)]
    struct ModelResponse {
        code: String,
        message: String,
        #[serde(default)]
        summary: String,
    }

    let proposal: ModelResponse = serde_json::from_str(response)
        .map_err(|_| "Le modèle a renvoyé une proposition incomplète ou illisible.".to_string())?;
    let code = proposal.code.trim();
    if code.is_empty() && !proposal.message.trim().is_empty() {
        return Ok(Proposal::Clarification(proposal.message.trim().to_string()));
    }

    if code.is_empty() {
        return Err("Le modèle n'a renvoyé aucun code.".into());
    }

    // Conserve le candidat pour que le panneau puisse montrer la ligne signalée.
    let diagnostic = match crate::validation::parse_code(code) {
        Ok(statements) => {
            let declarations: std::collections::HashSet<_> =
                statements.iter().filter_map(declaration).collect();
            if declarations.is_empty() || declarations.len() != statements.len() {
                Some(
                    "La proposition doit contenir uniquement des déclarations IS distinctes."
                        .into(),
                )
            } else if target.is_some_and(|target| !target.matches(&declarations)) {
                Some("La proposition doit conserver le type et le nom de l’élément ouvert et toutes les déclarations du brouillon.".into())
            } else {
                None
            }
        }
        Err(error) => Some(error),
    };
    if let Some(diagnostic) = diagnostic {
        return Ok(Proposal::Invalid {
            code: format!("{code}\n"),
            diagnostic,
        });
    }
    Ok(Proposal::Code(
        format!("{code}\n"),
        crate::ai::agent::conversation::proposal_summary(&proposal.summary),
    ))
}

#[cfg(test)]
mod tests {
    use super::{
        decode_proposal, proposal_prompt, EditKind, EditTarget, Proposal, LANGUAGE_REFERENCE,
    };
    use crate::ai::agent::conversation::ConversationTurn;
    use crate::context::Context;

    #[test]
    /// Vérifie la transmission d’une clarification et la priorité du brouillon actuel.
    fn editor_proposal_transmet_la_clarification_et_le_brouillon_courant() {
        let history: Vec<ConversationTurn> = serde_json::from_value(serde_json::json!([
            {
                "instruction": "Modifier la vitesse",
                "type": "clarification",
                "clarification": "Quelle vitesse ?"
            },
            {
                "instruction": "Vingt",
                "type": "proposal",
                "code": "template CTA { attribute vitesse: int = 20; }",
                "diagnostic": null
            }
        ]))
        .unwrap();
        assert!(history.iter().all(ConversationTurn::is_valid));
        let context = Context::new();
        let draft = EditTarget {
            kind: EditKind::Template,
            name: "CTA".into(),
            code: "template CTA { attribute vitesse: int = 18; }".into(),
        };

        let prompt = proposal_prompt(
            "Utilise 25",
            &history,
            &context.snapshot(),
            &context.editor_metadata(),
            Some(&draft),
        );

        assert!(prompt.contains("Quelle vitesse ?"));
        assert!(prompt.contains("attribute vitesse: int = 20;"));
        assert!(prompt.contains(&draft.code));
        assert!(prompt.contains("Utilise 25"));
    }

    #[test]
    /// Vérifie le traitement des déclarations IS complètes.
    fn editor_proposal_accepte_des_declarations_completes() {
        let code = "global Ventilation { cta1: CTA; cta2: CTA; }";
        let response = serde_json::json!({ "code": code, "message": "" });
        assert_eq!(
            decode_proposal(&response.to_string(), None),
            Ok(Proposal::Code(format!("{code}\n"), None))
        );

        for invalid in [
            "template {",
            "global Incomplete {",
            "println(\"exécution\");",
        ] {
            let response = serde_json::json!({ "code": invalid, "message": "" });
            let Ok(Proposal::Invalid { code, diagnostic }) =
                decode_proposal(&response.to_string(), None)
            else {
                panic!("Proposition invalide non conservée : {invalid}");
            };
            assert_eq!(code.trim_end(), invalid);
            assert!(!diagnostic.is_empty());
        }
        assert!(decode_proposal("{\"code\":", None).is_err());
        assert_eq!(
            decode_proposal(r#"{"code":"","message":"Quel template utiliser ?"}"#, None),
            Ok(Proposal::Clarification("Quel template utiliser ?".into()))
        );
    }

    #[test]
    /// Vérifie qu’un brouillon peut couvrir plusieurs déclarations.
    fn editor_proposal_accepte_plusieurs_declarations_en_edition() {
        let target = EditTarget {
            kind: EditKind::Template,
            name: "Ventilation".into(),
            code: "template Ventilation {}".into(),
        };
        let response = |code| serde_json::json!({ "code": code, "message": "" }).to_string();
        let changed = "template Ventilation { attribute active: bool = true; }";
        assert_eq!(
            decode_proposal(&response(changed), Some(&target)),
            Ok(Proposal::Code(format!("{changed}\n"), None))
        );
        let combined =
            "template Ventilation {} function adjust() {} global Plant { fan: Ventilation; }";
        assert_eq!(
            decode_proposal(&response(combined), Some(&target)),
            Ok(Proposal::Code(format!("{combined}\n"), None))
        );
        let expanded_draft = EditTarget {
            code: combined.into(),
            ..target
        };
        for code in [
            "template Autre {}",
            "function Ventilation() {}",
            "template Ventilation {} function adjust() {}",
            "template Ventilation {} template Ventilation {}",
            "template Ventilation {} println(\"test\");",
        ] {
            assert!(matches!(
                decode_proposal(&response(code), Some(&expanded_draft)),
                Ok(Proposal::Invalid { .. })
            ));
        }
    }

    #[test]
    /// Vérifie que les exemples de référence sont acceptés par le parseur IS.
    fn editor_proposal_exemples_de_la_reference_valides() {
        let reference = LANGUAGE_REFERENCE.replace("\r\n", "\n");
        let examples: Vec<_> = reference
            .split("```is\n")
            .skip(1)
            .filter_map(|block| block.split_once("```").map(|(source, _)| source))
            .collect();
        assert!(!examples.is_empty());
        for example in examples {
            crate::validation::parse_code(example).unwrap();
        }
    }
}
