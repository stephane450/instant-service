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
//! Exploration du contexte runtime : résolution, recherche et pagination.
//! Ce service ne connaît ni les utilisateurs, ni Axum, ni les codes HTTP.
use super::{
    runtime::{child, children, is_measurement, node},
    BrowseError, BrowseQuery, BrowseResponse, Node, MAX_SCAN,
};
use crate::{ast::Value, context::Context};
use std::sync::Arc;
use crate::lock::Mutex;

const PAGE: usize = 100;

/// Recherche récursive bornée en nombre de nœuds et en profondeur, y compris les cycles.
fn scan(
    entries: Vec<(String, String, Value)>,
    path: &[String],
    q: &str,
    budget: &mut usize,
    out: &mut Vec<Node>,
    limited: &mut bool,
    measurement_fields: bool,
    declared_type: &dyn Fn(&[String]) -> Option<crate::ast::FieldType>,
) {
    for (segment, name, value) in entries {
        if *budget == 0 || path.len() >= 32 {
            *limited = true;
            break;
        }
        *budget -= 1;
        let mut path = path.to_vec();
        path.push(segment);
        let mut entry = node(name, path.clone(), &value);
        if let Some(field_type) = declared_type(&path) {
            entry.field_type = super::runtime::type_label(&field_type);
        }
        if measurement_fields && matches!(entry.name.as_str(), "emission_time" | "reception_time") {
            entry.value_format = Some("unix_microseconds");
        }
        if q.is_empty()
            || format!("{} {}", path.join("."), entry.field_type)
                .to_lowercase()
                .contains(q)
        {
            out.push(entry);
        }
        if !q.is_empty() {
            match children(&value) {
                Ok(entries) => scan(
                    entries,
                    &path,
                    q,
                    budget,
                    out,
                    limited,
                    is_measurement(&value),
                    declared_type,
                ),
                Err(_) => *limited = true,
            }
        }
    }
}

/// Lit un chemin exact depuis les mêmes racines et alias que le navigateur.
pub fn read_path(
    ctx: &Arc<Mutex<Context>>,
    path: Vec<String>,
) -> Result<(Node, String), BrowseError> {
    if path.is_empty() || path.len() > 32 || path.iter().any(|part| part.len() > 2048) {
        return Err(BrowseError::InvalidPath);
    }
    let snapshot = super::roots::snapshot(ctx)?;
    let path = super::roots::canonical_path(path, &snapshot.aliases);
    let mut value = snapshot
        .values
        .get(&path[0])
        .cloned()
        .ok_or(BrowseError::NotFound)?;
    let mut measurement_field = false;
    for segment in &path[1..] {
        measurement_field = is_measurement(&value);
        value = child(value, segment)?.ok_or(BrowseError::NotFound)?;
    }
    let name = path.last().unwrap().clone();
    let mut result = node(name, path.clone(), &value);
    if let Some(field_type) = snapshot.declared_type(&path) {
        result.field_type = super::runtime::type_label(&field_type);
    }
    if measurement_field && matches!(result.name.as_str(), "emission_time" | "reception_time") {
        result.value_format = Some("unix_microseconds");
    }
    Ok((result, chrono::Utc::now().to_rfc3339()))
}

/// Lit une branche ou recherche dans son sous-arbre sans bloquer les objets occupés.
pub fn browse(
    ctx: &Arc<Mutex<Context>>,
    query: BrowseQuery,
) -> Result<BrowseResponse, BrowseError> {
    let selection: Option<Vec<(Vec<String>, bool)>> = query
        .value_selection
        .as_deref()
        .map(serde_json::from_str)
        .transpose()
        .map_err(|_| BrowseError::InvalidPath)?;
    let path: Vec<String> = serde_json::from_str(query.path.as_deref().unwrap_or("[]"))
        .map_err(|_| BrowseError::InvalidPath)?;
    if path.len() > 32
        || path.iter().any(|v| v.len() > 2048)
        || query.q.as_ref().is_some_and(|q| q.len() > 256)
    {
        return Err(BrowseError::QueryTooLong);
    }
    let snapshot = super::roots::snapshot(ctx)?;
    let roots = &snapshot.values;
    let aliases = &snapshot.aliases;
    let path = super::roots::canonical_path(path, &aliases);
    let (entries, measurement_fields) = if let Some(root) = path.first() {
        let mut value = roots.get(root).cloned();
        for segment in &path[1..] {
            value = match value {
                Some(v) => child(v, segment)?,
                None => None,
            };
        }
        let value = value.ok_or(BrowseError::NotFound)?;
        (children(&value)?, is_measurement(&value))
    } else {
        (
            roots
                .iter()
                .map(|(k, v)| (k.clone(), k.clone(), v.clone()))
                .collect(),
            false,
        )
    };
    let mut nodes = vec![];
    let mut limited = entries.len() >= MAX_SCAN;
    let mut budget = MAX_SCAN;
    scan(
        entries,
        &path,
        &query.q.unwrap_or_default().trim().to_lowercase(),
        &mut budget,
        &mut nodes,
        &mut limited,
        measurement_fields,
        &|path| snapshot.declared_type(path),
    );
    // Les branches peuvent etre parcourues sans transmettre leurs valeurs.
    // La regle la plus proche permet d'exclure un enfant d'un parent selectionne.
    if let Some(selection) = selection {
        for node in &mut nodes {
            let selected = selection
                .iter()
                .filter(|(path, _)| node.path.starts_with(path))
                .max_by_key(|(path, _)| path.len())
                .is_some_and(|(_, selected)| *selected);
            if !selected {
                node.value = None;
                node.error = None;
            }
        }
    }
    let total = nodes.len();
    Ok(BrowseResponse {
        aliases: if path.is_empty() {
            aliases.clone()
        } else {
            Default::default()
        },
        path,
        nodes: nodes.into_iter().skip(query.offset).take(PAGE).collect(),
        total,
        limited,
        read_at: chrono::Utc::now().to_rfc3339(),
    })
}

#[cfg(test)]
mod tests;
