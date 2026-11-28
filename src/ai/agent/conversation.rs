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

//! Gère le fil de conversation de l’assistant pour une session utilisateur.
//!
//! Un tour associe une demande utilisateur à une seule réponse de l’assistant :
//! une réponse directe, une question de clarification ou une proposition. Il peut
//! aussi mentionner les éléments consultés. Le fil est partagé entre les compétences,
//! et chaque tour garde sa compétence d’origine. La lecture du fil, par le panneau
//! comme par le modèle, est filtrée selon les droits actuels de l’utilisateur.
//!
//! Une correction issue de la revue visuelle peut remplacer la dernière proposition
//! du Designer si elle correspond au candidat examiné, en conservant son résumé
//! lorsque la correction n’en fournit pas.
//!
//! # Limites
//!
//! - Historique serveur : les 8 derniers tours exploitables. Un nouveau tour
//!   chasse le plus ancien si la limite est atteinte.
//! - Historique fourni par le client : chaque demande est plafonnée par
//!   `CHATGPT_INSTRUCTION_LIMIT` (16 000 caractères). L’adaptateur REST borne
//!   séparément les nouvelles demandes selon le fournisseur.
//! - Contenu conservé par tour : 4 000 caractères pour une réponse directe,
//!   2 000 pour une clarification, 16 000 pour le code d’une proposition,
//!   2 000 pour son diagnostic et 1 200 pour son résumé. Le stockage tronque
//!   ces champs et la validation d’un tour fourni par le client refuse les dépassements.
//!
//! Les limites de longueur comptent les valeurs scalaires Unicode (`str::chars`).
use crate::ai::skills::is_model::CHATGPT_INSTRUCTION_LIMIT;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub(crate) enum Skill {
    IsModel,
    Designer,
    Acquisition,
}

impl Skill {
    /// Associe chaque compétence au droit requis pour revoir ses tours.
    fn right(self) -> &'static str {
        match self {
            Self::IsModel => "editor.view",
            Self::Designer => "designer.view",
            Self::Acquisition => "acquisition.view",
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct ConversationTurn {
    instruction: String,
    #[serde(flatten)]
    reply: ConversationReply,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    inspections: Vec<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ConversationReply {
    Answer {
        answer: String,
    },
    Clarification {
        clarification: String,
    },
    Proposal {
        code: String,
        diagnostic: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        summary: Option<String>,
    },
}

const PROPOSAL_SUMMARY_LIMIT: usize = 1200;

/// Prépare un résumé borné pour l’affichage et l’historique.
pub(crate) fn proposal_summary(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(PROPOSAL_SUMMARY_LIMIT).collect())
}

impl ConversationTurn {
    /// Conserve les champs utiles de la réponse et borne leur taille avant stockage.
    pub(crate) fn from_reply(instruction: &str, reply_json: &Value) -> Option<Self> {
        let text = |key: &str, limit| {
            reply_json
                .get(key)
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(|value| value.chars().take(limit).collect::<String>())
        };
        let reply = if let Some(answer) = text("answer", 4000) {
            ConversationReply::Answer { answer }
        } else if let Some(clarification) = text("clarification", 2000) {
            ConversationReply::Clarification { clarification }
        } else {
            ConversationReply::Proposal {
                code: text("code", 16000).or_else(|| {
                    reply_json
                        .get("faceplate")
                        .filter(|value| value.is_object())
                        .map(|_| String::new())
                })?,
                diagnostic: text("diagnostic", 2000),
                summary: text("summary", PROPOSAL_SUMMARY_LIMIT),
            }
        };
        let inspections = reply_json
            .get("inspections")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        Some(Self {
            instruction: instruction.to_owned(),
            reply,
            inspections,
        })
    }

    /// Identifie la proposition à corriger, même si son code a été tronqué dans l’historique.
    fn matches_proposal(&self, instruction: &str, candidate: &str) -> bool {
        self.instruction == instruction
            && matches!(&self.reply,
            ConversationReply::Proposal { code, .. } if candidate.starts_with(code))
    }

    /// Vérifie les tailles des champs lorsqu’un historique est fourni par le client.
    pub(crate) fn is_valid(&self) -> bool {
        self.instruction.chars().count() <= CHATGPT_INSTRUCTION_LIMIT
            && match &self.reply {
                ConversationReply::Answer { answer } => answer.chars().count() <= 4000,
                ConversationReply::Clarification { clarification } => {
                    clarification.chars().count() <= 2000
                }
                ConversationReply::Proposal {
                    code,
                    diagnostic,
                    summary,
                } => {
                    code.chars().count() <= 16000
                        && diagnostic
                            .as_ref()
                            .is_none_or(|text| text.chars().count() <= 2000)
                        && summary
                            .as_ref()
                            .is_none_or(|text| text.chars().count() <= PROPOSAL_SUMMARY_LIMIT)
                }
            }
    }
}

#[derive(Default)]
pub(crate) struct Conversation {
    turns: Vec<(Skill, ConversationTurn)>,
}

impl std::fmt::Debug for Conversation {
    /// Évite de révéler le contenu du fil dans les journaux de débogage.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Conversation")
            .finish_non_exhaustive()
    }
}

impl Conversation {
    /// Fournit au modèle les tours autorisés, indépendamment du module ouvert.
    pub(crate) fn history(&self, has_right: impl Fn(&str) -> bool) -> Vec<&ConversationTurn> {
        self.visible_turns(has_right)
            .map(|(_, turn)| turn)
            .collect()
    }

    /// Fournit au panneau les tours autorisés avec le module à afficher pour chacun.
    pub(crate) fn display_history(&self, has_right: impl Fn(&str) -> bool) -> Vec<Value> {
        self.visible_turns(has_right)
            .map(|(skill, turn)| {
                let mut entry = json!(turn);
                entry["module"] = json!(match skill {
                    Skill::IsModel => "editor",
                    Skill::Designer => "designer",
                    Skill::Acquisition => "acquisition",
                });
                entry
            })
            .collect()
    }

    /// Applique les droits courants du lecteur à tous les tours du fil partagé.
    fn visible_turns(
        &self,
        has_right: impl Fn(&str) -> bool,
    ) -> impl Iterator<Item = &(Skill, ConversationTurn)> {
        let editor = has_right(Skill::IsModel.right());
        let designer = has_right(Skill::Designer.right());
        let acquisition = has_right(Skill::Acquisition.right());
        self.turns.iter().filter(move |(skill, _)| match skill {
            Skill::IsModel => editor,
            Skill::Designer => designer,
            Skill::Acquisition => acquisition,
        })
    }

    /// Ajoute un tour exploitable et conserve au plus les huit plus récents.
    pub(crate) fn remember(&mut self, skill: Skill, instruction: &str, reply: Value) {
        let Some(turn) = ConversationTurn::from_reply(instruction, &reply) else {
            return;
        };
        if self.turns.len() == 8 {
            self.turns.remove(0);
        }
        self.turns.push((skill, turn));
    }

    /// Intègre une correction visuelle à la dernière proposition du Designer et conserve son résumé si nécessaire.
    pub(crate) fn revise_view(&mut self, instruction: &str, candidate: &str, reply: &Value) {
        if reply
            .get("code")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            return;
        }
        if let Some((Skill::Designer, turn)) = self.turns.last_mut() {
            if turn.matches_proposal(instruction, candidate) {
                if let Some(corrected) = ConversationTurn::from_reply(instruction, reply) {
                    let mut corrected = corrected;
                    if let (
                        ConversationReply::Proposal {
                            summary: previous, ..
                        },
                        ConversationReply::Proposal { summary, .. },
                    ) = (&turn.reply, &mut corrected.reply)
                    {
                        if summary.is_none() {
                            summary.clone_from(previous);
                        }
                    }
                    *turn = corrected;
                }
            }
        }
    }
}
