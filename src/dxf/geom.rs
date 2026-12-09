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

//! Géométrie plane : transformations affines, repère objet et discrétisation des courbes.
//!
//! Toutes les courbes sont converties en polylignes dès la lecture : le rendu n'a ainsi
//! qu'une seule forme de primitive à tracer, et les transformations non uniformes des blocs
//! (symétrie, échelle différente en X et Y) s'appliquent sans cas particulier.

use std::f64::consts::PI;

pub(crate) type P2 = [f64; 2];

/// Transformation affine du plan : `x' = a·x + b·y + c`, `y' = d·x + e·y + f`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Aff(pub(crate) [f64; 6]);

impl Aff {
    pub(crate) const ID: Aff = Aff([1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);

    pub(crate) fn apply(&self, p: P2) -> P2 {
        let m = &self.0;
        [m[0] * p[0] + m[1] * p[1] + m[2], m[3] * p[0] + m[4] * p[1] + m[5]]
    }

    /// Applique seulement la partie linéaire, pour transformer une direction.
    pub(crate) fn apply_vec(&self, v: P2) -> P2 {
        let m = &self.0;
        [m[0] * v[0] + m[1] * v[1], m[3] * v[0] + m[4] * v[1]]
    }

    /// Composition `self ∘ other` : `other` s'applique en premier.
    pub(crate) fn after(&self, other: &Aff) -> Aff {
        let a = &self.0;
        let b = &other.0;
        Aff([
            a[0] * b[0] + a[1] * b[3],
            a[0] * b[1] + a[1] * b[4],
            a[0] * b[2] + a[1] * b[5] + a[2],
            a[3] * b[0] + a[4] * b[3],
            a[3] * b[1] + a[4] * b[4],
            a[3] * b[2] + a[4] * b[5] + a[5],
        ])
    }

    pub(crate) fn translate(x: f64, y: f64) -> Aff {
        Aff([1.0, 0.0, x, 0.0, 1.0, y])
    }

    pub(crate) fn rotate(angle: f64) -> Aff {
        let (s, c) = angle.sin_cos();
        Aff([c, -s, 0.0, s, c, 0.0])
    }

    pub(crate) fn scale(sx: f64, sy: f64) -> Aff {
        Aff([sx, 0.0, 0.0, 0.0, sy, 0.0])
    }
}

/// Passage du repère objet (OCS) d'une entité au plan XY général.
///
/// AutoCAD stocke cercles, arcs, polylignes, textes, hachures et insertions dans un repère
/// déduit de leur normale d'extrusion (algorithme « arbitrary axis »). Une normale (0, 0, -1)
/// est fréquente : c'est ainsi qu'est enregistrée une symétrie. L'ignorer placerait ces
/// entités en miroir.
pub(crate) fn ocs(normal: [f64; 3]) -> Aff {
    let len = (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
    if !len.is_finite() || len < 1e-12 {
        return Aff::ID;
    }
    let n = [normal[0] / len, normal[1] / len, normal[2] / len];
    if n[0].abs() < 1e-9 && n[1].abs() < 1e-9 && n[2] > 0.0 {
        return Aff::ID;
    }
    let cross = |a: [f64; 3], b: [f64; 3]| {
        [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
    };
    let unit = |v: [f64; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        [v[0] / l, v[1] / l, v[2] / l]
    };
    let ax = if n[0].abs() < 1.0 / 64.0 && n[1].abs() < 1.0 / 64.0 {
        unit(cross([0.0, 1.0, 0.0], n))
    } else {
        unit(cross([0.0, 0.0, 1.0], n))
    };
    let ay = unit(cross(n, ax));
    Aff([ax[0], ay[0], 0.0, ax[1], ay[1], 0.0])
}

/// Nombre de segments d'un cercle complet, selon sa taille relative au dessin.
///
/// Un plan contient des milliers de petits cercles (têtes de vis, motifs) : les discrétiser
/// finement gonflerait le SVG sans gain visible à l'échelle d'un synoptique.
pub(crate) fn circle_segments(radius: f64, extent: f64) -> usize {
    let relative = radius.abs() / extent.max(1e-9);
    if relative < 1.0 / 20000.0 {
        8
    } else if relative < 1.0 / 2000.0 {
        16
    } else if relative < 1.0 / 200.0 {
        32
    } else {
        72
    }
}

fn steps(sweep: f64, full: usize) -> usize {
    ((sweep.abs() / (2.0 * PI)) * full as f64).ceil().clamp(2.0, 720.0) as usize
}

/// Arc de cercle de centre `c`, d'angle initial `a0` et de balayage signé `sweep` (radians).
pub(crate) fn arc(c: P2, r: f64, a0: f64, sweep: f64, extent: f64, out: &mut Vec<P2>) {
    let n = steps(sweep, circle_segments(r, extent));
    for k in 0..=n {
        let a = a0 + sweep * k as f64 / n as f64;
        out.push([c[0] + r * a.cos(), c[1] + r * a.sin()]);
    }
}

/// Arc d'ellipse paramétré par ses demi-axes vectoriels, de `t0` à `t1` (radians).
pub(crate) fn ellipse(c: P2, major: P2, minor: P2, t0: f64, t1: f64, extent: f64, out: &mut Vec<P2>) {
    let r = (major[0] * major[0] + major[1] * major[1]).sqrt();
    let n = steps(t1 - t0, circle_segments(r, extent));
    for k in 0..=n {
        let (sin, cos) = (t0 + (t1 - t0) * k as f64 / n as f64).sin_cos();
        out.push([
            c[0] + major[0] * cos + minor[0] * sin,
            c[1] + major[1] * cos + minor[1] * sin,
        ]);
    }
}

/// Points d'un segment de polyligne à renflement (bulge), point de départ exclu.
///
/// Le renflement est la tangente du quart de l'angle de l'arc : positif dans le sens
/// trigonométrique, nul pour un segment droit.
pub(crate) fn bulge(p1: P2, p2: P2, bulge: f64, extent: f64, out: &mut Vec<P2>) {
    let (dx, dy) = (p2[0] - p1[0], p2[1] - p1[1]);
    let chord = (dx * dx + dy * dy).sqrt();
    if bulge.abs() < 1e-9 || chord < 1e-12 || !bulge.is_finite() {
        out.push(p2);
        return;
    }
    let half = chord / 2.0;
    let sagitta = bulge * half;
    let r = (half * half + sagitta * sagitta) / (2.0 * sagitta.abs());
    let normal = [-dy / chord, dx / chord];
    let offset = bulge.signum() * (r - sagitta.abs());
    let c = [(p1[0] + p2[0]) / 2.0 + normal[0] * offset, (p1[1] + p2[1]) / 2.0 + normal[1] * offset];
    let a0 = (p1[1] - c[1]).atan2(p1[0] - c[0]);
    let start = out.len();
    arc(c, r, a0, 4.0 * bulge.atan(), extent, out);
    out.remove(start);
    if let Some(last) = out.last_mut() {
        *last = p2;
    }
}

/// Évalue une B-spline, éventuellement rationnelle, par l'algorithme de de Boor.
///
/// Un vecteur de nœuds incohérent ne fait pas échouer l'import : la spline est alors
/// approchée par son polygone de contrôle.
pub(crate) fn bspline(degree: usize, knots: &[f64], ctrl: &[P2], weights: &[f64], samples: usize, out: &mut Vec<P2>) {
    let n = ctrl.len();
    if n == 0 {
        return;
    }
    if degree == 0 || n <= degree || knots.len() != n + degree + 1 || knots.iter().any(|k| !k.is_finite()) {
        out.extend_from_slice(ctrl);
        return;
    }
    let weight = |i: usize| if weights.len() == n { weights[i] } else { 1.0 };
    let (u0, u1) = (knots[degree], knots[n]);
    if u1 <= u0 {
        out.extend_from_slice(ctrl);
        return;
    }
    for s in 0..=samples {
        let u = if s == samples { u1 - (u1 - u0) * 1e-12 } else { u0 + (u1 - u0) * s as f64 / samples as f64 };
        let mut k = degree;
        while k < n - 1 && u >= knots[k + 1] {
            k += 1;
        }
        let mut d: Vec<[f64; 3]> = (0..=degree)
            .map(|j| {
                let i = k + j - degree;
                let w = weight(i);
                [ctrl[i][0] * w, ctrl[i][1] * w, w]
            })
            .collect();
        for r in 1..=degree {
            for j in (r..=degree).rev() {
                let i = k + j - degree;
                let den = knots[i + degree + 1 - r] - knots[i];
                let a = if den.abs() < 1e-15 { 0.0 } else { (u - knots[i]) / den };
                let previous = d[j - 1];
                for (value, before) in d[j].iter_mut().zip(previous) {
                    *value = (1.0 - a) * before + a * *value;
                }
            }
        }
        let p = d[degree];
        if p[2].abs() > 1e-15 {
            out.push([p[0] / p[2], p[1] / p[2]]);
        }
    }
}
