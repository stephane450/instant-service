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

//! Recense les liaisons des faceplates et vérifie que le Viewer peut lire les champs du template.

use super::faceplates::FaceplateDefinition;
use crate::{ast::FieldType, context::Context};
use serde_json::Value;
use std::collections::BTreeSet;

/// Recense les chemins de template utilisés par le dessin et la définition.
pub(crate) fn binding_paths(
    source: &Value,
    definition: Option<&FaceplateDefinition>,
) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    collect_paths(source, false, &mut paths);
    if let Some(definition) = definition {
        paths.extend(
            definition
                .mappings
                .iter()
                .map(|mapping| mapping.template_field.clone()),
        );
        if let Some(binding) = &definition.state_binding {
            collect_paths(binding, false, &mut paths);
        }
    }
    paths
}

/// Construit les diagnostics de liaison pour les chemins inconnus ou non publiés.
pub(crate) fn binding_warnings(
    context: &Context,
    template: &str,
    source: &Value,
    definition: Option<&FaceplateDefinition>,
) -> Vec<String> {
    binding_paths(source, definition).into_iter().filter_map(|path| {
        match field_publication(context, template, &path) {
            Some(true) => None,
            Some(false) => Some(format!(
                "this.{path} utilise un champ non publié du template {template}. Le Viewer ne pourra pas lire sa valeur. Si tu souhaites l’exposer, ajoute published dans l’Éditeur IS puis déploie le template."
            )),
            None => Some(format!(
                "this.{path} ne correspond pas à un champ du template {template}. Vérifie ce binding."
            )),
        }
    }).collect()
}

/// Résout les segments d’un chemin et vérifie la publication de chacun.
fn field_publication(context: &Context, template: &str, path: &str) -> Option<bool> {
    let mut template = template;
    let mut published = true;
    let mut segments = path.split('.').peekable();
    while let Some(segment) = segments.next() {
        let field = context
            .external_field_definitions(context.templates.get(template)?)
            .into_iter()
            .find(|field| field.name == segment)?;
        published &= Context::is_published_field(&context.templates, template, segment);
        if segments.peek().is_some() {
            let FieldType::Template(name) = &field.field_type else {
                return None;
            };
            template = name;
        }
    }
    Some(published)
}

/// Parcourt le JSON pour extraire les références de liaison et les usages de this dans les expressions.
fn collect_paths(value: &Value, expression: bool, paths: &mut BTreeSet<String>) {
    match value {
        Value::Object(object) => {
            for (key, value) in object {
                collect_paths(
                    value,
                    expression
                        || matches!(
                            key.as_str(),
                            "variable" | "expression" | "defaultExpression" | "propertyExpressions"
                        ),
                    paths,
                );
            }
        }
        Value::Array(array) => {
            for value in array {
                collect_paths(value, expression, paths);
            }
        }
        Value::String(text) if expression => {
            let mut chars = text.char_indices().peekable();
            while let Some((start, ch)) = chars.next() {
                if ch == '\\' {
                    chars.next();
                } else if matches!(ch, '\'' | '"') {
                    while let Some((_, next)) = chars.next() {
                        if next == '\\' {
                            chars.next();
                        } else if next == ch {
                            break;
                        }
                    }
                } else if ch.is_ascii_alphabetic() || ch == '_' {
                    while chars
                        .next_if(|(_, next)| {
                            next.is_ascii_alphanumeric() || matches!(next, '_' | '.')
                        })
                        .is_some()
                    {}
                    let end = chars.peek().map_or(text.len(), |(position, _)| *position);
                    if let Some(path) = text[start..end].strip_prefix("this.") {
                        if !path.is_empty() {
                            paths.insert(path.to_owned());
                        }
                    }
                }
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// Vérifie que les champs non publiés sont signalés sans modification du template.
    fn editor_proposal_faceplate_reports_unpublished_fields_without_changing_them() {
        let mut context = Context::new();
        let ast = crate::validation::parse_code(
            "template Disjoncteur { attribute Ferme: bool = false; attribute published Disjoncte: bool = false; }"
        ).unwrap();
        crate::validation::validate_and_load_code(&mut context, &ast).unwrap();
        let view = serde_json::json!({ "shapes": [
            {"bindings": {"text": {"expression": "this.Ferme ? 'this.Ignore' : 'ouvert'"}}},
            {"bindings": {"visibility": {"expression": "this.Disjoncte || this.Inconnu"}}}
        ]});
        let warnings = binding_warnings(&context, "Disjoncteur", &view, None);
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("this.Ferme") && warnings[0].contains("non publié"));
        assert!(warnings[1].contains("this.Inconnu"));
        assert!(!Context::is_published_field(
            &context.templates,
            "Disjoncteur",
            "Ferme"
        ));
    }
}
