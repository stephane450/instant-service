<!--
Copyright 2025 Stéphane Berruer

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

    http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
-->

# Éditeur graphique des templates

Le double-clic sur un template ouvre sa fiche. « Voir le code » affiche le buffer
principal ; « Éditeur graphique » analyse à nouveau ce même buffer, sans recharger
la définition déployée. Les erreurs de syntaxe laissent le code accessible.

## Responsabilités

| Module | Responsabilité |
| --- | --- |
| `web/editor/template-editor.js` | Navigation, requêtes de description, opérations structurelles et synchronisation avec le buffer principal. |
| `web/editor/template-document.js` | Remplacement de plages de source et ajustement des positions après chaque modification. Aucun accès au DOM ou au réseau. |
| `web/editor/template-editor-view.js` | Formulaire, événements de saisie et cycle de vie du Monaco dédié au corps de méthode. |
| `web/editor/template-faceplates.js` | Catalogue facultatif des faceplates directement associés et liens vers le designer. |
| `src/rest/handlers/template_editor.rs` | Autorisation, consultation du contexte, choix des parents et résolution des membres hérités. |
| `src/rest/handlers/template_editor/source.rs` | Analyse syntaxique et extraction des plages lexicales, sans contexte ni effet de bord. |

## Source et déploiement

`POST /api/context/template_editor`, avec `{ "code": "template …" }`, décrit un
buffer contenant exactement un template. La réponse contient `document`, `parents`
et `inherited`. Toutes les plages sont exprimées en unités UTF-16 pour correspondre
aux indices JavaScript et à Monaco ; le lexer Rust travaille initialement en octets.

Les membres hérités sont consultables. Les parents proposés excluent les builtins,
le template lui-même, ses descendants et les chaînes cycliques. Le verrouillage
déployé est conservé même si le brouillon retire le mot-clé `locked`.

Les saisies mettent immédiatement à jour le buffer principal via des éditions Monaco,
sans modifier sa référence de déploiement. Ajouter/supprimer un membre ou changer
de parent analyse d'abord le candidat : une erreur conserve le formulaire et le
brouillon. Une réponse devenue obsolète après navigation ou nouvelle saisie est ignorée.

Le bouton Déployer utilise toujours `/api/preview` puis `/api/run` et les règles
existantes de validation, de redéfinition, d'analyse d'impact et de persistance.
L'API de description n'exécute rien et ne modifie pas le contexte.

Les remplacements préservent les commentaires et les éléments hors de la plage
éditée dans le buffer. Le chargement initial et la persistance gardent leur
sérialisation AST existante : la conservation intégrale des commentaires sur disque
ne fait pas partie de cette première version.

## Périmètre initial

- Attributs locaux : nom, type libre avec suggestions, expression initiale,
  `published`, ajout et suppression.
- Méthodes locales : signature textuelle, corps Monaco, ajout et suppression.
- Alarmes visibles ; leur modification passe par la vue code.
- Faceplates directement associés listés ; ouverture dans le designer via
  `/viewer/designer.html?faceplate=<id>`. Les permissions du designer/runtime
  restent nécessaires pour consulter ce catalogue.
- La création et le renommage du template restent possibles dans le code.

## Vérification

```text
cargo test --bin instant-service template_editor --offline
node --test tests/template-editor.test.cjs tests/editor-diagnostics.test.cjs
node tests/template-editor.browser.cjs
```

Le test navigateur sert des API simulées et utilise le Monaco livré avec le projet.
Il ne déploie aucun code et ne touche pas aux données du projet.
