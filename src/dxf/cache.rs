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

//! Dessin déplié et compact, conservé entre deux rendus.
//!
//! Chaque primitive garde ce qui permet de la filtrer sans relire le fichier : calque
//! effectif, bloc de premier niveau, type DXF d'origine. Les sommets sont stockés en `f32`
//! relativement à l'origine du dessin : la précision reste inférieure au dixième de
//! millimètre sur un site de plusieurs kilomètres, pour un quart de la mémoire d'un
//! stockage en `f64` absolu. Sur un plan de 196 Mo, le cache occupe environ 40 Mo.

use super::geom::P2;
use std::collections::HashMap;

/// Marqueur de couleur « DuCalque », résolue au rendu pour suivre la couleur du calque.
pub(crate) const BY_LAYER: u32 = 0x8000_0000;

/// Bloc de premier niveau d'une primitive posée directement dans l'espace objet.
pub(crate) const NO_BLOCK: u32 = u32::MAX;

/// Manière de tracer une primitive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Stroke,
    /// Aplat : solide ou hachure pleine.
    Fill,
    /// Hachure à motif, rendue comme un aplat léger plutôt que trait par trait.
    Pattern,
    /// Masque AutoCAD : aplat de la couleur du fond, qui cache ce qui est dessous.
    Wipeout,
    Point,
}

/// Types DXF d'origine proposés au filtrage. Le contenu d'une cote porte le type
/// `DIMENSION` quel que soit son tracé, pour pouvoir masquer toutes les cotes d'un coup.
pub(crate) const TYPE_NAMES: &[&str] = &[
    "LINE", "LWPOLYLINE", "POLYLINE", "CIRCLE", "ARC", "ELLIPSE", "SPLINE", "HATCH", "SOLID",
    "WIPEOUT", "POINT", "TEXT", "MTEXT", "ATTRIB", "DIMENSION", "LEADER", "3DFACE", "INSERT",
];

pub(crate) fn type_id(name: &str) -> u8 {
    TYPE_NAMES.iter().position(|n| *n == name).unwrap_or(0) as u8
}

pub(crate) struct Layer {
    pub(crate) name: String,
    pub(crate) rgb: u32,
    pub(crate) frozen: bool,
    pub(crate) off: bool,
    /// Primitives et textes rattachés au calque après dépliage des blocs.
    pub(crate) count: usize,
}

pub(crate) struct Prim {
    /// Plage dans [`Cache::points`] ; les boucles d'une même primitive sont séparées par NaN.
    pub(crate) start: u32,
    pub(crate) len: u32,
    pub(crate) block: u32,
    pub(crate) color: u32,
    pub(crate) layer: u16,
    pub(crate) kind: Kind,
    pub(crate) closed: bool,
    pub(crate) source: u8,
}

pub(crate) struct Text {
    pub(crate) at: [f32; 2],
    pub(crate) height: f32,
    pub(crate) rotation: f32,
    /// Alignement : colonne (0 gauche, 1 centre, 2 droite) + 3 × ligne (0 bas, 1 milieu, 2 haut).
    pub(crate) anchor: u8,
    pub(crate) content: String,
    pub(crate) layer: u16,
    pub(crate) block: u32,
    pub(crate) color: u32,
    pub(crate) source: u8,
}

#[derive(Default)]
pub(crate) struct Cache {
    pub(crate) origin: P2,
    pub(crate) layers: Vec<Layer>,
    layer_index: HashMap<String, u16>,
    pub(crate) blocks: Vec<String>,
    /// Nombre d'insertions de chaque bloc dans l'espace objet.
    pub(crate) block_instances: Vec<u32>,
    block_index: HashMap<String, u32>,
    pub(crate) prims: Vec<Prim>,
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) texts: Vec<Text>,
}

impl Cache {
    pub(crate) fn layer_id(&mut self, name: &str) -> u16 {
        if let Some(&id) = self.layer_index.get(name) {
            return id;
        }
        // Au-delà de 65 535 calques, les suivants partagent le dernier : cas pathologique
        // qu'il vaut mieux dégrader que refuser.
        let id = self.layers.len().min(u16::MAX as usize) as u16;
        if (id as usize) == self.layers.len() {
            self.layers.push(Layer { name: name.to_string(), rgb: 0xFFFFFF, frozen: false, off: false, count: 0 });
        }
        self.layer_index.insert(name.to_string(), id);
        id
    }

    pub(crate) fn layer_named(&self, name: &str) -> Option<u16> {
        self.layer_index.get(name).copied()
    }

    pub(crate) fn block_id(&mut self, name: &str) -> u32 {
        if let Some(&id) = self.block_index.get(name) {
            return id;
        }
        let id = self.blocks.len() as u32;
        self.blocks.push(name.to_string());
        self.block_instances.push(0);
        self.block_index.insert(name.to_string(), id);
        id
    }

    pub(crate) fn block_named(&self, name: &str) -> Option<u32> {
        self.block_index.get(name).copied()
    }

    /// Ajoute une primitive faite d'une ou plusieurs boucles de points absolus.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_prim<L, I>(&mut self, layer: u16, color: u32, block: u32, source: u8, kind: Kind, closed: bool, loops: L)
    where
        L: IntoIterator<Item = I>,
        I: IntoIterator<Item = P2>,
    {
        let start = self.points.len();
        let [ox, oy] = self.origin;
        for (index, boucle) in loops.into_iter().enumerate() {
            if index > 0 {
                self.points.push([f32::NAN, f32::NAN]);
            }
            for p in boucle {
                if p[0].is_finite() && p[1].is_finite() {
                    self.points.push([(p[0] - ox) as f32, (p[1] - oy) as f32]);
                }
            }
        }
        // Une primitive sans sommet exploitable ou réduite à des séparateurs n'apporte rien.
        while self.points.len() > start && self.points.last().is_some_and(|p| p[0].is_nan()) {
            self.points.pop();
        }
        let len = self.points.len() - start;
        if len == 0 {
            return;
        }
        self.layers[layer as usize].count += 1;
        self.prims.push(Prim { start: start as u32, len: len as u32, block, color, layer, kind, closed, source });
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn push_text(&mut self, at: P2, height: f64, rotation: f64, anchor: u8, content: String, layer: u16, block: u32, color: u32, source: u8) {
        let [ox, oy] = self.origin;
        if !(at[0].is_finite() && at[1].is_finite() && height.is_finite() && height > 0.0) {
            return;
        }
        self.layers[layer as usize].count += 1;
        self.texts.push(Text {
            at: [(at[0] - ox) as f32, (at[1] - oy) as f32],
            height: height as f32,
            rotation: rotation as f32,
            anchor,
            content,
            layer,
            block,
            color,
            source,
        });
    }

    pub(crate) fn prim_points(&self, prim: &Prim) -> &[[f32; 2]] {
        &self.points[prim.start as usize..(prim.start + prim.len) as usize]
    }

    /// Mémoire occupée, pour la journalisation et les tests de non-régression.
    pub(crate) fn bytes(&self) -> usize {
        self.prims.capacity() * std::mem::size_of::<Prim>()
            + self.points.capacity() * std::mem::size_of::<[f32; 2]>()
            + self.texts.capacity() * std::mem::size_of::<Text>()
            + self.texts.iter().map(|t| t.content.capacity()).sum::<usize>()
    }
}
