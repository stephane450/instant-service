# Configurer une carte de valeur

La carte met en avant une valeur de consommation ou un KPI.

## Choisir les données

1. Renseigner un **nom** court et explicite.
2. Choisir la source **Compteurs** ou **KPI**.
3. Pour les compteurs, choisir le périmètre dans les filtres.
4. Pour les KPI, sélectionner un seul indicateur. Ses propres règles
   de calcul restent applicables ; les filtres de compteurs ne les remplacent pas.
5. Choisir les **décimales**, de 0 à 4.

## Période et comparaison

### Que représente le total ?

Avec une source **Compteurs**, la carte additionne les consommations calculées
des compteurs retenus, sur la période choisie. Deux compteurs indépendants de
10 et 20 kWh donnent 30 kWh. Ce n’est ni la moyenne de 15 kWh ni la somme de
leurs index cumulés. Le mode de chaque compteur détermine d’abord sa consommation.

Les unités doivent être compatibles. Sélectionner explicitement un compteur
général et ses sous-compteurs est refusé pour éviter de compter deux fois la
même consommation. Sans sélection explicite, un ancêtre retenu écarte ses descendants
du total. Vérifier les avertissements : un total partiel ne signifie pas que les
compteurs sans données ont réellement consommé zéro.

Avec une source **KPI**, la carte affiche le résultat de l’unique indicateur
sélectionné. Elle ne recalcule pas une somme des variables de sa formule.

Conserver **Hériter** pour reprendre les filtres du dashboard. Choisir un réglage
personnalisé uniquement pour une exception : une période ou un périmètre local
remplace le réglage correspondant du dashboard. Il ne s’y ajoute pas.

Choisir une comparaison pour afficher l’évolution par rapport à la période
précédente ou à l’année précédente. Sans référence exploitable, l’évolution
peut rester indisponible.

Exemple : une carte « Électricité du mois » sur les compteurs du bâtiment A.

## Vérifier et conserver

Utiliser **Aperçu** pour vérifier la valeur, son unité et les avertissements.
**Appliquer** met à jour le widget dans le dashboard en cours ; cliquer ensuite
sur **Enregistrer** dans le dashboard pour conserver la modification.
**Annuler** ferme le dialogue sans appliquer les changements.
