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

//! Recette d'import : l'ensemble des choix de nettoyage, enregistré avec le fond de plan.
//!
//! La recette désigne calques, blocs et types par leur **nom**, jamais par un index : elle
//! doit pouvoir être rejouée sur une autre version du même plan (nouvel indice), où les
//! index changent mais où les noms sont conservés. Elle mémorise aussi les calques connus
//! au moment de l'import, pour signaler ceux qu'un nouvel indice ajoute.
//!
//! Le cadre fixe la portion du dessin rendue. Une fois choisi, il ne bouge plus quand on
//! masque ou réaffiche des calques : les éléments du synoptique posés sur le fond restent
//! ainsi alignés d'une itération à l'autre et d'un réimport à l'autre.

use super::cache::{type_id, Cache, TYPE_NAMES};
use super::reader::Drawing;
use super::text_filter::TextFilter;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Fenêtre du dessin rendue, en coordonnées absolues du DXF.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Frame {
    pub(crate) x0: f64,
    pub(crate) y0: f64,
    pub(crate) x1: f64,
    pub(crate) y1: f64,
}

impl Frame {
    pub(crate) fn is_valid(&self) -> bool {
        [self.x0, self.y0, self.x1, self.y1].iter().all(|v| v.is_finite()) && self.x1 > self.x0 && self.y1 > self.y0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct Recipe {
    pub(crate) version: u32,
    /// Nom du fichier importé, pour mémoire : le fichier lui-même n'est pas conservé.
    pub(crate) source_file: String,
    pub(crate) hidden_layers: Vec<String>,
    /// Calques présents lors du dernier import, pour repérer ceux d'un nouvel indice.
    pub(crate) known_layers: Vec<String>,
    pub(crate) hidden_blocks: Vec<String>,
    pub(crate) hidden_types: Vec<String>,
    /// Cadre fixé ; absent, il est calculé sur les éléments visibles.
    pub(crate) frame: Option<Frame>,
    /// Largeur du SVG final en unités d'affichage : fixe la finesse des traits et l'arrondi.
    pub(crate) width: f64,
    pub(crate) stroke_width: f64,
    pub(crate) texts: bool,
    pub(crate) text_filter: TextFilter,
    /// Taille en dessous de laquelle un texte est omis, illisible à l'échelle du fond.
    pub(crate) min_text_size: f64,
    pub(crate) background: String,
    /// Rend en foncé les couleurs très claires, dessinées pour le fond noir d'AutoCAD.
    pub(crate) darken_light_colors: bool,
    /// Couleurs imposées par calque (nom → `#rrggbb`) : tout ce qui est tracé sur le calque
    /// prend cette couleur, quelle que soit celle choisie dans AutoCAD.
    pub(crate) layer_colors: BTreeMap<String, String>,
}

impl Default for Recipe {
    fn default() -> Self {
        Self {
            version: 1,
            source_file: String::new(),
            hidden_layers: Vec::new(),
            known_layers: Vec::new(),
            hidden_blocks: Vec::new(),
            // Les points sont des repères de construction, invisibles sur un plan imprimé.
            hidden_types: vec!["POINT".into()],
            frame: None,
            width: 3000.0,
            stroke_width: 0.6,
            texts: true,
            text_filter: TextFilter::default(),
            min_text_size: 3.0,
            background: "#ffffff".into(),
            darken_light_colors: true,
            layer_colors: BTreeMap::new(),
        }
    }
}

impl Recipe {
    /// Recette proposée au premier import : on reprend la visibilité décidée dans AutoCAD.
    pub(crate) fn for_drawing(drawing: &Drawing, source_file: &str) -> Recipe {
        let layers = &drawing.cache.layers;
        Recipe {
            source_file: source_file.to_string(),
            hidden_layers: layers.iter().filter(|l| l.frozen || l.off).map(|l| l.name.clone()).collect(),
            known_layers: layers.iter().map(|l| l.name.clone()).collect(),
            ..Recipe::default()
        }
    }

    /// Ramène les réglages numériques dans des bornes raisonnables : la recette vient du
    /// navigateur ou d'une vue enregistrée, elle n'est pas digne de confiance.
    pub(crate) fn sanitized(mut self) -> Recipe {
        let clamp = |v: f64, min: f64, max: f64, default: f64| if v.is_finite() { v.clamp(min, max) } else { default };
        self.width = clamp(self.width, 200.0, 20_000.0, 3000.0);
        self.stroke_width = clamp(self.stroke_width, 0.05, 20.0, 0.6);
        self.min_text_size = clamp(self.min_text_size, 0.0, 200.0, 3.0);
        if parse_color(&self.background).is_none() {
            self.background = "#ffffff".into();
        }
        self.frame = self.frame.filter(Frame::is_valid);
        self.layer_colors.retain(|_, color| parse_color(color).is_some());
        self
    }
}

/// Recette traduite en index sur un dessin donné.
pub(crate) struct Resolved {
    pub(crate) hidden_layers: Vec<bool>,
    pub(crate) hidden_blocks: Vec<bool>,
    pub(crate) hidden_types: Vec<bool>,
    pub(crate) frame: Option<Frame>,
    pub(crate) background: u32,
    pub(crate) stroke_width: f64,
    visible_texts: Vec<bool>,
    pub(crate) min_text_size: f64,
    pub(crate) darken_light_colors: bool,
    /// Couleur imposée de chaque calque, par index.
    pub(crate) layer_colors: Vec<Option<u32>>,
    /// Noms de la recette absents du dessin : à signaler après un réimport.
    pub(crate) missing_layers: Vec<String>,
    pub(crate) missing_blocks: Vec<String>,
}

impl Resolved {
    pub(crate) fn new(cache: &Cache, recipe: &Recipe) -> Resolved {
        let mut hidden_layers = vec![false; cache.layers.len()];
        let mut missing_layers = Vec::new();
        for name in &recipe.hidden_layers {
            match cache.layer_named(name) {
                Some(id) => hidden_layers[id as usize] = true,
                None => missing_layers.push(name.clone()),
            }
        }
        let mut layer_colors = vec![None; cache.layers.len()];
        for (name, color) in &recipe.layer_colors {
            let Some(rgb) = parse_color(color) else { continue };
            match cache.layer_named(name) {
                Some(id) => layer_colors[id as usize] = Some(rgb),
                None if !missing_layers.contains(name) => missing_layers.push(name.clone()),
                None => {}
            }
        }
        let mut hidden_blocks = vec![false; cache.blocks.len()];
        let mut missing_blocks = Vec::new();
        for name in &recipe.hidden_blocks {
            match cache.block_named(name) {
                Some(id) => hidden_blocks[id as usize] = true,
                None => missing_blocks.push(name.clone()),
            }
        }
        let mut hidden_types = vec![false; TYPE_NAMES.len()];
        for name in &recipe.hidden_types {
            if TYPE_NAMES.contains(&name.as_str()) {
                hidden_types[type_id(name) as usize] = true;
            }
        }
        let mut resolved = Resolved {
            hidden_layers,
            hidden_blocks,
            hidden_types,
            frame: recipe.frame.filter(Frame::is_valid),
            background: parse_color(&recipe.background).unwrap_or(0xFFFFFF),
            stroke_width: recipe.stroke_width,
            visible_texts: Vec::new(),
            min_text_size: recipe.min_text_size,
            darken_light_colors: recipe.darken_light_colors,
            layer_colors,
            missing_layers,
            missing_blocks,
        };
        // Le cadrage automatique parcourt les textes deux fois avant le dessin.
        // Mémoriser la décision par index évite de répéter les comparaisons de chaînes.
        // La taille en pixels dépend du cadre et reste donc du ressort du rendu.
        if recipe.texts {
            let accepts = recipe.text_filter.predicate();
            resolved.visible_texts = cache
                .texts
                .iter()
                .map(|t| resolved.shows(t.layer, t.block, t.source) && accepts(&t.content))
                .collect();
        }
        resolved
    }

    /// Même sélection pour le cadre, le SVG et le pointage. Quand les textes sont
    /// masqués globalement, le masque vide interrompt immédiatement le parcours.
    pub(super) fn texts<'a>(
        &'a self,
        cache: &'a Cache,
    ) -> impl Iterator<Item = &'a super::cache::Text> {
        self.visible_texts
            .iter()
            .zip(&cache.texts)
            .filter_map(|(&visible, text)| visible.then_some(text))
    }

    pub(crate) fn shows(&self, layer: u16, block: u32, source: u8) -> bool {
        !self.hidden_layers.get(layer as usize).copied().unwrap_or(false)
            && !self.hidden_blocks.get(block as usize).copied().unwrap_or(false)
            && !self.hidden_types.get(source as usize).copied().unwrap_or(false)
    }
}

pub(crate) fn parse_color(text: &str) -> Option<u32> {
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6).then(|| u32::from_str_radix(hex, 16).ok()).flatten()
}

// ------------------------------------------------------------------ résumé du dessin

/// Ce que le designer présente pour choisir quoi garder.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Summary<'a> {
    pub(crate) version: &'a str,
    pub(crate) units: &'a str,
    pub(crate) layers: Vec<LayerSummary<'a>>,
    pub(crate) types: Vec<Count>,
    pub(crate) blocks: Vec<Count>,
    pub(crate) primitives: usize,
    pub(crate) texts: usize,
    pub(crate) report: &'a super::reader::Report,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LayerSummary<'a> {
    pub(crate) name: &'a str,
    pub(crate) color: String,
    pub(crate) count: usize,
    pub(crate) frozen: bool,
    pub(crate) off: bool,
}

#[derive(Serialize)]
pub(crate) struct Count {
    pub(crate) name: String,
    pub(crate) count: usize,
}

impl Drawing {
    pub(crate) fn summary(&self) -> Summary<'_> {
        let cache = &self.cache;
        let mut per_type = vec![0usize; TYPE_NAMES.len()];
        for prim in &cache.prims {
            per_type[prim.source as usize] += 1;
        }
        for text in &cache.texts {
            per_type[text.source as usize] += 1;
        }
        let types = TYPE_NAMES
            .iter()
            .zip(per_type)
            .filter(|(_, count)| *count > 0)
            .map(|(name, count)| Count { name: name.to_string(), count })
            .collect();
        // Les blocs les plus insérés d'abord : ce sont eux qu'on cherche à exclure.
        let mut blocks: Vec<Count> = cache
            .blocks
            .iter()
            .zip(&cache.block_instances)
            .map(|(name, count)| Count { name: name.clone(), count: *count as usize })
            .collect();
        blocks.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.name.cmp(&b.name)));
        Summary {
            version: &self.version,
            units: &self.units,
            layers: cache
                .layers
                .iter()
                .filter(|l| l.count > 0)
                .map(|l| LayerSummary { name: &l.name, color: format!("#{:06x}", l.rgb), count: l.count, frozen: l.frozen, off: l.off })
                .collect(),
            types,
            blocks,
            primitives: cache.prims.len(),
            texts: cache.texts.len(),
            report: &self.report,
        }
    }
}
