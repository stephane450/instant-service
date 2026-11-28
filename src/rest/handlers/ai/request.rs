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

//! Valide le contrat de proposition partagé entre l’éditeur IS, le Designer et l’Acquisition.
//! Les limites de texte, d’historique et de pièces jointes sont appliquées ici.

use super::ApiError;
use crate::ai::{
    agent::conversation::ConversationTurn,
    skills::{
        designer::{proposal::ProposalRevision, VisualReview},
        is_model::{EditTarget, CHATGPT_INSTRUCTION_LIMIT, OLLAMA_INSTRUCTION_LIMIT},
    },
};
use axum::http::StatusCode;
use base64::{engine::general_purpose::STANDARD, Engine};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
pub struct EditorProposalRequest {
    pub(super) instruction: String,
    #[serde(default)]
    pub(super) provider: Provider,
    #[serde(default)]
    pub(super) model: String,
    pub(super) target: Option<EditTarget>,
    #[serde(default)]
    pub(super) auto_action: bool,
    pub(super) view: Option<Value>,
    pub(super) library: Option<Value>,
    pub(super) visual_review: Option<VisualReview>,
    pub(super) revision: Option<ProposalRevision>,
    pub(super) active_faceplate: Option<String>,
    history: Option<Vec<ConversationTurn>>,
    #[serde(default)]
    pub(super) inspect_project: bool,
    #[serde(default)]
    attachments: Vec<EditorAttachment>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Provider {
    #[default]
    Ollama,
    Chatgpt,
}

/// Vérifie les limites selon le fournisseur et prépare les pièces jointes.
pub(super) fn validate_request(
    payload: &EditorProposalRequest,
) -> Result<(&str, &[ConversationTurn], Vec<Value>), ApiError> {
    let instruction = payload.instruction.trim();
    let limit = match payload.provider {
        Provider::Ollama => OLLAMA_INSTRUCTION_LIMIT,
        Provider::Chatgpt => CHATGPT_INSTRUCTION_LIMIT,
    };
    if instruction.is_empty() || instruction.chars().count() > limit {
        return Err((
            StatusCode::BAD_REQUEST,
            format!("Décris ta demande en 1 à {limit} caractères."),
        ));
    }
    if matches!(payload.provider, Provider::Ollama) && !payload.attachments.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Les pièces jointes sont disponibles avec ChatGPT.".into(),
        ));
    }
    let attachments = attachment_content(&payload.attachments)
        .map_err(|message| (StatusCode::BAD_REQUEST, message))?;

    if payload
        .revision
        .as_ref()
        .is_some_and(|revision| revision.code.is_empty() || revision.code.len() > 512 * 1024)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Proposition à retoucher invalide ou trop volumineuse.".into(),
        ));
    }
    let history = payload.history.as_deref().unwrap_or_default();
    if history.len() > 8 || history.iter().any(|turn| !turn.is_valid()) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Historique de conversation trop long.".into(),
        ));
    }

    Ok((instruction, history, attachments))
}

const ATTACHMENT_LIMIT: usize = 5;
const ATTACHMENT_BYTES: usize = 10 * 1024 * 1024;
const ATTACHMENT_TEXT_BYTES: usize = 256 * 1024;

#[derive(Deserialize)]
struct EditorAttachment {
    name: String,
    data: String,
}

/// Vérifie les fichiers reçus et les convertit en contenus transmis au fournisseur.
fn attachment_content(files: &[EditorAttachment]) -> Result<Vec<Value>, String> {
    if files.len() > ATTACHMENT_LIMIT {
        return Err("Ajoute au maximum 5 pièces jointes.".into());
    }
    let mut total = 0;
    let mut text_bytes = 0;
    let mut content = Vec::new();
    for file in files {
        if file.name.is_empty()
            || file.name.len() > 1024
            || file.name.contains(['/', '\\'])
            || file.name.chars().any(char::is_control)
        {
            return Err("Nom de pièce jointe invalide.".into());
        }
        if file.data.len() > ATTACHMENT_BYTES.div_ceil(3) * 4 {
            return Err("La taille totale des pièces jointes dépasse 10 Mio.".into());
        }
        let bytes = STANDARD
            .decode(&file.data)
            .map_err(|_| format!("Pièce jointe illisible : {}.", file.name))?;
        total += bytes.len();
        if total > ATTACHMENT_BYTES {
            return Err("La taille totale des pièces jointes dépasse 10 Mio.".into());
        }
        if bytes.is_empty() {
            return Err(format!("Pièce jointe vide : {}.", file.name));
        }

        let extension = file
            .name
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase());
        let part = match extension.as_deref() {
            Some("pdf") if bytes.starts_with(b"%PDF-") => json!({
                "type": "input_file",
                "filename": file.name,
                "file_data": format!("data:application/pdf;base64,{}", file.data)
            }),
            Some("png") if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => image_part("png", &file.data),
            Some("jpg" | "jpeg") if bytes.starts_with(b"\xff\xd8\xff") => {
                image_part("jpeg", &file.data)
            }
            Some("webp")
                if bytes.starts_with(b"RIFF")
                    && bytes.get(8..12).is_some_and(|tag| tag == b"WEBP") =>
            {
                image_part("webp", &file.data)
            }
            Some(
                "txt" | "md" | "is" | "csv" | "tsv" | "json" | "log" | "xml" | "yaml" | "yml"
                | "ini" | "sql",
            ) => {
                text_bytes += bytes.len();
                if text_bytes > ATTACHMENT_TEXT_BYTES {
                    return Err("La taille totale des fichiers texte dépasse 256 Kio.".into());
                }
                let text = std::str::from_utf8(&bytes)
                    .ok()
                    .filter(|text| !text.contains('\0'))
                    .ok_or_else(|| format!("Le fichier {} doit être en UTF-8.", file.name))?;
                json!({"type": "input_text", "text": format!("Pièce jointe {} :\n{text}", file.name)})
            }
            _ => {
                return Err(format!(
                    "Format de pièce jointe non pris en charge ou fichier invalide : {}.",
                    file.name
                ))
            }
        };
        content.push(part);
    }
    Ok(content)
}

/// Construit la partie image à partir du format vérifié et des données encodées.
fn image_part(format: &str, data: &str) -> Value {
    json!({"type": "input_image", "image_url": format!("data:image/{format};base64,{data}")})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_proposal_accepts_multiple_chatgpt_attachments() {
        let file = |name: &str, bytes: &[u8]| EditorAttachment {
            name: name.into(),
            data: STANDARD.encode(bytes),
        };
        let content = attachment_content(&[
            file("specification.is", b"template Pump {}"),
            file("diagram.pdf", b"%PDF-1.7"),
            file("screen.PNG", b"\x89PNG\r\n\x1a\n"),
        ])
        .unwrap();

        assert_eq!(content[0]["type"], "input_text");
        assert!(content[0]["text"]
            .as_str()
            .unwrap()
            .contains("template Pump {}"));
        assert_eq!(content[1]["type"], "input_file");
        assert_eq!(content[1]["filename"], "diagram.pdf");
        assert_eq!(content[2]["type"], "input_image");
        assert!(content[2]["image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        for extension in ["XML", "yaml", "yml", "ini", "sql"] {
            let name = format!("configuration.{extension}");
            let content = attachment_content(&[file(&name, b"original file text")]).unwrap();
            assert_eq!(content[0]["type"], "input_text");
            assert_eq!(
                content[0]["text"],
                format!("Pièce jointe {name} :\noriginal file text")
            );
        }
        assert!(attachment_content(&[file("invalid.pdf", b"template Pump {}")]).is_err());
        assert!(attachment_content(&[file("invalid.is", b"\xff")]).is_err());
        assert!(attachment_content(&[file(
            "too-long.txt",
            &vec![b'a'; ATTACHMENT_TEXT_BYTES + 1]
        )])
        .is_err());
    }
}
