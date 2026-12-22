<!--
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
 -->
# Simulateur DXF du Designer

**IS-DEMO-CH-01** est un hôpital fictif dessiné en mètres, en espace objet
DXF ASCII R2010. Les deux indices sont construits par le code, sans lecture
d'un plan existant. Ce document de simulation ne constitue pas un plan
d'exécution. Les surfaces sont indicatives et les réseaux sont schématiques.

## Générer les deux plans

Depuis la racine du dépôt, avec Python 3 et le module `venv`, lancer sous Windows

```powershell
.\simul\dxf\start.ps1
```

Sous Linux ou macOS

```sh
sh simul/dxf/start.sh
```

Les lanceurs créent un environnement local et installent ezdxf. Si la dépendance
est déjà installée, `python simul/dxf/generate.py` suffit. L'option
`--revision B` limite la génération au second indice. L'option `--out dossier`
change la destination. Les fichiers de même nom sont remplacés.

## Essayer le réimport

1. Dans le Designer, importer `simul/dxf/out/IS-DEMO-CH-01-N00-A.dxf`.
   Repérer le hall central et les huit ailes. La partie nord regroupe les unités
   d'hébergement. La partie sud dessert les consultations, les blocs opératoires,
   l'imagerie et les laboratoires.
2. Masquer un lot de mobilier, afficher le calque `A-CVC` et tester les motifs
   d'inclusion `CTA-*` et `GTB-*`, un par ligne. Exclure `CTA-A-N*` pour retirer
   les repères techniques du noyau de l'aile A. Abaisser le seuil de taille
   des textes à zéro pour examiner les petites annotations.
3. Insérer le fond, puis placer un symbole sur un repère de l'aile A.
4. Sélectionner le fond dans la liste des formes et réimporter
   `IS-DEMO-CH-01-N00-B.dxf`. Vérifier le cadrage, le symbole et les filtres.
   L'aile D au nord-est s'allonge de 16,80 m. Dans l'aile E au sud-ouest,
   quatre locaux du côté est deviennent une salle de formation et une salle
   d'attente. Les nouveaux calques sont `REV-B-EXTENSION` et `REV-B-GTB-SONDES`.

## Contrôles

Les deux dessins définissent 108 blocs métier. Le lecteur Rust compte les
primitives après dépliage des blocs, avant filtrage des calques et des textes.

| Indice | Calques | Primitives | Textes |
| --- | ---: | ---: | ---: |
| A | 183 | 371 248 | 4 313 |
| B | 185 | 377 217 | 4 392 |

Les plafonds et les lots techniques sont initialement éteints. Les activer
pour tester le rendu complet. Le nombre de textes visibles dépend aussi de
la largeur de rendu et de la taille minimale choisie.

Avec l'environnement Python du simulateur, lancer
`python simul/dxf/test_generate.py` pour contrôler les blocs, les calques,
la stabilité des six ailes inchangées et la relecture du DXF.

Pour mesurer l'import avec le lecteur du projet, sous PowerShell

```powershell
$env:DXF_TEST_PLAN = 'simul/dxf/out/IS-DEMO-CH-01-N00-A.dxf'
cargo test --bin instant-service --no-default-features dxf::tests::real_plan -- --ignored --nocapture
```

## Organisation

- `generate.py` assemble, audite et écrit les fichiers.
- `drawing.py` gère les repères locaux et les primitives DXF.
- `symbols.py` et `details.py` définissent le mobilier et les détails techniques.
- `rooms.py` agence les locaux et répartit leurs entités par lot.
- `hospital.py` fixe la trame, les circulations et les modifications par indice.
- `site_plan.py` dessine les abords, les cotes générales et le cartouche.
