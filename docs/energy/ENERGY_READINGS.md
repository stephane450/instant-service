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

# Données des compteurs

L’onglet **Données** permet de consulter et exporter les relevés bruts, d’importer
un CSV, de saisir un relevé et de corriger une valeur.

## Ajouter un relevé

1. Sélectionner un compteur.
2. Renseigner l’horodatage dans le fuseau du navigateur.
3. Saisir la valeur brute (avant conversion d’unité), le type et la qualité.
4. Valider l’ajout.

L’ajout utilise les mêmes validations que l’import : un relevé
identique est ignoré, un conflit de valeur ou de qualité empêche l’écriture.
Le droit `energy.import_readings` est requis, en plus de `energy.view`.

## Supprimer des relevés

1. Sélectionner le compteur et renseigner les champs **Du / Au** de la consultation.
   Le début est inclus et la fin est exclue.
2. Saisir un **motif** de suppression.
3. Prévisualiser et vérifier le nombre de relevés, le compteur, les bornes UTC
   et le tableau des valeurs concernées (100 premières lignes maximum).
4. Confirmer la suppression.

Après l'ajout ou le retrait, le tableau principal est rechargé
avec les filtres courants, en restant visible pendant l'actualisation.
Le droit `energy.edit_readings` est requis pour le retrait, en plus de
`energy.view`. Une modification des critères invalide l’aperçu ; une modification
des données détectée à la confirmation impose un nouvel aperçu.

### Quels relevés peut-on supprimer ?

La suppression concerne les relevés ajoutés ou importés depuis cet onglet et
reconnus comme éligibles dans l’aperçu. Les anciennes données et la collecte
automatique ne sont pas éligibles. Vérifier la liste proposée avant de confirmer.

## Archivage et traçabilité

Les relevés retirés disparaissent des consultations habituelles. L’opération
est tracée avec l’auteur, le motif, la période et le nombre de relevés concernés.
Il n’existe pas d’action de restauration dans l’interface : vérifier l’aperçu
avant de confirmer.

## Actualisation et incidents réseau

La création de la colonne de provenance est automatique à la première opération.
Les changements peuvent devenir visibles avec un délai ; consulter à
nouveau après application. Une réponse réseau incertaine ne déclenche aucune
relance automatique : vérifier les relevés avant de réessayer.
