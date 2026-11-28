# Configurer un camembert

Le camembert affiche la part de chaque catégorie dans une consommation totale.
Il utilise des compteurs, sans comparaison avec une autre période.

## Choisir les réglages

1. Saisir le **nom** du graphique.
2. Choisir un regroupement par **compteur**, **localisation** ou **usage**.
3. Pour les localisations, choisir la **profondeur** de regroupement.
4. Choisir les **décimales**, entre 0 et 4.
5. Activer la **légende** pour reconnaître les catégories.
6. Choisir l’affichage des **pourcentages** : aucun, légende, graphique ou les deux.

Les pourcentages portent sur les valeurs représentées. Les étiquettes trop petites
ou susceptibles de se chevaucher peuvent être masquées ; consulter la légende
ou les infobulles pour retrouver ces valeurs.

## Choisir la période et le périmètre

### Que signifie le regroupement ?

Une part représente la consommation sur **toute la période sélectionnée**, selon
la catégorie choisie. Par **compteur**, chaque compteur retenu donne une part.
Par **localisation**, les consommations des compteurs du même lieu sont additionnées.
Par **usage**, celles des compteurs de l’usage retenu sont additionnées.
Ce regroupement ne calcule pas une moyenne et n’additionne pas les index bruts.

Exemple : deux compteurs indépendants de 10 et 30 kWh donnent deux parts par
compteur. S’ils sont dans le même bâtiment A, ils donnent une part de 40 kWh par
bâtiment. Avec un bâtiment B à 60 kWh, A représente 40 % et B 60 % du total affiché.
Ces pourcentages ne sont pas des objectifs ni des évolutions entre périodes.

**Profondeur** : les niveaux partent de la racine, avec 0 pour la racine, 1 pour
ses enfants et 2 pour le niveau suivant. Dans « Site → Bâtiment → Étage »,
choisir 1 pour les bâtiments. Filtrer sur un lieu ne change pas cette numérotation.
Une branche plus courte reste à son dernier lieu disponible.

Pour un regroupement par usage, un compteur ne doit conserver qu’un usage après
filtrage. Sinon le calcul est refusé : filtrer sur un usage, sans supposer de
répartition automatique. Les sélections explicites parent et enfant sont refusées
pour éviter le double comptage ; sans sélection explicite, un ancêtre retenu
écarte ses descendants du total. Les unités des consommations doivent être compatibles.

Garder **Hériter** pour suivre les réglages du dashboard. Un réglage personnalisé
remplace son équivalent global. Éviter de sélectionner à la fois un compteur
général et ses sous-compteurs lorsqu’ils représentent la même consommation.

Exemple : répartition de la consommation électrique entre bâtiments ce mois-ci.

## Vérifier et conserver

Cliquer sur **Aperçu** et vérifier les catégories, les unités et les avertissements.
**Appliquer** modifie le widget en cours. **Enregistrer** le dashboard conserve ce
changement. **Annuler** abandonne la saisie du dialogue.
