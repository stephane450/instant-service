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

//! Rendu SVG du dessin selon une recette, et désignation d'un élément de l'aperçu.
//!
//! Le SVG produit est un fond figé : il n'est jamais relu ni modifié, seulement affiché.
//! Tout est donc fait pour qu'il soit compact, car il voyage intégré au JSON de la vue :
//!
//! - les coordonnées sont des entiers en dixièmes d'unité d'affichage (le `viewBox` est dix
//!   fois plus grand que la taille affichée), relatives au point précédent dans un même
//!   sous-chemin ;
//! - les traits consécutifs de même couleur sont fusionnés en un seul `<path>`, en
//!   conservant l'ordre de tracé du fichier, qui décide de ce qui masque quoi ;
//! - les aplats consécutifs de même style partagent un groupe, mais gardent chacun leur
//!   chemin : fusionnés avec la règle pair-impair, deux aplats qui se chevauchent
//!   s'annuleraient ;
//! - les primitives entièrement hors du cadre sont omises.

use super::cache::{Cache, Kind, Prim, Text, BY_LAYER, NO_BLOCK, TYPE_NAMES};
use super::reader::Drawing;
use super::recipe::{Frame, Recipe, Resolved};
use serde::Serialize;
use std::fmt::Write;

/// Subdivision de l'unité d'affichage : les coordonnées sont arrondies au dixième.
const SUBDIVISION: f64 = 10.0;
/// Au-delà, un chemin de traits est clos et un nouveau commencé, pour ménager les moteurs
/// de rendu qui digèrent mal les attributs `d` de plusieurs mégaoctets.
const MAX_PATH_DATA: usize = 200_000;
/// Nombre maximal de sommets échantillonnés pour le cadre automatique.
const FRAME_SAMPLES: usize = 400_000;
/// Rapport entre la hauteur d'un caractère majuscule (hauteur DXF) et le corps de police.
const CAP_HEIGHT: f64 = 0.72;
/// Interligne d'un texte multiligne, en corps de police.
const LINE_SPACING: f64 = 1.2;
/// Opacité d'une hachure à motif rendue en aplat : assez pour la deviner, pas pour gêner.
const PATTERN_OPACITY: &str = "0.15";
/// Couleur substituée aux couleurs très claires, pensées pour le fond noir d'AutoCAD.
const DARKENED: u32 = 0x202020;

/// Résultat d'un rendu.
pub(crate) struct Rendered {
    pub(crate) svg: String,
    /// Taille affichée du SVG, en unités d'affichage.
    pub(crate) width: f64,
    pub(crate) height: f64,
    /// Cadre effectivement rendu ; absent quand rien n'est visible.
    pub(crate) frame: Option<Frame>,
    pub(crate) primitives: usize,
    pub(crate) texts: usize,
    /// Noms de la recette introuvables dans le dessin (après un réimport sur un autre indice).
    pub(crate) missing_layers: Vec<String>,
    pub(crate) missing_blocks: Vec<String>,
}

/// Élément désigné dans l'aperçu : ce qu'il faut masquer pour le faire disparaître.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Picked {
    pub(crate) layer: String,
    /// Bloc de premier niveau, absent pour une entité posée directement dans le plan.
    pub(crate) block: Option<String>,
    /// Type DXF d'origine.
    pub(crate) kind: String,
}

// ------------------------------------------------------------------ mise en page

/// Correspondance entre le repère du cache (relatif à l'origine du dessin) et l'affichage.
struct Layout {
    /// Cadre dans le repère du cache.
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    /// Unités d'affichage par unité de dessin.
    scale: f64,
    width: f64,
    height: f64,
    frame: Frame,
}

impl Layout {
    fn new(cache: &Cache, resolved: &Resolved, width: f64) -> Option<Layout> {
        let [ox, oy] = cache.origin;
        let (x0, y0, x1, y1) = match resolved.frame {
            Some(f) => (f.x0 - ox, f.y0 - oy, f.x1 - ox, f.y1 - oy),
            None => auto_frame(cache, resolved)?,
        };
        let scale = width / (x1 - x0);
        if !scale.is_finite() || scale <= 0.0 {
            return None;
        }
        Some(Layout {
            x0,
            y0,
            x1,
            y1,
            scale,
            width,
            height: (y1 - y0) * scale,
            frame: Frame { x0: x0 + ox, y0: y0 + oy, x1: x1 + ox, y1: y1 + oy },
        })
    }

    /// Abscisse affichée, en dixièmes.
    fn x(&self, x: f32) -> i64 {
        ((x as f64 - self.x0) * self.scale * SUBDIVISION).round() as i64
    }

    /// Ordonnée affichée, en dixièmes : l'axe vertical du SVG descend.
    fn y(&self, y: f32) -> i64 {
        ((self.y1 - y as f64) * self.scale * SUBDIVISION).round() as i64
    }

    /// Point de l'aperçu (unités d'affichage) ramené dans le repère du cache.
    fn to_drawing(&self, at: [f64; 2]) -> [f64; 2] {
        [self.x0 + at[0] / self.scale, self.y1 - at[1] / self.scale]
    }

    fn overlaps(&self, min: [f32; 2], max: [f32; 2]) -> bool {
        (max[0] as f64) >= self.x0 && (min[0] as f64) <= self.x1 && (max[1] as f64) >= self.y0 && (min[1] as f64) <= self.y1
    }
}

/// Cadre automatique : emprise des éléments visibles, débarrassée des valeurs extrêmes.
///
/// Un plan contient presque toujours quelques entités égarées très loin du dessin (reste
/// de copier-coller, point d'origine d'un bloc). Une emprise brute réduirait le plan utile
/// à un timbre-poste ; on retient donc les quantiles 0,1 % et 99,9 % des sommets visibles,
/// puis une marge de 2 %.
fn auto_frame(cache: &Cache, resolved: &Resolved) -> Option<(f64, f64, f64, f64)> {
    let visible_prims = || cache.prims.iter().filter(|p| resolved.shows(p.layer, p.block, p.source));
    let visible_texts = || cache.texts.iter().filter(|t| resolved.texts && resolved.shows(t.layer, t.block, t.source));
    let total = visible_prims().map(|p| p.len as usize).sum::<usize>() + visible_texts().count();
    let stride = (total / FRAME_SAMPLES).max(1);
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    let points = visible_prims().flat_map(|p| cache.prim_points(p).iter().copied()).chain(visible_texts().map(|t| t.at));
    for (index, p) in points.filter(|p| !p[0].is_nan()).enumerate() {
        if index % stride == 0 {
            xs.push(p[0]);
            ys.push(p[1]);
        }
    }
    if xs.is_empty() {
        return None;
    }
    let (x0, x1) = (quantile(&mut xs, 0.001), quantile(&mut xs, 0.999));
    let (y0, y1) = (quantile(&mut ys, 0.001), quantile(&mut ys, 0.999));
    let size = (x1 - x0).max(y1 - y0);
    // Un dessin réduit à un point reçoit un cadre arbitraire d'une unité.
    let margin = if size > 0.0 { 0.02 * size } else { 0.5 };
    Some((x0 - margin, y0 - margin, x1 + margin, y1 + margin))
}

fn quantile(values: &mut [f32], q: f64) -> f64 {
    let k = ((values.len() - 1) as f64 * q).round() as usize;
    *values.select_nth_unstable_by(k, |a, b| a.total_cmp(b)).1 as f64
}

fn resolve_color(cache: &Cache, resolved: &Resolved, color: u32, layer: u16) -> u32 {
    // Une couleur imposée est un choix explicite : elle n'est jamais assombrie.
    if let Some(rgb) = resolved.layer_colors.get(layer as usize).copied().flatten() {
        return rgb;
    }
    let rgb = if color & BY_LAYER != 0 { cache.layers[layer as usize].rgb } else { color & 0xFF_FFFF };
    if resolved.darken_light_colors {
        let (r, g, b) = ((rgb >> 16) & 0xFF, (rgb >> 8) & 0xFF, rgb & 0xFF);
        if 0.2126 * r as f64 + 0.7152 * g as f64 + 0.0722 * b as f64 > 215.0 {
            return DARKENED;
        }
    }
    rgb
}

// ------------------------------------------------------------------ rendu

/// Rend le dessin selon la recette, à la largeur d'affichage qu'elle fixe.
pub(crate) fn render(drawing: &Drawing, recipe: &Recipe) -> Rendered {
    let cache = &drawing.cache;
    let resolved = Resolved::new(cache, recipe);
    let width = recipe.width;
    let Some(layout) = Layout::new(cache, &resolved, width) else {
        // Rien de visible : un SVG vide mais valide, pour que l'aperçu reste cohérent.
        let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.0}\" height=\"{width:.0}\"/>");
        return Rendered {
            svg,
            width,
            height: width,
            frame: None,
            primitives: 0,
            texts: 0,
            missing_layers: resolved.missing_layers,
            missing_blocks: resolved.missing_blocks,
        };
    };

    let (view_w, view_h) = ((layout.width * SUBDIVISION).round(), (layout.height * SUBDIVISION).round());
    let mut out = String::with_capacity(1 << 20);
    let _ = write!(
        out,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {view_w} {view_h}\" width=\"{:.1}\" height=\"{:.1}\" \
         fill=\"none\" stroke-linecap=\"round\" stroke-linejoin=\"round\" font-family=\"Arial,Helvetica,sans-serif\">\
         <rect width=\"{view_w}\" height=\"{view_h}\" fill=\"#{:06x}\"/>",
        layout.width, layout.height, resolved.background
    );
    out.push('\n');

    let mut writer = Writer { out, style: None, data: String::new(), stroke_width: resolved.stroke_width * SUBDIVISION };
    let mut primitives = 0;
    for prim in &cache.prims {
        if !resolved.shows(prim.layer, prim.block, prim.source) {
            continue;
        }
        let points = cache.prim_points(prim);
        let Some((min, max)) = bounds(points) else { continue };
        if !layout.overlaps(min, max) {
            continue;
        }
        let rgb = resolve_color(cache, &resolved, prim.color, prim.layer);
        let style = match prim.kind {
            Kind::Stroke => Style::Stroke(rgb),
            Kind::Point => Style::Point(rgb),
            Kind::Fill => Style::Fill(rgb),
            Kind::Pattern => Style::Pattern(rgb),
            Kind::Wipeout => Style::Fill(resolved.background),
        };
        writer.begin(style);
        trace(&mut writer.data, points, &layout, prim_is_closed(prim), prim.kind == Kind::Point);
        writer.end_primitive();
        primitives += 1;
    }
    writer.close();
    let mut out = writer.out;

    let mut texts = 0;
    if resolved.texts {
        for text in &cache.texts {
            if resolved.shows(text.layer, text.block, text.source) && write_text(&mut out, cache, &resolved, &layout, text) {
                texts += 1;
            }
        }
    }
    out.push_str("</svg>\n");
    Rendered {
        svg: out,
        width: layout.width,
        height: layout.height,
        frame: Some(layout.frame),
        primitives,
        texts,
        missing_layers: resolved.missing_layers,
        missing_blocks: resolved.missing_blocks,
    }
}

fn prim_is_closed(prim: &Prim) -> bool {
    prim.closed || matches!(prim.kind, Kind::Fill | Kind::Pattern | Kind::Wipeout)
}

fn bounds(points: &[[f32; 2]]) -> Option<([f32; 2], [f32; 2])> {
    let mut min = [f32::INFINITY; 2];
    let mut max = [f32::NEG_INFINITY; 2];
    for p in points.iter().filter(|p| !p[0].is_nan()) {
        min = [min[0].min(p[0]), min[1].min(p[1])];
        max = [max[0].max(p[0]), max[1].max(p[1])];
    }
    (min[0] <= max[0]).then_some((min, max))
}

/// Style de tracé ; deux primitives consécutives de même style partagent un élément SVG.
#[derive(Clone, Copy, PartialEq)]
enum Style {
    Stroke(u32),
    Point(u32),
    Fill(u32),
    Pattern(u32),
}

impl Style {
    fn is_area(self) -> bool {
        matches!(self, Style::Fill(_) | Style::Pattern(_))
    }
}

struct Writer {
    out: String,
    style: Option<Style>,
    /// Données de chemin en cours d'accumulation.
    data: String,
    stroke_width: f64,
}

impl Writer {
    fn begin(&mut self, style: Style) {
        if self.style == Some(style) {
            return;
        }
        self.close();
        match style {
            Style::Fill(rgb) => {
                let _ = write!(self.out, "<g fill=\"#{rgb:06x}\" fill-rule=\"evenodd\">");
            }
            Style::Pattern(rgb) => {
                let _ = write!(self.out, "<g fill=\"#{rgb:06x}\" fill-opacity=\"{PATTERN_OPACITY}\" fill-rule=\"evenodd\">");
            }
            Style::Stroke(_) | Style::Point(_) => {}
        }
        self.style = Some(style);
    }

    /// Les aplats gardent un chemin chacun ; les traits s'accumulent jusqu'à la limite.
    fn end_primitive(&mut self) {
        if self.style.is_some_and(Style::is_area) || self.data.len() > MAX_PATH_DATA {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.data.is_empty() {
            return;
        }
        let width = self.stroke_width;
        let _ = match self.style {
            Some(Style::Stroke(rgb)) => writeln!(self.out, "<path stroke=\"#{rgb:06x}\" stroke-width=\"{width:.1}\" d=\"{}\"/>", self.data),
            Some(Style::Point(rgb)) => {
                writeln!(self.out, "<path stroke=\"#{rgb:06x}\" stroke-width=\"{:.1}\" d=\"{}\"/>", width * 2.0, self.data)
            }
            Some(Style::Fill(_) | Style::Pattern(_)) => write!(self.out, "<path d=\"{}\"/>", self.data),
            None => Ok(()),
        };
        self.data.clear();
    }

    fn close(&mut self) {
        self.flush();
        if self.style.is_some_and(Style::is_area) {
            self.out.push_str("</g>\n");
        }
        self.style = None;
    }
}

/// Ajoute les sous-chemins d'une primitive : `M` absolu, puis déplacements relatifs.
///
/// Les sommets qui tombent sur le même dixième que le précédent sont omis : à l'échelle
/// d'un fond, c'est l'essentiel du gain sur les courbes finement discrétisées.
fn trace(data: &mut String, points: &[[f32; 2]], layout: &Layout, closed: bool, point: bool) {
    let mut pen: Option<(i64, i64)> = None;
    // Vrai juste après une lettre de commande : le nombre suivant n'a pas besoin de séparateur.
    let mut after_command = false;
    let mut segments_started = false;
    for p in points {
        if p[0].is_nan() {
            if closed && pen.is_some() {
                data.push('Z');
            }
            pen = None;
            continue;
        }
        let (x, y) = (layout.x(p[0]), layout.y(p[1]));
        match pen {
            None => {
                data.push('M');
                push_number(data, x, true);
                push_number(data, y, false);
                if point {
                    data.push_str("h0");
                }
                segments_started = false;
            }
            Some((px, py)) => {
                let (dx, dy) = (x - px, y - py);
                if dx == 0 && dy == 0 {
                    continue;
                }
                if !segments_started {
                    data.push('l');
                    segments_started = true;
                    after_command = true;
                }
                push_number(data, dx, after_command);
                push_number(data, dy, false);
                after_command = false;
            }
        }
        pen = Some((x, y));
    }
    if closed && pen.is_some() {
        data.push('Z');
    }
}

/// Écrit un entier ; le signe moins sert de séparateur, l'espace n'est ajouté qu'au besoin.
fn push_number(data: &mut String, value: i64, after_command: bool) {
    if !after_command && value >= 0 {
        data.push(' ');
    }
    let _ = write!(data, "{value}");
}

/// Écrit un texte s'il est assez grand pour être lu et touche le cadre.
fn write_text(out: &mut String, cache: &Cache, resolved: &Resolved, layout: &Layout, text: &Text) -> bool {
    let size = text.height as f64 * layout.scale / CAP_HEIGHT;
    if size < resolved.min_text_size {
        return false;
    }
    let lines: Vec<&str> = text.content.split('\n').collect();
    // Emprise approximative : on ne connaît pas la police, une demi-hauteur par caractère suffit
    // à décider si le texte peut toucher le cadre.
    let reach = text.height as f64 * (0.6 * lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64 + LINE_SPACING * lines.len() as f64 / CAP_HEIGHT);
    let reach = reach as f32;
    if !layout.overlaps([text.at[0] - reach, text.at[1] - reach], [text.at[0] + reach, text.at[1] + reach]) {
        return false;
    }
    let (x, y) = (layout.x(text.at[0]), layout.y(text.at[1]));
    let font = size * SUBDIVISION;
    let rgb = resolve_color(cache, resolved, text.color, text.layer);
    let _ = write!(out, "<text x=\"{x}\" y=\"{y}\" font-size=\"{font:.1}\" fill=\"#{rgb:06x}\"");
    match text.anchor % 3 {
        1 => out.push_str(" text-anchor=\"middle\""),
        2 => out.push_str(" text-anchor=\"end\""),
        _ => {}
    }
    let row = text.anchor / 3;
    match row {
        1 => out.push_str(" dominant-baseline=\"central\""),
        2 => out.push_str(" dominant-baseline=\"hanging\""),
        _ => {}
    }
    if text.rotation.abs() > 1e-4 {
        let _ = write!(out, " transform=\"rotate({:.2} {x} {y})\"", -(text.rotation as f64).to_degrees());
    }
    out.push('>');
    if lines.len() == 1 {
        push_escaped(out, lines[0]);
    } else {
        // Le point d'attache désigne le bloc de lignes entier : on remonte la première ligne
        // de ce qui dépasse sous lui (tout pour un ancrage bas, la moitié pour un ancrage centré).
        let extra = (lines.len() - 1) as f64 * LINE_SPACING;
        let first = match row {
            0 => -extra,
            1 => -extra / 2.0,
            _ => 0.0,
        };
        for (index, line) in lines.iter().enumerate() {
            let dy = if index == 0 { first } else { LINE_SPACING };
            let _ = write!(out, "<tspan x=\"{x}\"");
            if dy != 0.0 {
                let _ = write!(out, " dy=\"{dy:.2}em\"");
            }
            out.push('>');
            push_escaped(out, line);
            out.push_str("</tspan>");
        }
    }
    out.push_str("</text>\n");
    true
}

fn push_escaped(out: &mut String, text: &str) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            // Les caractères de contrôle sont interdits en XML et rendraient le SVG illisible.
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => out.push(c),
        }
    }
}

// ------------------------------------------------------------------ désignation

/// Retrouve l'élément visible sous un point de l'aperçu.
///
/// `at` est en unités d'affichage du rendu de la même recette, origine en haut à gauche ;
/// `tolerance` est la distance de capture, dans la même unité. Un trait ou un texte proche
/// l'emporte sur un aplat qui contient le point : on vise d'ordinaire un symbole, rarement
/// la hachure qui l'entoure. À égalité, l'élément tracé en dernier, donc au-dessus, gagne.
pub(crate) fn pick(drawing: &Drawing, recipe: &Recipe, at: [f64; 2], tolerance: f64) -> Option<Picked> {
    let cache = &drawing.cache;
    let resolved = Resolved::new(cache, recipe);
    let layout = Layout::new(cache, &resolved, recipe.width)?;
    let target = layout.to_drawing(at);
    let reach = tolerance.max(0.0) / layout.scale;

    // (distance, calque, bloc, type) du meilleur candidat
    let mut best: Option<(f64, u16, u32, u8)> = None;
    let mut area: Option<(u16, u32, u8)> = None;
    for prim in cache.prims.iter().filter(|p| resolved.shows(p.layer, p.block, p.source)) {
        let points = cache.prim_points(prim);
        let distance = distance_to(points, prim_is_closed(prim), target);
        if distance <= reach && best.is_none_or(|b| distance <= b.0) {
            best = Some((distance, prim.layer, prim.block, prim.source));
        }
        if matches!(prim.kind, Kind::Fill | Kind::Pattern | Kind::Wipeout) && contains(points, target) {
            area = Some((prim.layer, prim.block, prim.source));
        }
    }
    if resolved.texts {
        for text in cache.texts.iter().filter(|t| resolved.shows(t.layer, t.block, t.source)) {
            if text.height as f64 * layout.scale / CAP_HEIGHT < resolved.min_text_size {
                continue;
            }
            // Un texte touché compte comme à distance nulle : il l'emporte sur les traits.
            if text_contains(text, target, reach) {
                best = Some((0.0, text.layer, text.block, text.source));
            }
        }
    }
    let (layer, block, source) = best.map(|(_, l, b, s)| (l, b, s)).or(area)?;
    Some(Picked {
        layer: cache.layers[layer as usize].name.clone(),
        block: (block != NO_BLOCK).then(|| cache.blocks[block as usize].clone()),
        kind: TYPE_NAMES[source as usize].to_string(),
    })
}

/// Distance du point au tracé (segments de chaque boucle, fermeture comprise).
fn distance_to(points: &[[f32; 2]], closed: bool, target: [f64; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for boucle in points.split(|p| p[0].is_nan()) {
        let as_f64 = |p: &[f32; 2]| [p[0] as f64, p[1] as f64];
        match boucle {
            [] => {}
            [single] => best = best.min(segment_distance(as_f64(single), as_f64(single), target)),
            _ => {
                for pair in boucle.windows(2) {
                    best = best.min(segment_distance(as_f64(&pair[0]), as_f64(&pair[1]), target));
                }
                if closed {
                    best = best.min(segment_distance(as_f64(&boucle[boucle.len() - 1]), as_f64(&boucle[0]), target));
                }
            }
        }
    }
    best
}

fn segment_distance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    let (cx, cy) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (cx * cx + cy * cy).sqrt()
}

/// Appartenance selon la règle pair-impair, celle du rendu des aplats.
fn contains(points: &[[f32; 2]], target: [f64; 2]) -> bool {
    let mut inside = false;
    for boucle in points.split(|p| p[0].is_nan()) {
        let n = boucle.len();
        for i in 0..n {
            let (a, b) = (boucle[i], boucle[(i + n - 1) % n]);
            let (ax, ay, bx, by) = (a[0] as f64, a[1] as f64, b[0] as f64, b[1] as f64);
            if (ay > target[1]) != (by > target[1]) && target[0] < (bx - ax) * (target[1] - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
    }
    inside
}

/// Le point tombe-t-il dans l'emprise approximative du texte ?
fn text_contains(text: &Text, target: [f64; 2], reach: f64) -> bool {
    let height = text.height as f64;
    let lines: Vec<&str> = text.content.split('\n').collect();
    let chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f64;
    let width = 0.6 * height / CAP_HEIGHT * chars;
    let block = height * (1.0 + (lines.len() - 1) as f64 * LINE_SPACING / CAP_HEIGHT);
    // Point exprimé dans le repère du texte : abscisse le long de la ligne de base.
    let (sin, cos) = (text.rotation as f64).sin_cos();
    let (dx, dy) = (target[0] - text.at[0] as f64, target[1] - text.at[1] as f64);
    let (u, v) = (dx * cos + dy * sin, -dx * sin + dy * cos);
    let (u0, u1) = match text.anchor % 3 {
        1 => (-width / 2.0, width / 2.0),
        2 => (-width, 0.0),
        _ => (0.0, width),
    };
    let (v0, v1) = match text.anchor / 3 {
        1 => (-block / 2.0, block / 2.0),
        2 => (-block, 0.0),
        _ => (-0.3 * height, block),
    };
    u >= u0 - reach && u <= u1 + reach && v >= v0 - reach && v <= v1 + reach
}
