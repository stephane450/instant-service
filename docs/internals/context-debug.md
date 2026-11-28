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
# Explorateur Debug → Contexte

`/debug/` est un outil de lecture du contexte actif du backend. Il ne lance pas
le viewer, le programme, ni l’acquisition. Les objets doivent déjà avoir été
chargés ; leurs valeurs évoluent seulement si un composant actif les modifie.

Le module est activé par défaut et peut être désactivé avec `modules.debug: false`
dans la configuration serveur. Il ne dépend pas des modules éditeur ou acquisition.

## Autorisation

`GET /api/debug/context` exige **les deux** droits `debug.view_context` et
`context.read_variables`, ainsi qu’un mot de passe changé si le compte l’exige.
Le premier droit est ajouté au catalogue des profils administrables. Aucun profil
existant n’est modifié pour l’accorder automatiquement. Le droit de lecture du
contexte actuel est global ; il n’existe pas de filtrage de variables par profil.

L’entrée de navigation et le lien « Voir dans le contexte » des mappings exigent
également les deux droits. Les diagnostics acquisition sont demandés séparément
aux API existantes, uniquement avec `acquisition.view`. L’explorateur n’expose
aucune route d’écriture et n’utilise pas les permissions `editor.view` ou
`runtime.view` comme dérogation.

## Navigation et lectures

L’arborescence expose uniquement les sections globales et leurs instances, les champs d’objets,
les listes et les maps. Les collections non publiées sont accessibles ici au
titre du droit global de lecture du contexte, sans élargir les API publiques
réservées aux collections publiées. Les données natives opaques des objets,
les variables locales temporaires, les variables sans appartenance à une section et les définitions de fonctions ne sont pas
exposées. Les champs d’un objet builtin sont ceux présents dans son instance.

Paramètres de l’API :

- `path` : tableau JSON de segments, vide à la racine.
- `q` : recherche insensible à la casse dans les chemins et les types,
  récursive depuis la branche choisie.
- `offset` : décalage dans les résultats, par pages de 100.

Les clés de map sont préfixées `s:` pour les chaînes et `i:` pour les entiers ;
les indices de liste sont des nombres sous forme de chaîne. Cela préserve les
clés contenant des points et distingue la clé entière `1` de la chaîne `"1"`.
Le formulaire de chemin et les liens acquisition utilisent les chemins pointés
usuels des objets ; les collections se parcourent via leurs boutons de branche.

Chaque réponse inclut les nœuds, le nombre de résultats, un indicateur `limited`
et l’heure de lecture. La recherche examine au maximum 10 000 nœuds et 32 niveaux,
ce qui borne aussi les références cycliques. Les textes sont limités à 4096
caractères avec une indication explicite. Les objets temporairement indisponibles sont signalés. Les branches sont lues successivement : leurs valeurs ne représentent pas nécessairement le même instant.

Le rafraîchissement automatique est désactivé par défaut. Une fois activé, il
relit uniquement les nœuds cochés déjà chargés toutes les deux secondes lorsque l’onglet est visible,
sans superposer les cycles. Une révocation de droit supprime les valeurs affichées
lors du prochain appel refusé. Les erreurs de chargement utilisent la bannière commune en bas de page ; les échecs réseau affichent un message traduit plutôt que le texte technique du navigateur. Les diagnostics par champ restent en rouge.
Les diagnostics concernent les mappings appliqués, pas les éditions non appliquées
du brouillon acquisition.

## Suivi sélectif des valeurs

Les cases des lignes contrôlent le suivi automatique, indépendamment du dépliage
et du chemin sélectionné. Cocher une section ou un objet inclut ses descendants ;
un enfant peut ensuite être exclu, avec un état partiel sur ses parents.
« Tout désélectionner » vide ces règles et annule la lecture en cours. Sans
sélection, l’horloge ne déclenche aucune requête de valeurs ni de diagnostics.
Le bouton « Actualiser » reste une lecture manuelle de l’arborescence chargée.

Un chemin suivi disparu est
signalé sur sa ligne. Les valeurs non suivies ne sont donc pas nécessairement
contemporaines de l’heure « Sélection lue » affichée après un cycle automatique.
La sélection est conservée pendant la navigation et la recherche, mais reste
locale à la page ; elle n’est pas enregistrée au rechargement.
