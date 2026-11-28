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

//! Inclut le corpus de référence InstantService assemblé à la compilation.
//!
//! Le texte généré dans OUT_DIR contient les chapitres injectés dans le prompt
//! de la compétence Éditeur IS. Le test compare leur contenu aux sources du
//! dépôt pour détecter les chapitres oubliés ou tronqués.

pub(super) const CHAPTERS: &str = include_str!(concat!(env!("OUT_DIR"), "/is-reference.md"));

#[cfg(test)]
mod tests {
    use super::CHAPTERS;

    #[test]
    /// Vérifie que les chapitres sources figurent intégralement dans le corpus compilé.
    fn editor_proposal_corpus_contient_chaque_chapitre_integral() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/language");
        for item in std::fs::read_dir(directory).unwrap() {
            let path = item.unwrap().path();
            if path.is_file() && path.file_name().unwrap() != "AI_REFERENCE.md" {
                let chapter = std::fs::read_to_string(&path).unwrap();
                assert!(
                    CHAPTERS.contains(&chapter),
                    "Chapitre incomplet : {}",
                    path.display()
                );
            }
        }
    }
}
