# créer et exploiter les dashboards Energy

L’onglet **Dashboards** d’Energy Manager permet de créer des vues personnelles
avec des cartes KPI, courbes, barres, répartitions circulaires et tableaux.
Le module Energy doit être activé et le compte doit disposer de `energy.view`.
Les vues sont personnelles par défaut. Leur propriétaire peut les rendre
disponibles en lecture dans la vue occupant.

Un **dashboard** est une définition enregistrée : filtres, widgets et disposition.
Un **widget** est un bloc qui présente des données calculées à la demande.
Enregistrer une vue ne copie pas les mesures : les lectures utilisent les
historiques QuestDB et les configurations Energy courantes.

Pour l'activation, les profils, la publication et les sauvegardes, consultez le
[guide administrateur des dashboards](ENERGY_DASHBOARDS_ADMIN.md).

## 1. Choisir la représentation adaptée

| Je veux… | Widget | Source et regroupement |
| --- | --- | --- |
| Lire une consommation totale | Carte KPI | Compteurs, total du périmètre. |
| Suivre un ratio comme kWh/m² | Carte KPI | Un KPI existant. |
| Observer une évolution | Courbe | Compteurs par usage, localisation ou compteur ; ou KPI compatibles. |
| Comparer des bâtiments ou des usages | Barres | Compteurs regroupés par localisation ou usage. |
| Comparer les consommations de chaque mois | Barres temporelles | Compteurs, regroupement par temps. |
| Montrer la part de chaque usage | Donut ou camembert | Compteurs, usages non recouvrants. |
| Vérifier les valeurs individuelles | Tableau | Compteurs ou KPI, lignes indépendantes. |
| Explorer un général et son sous-comptage | Consommations par usage | Compteurs imbriqués et reste à compter. |

Une carte nommée « Carte KPI » peut donc afficher soit une consommation de
compteurs, soit un indicateur défini dans l'[éditeur KPI](KPI.md).
Préparez d'abord les [compteurs, usages et localisations](ENERGY_METERS.md).

## 2. Créer et organiser une vue

1. Ouvrir **Dashboards**, puis **Créer un dashboard** et renseigner son nom.
2. Utiliser **Filtres du dashboard** pour choisir la période, la comparaison,
   les localisations et les usages ; préciser les compteurs si nécessaire.
   Les sélecteurs s’ouvrent à la demande avec recherche et cases à cocher.
3. Ajouter un widget depuis la palette, choisir ses données et demander un **Aperçu**.
4. Cliquer sur **Appliquer**, puis déplacer et redimensionner le widget dans la grille.
   Glisser l’en-tête à la souris pour déplacer un widget ; utiliser la poignée
   en bas à droite pour le redimensionner. Une zone en pointillés indique la
   position de dépôt et les voisins se réorganisent dans l’aperçu. Le point de
   prise est conservé ; les espacements de grille sont pris en compte. Déplacer
   le pointeur au bord de l’écran fait défiler la page ; **Échap** annule le geste.
   La disposition n’est modifiée qu’au relâchement, sans recharger les graphiques.
5. Cliquer sur **Enregistrer** pour conserver la vue côté serveur.

Le choix **Camembert** est disponible dans la configuration du widget Donut.
Le réglage **Afficher les pourcentages** propose **Non**, **Dans la légende**,
**Sur le graphique** ou **Graphique et légende**. Il est mémorisé par widget et
s’applique aux donuts et camemberts, avec les décimales configurées. Les parts
utilisent le total mesuré affiché, y compris **Autres** ; une catégorie sans
mesure affiche « — » dans la légende. Les petites parts inférieures à 5 % et les
étiquettes qui se chevaucheraient ne sont pas inscrites dans les secteurs ; leurs
pourcentages restent accessibles dans les infobulles et la légende si activée.
**Mes dashboards** présente les vues dans une table, avec nombre de widgets et
date de modification. La recherche porte sur le nom et la description, sans
sensibilité aux accents. Cliquer sur le nom ouvre la vue ; les icônes permettent
d’ouvrir, renommer, dupliquer ou supprimer. Leurs infobulles indiquent l’action.
La suppression demande confirmation et ne supprime aucune donnée énergétique.

### Premier dashboard : suivi électrique d'un bâtiment

1. Créez **Suivi électrique — Bâtiment A**.
2. Dans les filtres, choisissez **Mois courant**, le fuseau du site, la
   localisation **Bâtiment A**, ses descendants et l'usage **Électricité**.
3. Ajoutez une **Carte KPI**, source compteurs, pour la consommation totale.
   Donnez-lui un titre explicite, par exemple **Électricité du mois — kWh**.
4. Ajoutez une **Courbe** des mêmes compteurs avec une granularité de calcul
   journalière et un regroupement des séries par localisation ou compteur.
   Vérifiez dans l'aperçu que le nombre de séries et le périmètre sont ceux attendus.
5. Ajoutez un **Tableau** pour contrôler les valeurs des compteurs contributeurs.
6. Pour une répartition métier, ajoutez un **Donut** regroupé par usage et
   personnalisez ses usages : **Éclairage**, **Chauffage**, **Prises**.
   Ces étiquettes doivent exister et ne pas se recouvrir sur les compteurs retenus.
7. Vérifiez chaque aperçu, appliquez les widgets, disposez-les puis enregistrez.

Si le total et les secteurs ne représentent pas exactement les mêmes départs,
leurs sommes peuvent différer. Un général électrique inclut parfois des départs
sans sous-compteur ; un donut ne peut pas inventer leur répartition.

### Réglages de présentation

Le titre doit indiquer ce qui est mesuré et, si nécessaire, le périmètre ou la
période locale. Les décimales règlent l'affichage, pas la précision du calcul.
La légende identifie les séries. Sur une courbe, l'échelle automatique adapte
l'axe aux valeurs ; vérifiez l'axe avant de comparer visuellement deux widgets.

**Comprendre le calcul.** La disposition utilise une grille de 12 colonnes. Les
widgets ont une largeur de 3 à 12 colonnes et une hauteur de 2 à 12 unités.
Le serveur refuse les chevauchements. Sur petit écran, la consultation passe
sur une colonne ; préparez la disposition sur ordinateur.

## 3. Comprendre les filtres et les sources

Les sélecteurs présentent des choix à cocher avec recherche, résumé et compteur
de sélection. Les usages reprennent leurs pastilles de couleur et les compteurs
affichent leur unité et leur localisation. La recherche réduit les choix visibles
sans perdre la sélection. **Effacer la sélection** retire tous les choix ; une
sélection vide signifie tous les éléments autorisés pour les filtres de périmètre.
Les choix d’une même famille se combinent par OU, les familles par ET.

Les filtres actifs apparaissent aussi sous forme de pastilles : la croix retire
uniquement la famille concernée. **Réinitialiser** rétablit le mois courant,
l’absence de comparaison, le fuseau du navigateur et un périmètre sans restriction
supplémentaire. Ces changements attendent **Appliquer** ; le message **Modifications
à appliquer** distingue la sélection en cours des données affichées.

**Options avancées** contient le fuseau horaire, l’inclusion des compteurs
désactivés pour l’historique et l’exception permettant d’exclure les localisations
descendantes. Par défaut, sélectionner un bâtiment inclut ses niveaux et zones.
Le fuseau se choisit dans une liste déroulante commune aux autres écrans Energy ;
les fuseaux déjà enregistrés, y compris leurs alias, restent sélectionnables.
Un indicateur signale les exceptions actives même lorsque le volet est replié.
Les anciens réglages sont conservés ; replier le volet ne les réinitialise pas.

Un widget suit les filtres du dashboard, sauf réglage marqué **Personnaliser**.
Un réglage local remplace la famille globale correspondante ; le badge **Réglages
locaux** le signale. Une sélection vide ne remplace jamais un résultat vide par
tous les compteurs.

Les KPI existants sont disponibles dans les cartes, courbes et tableaux. Leurs
formules, sources, objectifs, périodicités et fuseaux restent ceux de l’éditeur KPI.
Les filtres de localisation et d’usage du dashboard ne changent pas leurs sources.
Les graphiques ne mélangent pas compteurs et KPI. Plusieurs KPI d’une courbe doivent
partager unité, périodicité et fuseau.

Les totaux automatiques retiennent le compteur le plus haut de chaque branche
après filtrage. Sélectionner explicitement un parent et son descendant est refusé
dans un agrégat ; un tableau ou des courbes peuvent les afficher séparément.
Pour une répartition par usage, seules les étiquettes appartenant au filtre
sélectionné sont considérées. Une étiquette générale hors filtre ne bloque pas
le regroupement métier. Si un compteur correspond encore à plusieurs usages
sélectionnés, la répartition reste refusée pour éviter de compter sa consommation
plusieurs fois. Les unités incompatibles ne sont pas additionnées.

### Exemple de combinaison et de réglage local

Avec les localisations **Bâtiment A** et **Bâtiment B** et l'usage **Éclairage**,
le périmètre contient les compteurs d'éclairage de A **ou** B. Il ne contient
pas tous les compteurs de ces bâtiments ni tous les éclairages des autres sites.

Un widget qui personnalise la localisation sur **Bâtiment C** remplace A et B
pour cette seule famille ; il conserve l'usage Éclairage hérité. Un filtre local
vide signifie aucune restriction pour sa famille, tandis qu'une intersection de
filtres sans compteur reste un résultat vide. Le détail **Réglages locaux** aide
à comprendre pourquoi deux widgets d'une même vue diffèrent.

### Prévenir le double comptage

**Comprendre le calcul.** La sélection est filtrée avant de chercher les ancêtres
déjà retenus. Dans un agrégat automatique, un général de 1 000 kWh et ses deux
enfants de 200 et 600 kWh ne donnent pas 1 800 kWh : le général retenu couvre sa
branche. Si un filtre retire ce général, ses enfants peuvent devenir contributeurs.

Cette résolution utilise la filiation des compteurs, pas l'arbre des localisations.
Deux compteurs distincts lisant le même chemin ne sont pas fusionnés automatiquement.
Un regroupement par usage exige au plus une étiquette effective par compteur
après application du filtre d'usages ; sinon, réduisez les usages sélectionnés.

Les unités sont comparées comme des libellés exacts, sans conversion générale :
`mWh` et `MWh` sont différents. Pour une puissance ou un débit, l'intégrale est
convertie de l'unité mesurée vers l'unité du résultat configurée sur le compteur
(par exemple `W` vers `kWh` ou `L/min` vers `m³`). Un tableau peut présenter des
unités différentes sur des lignes séparées ; un agrégat doit rester homogène.

### Widget « Consommations par usage »

Ce widget reprend la vue de consommation Energy : usages dépliables, compteurs
imbriqués, proportions par parent, reste à compter et liens vers les historiques.
Il utilise les règles de cette vue, pas la résolution des agrégats génériques
décrite ci-dessus. Le [guide des compteurs](ENERGY_METERS.md) explique cette distinction.

Un usage apparaît une seule fois. Si ses compteurs utilisent plusieurs unités,
le widget affiche les sous-totaux et les compteurs séparément par unité sous cet
usage, sans additionner ni convertir leurs valeurs. Les unités sont comparées
exactement : `l`, `I` (i majuscule) et `m3` constituent trois groupes distincts.
Dépliez l’usage, puis les compteurs parents pour consulter leurs sous-compteurs.
Un sous-compteur est exclu du total uniquement si son parent appartient au même
usage, à la même unité et au périmètre de localisation retenu.

Son périmètre accepte tous les éléments ou **une localisation et un usage maximum**.
Il exige l'inclusion des localisations descendantes et ne propose ni sélection
explicite de compteurs, ni inclusion des désactivés, ni comparaison temporelle.
Si les filtres globaux sont incompatibles, personnalisez ceux de ce widget.

## 4. Périodes, comparaisons et calculs

Les dates personnalisées incluent le dernier jour choisi dans le fuseau affiché.
Les périodes courantes s’arrêtent à l’instant de lecture. Les jours suivent le
calendrier local, y compris les changements d’heure. Les dates de référence sont
consultables dans les données des graphiques.

| Période | Bornes |
| --- | --- |
| Mois courant | Du premier jour du mois à l'instant de lecture. |
| Année courante | Du 1er janvier à l'instant de lecture. |
| 30 derniers jours | Même heure locale 30 jours auparavant, jusqu'à l'instant de lecture. |
| Personnalisée | Du début du premier jour à la fin du dernier jour choisi, limitée à l'instant présent. |

**Comprendre le calcul.** Les calculs utilisent des bornes UTC en millisecondes, avec
une fin exclusive. Du 1er au 31 mars signifie jusqu'au 1er avril à minuit dans
le fuseau choisi. Une période entièrement future ou vide est refusée. Trente
jours civils peuvent représenter une durée différente de `30 × 24 h` lorsqu'un
changement d'heure intervient.

### Calcul des valeurs et des points

Les compteurs cumulatifs utilisent leurs progressions d'index et leur coefficient ;
les puissances et débits sont intégrés puis convertis dans l'unité du résultat
configurée sur chaque compteur. Les cartes présentent le résultat sur
la période globale. Les courbes et barres temporelles recalculent la consommation
sur chaque intervalle journalier, mensuel ou annuel configuré.

Un KPI conserve sa formule et sa périodicité. Un ratio mensuel est recalculé depuis
les sources de chaque mois ; le résultat de la carte annuelle n'est pas la somme
des ratios mensuels. Les filtres géographiques du dashboard ne transforment pas
un KPI de tout le site en KPI d'un bâtiment.

### Choisir une référence temporelle

- **Période précédente** : un mois civil complet se compare au mois civil précédent,
  une année civile complète à la précédente. Dans les autres cas, la référence
  précède immédiatement la sélection et a la même durée écoulée.
- **Même période N−1** : les deux bornes sont décalées de 12 mois dans le fuseau
  choisi. Une date telle que le 29 février peut être ajustée ; consultez les
  bornes de référence calculées.

Un mois courant incomplet ne se compare donc pas automatiquement au mois précédent
entier. La comparaison du dashboard est distincte de l'objectif d'un KPI : le
premier compare deux résultats, le second applique la cible définie dans le KPI.

**Appliquer** change la sélection de consultation ; **Actualiser** relance la
lecture. Ces actions n’enregistrent pas de nouveaux réglages par défaut en mode
consultation. Rouvrir la vue restaure sa définition enregistrée.

## 5. Qualité, données manquantes et lecture des graphiques

Zéro et absence sont distingués : une valeur absente s’affiche « — ». Les résultats
partiels sont signalés discrètement par **Partiel**, en gris près de la période.
Le survol explique l’état ; un clic ouvre la couverture des sources. Une période
civile simplement en cours ne déclenche pas d’avertissement supplémentaire.
Les erreurs empêchant la lecture restent explicitement visibles. Pendant une nouvelle lecture, les anciennes
valeurs sont atténuées ; après échec, elles sont marquées **Valeurs non actualisées**.
Un widget en erreur dispose de **Réessayer** sans bloquer les autres widgets.

Une comparaison affiche `(valeur courante − référence) / référence × 100` dès
que les deux valeurs sont disponibles et finies et que la référence est non nulle.
Si une des périodes n’est couverte que partiellement, le pourcentage reste visible
avec un astérisque discret, sans prorata ni projection. Survoler
la comparaison explique la couverture partielle. Une référence absente ou égale à zéro
laisse le pourcentage indisponible, avec une explication dans l’infobulle.

Par exemple, 120 kWh contre 100 kWh donnent **+20 %**. Ce signe décrit une
variation, pas un verdict métier : une augmentation de production peut être
souhaitable, une augmentation de consommation peut nécessiter une analyse.

Les données des graphiques et la couverture des sources sont accessibles dans des
volets dépliables. La couverture indique les bornes et le nombre de relevés ; elle
ne garantit pas à elle seule l’absence de lacunes entre les relevés.
Une répartition circulaire utilise les valeurs mesurées non négatives dont le
total est strictement positif. Une couverture partielle ou un compteur sans
relevé ne bloque pas les autres valeurs : l’indicateur **Partiel** précise, au survol
ou dans son détail, que les pourcentages portent sur les données disponibles, sans projection.
Les catégories sans mesure restent identifiées dans la légende et le détail,
sans être transformées en zéros mesurés. Si toutes les données manquent, si le
total est nul ou si une valeur est négative, un message spécifique l’indique.
La répartition n’accepte pas de comparaison temporelle.

**Comprendre le calcul — agrégation partielle.** Un total scalaire peut additionner
les valeurs disponibles et rester marqué partiel si un contributeur manque.
Les points d'une série regroupée sont plus stricts : si un contributeur du groupe
manque sur l'intervalle, le point agrégé est absent. Cela évite de représenter une
baisse artificielle de la courbe comme une baisse réelle de consommation.

Avec 200 kWh d'éclairage, 600 kWh de chauffage et des prises sans mesure, un donut
présente **25 %** et **75 %** sur les **800 kWh mesurés**. Il ne prouve pas que les
prises consomment zéro ni que ces parts couvrent tout le bâtiment. S'il y a plus
de huit catégories, les sept premières sont conservées et les suivantes réunies
dans **Autres** ; les contributeurs restent consultables dans le détail.

Vérifiez les bornes et le nombre de points dans **Couverture des sources**, puis
les valeurs dans le détail des données. Une intégration peut relier deux relevés
éloignés : la couverture des extrémités ne suffit pas à garantir une mesure continue.

## 6. Enregistrement, publication et droits

Les définitions sont personnelles, propres au projet et retrouvées depuis un
autre navigateur. **Annuler** restaure la dernière version enregistrée. Un conflit
entre deux onglets conserve la copie de travail et propose **Enregistrer une copie**
ou **Recharger la version enregistrée**.

### Enregistrer ou consulter

**Appliquer** un widget le place dans la copie de travail ; **Enregistrer** conserve
le dashboard complet. Un aperçu ne sauvegarde pas la définition. En consultation,
changer la période puis appliquer ne remplace pas les filtres enregistrés.
Une duplication crée une définition indépendante ; elle ne duplique pas les mesures.

Les révisions empêchent qu'un onglet écrase silencieusement les modifications
d'un autre. En cas de conflit, conservez votre travail avec **Enregistrer une copie**
ou rechargez la définition du serveur avant de reprendre les changements.

### Publier dans la vue occupant

Dans l'éditeur, cochez **Disponible dans la vue occupant**, puis enregistrez.
Le dashboard apparaît en lecture dans le choix de vue de la page occupant.
Seul son propriétaire conserve les actions de modification et de retrait de la
publication. Décochez l'option et enregistrez pour le retirer de cette liste.

La publication le rend consultable par les comptes disposant de `energy.view_public`
ou `energy.view` ; elle ne crée pas un accès anonyme ni une liste de destinataires.
Ces comptes doivent avoir terminé le changement de mot de passe requis.
Vérifiez les périmètres et les résultats avant de publier.

La vue occupant conserve la période choisie. Sa localisation globale s'applique
si le dashboard n'impose pas déjà de localisation ; les réglages locaux des
widgets conservent leur priorité. Les KPI restent liés à leurs sources propres.
Les badges signalent les périmètres imposés. Le choix du dashboard peut être
retrouvé par l'URL `?dashboard=ID`, sous réserve des droits et de sa publication.
Si aucune vue n'est publiée, la page affiche un état vide.

| Action | Droit et propriété |
| --- | --- |
| Créer et consulter ses dashboards personnels | `energy.view` |
| Modifier, supprimer ou publier une définition | `energy.view`, propriétaire du dashboard |
| Lire un dashboard publié | `energy.view_public` ou `energy.view` |
| Modifier les compteurs ou les KPI utilisés | Droits propres aux éditeurs correspondants |

### Conserver ses vues

Enregistrer le dashboard avant de quitter la page. Pour les sauvegardes et les restaurations, contacter l’administrateur : les vues et les mesures doivent toutes deux être conservées.

## 7. Limites et diagnostic

- 20 dashboards par compte et projet, 20 widgets par dashboard.
- Les widgets de compteurs n’ont pas de plafond de 128 sources : leurs valeurs
  sont calculées par lots, sans troncature du périmètre. Les tableaux conservent
  toutes les lignes et les paginent par 20.
- Les courbes peuvent regrouper des centaines de compteurs par usage ou
  localisation ; les nouvelles courbes proposent le regroupement par usage.
  La limite de 8 porte sur les séries affichées après regroupement. Le mode
  **Par compteur** reste disponible pour comparer des compteurs individuellement.
  Les barres temporelles agrègent tous les compteurs sélectionnés dans une série.
- Les widgets de KPI conservent leurs limites propres de définitions et de sources.
- 20 catégories pour les barres ; 8 secteurs pour les répartitions, avec regroupement
  en **Autres** et détail dans le tableau accessible.
- Périodes de dix ans maximum, sous réserve des limites plus strictes du moteur KPI
  sur les relevés et les points de courbe. Une limite dépassée demande de réduire
  la sélection ; les résultats ne sont pas tronqués silencieusement.
- Consultation sur une colonne sur écran étroit ; édition de grille prévue sur ordinateur.
- Pas de partage d'édition entre propriétaires, d'export propre aux widgets ou
  d'actualisation automatique des dashboards personnels.

| Symptôme | Vérification ou action |
| --- | --- |
| Le widget ne retourne aucun compteur | Intersection des filtres, localisation des compteurs et activation. |
| Deux widgets diffèrent malgré les filtres globaux | Réglages locaux et sources KPI à périmètre fixe. |
| Double comptage refusé | Retirer le parent ou ses descendants de la sélection explicite d'un agrégat. |
| Regroupement par usage refusé | Ne garder qu'une étiquette effective par compteur dans les usages sélectionnés. |
| Unités incompatibles | Réduire le périmètre ou afficher les compteurs dans un tableau. |
| Donut indisponible | Total nul, données toutes absentes, valeur négative ou comparaison active. |
| Trop de séries | Regrouper par usage ou localisation ; contrôler les huit séries finales. |
| Consommations par usage refuse les filtres | Une localisation et un usage maximum, descendants inclus, sans comparaison ni sélection de compteurs. |
| Valeurs anciennes après erreur | Vérifier Historian puis utiliser Réessayer ou Actualiser. |
| Évolution en pourcentage absente | Référence manquante, nulle ou résultat non fini ; consulter l'infobulle. |
| Dashboard absent de la vue occupant | Publication enregistrée, droits et compte autorisé à consulter. |
| Enregistrement refusé | Révision concurrente, quota, disposition ou stockage ; conserver la copie de travail. |

### Sources de consommation par période

Les widgets acceptent les compteurs de type **Consommation par période**,
y compris dans une sélection contenant des compteurs à index ou en puissance.
Pour une source mensuelle, choisissez des mois complets (ou une année complète)
et le même fuseau que celui du compteur. Dans un widget à courbes ou barres
par temps, choisissez la granularité mensuelle ou annuelle. Une granularité plus
fine ou une période tronquée produit une valeur indisponible, sans prorata.
Une valeur datée de n'importe quel jour du mois représente le mois entier,
dans le fuseau du compteur. Une seule valeur est attendue par période, comme décrit
dans [le guide des compteurs](ENERGY_METERS.md#consommation-par-période).
