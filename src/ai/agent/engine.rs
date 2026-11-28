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

//! Exécute les générations structurées pour les compétences de l’assistant.
//!
//! La présence d’une connexion sélectionne ChatGPT et le modèle demandé. Sinon,
//! le moteur utilise le modèle configuré dans Ollama. La compétence fournit
//! le contrat JSON. ChatGPT reçoit les pièces jointes de la demande et la
//! capture de revue éventuelle. Ollama reçoit seulement cette capture.
//!
//! Après chaque appel, la compétence peut compléter le prompt et demander
//! une nouvelle génération. Elle fixe la condition d’arrêt de cette boucle.
//! Les clients des fournisseurs gèrent les délais réseau.
use super::super::{
    providers::chatgpt::{ChatGptSession, StructuredRequest},
    AiState,
};
use serde_json::Value;
use std::ops::ControlFlow;

pub(crate) struct Engine<'a> {
    pub ai: &'a AiState,
    pub connection: Option<&'a ChatGptSession>,
    pub model: &'a str,
    pub attachments: &'a [Value],
}

impl Engine<'_> {
    /// Répète la génération avec le prompt ajusté jusqu’à ce que la compétence rende son résultat.
    pub(crate) async fn run<T, E>(
        &self,
        mut prompt: String,
        schema_name: &str,
        schema: Value,
        image: Option<(&str, Value)>,
        mut step: impl FnMut(Result<String, String>, &mut String) -> ControlFlow<Result<T, E>>,
    ) -> Result<T, E> {
        let mut attachments = self.attachments.to_vec();
        if let Some((_, part)) = &image {
            attachments.push(part.clone());
        }
        loop {
            let result = match self.connection {
                Some(session) => {
                    self.ai
                        .chatgpt
                        .generate_structured(
                            session,
                            StructuredRequest {
                                model: self.model,
                                prompt: &prompt,
                                attachments: &attachments,
                                schema_name,
                                schema: schema.clone(),
                            },
                        )
                        .await
                }
                None => {
                    self.ai
                        .ollama
                        .generate_with_image(
                            &prompt,
                            schema.clone(),
                            image.as_ref().map(|(base64, _)| *base64),
                        )
                        .await
                }
            };
            if let ControlFlow::Break(result) = step(result, &mut prompt) {
                return result;
            }
        }
    }
}
