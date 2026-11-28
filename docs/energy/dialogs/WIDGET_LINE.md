# Configurer une courbe

La courbe montre l’évolution d’une consommation ou d’un KPI dans le temps.

## Renseigner les réglages

| Réglage | Choix conseillé |
| --- | --- |
| Nom | Un titre qui indique le sujet et le périmètre. |
| Source | Compteurs pour des consommations ; KPI pour des indicateurs existants. |
| Décimales | Entre 0 et 4 selon la précision utile. |
| Légende | L’afficher pour reconnaître les séries. |
| Échelle automatique | L’activer pour voir les petites variations ; la désactiver pour inclure zéro. |
| Regroupement | Pour les compteurs, choisir des séries par compteur, localisation ou usage. |
| Profondeur | Pour un regroupement par localisation, choisir le niveau voulu. |
| Période de calcul | Pour les compteurs, choisir des points journaliers, mensuels ou annuels. |

Avec une source KPI, sélectionner les indicateurs. Leur période de calcul est
définie dans leur configuration ; le regroupement des compteurs ne s’applique pas.

## Choisir la période et les filtres

### Que signifie « Regrouper par » ?

Ce choix définit **ce que représente une courbe**, pas la façon de résumer les
relevés bruts. Pour chaque intervalle, la consommation est d’abord calculée pour
chaque compteur, puis les consommations d’un même groupe sont additionnées.
Ce n’est pas une moyenne des compteurs ni une somme de leurs index bruts.

| Choix | Une courbe représente… | Exemple |
| --- | --- | --- |
| Compteur | Un compteur distinct. | Deux compteurs donnent deux courbes, même dans le même bâtiment. |
| Localisation | Le total des compteurs d’un lieu au niveau choisi. | 10 kWh et 20 kWh dans le bâtiment A donnent un point à 30 kWh. |
| Usage | Le total des compteurs portant l’usage retenu. | Tous les compteurs Chauffage retenus forment une courbe Chauffage. |

**Profondeur des localisations** : 0 désigne la racine, 1 ses enfants, 2 le niveau
suivant. Avec « Site → Bâtiment → Étage », 0 regroupe par site, 1 par bâtiment,
2 par étage. Le niveau est compté depuis la racine, pas depuis le lieu filtré.
Si une branche est plus courte, son dernier lieu disponible est utilisé.

**Période de calcul** définit la largeur de chaque point : jour, mois ou an.
Sur une sélection annuelle avec un calcul mensuel, chaque point représente un
mois ; ce n’est pas douze points portant chacun le total annuel.

Un regroupement par usage est refusé si un compteur conserve plusieurs usages
possibles après filtrage : sélectionner un usage pour lever l’ambiguïté. La
consommation n’est pas partagée automatiquement entre les étiquettes.
Les totaux regroupés exigent des unités compatibles. Une courbe par compteur
peut présenter séparément les compteurs parents et enfants ; ne pas additionner
ensuite ces courbes comme si elles représentaient des consommations indépendantes.

**Hériter** reprend les réglages du dashboard. Un filtre personnalisé remplace
la famille correspondante : une sélection locale de compteurs ne s’ajoute pas
à la sélection globale. Vérifier aussi le fuseau horaire et la comparaison.

Exemple : consommation électrique journalière du mois, avec une courbe par usage.
Des points manquants ne représentent pas nécessairement une consommation nulle.

## Vérifier et conserver

Cliquer sur **Aperçu**, puis vérifier les séries, les unités et les avertissements.
**Appliquer** modifie le dashboard en cours. **Enregistrer** le dashboard conserve
la modification. **Annuler** abandonne les changements du dialogue.
