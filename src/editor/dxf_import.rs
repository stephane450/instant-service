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

//! Sessions d'import de fond de plan DXF du designer.
//!
//! L'import se fait en deux temps. L'ouverture lit le fichier une seule fois et garde le
//! dessin déplié en mémoire dans une session ; le designer enchaîne ensuite autant
//! d'aperçus que nécessaire en ne renvoyant que la recette, puis fige le résultat en image.
//! Relire un plan de 200 Mo à chaque case cochée prendrait plusieurs secondes ; le rendre
//! depuis la session prend quelques dizaines de millisecondes.
//!
//! Un dessin en session pèse jusqu'à quelques centaines de mégaoctets : chaque utilisateur
//! n'a qu'une session, remplacée à la réouverture, les sessions inactives expirent, et leur
//! nombre total est plafonné.

use super::service::{ErrorKind, ServiceError};
use crate::dxf::{self, Drawing, Frame, Picked, Recipe};
use crate::lock::Mutex;
use base64::Engine;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Inactivité au-delà de laquelle une session est libérée.
const SESSION_TTL: Duration = Duration::from_secs(15 * 60);
/// Nombre maximal de sessions simultanées, tous utilisateurs confondus.
const MAX_SESSIONS: usize = 4;
/// Distance de capture maximale acceptée pour la désignation, en unités d'affichage.
const MAX_PICK_TOLERANCE: f64 = 50.0;

struct Session {
    owner: String,
    drawing: Arc<Drawing>,
    last_used: Instant,
}

static SESSIONS: Mutex<BTreeMap<String, Session>> = Mutex::new(BTreeMap::new());

/// Réponse à l'ouverture : de quoi composer le dialogue de nettoyage.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Opened {
    pub(crate) session: String,
    pub(crate) summary: serde_json::Value,
    /// Recette proposée pour un premier import ; un réimport garde la sienne.
    pub(crate) recipe: Recipe,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Preview {
    pub(crate) svg: String,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) frame: Option<Frame>,
    pub(crate) primitives: usize,
    pub(crate) texts: usize,
    pub(crate) missing_layers: Vec<String>,
    pub(crate) missing_blocks: Vec<String>,
}

/// Fond de plan figé, prêt à être posé dans la vue.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Finalized {
    /// Image SVG en data URL, intégrée telle quelle au JSON de la vue.
    pub(crate) image_data: String,
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// Recette à enregistrer avec l'image : cadre figé et calques connus mis à jour.
    pub(crate) recipe: Recipe,
    pub(crate) bytes: usize,
}

fn not_found() -> ServiceError {
    (ErrorKind::NotFound, "La session d'import a expiré : rouvrez le fichier DXF.".to_string())
}

/// Retire les sessions expirées. Les dessins sont rendus à l'appelant pour être libérés
/// hors du verrou : la libération d'un gros dessin n'est pas instantanée.
fn purge(sessions: &mut BTreeMap<String, Session>) -> Vec<Session> {
    let expired: Vec<String> = sessions.iter().filter(|(_, s)| s.last_used.elapsed() > SESSION_TTL).map(|(id, _)| id.clone()).collect();
    expired.into_iter().filter_map(|id| sessions.remove(&id)).collect()
}

/// Dessin d'une session de l'utilisateur, dont l'inactivité repart de zéro.
fn drawing(owner: &str, id: &str) -> Result<Arc<Drawing>, ServiceError> {
    let (drawing, _released) = {
        let mut sessions = SESSIONS.lock().unwrap();
        let released = purge(&mut sessions);
        let session = sessions.get_mut(id).filter(|s| s.owner == owner).ok_or_else(not_found)?;
        session.last_used = Instant::now();
        (session.drawing.clone(), released)
    };
    Ok(drawing)
}

/// Lit un DXF et ouvre une session ; remplace la session précédente de l'utilisateur.
///
/// Opération longue (plus d'une seconde sur un gros plan) : à appeler hors de l'exécuteur
/// asynchrone.
pub(crate) fn open(owner: &str, file_name: &str, content: &[u8]) -> Result<Opened, ServiceError> {
    // La place est vérifiée avant la lecture, pour ne pas lire en vain un plan de 200 Mo.
    let previous = {
        let mut sessions = SESSIONS.lock().unwrap();
        let mut released = purge(&mut sessions);
        released.extend(take_owned(&mut sessions, owner));
        if sessions.len() >= MAX_SESSIONS {
            return Err((
                ErrorKind::Conflict,
                "Trop d'imports DXF sont en cours sur le serveur : réessayez dans quelques minutes.".to_string(),
            ));
        }
        released
    };
    drop(previous);

    let started = Instant::now();
    let drawing = dxf::read(content).map_err(|error| match error {
        dxf::ReadError::Io(_) => (ErrorKind::Internal, error.to_string()),
        _ => (ErrorKind::Invalid, error.to_string()),
    })?;
    println!(
        "[DXF] {file_name} lu en {:.2} s : {} primitives, {} textes, {:.1} Mo en mémoire",
        started.elapsed().as_secs_f64(),
        drawing.cache.prims.len(),
        drawing.cache.texts.len(),
        drawing.cache.bytes() as f64 / 1048576.0
    );
    let summary = serde_json::to_value(drawing.summary()).map_err(|error| (ErrorKind::Internal, error.to_string()))?;
    let recipe = Recipe::for_drawing(&drawing, file_name);
    let id = uuid::Uuid::new_v4().to_string();

    let mut sessions = SESSIONS.lock().unwrap();
    // Deux ouvertures simultanées ont pu passer le contrôle de place : on revérifie.
    let replaced = take_owned(&mut sessions, owner);
    if sessions.len() >= MAX_SESSIONS {
        return Err((ErrorKind::Conflict, "Trop d'imports DXF sont en cours sur le serveur : réessayez dans quelques minutes.".to_string()));
    }
    sessions.insert(id.clone(), Session { owner: owner.to_string(), drawing: Arc::new(drawing), last_used: Instant::now() });
    drop(sessions);
    drop(replaced);
    Ok(Opened { session: id, summary, recipe })
}

fn take_owned(sessions: &mut BTreeMap<String, Session>, owner: &str) -> Vec<Session> {
    let ids: Vec<String> = sessions.iter().filter(|(_, s)| s.owner == owner).map(|(id, _)| id.clone()).collect();
    ids.into_iter().filter_map(|id| sessions.remove(&id)).collect()
}

pub(crate) fn preview(owner: &str, id: &str, recipe: Recipe) -> Result<Preview, ServiceError> {
    let drawing = drawing(owner, id)?;
    let rendered = dxf::render(&drawing, &recipe.sanitized());
    Ok(Preview {
        svg: rendered.svg,
        width: rendered.width,
        height: rendered.height,
        frame: rendered.frame,
        primitives: rendered.primitives,
        texts: rendered.texts,
        missing_layers: rendered.missing_layers,
        missing_blocks: rendered.missing_blocks,
    })
}

/// Élément sous le point `at` de l'aperçu rendu avec la même recette.
pub(crate) fn pick(owner: &str, id: &str, recipe: Recipe, at: [f64; 2], tolerance: f64) -> Result<Option<Picked>, ServiceError> {
    if !at.iter().all(|v| v.is_finite()) {
        return Err((ErrorKind::BadRequest, "Point de désignation invalide.".to_string()));
    }
    let drawing = drawing(owner, id)?;
    let tolerance = if tolerance.is_finite() { tolerance.clamp(0.0, MAX_PICK_TOLERANCE) } else { 5.0 };
    Ok(dxf::pick(&drawing, &recipe.sanitized(), at, tolerance))
}

/// Fige le fond de plan : l'image finale et la recette qui permettra de la refaire.
pub(crate) fn finalize(owner: &str, id: &str, recipe: Recipe) -> Result<Finalized, ServiceError> {
    let drawing = drawing(owner, id)?;
    let mut recipe = recipe.sanitized();
    let rendered = dxf::render(&drawing, &recipe);
    let Some(frame) = rendered.frame else {
        return Err((ErrorKind::Invalid, "Rien n'est visible avec ces réglages : réaffichez au moins un calque.".to_string()));
    };
    // Le cadre est figé dans la recette : un réimport, même avec d'autres calques masqués,
    // retombera exactement au même endroit sous les éléments du synoptique.
    recipe.frame = Some(frame);
    recipe.known_layers = drawing.cache.layers.iter().filter(|l| l.count > 0).map(|l| l.name.clone()).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(rendered.svg.as_bytes());
    Ok(Finalized {
        image_data: format!("data:image/svg+xml;base64,{encoded}"),
        width: rendered.width,
        height: rendered.height,
        recipe,
        bytes: rendered.svg.len(),
    })
}

/// Libère la session ; sans effet si elle a déjà expiré.
pub(crate) fn close(owner: &str, id: &str) {
    let released = {
        let mut sessions = SESSIONS.lock().unwrap();
        let mut released = purge(&mut sessions);
        if sessions.get(id).is_some_and(|s| s.owner == owner) {
            released.extend(sessions.remove(id));
        }
        released
    };
    drop(released);
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAN: &str = "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nMURS\n10\n0\n20\n0\n11\n100\n21\n50\n0\nENDSEC\n0\nEOF\n";

    #[test]
    fn a_session_belongs_to_its_owner_and_is_replaced_on_reopen() {
        let first = open("dxf-test-alice", "plan.dxf", PLAN.as_bytes()).unwrap();
        assert_eq!(first.recipe.source_file, "plan.dxf");
        assert!(preview("dxf-test-bob", &first.session, first.recipe.clone()).is_err());
        let shown = preview("dxf-test-alice", &first.session, first.recipe.clone()).unwrap();
        assert_eq!(shown.primitives, 1);

        let second = open("dxf-test-alice", "plan-b.dxf", PLAN.as_bytes()).unwrap();
        assert_eq!(preview("dxf-test-alice", &first.session, first.recipe.clone()).err().unwrap().0, ErrorKind::NotFound);

        let done = finalize("dxf-test-alice", &second.session, second.recipe.clone()).unwrap();
        assert!(done.image_data.starts_with("data:image/svg+xml;base64,"));
        assert!(done.recipe.frame.is_some());
        assert_eq!(done.recipe.known_layers, vec!["MURS".to_string()]);

        close("dxf-test-alice", &second.session);
        assert!(preview("dxf-test-alice", &second.session, second.recipe).is_err());
    }

    #[test]
    fn an_unreadable_file_is_refused_without_a_session() {
        let error = open("dxf-test-carol", "photo.dxf", b"\x89PNG\r\n").err().unwrap();
        assert_eq!(error.0, ErrorKind::Invalid);
    }
}
