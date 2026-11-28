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

//! Envoie une demande structurée à Responses et reconstitue la réponse depuis le flux SSE.
//!
//! Le contrat JSON strict est fourni par la compétence. La lecture assemble
//! les fragments et rend la réponse après réception de l’événement de fin
//! confirmé. Une erreur ou une fin prématurée est remontée à l’appelant.
//!
//! # Limites
//!
//! Le délai est de 60 secondes. Le tampon SSE est borné à 2 Mio et le texte
//! accumulé à 256 Kio.

use super::{api_error, ChatGptClient, ChatGptSession, RESOURCE};
use futures::StreamExt;
use reqwest::StatusCode;
use serde_json::Value;
use std::time::Duration;

/// Chaque appelant fournit le contrat de sortie qu'il sait interpréter.
pub(crate) struct StructuredRequest<'a> {
    pub model: &'a str,
    pub prompt: &'a str,
    pub attachments: &'a [Value],
    pub schema_name: &'a str,
    pub schema: Value,
}

impl ChatGptClient {
    /// Utilise les seuls modèles visibles pour le compte authentifié.
    pub(crate) async fn generate_structured(
        &self,
        session: &ChatGptSession,
        request: StructuredRequest<'_>,
    ) -> Result<String, String> {
        let StructuredRequest {
            model,
            prompt,
            attachments,
            schema_name,
            schema,
        } = request;
        let access = self.access_token(session, model).await?;
        let mut content = vec![serde_json::json!({"type": "input_text", "text": prompt})];
        content.extend_from_slice(attachments);
        let response = self
            .http
            .post(format!("{RESOURCE}/responses"))
            .timeout(Duration::from_secs(60))
            .bearer_auth(&access)
            .json(&serde_json::json!({
                "model": model,
                "input": [{"role": "user", "content": content}],
                "store": false,
                "stream": true,
                "text": {"format": {
                    "name": schema_name,
                    "type": "json_schema",
                    "strict": true,
                    "schema": schema,
                }},
            }))
            .send()
            .await
            .map_err(|_| "La requête à ChatGPT a échoué ou a dépassé le délai.".to_string())?;
        if !response.status().is_success() {
            let status = response.status();
            if status == StatusCode::UNAUTHORIZED {
                let mut data = session.data.lock().await;
                if data
                    .account
                    .as_ref()
                    .is_some_and(|account| account.tokens.access_token == access)
                {
                    data.account = None;
                }
            }
            return Err(api_error(status));
        }

        // Un texte partiel n'est exploitable qu'après l'événement de fin confirmé.
        let mut stream = response.bytes_stream();
        let mut buffer = Vec::new();
        let mut output = String::new();
        while let Some(chunk) = stream.next().await {
            buffer.extend_from_slice(
                &chunk.map_err(|_| "Le flux ChatGPT a été interrompu.".to_string())?,
            );
            if buffer.len() > 2 * 1024 * 1024 {
                return Err("La réponse ChatGPT dépasse la taille maximale.".into());
            }
            let mut consumed = 0;
            while let Some(end) = buffer[consumed..].iter().position(|byte| *byte == b'\n') {
                let end = consumed + end;
                let line = &buffer[consumed..end];
                consumed = end + 1;
                let Some(data) = line.strip_prefix(b"data:") else {
                    continue;
                };
                let event: serde_json::Value = match serde_json::from_slice(data) {
                    Ok(event) => event,
                    Err(_) => continue,
                };
                if apply_event(&event, &mut output)? {
                    return Ok(output);
                }
            }
            buffer.drain(..consumed);
        }
        Err("ChatGPT n'a pas confirmé la fin de la réponse.".into())
    }
}

/// Ajoute les fragments de texte et indique si le fournisseur a confirmé la fin.
fn apply_event(event: &serde_json::Value, output: &mut String) -> Result<bool, String> {
    match event["type"].as_str() {
        Some("response.output_text.delta") => {
            if let Some(delta) = event["delta"].as_str() {
                output.push_str(delta);
            }
            if output.len() > 256 * 1024 {
                return Err("La réponse ChatGPT dépasse la taille maximale.".into());
            }
        }
        Some("response.completed") if !output.is_empty() => return Ok(true),
        Some("response.completed") => return Err("ChatGPT n'a pas renvoyé de texte.".into()),
        Some("response.failed" | "response.incomplete" | "error") => {
            let code = event["response"]["error"]["code"]
                .as_str()
                .or(event["code"].as_str());
            return Err(match code {
                Some(
                    "subscription_sharing_usage_limit_exceeded"
                    | "subscription_sharing_usage_unavailable",
                ) => "Le forfait ChatGPT a atteint sa limite ou est indisponible.".into(),
                _ => "ChatGPT n'a pas pu terminer la réponse.".into(),
            });
        }
        _ => {}
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::apply_event;

    #[test]
    /// Vérifie qu’un fragment seul ne vaut pas confirmation de fin de réponse.
    fn chatgpt_responses_exige_la_fin_du_flux() {
        let mut output = String::new();
        assert_eq!(
            apply_event(
                &serde_json::json!({
                    "type": "response.output_text.delta", "delta": "proposition"
                }),
                &mut output
            ),
            Ok(false)
        );
        assert_eq!(output, "proposition");
        assert!(apply_event(
            &serde_json::json!({"type":"response.incomplete"}),
            &mut output
        )
        .is_err());
        assert_eq!(
            apply_event(
                &serde_json::json!({"type":"response.completed"}),
                &mut output
            ),
            Ok(true)
        );
    }
}
