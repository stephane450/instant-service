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

//! Lecture en flux d'un DXF ASCII et dépliage des blocs dans le cache.
//!
//! Le fichier est parcouru une seule fois, enregistrement par enregistrement (un
//! enregistrement court d'un code 0 au suivant). Les définitions de blocs, qui précèdent
//! toujours l'espace objet, sont gardées sous forme intermédiaire ; chaque entité de
//! l'espace objet est ensuite dépliée immédiatement dans le cache. Les définitions sont
//! libérées à la fin de la lecture : seul le cache survit.
//!
//! La lecture privilégie la robustesse : une entité incomplète ou inconnue est ignorée et
//! comptée dans le rapport, jamais fatale. Seuls un DXF binaire, un fichier qui n'est pas
//! un DXF ou un dessin démesuré interrompent l'import.

use super::cache::{type_id, Cache, Kind, BY_LAYER, NO_BLOCK, TYPE_NAMES};
use super::geom::{self, Aff, P2};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::PI;
use std::io::BufRead;

/// Nombre maximal de sommets après dépliage (environ 240 Mo de cache). Au-delà, le plan
/// n'est de toute façon plus exploitable comme fond de synoptique.
const MAX_POINTS: usize = 30_000_000;
/// Profondeur maximale d'imbrication des blocs : protège d'une référence circulaire.
const MAX_DEPTH: u32 = 32;
/// Nombre maximal de copies d'une insertion en réseau.
const MAX_ARRAY: u32 = 10_000;

#[derive(Debug)]
pub(crate) enum ReadError {
    Binary,
    NotDxf,
    TooLarge,
    Io(std::io::Error),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::Binary => write!(f, "Le DXF binaire n'est pas pris en charge : enregistrez le plan au format DXF ASCII."),
            ReadError::NotDxf => write!(f, "Le fichier n'est pas un DXF lisible."),
            ReadError::TooLarge => write!(f, "Le dessin déplié dépasse {} millions de sommets : allégez le plan avant de l'importer.", MAX_POINTS / 1_000_000),
            ReadError::Io(error) => write!(f, "Lecture du fichier impossible : {error}"),
        }
    }
}

/// Bilan de l'import, présenté à l'utilisateur pour qu'il sache ce qui manque.
#[derive(Default, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    /// Entités de l'espace objet converties, par type.
    pub(crate) converted: BTreeMap<String, usize>,
    /// Entités ignorées (espace objet et blocs), par motif.
    pub(crate) ignored: BTreeMap<String, usize>,
    pub(crate) missing_blocks: usize,
    pub(crate) too_deep: usize,
}

/// Dessin lu, prêt à être rendu autant de fois que nécessaire.
pub(crate) struct Drawing {
    pub(crate) cache: Cache,
    pub(crate) report: Report,
    pub(crate) version: String,
    pub(crate) units: String,
}

/// Lit un DXF ASCII complet.
pub(crate) fn read(input: impl BufRead) -> Result<Drawing, ReadError> {
    let mut reader = Reader::default();
    let mut lines = Lines { input, buf: Vec::new() };
    let mut record = Record::default();
    let mut started = false;
    let mut seen_section = false;
    while let Some(code) = lines.next()? {
        if !started && code.starts_with("AutoCAD Binary DXF") {
            return Err(ReadError::Binary);
        }
        let Some(value) = lines.next()? else { break };
        let Ok(code) = code.trim().parse::<i32>() else {
            // Une ligne de code illisible désynchronise la lecture : au début du fichier,
            // c'est que ce n'est pas un DXF ; plus loin, on abandonne l'enregistrement courant.
            if !seen_section {
                return Err(ReadError::NotDxf);
            }
            continue;
        };
        if code == 0 {
            if started {
                reader.handle(&record)?;
            }
            seen_section |= value == "SECTION";
            record.kind = value;
            record.pairs.clear();
            started = true;
            if record.kind == "EOF" {
                break;
            }
        } else {
            record.pairs.push((code, value));
        }
    }
    if started && record.kind != "EOF" {
        reader.handle(&record)?;
    }
    if !seen_section {
        return Err(ReadError::NotDxf);
    }
    let units = reader.units();
    let version = reader.header_value("$ACADVER").unwrap_or_default();
    Ok(Drawing { cache: reader.cache, report: reader.report, version, units })
}

// ------------------------------------------------------------------ lignes et enregistrements

struct Lines<R> {
    input: R,
    buf: Vec<u8>,
}

impl<R: BufRead> Lines<R> {
    fn next(&mut self) -> Result<Option<String>, ReadError> {
        self.buf.clear();
        if self.input.read_until(b'\n', &mut self.buf).map_err(ReadError::Io)? == 0 {
            return Ok(None);
        }
        while matches!(self.buf.last(), Some(b'\n' | b'\r')) {
            self.buf.pop();
        }
        // Depuis AutoCAD 2007 le DXF est en UTF-8 ; les fichiers plus anciens sont dans la
        // page de code Windows du poste qui les a produits, presque toujours Windows-1252.
        Ok(Some(match std::str::from_utf8(&self.buf) {
            Ok(text) => text.to_owned(),
            Err(_) => self.buf.iter().map(|&b| windows_1252(b)).collect(),
        }))
    }
}

fn windows_1252(byte: u8) -> char {
    const HIGH: [char; 32] = [
        '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
        '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9F => HIGH[(byte - 0x80) as usize],
        _ => byte as char,
    }
}

#[derive(Default)]
struct Record {
    kind: String,
    pairs: Vec<(i32, String)>,
}

impl Record {
    fn text(&self, code: i32) -> Option<&str> {
        self.pairs.iter().find(|(c, _)| *c == code).map(|(_, v)| v.as_str())
    }
    fn number(&self, code: i32) -> Option<f64> {
        self.text(code).and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| v.is_finite())
    }
    fn number_or(&self, code: i32, default: f64) -> f64 {
        self.number(code).unwrap_or(default)
    }
    fn integer(&self, code: i32) -> Option<i64> {
        self.number(code).map(|v| v as i64)
    }
    fn point(&self, x_code: i32) -> P2 {
        [self.number_or(x_code, 0.0), self.number_or(x_code + 10, 0.0)]
    }
    fn extrusion(&self) -> [f64; 3] {
        [self.number_or(210, 0.0), self.number_or(220, 0.0), self.number_or(230, 1.0)]
    }
    /// Couples (x, y) successifs des codes donnés, dans l'ordre du fichier.
    fn points(&self, x_code: i32, y_code: i32) -> Vec<P2> {
        let mut out = Vec::new();
        let mut x = None;
        for (code, value) in &self.pairs {
            if *code == x_code {
                x = value.trim().parse::<f64>().ok();
            } else if *code == y_code {
                if let Some(px) = x.take() {
                    out.push([px, value.trim().parse().unwrap_or(0.0)]);
                }
            }
        }
        out
    }
    fn numbers(&self, code: i32) -> Vec<f64> {
        self.pairs.iter().filter(|(c, _)| *c == code).filter_map(|(_, v)| v.trim().parse().ok()).collect()
    }
}

// ------------------------------------------------------------------ entités intermédiaires

#[derive(Clone, Copy)]
enum Color {
    ByLayer,
    ByBlock,
    Rgb(u32),
}

enum Geometry {
    Shape { loops: Vec<Vec<P2>>, closed: bool, kind: Kind },
    Point(P2),
    Text { at: P2, height: f64, rotation: f64, anchor: u8, content: String },
    Insert(Insert),
}

struct Insert {
    name: String,
    at: P2,
    scale: P2,
    rotation: f64,
    columns: u32,
    rows: u32,
    spacing: P2,
    ocs: Aff,
}

struct Entity {
    layer: String,
    color: Color,
    source: u8,
    geometry: Geometry,
}

struct Block {
    base: P2,
    entities: Vec<Entity>,
}

/// Ancienne polyligne en cours : ses sommets arrivent dans les enregistrements VERTEX suivants.
struct PendingPolyline {
    layer: String,
    color: Color,
    flags: i64,
    ocs: Aff,
    vertices: Vec<(P2, f64)>,
}

/// Contexte hérité par le contenu d'un bloc lors du dépliage.
struct Inherited {
    /// Calque effectif de l'insertion : remplace le calque « 0 » du contenu.
    layer: Option<u16>,
    /// Couleur résolue de l'insertion : remplace la couleur « DuBloc » du contenu.
    color: u32,
    block: u32,
    /// Type imposé à tout le contenu, pour que le tracé d'une cote reste une cote.
    source: Option<u8>,
    depth: u32,
}

// ------------------------------------------------------------------ lecteur

#[derive(Default)]
struct Reader {
    section: String,
    header: HashMap<String, Vec<String>>,
    blocks: HashMap<String, Block>,
    current_block: Option<String>,
    pending: Option<PendingPolyline>,
    /// Taille du dessin déclarée, pour adapter la finesse des courbes.
    extent: f64,
    cache: Cache,
    report: Report,
}

impl Reader {
    fn header_value(&self, name: &str) -> Option<String> {
        self.header.get(name).and_then(|values| values.first()).cloned()
    }

    fn units(&self) -> String {
        let code = self.header_value("$INSUNITS").and_then(|v| v.parse::<i64>().ok()).unwrap_or(0);
        match code {
            1 => "in",
            2 => "ft",
            4 => "mm",
            5 => "cm",
            6 => "m",
            7 => "km",
            _ => "",
        }
        .to_string()
    }

    fn handle(&mut self, record: &Record) -> Result<(), ReadError> {
        match record.kind.as_str() {
            "SECTION" => {
                self.section = record.text(2).unwrap_or_default().to_string();
                if self.section == "HEADER" {
                    self.read_header(record);
                }
                return Ok(());
            }
            "ENDSEC" => {
                self.section.clear();
                return Ok(());
            }
            _ => {}
        }
        match self.section.as_str() {
            "TABLES" if record.kind == "LAYER" => self.read_layer(record),
            "BLOCKS" => self.read_block_record(record),
            "ENTITIES" => {
                // L'espace papier (cartouches, fenêtres de présentation) n'est pas le plan.
                if record.integer(67) == Some(1) {
                    self.ignore(&format!("{} (espace papier)", record.kind));
                    return Ok(());
                }
                if let Some(entity) = self.parse_entity(record) {
                    let root = Inherited { layer: None, color: 0xFFFFFF, block: NO_BLOCK, source: None, depth: 0 };
                    expand(&self.blocks, &mut self.cache, &mut self.report, &entity, &Aff::ID, &root);
                    if self.cache.points.len() > MAX_POINTS {
                        return Err(ReadError::TooLarge);
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn read_header(&mut self, record: &Record) {
        let mut current: Option<String> = None;
        for (code, value) in &record.pairs {
            if *code == 9 {
                current = Some(value.clone());
                self.header.insert(value.clone(), Vec::new());
            } else if let Some(name) = &current {
                if let Some(values) = self.header.get_mut(name) {
                    values.push(value.trim().to_string());
                }
            }
        }
        let point = |name: &str| -> Option<P2> {
            let values = self.header.get(name)?;
            Some([values.first()?.parse().ok()?, values.get(1)?.parse().ok()?])
        };
        self.extent = 1e5;
        if let (Some(min), Some(max)) = (point("$EXTMIN"), point("$EXTMAX")) {
            let extent = ((max[0] - min[0]).powi(2) + (max[1] - min[1]).powi(2)).sqrt();
            // L'emprise déclarée sert d'ordre de grandeur et d'origine des coordonnées ;
            // elle est souvent fausse (entité parasite), d'où le cadre calculé au rendu.
            if extent.is_finite() && extent > 0.0 && extent < 1e12 {
                self.extent = extent;
                self.cache.origin = min;
            }
        }
    }

    fn read_layer(&mut self, record: &Record) {
        let name = record.text(2).unwrap_or("0").to_string();
        let aci = record.integer(62).unwrap_or(7);
        let rgb = record
            .integer(420)
            .map(|v| v as u32 & 0xFFFFFF)
            .unwrap_or_else(|| aci_rgb(aci.unsigned_abs().min(255) as u8));
        let id = self.cache.layer_id(&name);
        let layer = &mut self.cache.layers[id as usize];
        layer.rgb = rgb;
        layer.frozen = record.integer(70).unwrap_or(0) & 1 != 0;
        // Une couleur négative est la façon dont le DXF note un calque éteint.
        layer.off = aci < 0;
    }

    fn read_block_record(&mut self, record: &Record) {
        match record.kind.as_str() {
            "BLOCK" => {
                let name = record.text(2).unwrap_or_default().to_string();
                if record.integer(70).unwrap_or(0) & 4 != 0 {
                    self.ignore("XREF (référence externe)");
                }
                self.blocks.insert(name.clone(), Block { base: record.point(10), entities: Vec::new() });
                self.current_block = Some(name);
            }
            "ENDBLK" => self.current_block = None,
            _ => {
                if let Some(entity) = self.parse_entity(record) {
                    if let Some(block) = self.current_block.as_ref().and_then(|name| self.blocks.get_mut(name)) {
                        block.entities.push(entity);
                    }
                }
            }
        }
    }

    fn ignore(&mut self, reason: &str) {
        *self.report.ignored.entry(reason.to_string()).or_default() += 1;
    }

    fn color(record: &Record) -> Color {
        if let Some(true_color) = record.integer(420) {
            return Color::Rgb(true_color as u32 & 0xFFFFFF);
        }
        match record.integer(62) {
            None | Some(256) => Color::ByLayer,
            Some(0) => Color::ByBlock,
            Some(aci) => Color::Rgb(aci_rgb(aci.unsigned_abs().min(255) as u8)),
        }
    }

    /// Convertit un enregistrement en entité intermédiaire, en coordonnées du plan XY.
    fn parse_entity(&mut self, record: &Record) -> Option<Entity> {
        let kind = record.kind.as_str();
        if record.integer(60) == Some(1) {
            self.ignore(&format!("{kind} (invisible)"));
            return None;
        }
        let layer = record.text(8).unwrap_or("0").to_string();
        let color = Self::color(record);
        let extent = if self.extent > 0.0 { self.extent } else { 1e5 };
        let entity = |geometry: Geometry, source: &str| Entity { layer: layer.clone(), color, source: type_id(source), geometry };
        let shape = |loops: Vec<Vec<P2>>, closed: bool, kind: Kind| Geometry::Shape { loops, closed, kind };
        match kind {
            "LINE" => Some(entity(shape(vec![vec![record.point(10), record.point(11)]], false, Kind::Stroke), "LINE")),
            "POINT" => Some(entity(Geometry::Point(record.point(10)), "POINT")),
            "CIRCLE" | "ARC" => {
                let ocs = geom::ocs(record.extrusion());
                let (center, radius) = (record.point(10), record.number_or(40, 0.0));
                let (start, sweep) = if kind == "CIRCLE" {
                    (0.0, 2.0 * PI)
                } else {
                    let start = record.number_or(50, 0.0).to_radians();
                    let end = record.number_or(51, 360.0).to_radians();
                    (start, (end - start).rem_euclid(2.0 * PI).max(1e-9))
                };
                let mut points = Vec::new();
                geom::arc(center, radius, start, sweep, extent, &mut points);
                let points = points.into_iter().map(|p| ocs.apply(p)).collect();
                Some(entity(shape(vec![points], kind == "CIRCLE", Kind::Stroke), kind))
            }
            "ELLIPSE" => {
                let center = record.point(10);
                let major = [record.number_or(11, 1.0), record.number_or(21, 0.0)];
                let ratio = record.number_or(40, 1.0);
                // Le petit axe est perpendiculaire au grand dans le sens de la normale.
                let nz = record.extrusion()[2].signum();
                let minor = [-nz * ratio * major[1], nz * ratio * major[0]];
                let start = record.number_or(41, 0.0);
                let mut end = record.number_or(42, 2.0 * PI);
                while end <= start {
                    end += 2.0 * PI;
                }
                let mut points = Vec::new();
                geom::ellipse(center, major, minor, start, end, extent, &mut points);
                let closed = (end - start - 2.0 * PI).abs() < 1e-6;
                Some(entity(shape(vec![points], closed, Kind::Stroke), "ELLIPSE"))
            }
            "LWPOLYLINE" => {
                let ocs = geom::ocs(record.extrusion());
                let closed = record.integer(70).unwrap_or(0) & 1 != 0;
                let mut vertices: Vec<(P2, f64)> = Vec::new();
                let mut x = None;
                for (code, value) in &record.pairs {
                    let number = || value.trim().parse::<f64>().unwrap_or(0.0);
                    match code {
                        10 => x = Some(number()),
                        20 => {
                            if let Some(px) = x.take() {
                                vertices.push(([px, number()], 0.0));
                            }
                        }
                        42 => {
                            if let Some(last) = vertices.last_mut() {
                                last.1 = number();
                            }
                        }
                        _ => {}
                    }
                }
                let points = with_bulges(&vertices, closed, extent).into_iter().map(|p| ocs.apply(p)).collect();
                Some(entity(shape(vec![points], closed, Kind::Stroke), "LWPOLYLINE"))
            }
            "POLYLINE" => {
                let flags = record.integer(70).unwrap_or(0);
                // Les polylignes 3D sont en coordonnées générales ; les 2D dans leur repère objet.
                let ocs = if flags & 8 != 0 { Aff::ID } else { geom::ocs(record.extrusion()) };
                self.pending = Some(PendingPolyline { layer, color, flags, ocs, vertices: Vec::new() });
                None
            }
            "VERTEX" => {
                if let Some(pending) = self.pending.as_mut() {
                    // Les sommets de contrôle d'une polyligne lissée ne sont pas sur la courbe.
                    if record.integer(70).unwrap_or(0) & 16 == 0 {
                        pending.vertices.push((record.point(10), record.number_or(42, 0.0)));
                    }
                }
                None
            }
            "SEQEND" => {
                let pending = self.pending.take()?;
                if pending.flags & (16 | 64) != 0 {
                    self.ignore("POLYLINE (maillage 3D)");
                    return None;
                }
                let closed = pending.flags & 1 != 0;
                let points = with_bulges(&pending.vertices, closed, extent).into_iter().map(|p| pending.ocs.apply(p)).collect();
                Some(Entity { layer: pending.layer, color: pending.color, source: type_id("POLYLINE"), geometry: shape(vec![points], closed, Kind::Stroke) })
            }
            "SPLINE" => {
                let degree = record.integer(71).unwrap_or(3).clamp(1, 10) as usize;
                let control = record.points(10, 20);
                let mut points = Vec::new();
                if control.len() > degree {
                    let samples = (control.len() * 8).clamp(16, 400);
                    geom::bspline(degree, &record.numbers(40), &control, &record.numbers(41), samples, &mut points);
                } else {
                    points = record.points(11, 21);
                }
                if points.len() < 2 {
                    self.ignore("SPLINE (dégénérée)");
                    return None;
                }
                Some(entity(shape(vec![points], record.integer(70).unwrap_or(0) & 1 != 0, Kind::Stroke), "SPLINE"))
            }
            "SOLID" | "TRACE" => {
                let ocs = geom::ocs(record.extrusion());
                // Les sommets d'un solide sont dans l'ordre 1-2-4-3.
                let points = [record.point(10), record.point(11), record.point(13), record.point(12)].map(|p| ocs.apply(p));
                Some(entity(shape(vec![points.to_vec()], true, Kind::Fill), "SOLID"))
            }
            "3DFACE" => {
                let points = vec![record.point(10), record.point(11), record.point(12), record.point(13)];
                Some(entity(shape(vec![points], true, Kind::Stroke), "3DFACE"))
            }
            "HATCH" => {
                let ocs = geom::ocs(record.extrusion());
                let loops = hatch_loops(record, extent);
                if loops.is_empty() {
                    self.ignore("HATCH (contour vide)");
                    return None;
                }
                let loops = loops.into_iter().map(|l| l.into_iter().map(|p| ocs.apply(p)).collect()).collect();
                let kind = if record.integer(70) == Some(1) { Kind::Fill } else { Kind::Pattern };
                Some(entity(shape(loops, true, kind), "HATCH"))
            }
            "WIPEOUT" => Some(entity(shape(vec![wipeout_outline(record)], true, Kind::Wipeout), "WIPEOUT")),
            "TEXT" | "ATTRIB" => self.parse_text(record, kind).map(|g| entity(g, kind)),
            "MTEXT" => parse_mtext(record).map(|g| entity(g, "MTEXT")),
            "INSERT" => Some(entity(
                Geometry::Insert(Insert {
                    name: record.text(2).unwrap_or_default().to_string(),
                    at: record.point(10),
                    scale: [record.number_or(41, 1.0), record.number_or(42, 1.0)],
                    rotation: record.number_or(50, 0.0).to_radians(),
                    columns: record.integer(70).unwrap_or(1).clamp(1, MAX_ARRAY as i64) as u32,
                    rows: record.integer(71).unwrap_or(1).clamp(1, MAX_ARRAY as i64) as u32,
                    spacing: [record.number_or(44, 0.0), record.number_or(45, 0.0)],
                    ocs: geom::ocs(record.extrusion()),
                }),
                "INSERT",
            )),
            // Le tracé d'une cote est un bloc anonyme déjà positionné : on l'insère tel quel.
            "DIMENSION" => Some(entity(
                Geometry::Insert(Insert {
                    name: record.text(2).unwrap_or_default().to_string(),
                    at: [0.0, 0.0],
                    scale: [1.0, 1.0],
                    rotation: 0.0,
                    columns: 1,
                    rows: 1,
                    spacing: [0.0, 0.0],
                    ocs: Aff::ID,
                }),
                "DIMENSION",
            )),
            "LEADER" => {
                let points = record.points(10, 20);
                (points.len() >= 2).then(|| entity(shape(vec![points], false, Kind::Stroke), "LEADER"))
            }
            // Les définitions d'attributs ne sont pas affichées : seules leurs valeurs (ATTRIB) le sont.
            "ATTDEF" => None,
            _ => {
                self.ignore(kind);
                None
            }
        }
    }

    fn parse_text(&mut self, record: &Record, kind: &str) -> Option<Geometry> {
        if kind == "ATTRIB" && record.integer(70).unwrap_or(0) & 1 != 0 {
            self.ignore("ATTRIB (invisible)");
            return None;
        }
        let content = clean_text(record.text(1).unwrap_or_default());
        if content.trim().is_empty() {
            return None;
        }
        let ocs = geom::ocs(record.extrusion());
        let horizontal = record.integer(72).unwrap_or(0);
        // Le code d'alignement vertical d'un attribut est 74 ; 73 y désigne autre chose.
        let vertical = record.integer(if kind == "ATTRIB" { 74 } else { 73 }).unwrap_or(0);
        let aligned = (horizontal != 0 || vertical != 0) && record.text(11).is_some();
        let at = if aligned { record.point(11) } else { record.point(10) };
        let rotation = record.number_or(50, 0.0).to_radians();
        let direction = ocs.apply_vec([rotation.cos(), rotation.sin()]);
        let column = match horizontal {
            1 | 4 => 1,
            2 => 2,
            _ => 0,
        };
        let row = match (horizontal, vertical) {
            (4, _) | (_, 2) => 1,
            (_, 3) => 2,
            _ => 0,
        };
        Some(Geometry::Text {
            at: ocs.apply(at),
            height: record.number_or(40, 1.0),
            rotation: direction[1].atan2(direction[0]),
            anchor: column + 3 * row,
            content,
        })
    }
}

fn parse_mtext(record: &Record) -> Option<Geometry> {
    // Un texte long est découpé en morceaux de code 3, le dernier morceau en code 1.
    let mut raw = String::new();
    for (code, value) in &record.pairs {
        if *code == 3 {
            raw.push_str(value);
        }
    }
    raw.push_str(record.text(1).unwrap_or_default());
    let content = strip_mtext(&raw);
    if content.trim().is_empty() {
        return None;
    }
    let rotation = if record.text(11).is_some() {
        record.number_or(21, 0.0).atan2(record.number_or(11, 1.0))
    } else {
        record.number_or(50, 0.0)
    };
    // Point d'attache 1 à 9 : de haut-gauche à bas-droite, ligne par ligne.
    let attachment = (record.integer(71).unwrap_or(1).clamp(1, 9) - 1) as u8;
    Some(Geometry::Text {
        at: record.point(10),
        height: record.number_or(40, 1.0),
        rotation,
        anchor: attachment % 3 + 3 * (2 - attachment / 3),
        content,
    })
}

fn wipeout_outline(record: &Record) -> Vec<P2> {
    let (at, u, v) = (record.point(10), record.point(11), record.point(12));
    let mut clip = record.points(14, 24);
    // Un contour à deux points est un rectangle donné par ses coins opposés.
    if clip.len() == 2 {
        let (a, b) = (clip[0], clip[1]);
        clip = vec![a, [b[0], a[1]], b, [a[0], b[1]]];
    }
    if clip.len() < 3 {
        clip = vec![[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5], [-0.5, 0.5]];
    }
    // Le contour est exprimé en pixels d'une image unité centrée, axe vertical vers le bas.
    clip.iter()
        .map(|c| {
            let (a, b) = (c[0] + 0.5, 0.5 - c[1]);
            [at[0] + u[0] * a + v[0] * b, at[1] + u[1] * a + v[1] * b]
        })
        .collect()
}

fn with_bulges(vertices: &[(P2, f64)], closed: bool, extent: f64) -> Vec<P2> {
    let mut out = Vec::with_capacity(vertices.len());
    let Some(first) = vertices.first() else { return out };
    out.push(first.0);
    let n = vertices.len();
    let segments = if closed { n } else { n - 1 };
    for i in 0..segments {
        geom::bulge(vertices[i].0, vertices[(i + 1) % n].0, vertices[i].1, extent, &mut out);
    }
    // Le dernier point d'une polyligne fermée revient sur le premier : la fermeture suffit.
    if closed && out.len() > 1 {
        out.pop();
    }
    out
}

/// Contours d'une hachure : polylignes ou suites d'arêtes (segments, arcs, ellipses, splines).
///
/// Le format enchaîne des groupes de codes répétés sans délimiteur ; la lecture avance donc
/// d'un code attendu au suivant, en tolérant les codes inattendus intercalés.
fn hatch_loops(record: &Record, extent: f64) -> Vec<Vec<P2>> {
    let pairs = &record.pairs;
    let Some(first) = pairs.iter().position(|(code, _)| *code == 91) else { return Vec::new() };
    let value = |i: usize| pairs.get(i).and_then(|(_, v)| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let code_at = |i: usize| pairs.get(i).map(|(c, _)| *c);
    let take = |i: &mut usize, code: i32| -> f64 {
        while *i < pairs.len() && pairs[*i].0 != code {
            *i += 1;
        }
        let v = value(*i);
        *i += 1;
        v
    };
    let path_count = value(first) as usize;
    let mut i = first + 1;
    let mut loops = Vec::new();
    for _ in 0..path_count.min(100_000) {
        if i >= pairs.len() {
            break;
        }
        let flags = take(&mut i, 92) as i64;
        let mut points: Vec<P2> = Vec::new();
        if flags & 2 != 0 {
            let has_bulge = take(&mut i, 72) != 0.0;
            take(&mut i, 73);
            let count = take(&mut i, 93) as usize;
            let mut vertices = Vec::with_capacity(count.min(1_000_000));
            for _ in 0..count {
                let x = take(&mut i, 10);
                let y = take(&mut i, 20);
                let b = if has_bulge && code_at(i) == Some(42) { take(&mut i, 42) } else { 0.0 };
                vertices.push(([x, y], b));
            }
            points = with_bulges(&vertices, true, extent);
        } else {
            let edges = take(&mut i, 93) as usize;
            for _ in 0..edges.min(1_000_000) {
                let mut edge = Vec::new();
                match take(&mut i, 72) as i64 {
                    1 => {
                        edge.push([take(&mut i, 10), take(&mut i, 20)]);
                        edge.push([take(&mut i, 11), take(&mut i, 21)]);
                    }
                    2 => {
                        let center = [take(&mut i, 10), take(&mut i, 20)];
                        let radius = take(&mut i, 40);
                        let (start, end) = (take(&mut i, 50).to_radians(), take(&mut i, 51).to_radians());
                        let (start, sweep) = edge_sweep(start, end, take(&mut i, 73) != 0.0);
                        geom::arc(center, radius, start, sweep, extent, &mut edge);
                    }
                    3 => {
                        let center = [take(&mut i, 10), take(&mut i, 20)];
                        let major = [take(&mut i, 11), take(&mut i, 21)];
                        let ratio = take(&mut i, 40);
                        let (start, end) = (take(&mut i, 50).to_radians(), take(&mut i, 51).to_radians());
                        let (start, sweep) = edge_sweep(start, end, take(&mut i, 73) != 0.0);
                        let minor = [-major[1] * ratio, major[0] * ratio];
                        geom::ellipse(center, major, minor, start, start + sweep, extent, &mut edge);
                    }
                    4 => {
                        let degree = take(&mut i, 94) as usize;
                        let rational = take(&mut i, 73) != 0.0;
                        take(&mut i, 74);
                        let knot_count = take(&mut i, 95) as usize;
                        let control_count = take(&mut i, 96) as usize;
                        let knots: Vec<f64> = (0..knot_count.min(100_000)).map(|_| take(&mut i, 40)).collect();
                        let mut control = Vec::new();
                        let mut weights = Vec::new();
                        for _ in 0..control_count.min(100_000) {
                            control.push([take(&mut i, 10), take(&mut i, 20)]);
                            if rational && code_at(i) == Some(42) {
                                weights.push(take(&mut i, 42));
                            }
                        }
                        // Points d'ajustement (R2010+) : le code 97 n'en annonce que s'il est
                        // suivi d'un code 11, sinon c'est le compte des objets source du contour.
                        if code_at(i) == Some(97) && code_at(i + 1) == Some(11) {
                            let fit = take(&mut i, 97) as usize;
                            for _ in 0..fit {
                                take(&mut i, 11);
                                take(&mut i, 21);
                            }
                            if code_at(i) == Some(12) {
                                for code in [12, 22, 13, 23] {
                                    take(&mut i, code);
                                }
                            }
                        }
                        geom::bspline(degree.clamp(1, 10), &knots, &control, &weights, (control.len() * 8).clamp(16, 200), &mut edge);
                    }
                    _ => {}
                }
                // Les arêtes se touchent : on évite de répéter le point de jonction.
                let joined = matches!((points.last(), edge.first()), (Some(a), Some(b)) if (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-9);
                points.extend(edge.into_iter().skip(joined as usize));
            }
        }
        if code_at(i) == Some(97) {
            let sources = take(&mut i, 97) as usize;
            for _ in 0..sources {
                if code_at(i) == Some(330) {
                    i += 1;
                }
            }
        }
        if points.len() >= 3 {
            loops.push(points);
        }
    }
    loops
}

/// Angle de départ et balayage signé d'une arête d'arc de hachure. Dans le sens horaire,
/// le DXF donne les angles en miroir : on les remet dans le sens trigonométrique.
fn edge_sweep(start: f64, end: f64, counter_clockwise: bool) -> (f64, f64) {
    let sweep = (end - start).rem_euclid(2.0 * PI);
    let sweep = if sweep < 1e-9 { 2.0 * PI } else { sweep };
    if counter_clockwise {
        (start, sweep)
    } else {
        (-start, -sweep)
    }
}

// ------------------------------------------------------------------ dépliage

fn expand(blocks: &HashMap<String, Block>, cache: &mut Cache, report: &mut Report, entity: &Entity, m: &Aff, inherited: &Inherited) {
    // Le calque « 0 » et la couleur « DuBloc » du contenu d'un bloc prennent ceux de
    // l'insertion : c'est ce qui donne aux symboles la couleur du calque où ils sont posés.
    let layer = match inherited.layer {
        Some(parent) if entity.layer == "0" => parent,
        _ => cache.layer_id(&entity.layer),
    };
    let color = match entity.color {
        Color::Rgb(rgb) => rgb,
        Color::ByLayer => BY_LAYER,
        Color::ByBlock if inherited.color == BY_LAYER => cache.layers[inherited.layer.unwrap_or(layer) as usize].rgb,
        Color::ByBlock => inherited.color,
    };
    let source = inherited.source.unwrap_or(entity.source);
    if inherited.depth == 0 {
        *report.converted.entry(TYPE_NAMES[entity.source as usize].to_string()).or_default() += 1;
    }
    match &entity.geometry {
        Geometry::Shape { loops, closed, kind } => {
            cache.push_prim(layer, color, inherited.block, source, *kind, *closed, loops.iter().map(|l| l.iter().map(|p| m.apply(*p))));
        }
        Geometry::Point(p) => {
            cache.push_prim(layer, color, inherited.block, source, Kind::Point, false, [[m.apply(*p)]]);
        }
        Geometry::Text { at, height, rotation, anchor, content } => {
            // La hauteur et l'orientation suivent la transformation du bloc ; une symétrie
            // ne retourne pas le texte, qui doit rester lisible.
            let along = m.apply_vec([rotation.cos(), rotation.sin()]);
            let across = m.apply_vec([-rotation.sin() * height, rotation.cos() * height]);
            let height = (across[0] * across[0] + across[1] * across[1]).sqrt();
            cache.push_text(m.apply(*at), height, along[1].atan2(along[0]), *anchor, content.clone(), layer, inherited.block, color, source);
        }
        Geometry::Insert(insert) => {
            let Some(block) = blocks.get(&insert.name) else {
                report.missing_blocks += 1;
                return;
            };
            if inherited.depth >= MAX_DEPTH {
                report.too_deep += 1;
                return;
            }
            let block_id = if inherited.depth == 0 {
                let id = cache.block_id(&insert.name);
                cache.block_instances[id as usize] += 1;
                id
            } else {
                inherited.block
            };
            let dimension = type_id("DIMENSION");
            let child = Inherited {
                layer: Some(layer),
                color,
                block: block_id,
                source: inherited.source.or((source == dimension).then_some(dimension)),
                depth: inherited.depth + 1,
            };
            let copies = insert.columns.saturating_mul(insert.rows);
            let (columns, rows) = if copies > MAX_ARRAY { (1, 1) } else { (insert.columns, insert.rows) };
            for row in 0..rows {
                for column in 0..columns {
                    // point = OCS( insertion + R · (décalage du réseau + S · (p − base)) )
                    let local = Aff::translate(insert.at[0], insert.at[1])
                        .after(&Aff::rotate(insert.rotation))
                        .after(&Aff::translate(column as f64 * insert.spacing[0], row as f64 * insert.spacing[1]))
                        .after(&Aff::scale(insert.scale[0], insert.scale[1]))
                        .after(&Aff::translate(-block.base[0], -block.base[1]));
                    let placed = m.after(&insert.ocs.after(&local));
                    for content in &block.entities {
                        expand(blocks, cache, report, content, &placed, &child);
                    }
                }
            }
        }
    }
}

// ------------------------------------------------------------------ textes

/// Remplace les codes spéciaux AutoCAD (%%d, %%c, \U+XXXX…) par leurs caractères.
fn clean_text(text: &str) -> String {
    let text = unescape_unicode(text);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '%' && chars.peek() == Some(&'%') {
            chars.next();
            match chars.next().map(|c| c.to_ascii_lowercase()) {
                Some('d') => out.push('°'),
                Some('c') => out.push('Ø'),
                Some('p') => out.push('±'),
                Some('%') => out.push('%'),
                Some('u' | 'o') | None => {}
                Some(other) => {
                    out.push_str("%%");
                    out.push(other);
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn unescape_unicode(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '\\' && chars.get(i + 1) == Some(&'U') && chars.get(i + 2) == Some(&'+') && i + 7 <= chars.len() {
            let hex: String = chars[i + 3..i + 7].iter().collect();
            if let Some(c) = u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                out.push(c);
                i += 7;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Retire la mise en forme d'un texte multiligne (polices, hauteurs, couleurs…) pour n'en
/// garder que le contenu et ses retours à la ligne.
fn strip_mtext(text: &str) -> String {
    let chars: Vec<char> = unescape_unicode(text).chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            let code = chars[i + 1];
            i += 2;
            match code {
                'P' | 'X' => out.push('\n'),
                '~' => out.push(' '),
                '\\' | '{' | '}' => out.push(code),
                'f' | 'F' | 'H' | 'W' | 'A' | 'C' | 'c' | 'Q' | 'T' | 'p' => {
                    while i < chars.len() && chars[i] != ';' {
                        i += 1;
                    }
                    i += 1;
                }
                // Fraction empilée « \S1^2; » : rendue « 1/2 ».
                'S' => {
                    while i < chars.len() && chars[i] != ';' {
                        out.push(if matches!(chars[i], '^' | '#') { '/' } else { chars[i] });
                        i += 1;
                    }
                    i += 1;
                }
                _ => {}
            }
            continue;
        }
        if c != '{' && c != '}' {
            out.push(c);
        }
        i += 1;
    }
    clean_text(&out)
}

// ------------------------------------------------------------------ couleurs

/// Couleur RVB d'un index de couleur AutoCAD (ACI).
pub(crate) fn aci_rgb(index: u8) -> u32 {
    match index {
        1 => 0xFF0000,
        2 => 0xFFFF00,
        3 => 0x00FF00,
        4 => 0x00FFFF,
        5 => 0x0000FF,
        6 => 0xFF00FF,
        8 => 0x808080,
        9 => 0xC0C0C0,
        250 => 0x333333,
        251 => 0x505050,
        252 => 0x696969,
        253 => 0x828282,
        254 => 0xBEBEBE,
        10..=249 => {
            // Roue de 24 teintes ; à l'intérieur d'une teinte, luminosité décroissante et
            // saturation alternée (index pair pleine, impair à moitié).
            let k = index as u32 - 10;
            let hue = (k / 10) as f64 * 15.0;
            let shade = (k % 10) as usize;
            let value = [1.0, 1.0, 0.8, 0.8, 0.6, 0.6, 0.5, 0.5, 0.3, 0.3][shade];
            let saturation = if shade.is_multiple_of(2) { 1.0 } else { 0.5 };
            hsv(hue, saturation, value)
        }
        // 0, 7 et 255 : blanc, rendu foncé sur fond clair au moment du rendu.
        _ => 0xFFFFFF,
    }
}

fn hsv(hue: f64, saturation: f64, value: f64) -> u32 {
    let chroma = value * saturation;
    let x = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = value - chroma;
    let (r, g, b) = match (hue / 60.0) as u32 {
        0 => (chroma, x, 0.0),
        1 => (x, chroma, 0.0),
        2 => (0.0, chroma, x),
        3 => (0.0, x, chroma),
        4 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let byte = |v: f64| ((v + m) * 255.0).round() as u32;
    (byte(r) << 16) | (byte(g) << 8) | byte(b)
}
