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

//! Prépare les définitions de faceplates et vérifie leurs liaisons au modèle IS.
//!
//! Un faceplate associe un graphique source à un template. Les propriétés
//! graphiques, expressions, mappings et liaisons d’état fournissent les chemins
//! à lire dans le template. La vérification parcourt aussi les champs des
//! templates imbriqués. Elle signale les chemins inconnus et les champs dont
//! la publication est insuffisante pour le Viewer.
use crate::editor::faceplates::FaceplateDefinition;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
pub(super) struct FaceplateDraft {
    name: String,
    template: String,
    #[serde(rename = "symbolName")]
    symbol_name: String,
    #[serde(default)]
    mappings: Vec<crate::editor::faceplates::FaceplateMapping>,
    #[serde(default, rename = "stateBinding")]
    state_binding: Option<Value>,
}

impl FaceplateDraft {
    /// Convertit le brouillon du modèle en définition de faceplate.
    pub(super) fn into_definition(self) -> FaceplateDefinition {
        FaceplateDefinition {
            id: uuid::Uuid::new_v4().to_string(),
            name: self.name.trim().to_owned(),
            template: self.template,
            symbol_name: self.symbol_name,
            symbol_library: "project".into(),
            mappings: self.mappings,
            state_binding: self.state_binding,
        }
    }
}

pub(super) const INSTRUCTIONS: &str = "
Pour ouvrir et modifier une vue ou un faceplate existant qui n'est pas la cible courante,
mets dans code un JSON de la forme {\"open\":\"reference exacte du catalogue\"}.
Les autres champs doivent rester vides. Si le nom est ambigu, demande une clarification.
Quand le catalogue contient opened, la vue courante est la cible demandée : effectue
la modification sur celle-ci. Pour modifier le modèle IS depuis une vue ordinaire, ouvre le faceplate associé si sa référence exacte figure dans le catalogue.
Pour dépanner un faceplate existant dont les états ou valeurs ne s'affichent pas,
ouvre d'abord le faceplate du catalogue s'il n'est pas la cible courante. Quand
activeFaceplate est fourni, demande l'inspection du template via le JSON {\"model\":true}
dans code avant de proposer une correction. Un champ absent des métadonnées publiées
peut exister dans le template sans published. Si modelDraft est fourni, termine avec une
proposition faceplate et view (view à null si le dessin est correct). Préserve les
liaisons valides et utilise uniquement les champs publiés par ce brouillon.
Si le catalogue contient activeFaceplate pour la cible courante, une modification de sa
définition utilise le même format faceplate et view que la création. Recopie name,
template, symbolName, mappings et stateBinding depuis activeFaceplate en appliquant seulement
les changements demandés. Préserve template et symbolName. Utilise view à null si le
graphique reste identique et inclus le JSON graphique complet si tu le modifies.
Pour une demande de creation de faceplate, renseigne code avec un objet JSON serialise
contenant faceplate et view. Faceplate contient name, template, symbolName et, si utiles,
mappings et stateBinding. Le template doit provenir de faceplateTemplates. Si le template
est ambigu ou indisponible, demande une clarification. Pour reutiliser une vue source
existante du projet, mets view a null et donne son nom exact dans symbolName. Pour une
nouvelle vue source, mets la vue JSON complete dans view et utilise son name dans symbolName.
Une vue ordinaire utilise le contrat de vue habituel. Dans une source de faceplate, this.champ
designe exclusivement le champ de l'instance du template auquel ce faceplate est associe.
N'utilise jamais this.* dans une vue ou un symbole ordinaires. Une vue source deja associee
peut conserver son contexte this.* lors d'une edition graphique.";

pub(crate) use crate::editor::bindings::binding_warnings;
