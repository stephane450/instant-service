# Configurer un graphique en anneau

L’anneau représente la répartition d’une consommation sur la période choisie.
Il utilise des compteurs et ne compare pas deux périodes.

## Renseigner les champs

| Champ | Utilisation |
| --- | --- |
| Nom | Décrire la répartition, par exemple « Électricité par bâtiment ». |
| Regroupement | Compteur, localisation ou usage. |
| Profondeur | Niveau de localisation, si ce regroupement est choisi. |
| Décimales | Précision des valeurs, de 0 à 4. |
| Légende | Afficher les noms des parts. |
| Pourcentages | Aucun, légende, graphique ou les deux. |

Les petites parts peuvent ne pas porter de pourcentage sur le graphique pour
éviter les chevauchements. Utiliser alors la légende ou les infobulles.

## Choisir les filtres

### Comprendre le regroupement et les parts

Chaque part est un **total de consommation sur toute la période sélectionnée** :

- **Compteur** : une part par compteur retenu.
- **Localisation** : une part par lieu au niveau choisi, additionnant ses compteurs.
- **Usage** : une part par usage retenu, additionnant les compteurs correspondants.

Il ne s’agit ni d’une moyenne ni de l’addition des index bruts. Deux compteurs
indépendants de 10 et 30 kWh dans le bâtiment A forment un groupe de 40 kWh.
Si le bâtiment B représente aussi 40 kWh, les deux bâtiments occupent chacun 50 %
du total représenté. Le pourcentage porte sur les parts mesurées affichées,
pas sur un objectif ni sur une durée.

**Profondeur** : 0 = racine ; 1 = ses enfants ; 2 = niveau suivant. Pour « Site →
Bâtiment → Étage », choisir 1 pour les bâtiments. Le filtre de lieu ne remet pas
ce compteur de niveaux à zéro. Une branche plus courte garde son dernier lieu.

Un regroupement par usage est refusé si un compteur appartient encore à plusieurs
usages après filtrage. Choisir un usage pour lever l’ambiguïté ; aucun partage
automatique n’est fait. Une sélection explicite parent et enfant est également
refusée ; sans sélection explicite, les descendants couverts par un ancêtre retenu
sont écartés des totaux. Des unités incompatibles empêchent l’agrégation.

**Hériter** reprend le périmètre et la période du dashboard. Une exception locale
remplace le réglage correspondant. Vérifier que les compteurs comparés utilisent
des unités compatibles et ne mélangent pas un total avec ses sous-compteurs.

## Vérifier et conserver

Demander un **Aperçu** pour contrôler les parts et les avertissements.
Une donnée manquante ne doit pas être interprétée comme une consommation nulle.
Cliquer sur **Appliquer**, puis **Enregistrer** le dashboard. **Annuler** abandonne
les changements du dialogue.
