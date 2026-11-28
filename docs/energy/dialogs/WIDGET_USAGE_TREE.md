# Configurer « Consommations par usage »

Ce widget présente les consommations dans une arborescence d’usages et de
localisations. Il utilise des compteurs, pas des KPI.

## Renseigner les réglages

Saisir un **nom** explicite et choisir les **décimales**, entre 0 et 4.
Conserver les filtres hérités uniquement s’ils respectent les contraintes
ci-dessous ; sinon choisir des réglages locaux adaptés.

## Définir un périmètre compatible

- Choisir au maximum **une localisation**.
- Choisir au maximum **un usage**.
- Inclure les **descendants**.
- Ne pas sélectionner explicitement de compteurs.
- Choisir **aucune comparaison**.

Exemple : suivre les usages électriques d’un bâtiment, avec ses descendants.
Les usages multiples d’un compteur sont des étiquettes : ils ne constituent
pas une ventilation automatique de sa consommation.

## Vérifier et conserver

### Lire les regroupements

Chaque nœud décrit un périmètre de consommation. Les niveaux parents et enfants
servent à expliquer la répartition : ne pas additionner un total et les éléments
qui le composent comme s’ils étaient indépendants. Par exemple, un total de
100 kWh comprenant 40 kWh de chauffage ne devient pas 140 kWh.

Le filtre d’usage choisit les compteurs du périmètre ; ce n’est pas une fonction
de moyenne ni une répartition égale entre les étiquettes d’un compteur.
Vérifier les unités, les branches et les avertissements avant d’interpréter un total.

Cliquer sur **Aperçu**. Si le widget refuse les filtres, vérifier d’abord les
sélections multiples, la sélection de compteurs et la comparaison héritée.
Corriger les réglages locaux avant de recommencer.

**Appliquer** ajoute ou modifie le widget dans le dashboard en cours.
**Enregistrer** le dashboard conserve le changement. **Annuler** abandonne
les changements du dialogue.
