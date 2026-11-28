# Configurer un tableau de valeurs

Le tableau présente les résultats et leurs informations de lecture sous forme
de lignes. Il accepte des compteurs ou des KPI.

## Choisir les données

1. Saisir un **nom** qui identifie le contenu du tableau.
2. Choisir la source **Compteurs** ou **KPI**.
3. Pour les KPI, sélectionner les indicateurs à afficher.
4. Choisir les **décimales**, de 0 à 4.
5. Vérifier la période et, si nécessaire, la comparaison.

Les KPI conservent leurs propres sources et règles de calcul. Leur sélection
ne devient pas une sélection de compteurs.

## Hériter ou personnaliser les filtres

### Les lignes sont-elles additionnées ?

Le tableau présente les compteurs ou KPI séparément. Une ligne de compteur
contient sa consommation calculée sur la période ; une ligne de KPI contient
le résultat de sa formule. Il n’existe pas ici de fonction de regroupement à choisir.

Exemple : un compteur général à 100 kWh et son sous-compteur à 40 kWh peuvent
être affichés ensemble pour comparaison. Ne pas additionner ces deux lignes
pour annoncer 140 kWh : les 40 kWh peuvent déjà faire partie des 100 kWh.
Les lignes peuvent aussi avoir des unités différentes ; leur juxtaposition
ne rend pas ces valeurs additionnables.

Avec **Hériter**, le tableau suit le dashboard. Une exception locale remplace
le réglage correspondant : période, périmètre ou autre filtre disponible.
Dans les filtres des compteurs, une sélection vide signifie tous les éléments
du périmètre autorisé. Pour une source KPI, sélectionner au moins un indicateur.

Exemple : afficher les consommations des compteurs d’un étage pour le mois courant.

## Vérifier et conserver

Utiliser **Aperçu** pour vérifier les lignes, les unités et les avertissements.
Un tiret ou un résultat indisponible ne signifie pas nécessairement zéro.
Cliquer sur **Appliquer**, puis **Enregistrer** le dashboard.
**Annuler** ferme le dialogue sans appliquer les changements.
