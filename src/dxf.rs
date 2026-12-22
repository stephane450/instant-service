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

//! Transforme un plan DXF en fond de plan SVG figé pour les synoptiques.
//!
//! Le domaine ne dépend ni du transport HTTP ni d'un état global : il lit un flux,
//! produit un dessin déplié en mémoire, puis le rend autant de fois que nécessaire
//! selon une recette. C'est ce qui permet le nettoyage itératif côté designer :
//!
//! 1. [`read`] lit le fichier une seule fois, déplie les blocs et range chaque primitive
//!    avec son calque effectif, son bloc de premier niveau et son type DXF d'origine ;
//! 2. [`render`] applique une [`Recipe`] (calques, blocs et types masqués, cadre, style)
//!    et produit un SVG compact, en quelques dizaines de millisecondes ;
//! 3. [`pick`] retrouve l'élément sous un point de l'aperçu, pour exclure son bloc ou
//!    son calque d'un clic.
//!
//! Le lecteur est écrit pour ce besoin plutôt qu'emprunté : la crate `dxf` ignore les
//! hachures et consomme environ cinq fois la taille du fichier en mémoire, ce qui rend
//! impossible la conservation du dessin entre deux itérations.
//!
//! # Limites
//!
//! Seul le DXF ASCII de l'espace objet est lu. Le DXF binaire est refusé avec un message
//! explicite ; les entités non gérées (MLINE, MULTILEADER, ACAD_TABLE, images, solides
//! 3D…) sont comptées dans le rapport d'import sans interrompre la lecture. Les types de
//! ligne et les épaisseurs ne sont pas rendus : un fond de plan est tracé en trait fin.

mod cache;
mod geom;
mod reader;
mod recipe;
mod render;
mod text_filter;
#[cfg(test)]
mod tests;

pub(crate) use reader::{read, Drawing, ReadError};
pub(crate) use recipe::{Frame, Recipe};
pub(crate) use render::{pick, render, Picked};
