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

//! Filtrage du contenu décodé des textes DXF, avant échappement SVG.
//! Un texte multiligne reste une seule entité, même si le motif traverse un saut de ligne.

use serde::{Deserialize, Serialize};

/// Partie persistante de la recette. Désactiver le filtre conserve les motifs saisis.
/// Les anciennes recettes n'ont pas cette rubrique et laissent donc tout passer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct TextFilter {
    enabled: bool,
    case_sensitive: bool,
    include: Vec<String>,
    exclude: Vec<String>,
}

impl TextFilter {
    /// Prépare les motifs une seule fois par résolution de recette. Les lignes vides
    /// ne doivent surtout pas transformer une liste d'inclusion vide en rejet global.
    pub(super) fn predicate(&self) -> impl Fn(&str) -> bool {
        let sensitive = self.case_sensitive;
        let prepare = |patterns: &[String]| {
            patterns
                .iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if sensitive {
                        s.to_owned()
                    } else {
                        s.to_lowercase()
                    }
                })
                .collect::<Vec<_>>()
        };
        let include = prepare(&self.include);
        let exclude = prepare(&self.exclude);
        let active = self.enabled && !(include.is_empty() && exclude.is_empty());
        move |content| {
            if !active {
                return true;
            }
            let lower;
            let text = if sensitive {
                content
            } else {
                lower = content.to_lowercase();
                &lower
            };
            // Une exclusion suffit, même si plusieurs inclusions correspondent.
            !exclude.iter().any(|p| matches_pattern(p, text))
                && (include.is_empty() || include.iter().any(|p| matches_pattern(p, text)))
        }
    }
}

/// Compare le texte entier. Seuls '*' et '?' sont spéciaux, les signes de ponctuation
/// des repères techniques (points, parenthèses, crochets…) restent littéraux.
/// On avance par caractères Unicode pour que '?' consomme aussi bien 'é' que 'A'.
fn matches_pattern(pattern: &str, text: &str) -> bool {
    let mut motif = pattern.chars();
    let mut rest = text.chars();
    let mut star = None;
    while let Some(c) = rest.clone().next() {
        match motif.next() {
            // Essayer d'abord une étoile vide. En cas d'échec, seule la dernière
            // étoile doit s'étendre : elle peut absorber tout décalage antérieur.
            Some('*') => star = Some((motif.clone(), rest.clone())),
            Some(p) if p == '?' || p == c => {
                rest.next();
            }
            _ => {
                let Some((suffix, start)) = &mut star else {
                    return false;
                };
                start.next();
                rest = start.clone();
                motif = suffix.clone();
            }
        }
    }
    motif.all(|p| p == '*')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motifs_sur_le_texte_entier() {
        assert!(matches_pattern("CTA??", "CTAé1"));
        assert!(!matches_pattern("CTA", "CTA01"));
        assert!(matches_pattern("*a*b**", "aa\nb"));
        assert!(matches_pattern("*mm", "10 mm"));
        assert!(!matches_pattern("A.1", "AB1"));
    }

    #[test]
    fn exclusions_seules_et_casse() {
        let mut filter = TextFilter {
            enabled: true,
            include: vec!["  ".into()],
            exclude: vec!["*ÉTAGE*".into()],
            ..Default::default()
        };
        assert!(!filter.predicate()("1er étage"));
        assert!(filter.predicate()("Local"));
        filter.case_sensitive = true;
        assert!(filter.predicate()("1er étage"));
    }
}
