# Configurer un graphique en barres

Les barres comparent des consommations entre compteurs, lieux, usages ou périodes.
Ce widget utilise des compteurs.

## Choisir la représentation

1. Saisir un **nom** explicite.
2. Choisir le **regroupement** : compteur, localisation, usage ou temps.
3. Pour les localisations, choisir la **profondeur**.
4. Pour un regroupement par temps, choisir la **période de calcul** : jour, mois ou an.
5. Régler les **décimales** entre 0 et 4 et l’affichage de la **légende**.
6. Choisir où afficher les **pourcentages** : nulle part, dans la légende,
   sur le graphique ou aux deux endroits.

Les pourcentages sont une aide à la comparaison. Ne pas additionner des valeurs
d’unités différentes ni confondre usages multiples et partage d’une consommation.

## Définir le périmètre

### Que représente chaque barre ?

Le **regroupement** choisit les catégories affichées. L’**agrégation** du groupe
est l’addition des consommations calculées des compteurs retenus ; aucune
moyenne ni addition des index bruts n’est effectuée.

| Regroupement | Signification d’une barre |
| --- | --- |
| Compteur | La consommation d’un compteur sur toute la période sélectionnée. |
| Localisation | La somme des consommations des compteurs d’un même lieu, au niveau choisi, sur toute la période. |
| Usage | La somme des consommations des compteurs portant l’usage retenu, sur toute la période. |
| Temps | Le total du périmètre pour un intervalle : un jour, un mois ou un an selon la période de calcul. |

Exemple : deux compteurs indépendants consomment 10 et 20 kWh en janvier dans le
bâtiment A. Par compteur : deux barres de 10 et 20 kWh. Par localisation au niveau
bâtiment : une barre de 30 kWh. Par temps avec calcul mensuel : une barre Janvier
de 30 kWh, puis les totaux des autres mois sélectionnés.

**Profondeur** : 0 = racine, 1 = ses enfants, 2 = niveau suivant. Dans « Site →
Bâtiment → Étage », choisir 1 pour regrouper par bâtiment, même si le filtre
sélectionne déjà un bâtiment. Une branche plus courte reste à son dernier lieu.

Un compteur avec plusieurs usages encore retenus rend le regroupement par usage
ambigu : filtrer sur un usage. Aucun partage automatique entre usages n’est fait.
Pour les totaux, ne pas sélectionner explicitement un compteur général et ses
sous-compteurs ensemble : la sélection est refusée pour éviter le double comptage.
Sans sélection explicite, les descendants dont un ancêtre est retenu sont écartés.
Les totaux exigent aussi des unités compatibles ; les décimales ne convertissent pas les unités.

Garder **Hériter** pour suivre les filtres du dashboard. Un réglage personnalisé
remplace le filtre correspondant. Choisir une période, les compteurs concernés
et, si nécessaire, une comparaison avec une période précédente.

Exemple : comparer les consommations mensuelles de plusieurs bâtiments.

## Vérifier et conserver

**Aperçu** permet de contrôler les catégories et les valeurs avant application.
Corriger les sources ou les filtres si des avertissements apparaissent.
Cliquer sur **Appliquer**, puis **Enregistrer** le dashboard.
**Annuler** conserve le widget tel qu’il était avant l’ouverture du dialogue.
