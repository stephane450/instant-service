# création et calcul des KPI dans l'IHM Énergie

## 1. Comment fonctionne un KPI

Un KPI est une **formule** appliquée à des **variables**. Chaque variable est définie dans une **source**. Pour le calcul, l'application :

1. lit chaque source sur la période choisie (24 h, 7 jours, mois en cours, année en cours ou personnalisée) ;
2. réduit chaque source à un nombre ;
3. injecte ces nombres dans la formule.

Une **agrégation** transforme plusieurs relevés en une seule valeur : somme,
moyenne, minimum, etc.

### Partir du besoin métier

| Je veux calculer… | Sources nécessaires | Calcul |
|---|---|---|
| Une consommation | Compteur actif | Source **Compteur** |
| Une énergie à partir d'une puissance | Historian, puissance en kW | **Intégrale (heures)** |
| Une puissance moyenne | Historian, puissance en kW | **Moyenne temporelle** |
| Une consommation par m² | Compteur + constante surface | `energie / surface` |
| Une consommation par pièce | Énergie + quantité produite sur la période | `energie / production` |
| Un coût énergétique | Énergie + constante tarif par unité d'énergie | `energie * tarif` |
| Une consommation rapportée au climat | Énergie + KPI DJU | `energie / dju` |

### Créer son premier KPI : consommation par m²

1. Ouvrez **Nouveau KPI**, saisissez le nom **Consommation par m²** et l'unité **kWh/m²**.
2. Choisissez une périodicité **mensuelle** et le fuseau du site, par exemple `Europe/Paris`.
3. Ajoutez une source **Compteur**, nommez-la `energie` et choisissez un compteur
   dont la consommation est exprimée en kWh.
4. Ajoutez une source **Constante**, nommez-la `surface` et saisissez `600` pour 600 m².
5. Saisissez la formule `energie / surface`.
6. Sélectionnez une période couverte par les mesures, puis utilisez **Aperçu**.
   Pour 1 200 kWh sur la période, le résultat attendu est **2 kWh/m²**.
7. Vérifiez la couverture des sources, puis enregistrez.

L'unité est déclarative : l'application ne vérifie pas la cohérence dimensionnelle
et ne convertit pas les unités à partir de leur libellé. Vérifiez les unités des
sources et appliquez les conversions nécessaires dans les formules ou facteurs.

Dans la fenêtre **Nouveau KPI** / **Modifier le KPI**, vous renseignez :

- **Nom**, **Unité**, **Catégorie**, **Fuseau horaire**.
- **Périodicité de la courbe** : journalière, mensuelle ou annuelle.
- **Objectif** (optionnel) : valeur cible fixe, ou évolution par rapport à la même période de l'année précédente.
- **Formule**.
- **Sources** (bouton **Ajouter une source**).

La périodicité découpe la courbe en jours, mois ou années calendaires. Le fuseau
horaire fixe leurs limites : avec `Europe/Paris`, une journée de changement d'heure
peut durer 23 ou 25 heures. La formule est recalculée sur chaque intervalle ; pour
un ratio, les sources sont agrégées sur l'intervalle avant la division.
Par exemple, sur un an affiché avec une périodicité mensuelle, chaque point
représente le KPI recalculé sur son mois. La carte calcule le KPI sur l'ensemble
de la période sélectionnée ; elle n'additionne pas les ratios mensuels.

### Objectifs

Un objectif définit une cible et le sens de réussite : une valeur **au plus égale**
à la cible (par exemple une consommation) ou **au moins égale** (par exemple une production).

- **Cible fixe** : une valeur saisie, dans l'unité du KPI.
- **Référence N−1** : le KPI est recalculé sur la même période calendaire de l'année
  précédente, dans le même fuseau. Avec une évolution de **−5 %**, la cible vaut
  `référence × 0.95` : une référence de 100 donne une cible de 95.

La comparaison exige une période calendaire complète correspondant à la
périodicité du KPI. Sur une carte, une sélection couvrant plusieurs intervalles
est incompatible avec cette comparaison ; la courbe compare chaque intervalle séparément.
Une période en cours, tronquée ou dont la couverture est incomplète ne reçoit pas
de verdict « atteint » ou « non atteint ». Sans données de référence N−1, la cible
historique est indisponible ; la valeur du KPI peut rester consultable.

## 2. Les sources

Chaque source a un **nom de variable** (lettres, chiffres et _, en commençant par une lettre) et un **Type de source**.
Les noms sont uniques dans un KPI ; `pi` et `e` sont réservés aux constantes mathématiques.
**Historian** désigne les séries historiques stockées dans **QuestDB**. Le chemin
identifie la série ; aucune requête SQL n'est à saisir dans le KPI.

| Type | Rôle |
|---|---|
| **Constante** | Un nombre fixe (surface, tarif, etc.). |
| **Historian** | Une série de mesures lue par son **chemin**, qui doit être agrégée. |
| **Compteur** | La consommation d'un compteur actif, avec une référence à choisir. |
| **Autre KPI** | Le résultat d'un autre KPI sur la même période. |

Pour les sources **Compteur** et **Autre KPI**, cliquez sur le bouton **…** à côté
de la référence (infobulle **Choisir une source…**).
La fenêtre de sélection affiche les compteurs dans leur arborescence et les KPI
par catégorie. Dépliez les branches ou saisissez une recherche : les résultats
s’actualisent à chaque frappe et les branches correspondantes s’ouvrent.
La recherche ignore la casse et les accents ; elle porte sur le nom, la
description, l’identifiant, l’unité et le chemin du compteur ou la catégorie du KPI.
Les descriptions, unités et formules affichées aident à distinguer les références.
Cliquez sur une source pour la reporter dans le formulaire ; fermer la fenêtre
sans choisir conserve la sélection précédente et les autres champs de la source.

Les compteurs désactivés ou « estimés » ne peuvent pas être sélectionnés ; leurs
ancêtres peuvent rester visibles pour situer une branche. Le KPI en cours
d’édition et les KPI qui en dépendent, directement ou indirectement, ne sont pas
proposés pour éviter les dépendances circulaires.

Une source **Compteur** de type puissance ou débit intègre les relevés puis
applique la conversion configurée sur le compteur, par exemple `W` vers `kWh`
ou `L/min` vers `m³`. Sa valeur est dans l'unité du résultat du compteur ;
aucune conversion supplémentaire n'est nécessaire dans la formule du KPI.
Une source **Historian** reste une série brute : ses transformations, agrégations
et facteurs sont configurés explicitement dans le KPI.

### Dépendances entre KPI

Les chaînes sont possibles : un KPI peut dépendre d'un autre qui utilise lui-même
un troisième KPI. Les références inconnues et les dépendances circulaires, par
exemple A → B → A, sont refusées à la validation.

Le KPI référencé est recalculé avec les mêmes bornes temporelles que le KPI
appelant. Sa propre périodicité de courbe ne modifie pas ces bornes : un KPI
mensuel utilisant un KPI habituellement affiché par jour obtient son résultat
sur le mois, sans sommer ses résultats journaliers. Les objectifs des KPI
référencés n'interviennent pas dans la formule. Une erreur se propage aux dépendants.

## 3. Source « Historian » : les champs

| Champ | Rôle |
|---|---|
| **Chemin** | Chemin de la série de mesures. |
| **Agrégation** | Comment résumer les mesures en un nombre (section 4). |
| **Facteur multiplicatif** | Nombre multiplié au résultat final. Par défaut 1. |
| **Transformation des relevés (value)** | Formule appliquée à **chaque mesure avant** l'agrégation. |

L'ordre de calcul est toujours : **transformation, agrégation, puis facteur**.
Le facteur attend un nombre, pas une expression : saisissez par exemple
`0.041666666666666664` pour 1/24, et non `1 / 24`.

**Comprendre le calcul — delta transformé.** Si la transformation est `f(value)` et
le facteur $k$, le delta vaut :

$$
\Delta = k\left(f(x_{\mathrm{fin}})-f(x_{\mathrm{début}})\right)
$$
Une transformation non linéaire change donc la signification d'un delta d'index.

## 4. Les modes d'Agrégation

Exemple commun : une puissance en kW, mesurée à 0 h (2), 1 h (4) et 3 h (4).

| Libellé de la liste | Ce que ça calcule | Résultat de l'exemple |
|---|---|---|
| **Dernière valeur** | La dernière mesure de la période. | 4 |
| **Delta d'index** | Dernier relevé moins le premier. | 2 |
| **Somme des relevés** | Addition de toutes les mesures. | 10 |
| **Moyenne temporelle** | Moyenne pondérée par le temps. | ≈ 3,67 |
| **Minimum** | La plus petite valeur. | 2 |
| **Maximum** | La plus grande valeur. | 4 |
| **Intégrale (heures)** | Surface sous la courbe, en heures. | 11 |

### Dernière valeur
Pour le **dernier état connu sur la période choisie** : température, niveau, dernier index lu.

### Delta d'index
Pour un **index cumulatif** qui ne fait qu'augmenter, comme un compteur. Index 1000, 1040, 1100 : la consommation est 1100 − 1000 = **100**.

- Seules les valeurs aux deux bornes du calcul comptent ; elles peuvent être interpolées.
- Une remise à zéro pendant la période n'est pas corrigée : le résultat peut être
  sous-estimé ou négatif. Dans ce cas, utilisez une source de type **Compteur**,
  qui tient compte des remises à zéro internes à la période. Une borne située
  entre deux relevés traversant une remise à zéro reste indisponible.

### Somme des relevés
Additionne les valeurs, sans tenir compte du temps écoulé. Convient aux **quantités par relevé** (pièces produites à chaque relevé).

$$
S = \sum_{i=1}^{n} x_i
$$

Ici, $n$ est le nombre de relevés retenus et $x_i$ la quantité du relevé $i$.

À éviter sur une puissance : le résultat n'est ni une énergie ni une moyenne.

### Moyenne temporelle
La valeur **moyenne dans le temps**, calculée en supposant une évolution en ligne
droite entre deux mesures. Elle correspond à l'intégrale divisée par la durée couverte.

Dans l'exemple, la puissance passe de 2 à 4 kW pendant la première heure, puis
reste à 4 kW pendant deux heures. La moyenne temporelle vaut donc
`11 kWh / 3 h ≈ 3,67 kW`, tandis que la moyenne simple des trois relevés vaut 3,33 kW.
À utiliser pour une puissance moyenne ou une température moyenne.

**Comprendre le calcul.** Avec les instants `t_i` en secondes et les valeurs `x_i`
après transformation, la méthode des trapèzes donne :

$$
\overline{x} = \frac{1}{t_n-t_1}\int_{t_1}^{t_n} x(t)\,dt
= \frac{\displaystyle\sum_{i=1}^{n-1}\frac{x_i+x_{i+1}}{2}(t_{i+1}-t_i)}{t_n-t_1}
$$

La fonction $x(t)$ représente l’évolution linéaire entre les mesures ; $t_1$ et
$t_n$ délimitent la durée couverte. Les $n$ points incluent les bornes calculées.

La somme porte sur chaque paire de points consécutifs. Le facteur multiplicatif
de la source est appliqué ensuite.

### Minimum et Maximum
Pour un **creux** ou un **pic** : puissance de base, puissance maximale appelée.

### Intégrale (heures)
Pour passer d'une **puissance à une énergie** : 2 kW pendant 1 h donnent 2 kWh. L'application suppose une évolution en ligne droite entre deux mesures.

Dans l'exemple : (2+4)/2 × 1 h + (4+4)/2 × 2 h = 3 + 8 = **11 kWh**.

**Comprendre le calcul.** Avec les mêmes conventions que pour la moyenne :

$$
I_h = \frac{1}{3600}\int_{t_1}^{t_n} x(t)\,dt
= \sum_{i=1}^{n-1}\frac{x_i+x_{i+1}}{2}\frac{t_{i+1}-t_i}{3600}
$$

Les instants sont exprimés en secondes : le diviseur $3600$ convertit les durées
en heures. Pour une puissance $x$ en kW, $I_h$ s’exprime en kWh.

Le facteur multiplicatif est appliqué ensuite. Les durées sont les durées réelles
écoulées, y compris lors d'un changement d'heure.

### Quel mode choisir ?

| Ma donnée est… | Je veux… | Mode |
|---|---|---|
| Un index de compteur cumulatif | La consommation sur la période | **Delta d'index** |
| Une puissance | L'énergie consommée | **Intégrale (heures)** |
| Une puissance ou une température | Le niveau moyen | **Moyenne temporelle** |
| Une puissance | Le pic ou le creux | **Maximum** / **Minimum** |
| Une quantité par relevé | Le total | **Somme des relevés** |
| Un état | La valeur actuelle | **Dernière valeur** |

### Contraintes

- **Delta d'index**, **Moyenne temporelle** et **Intégrale (heures)** exigent
  **au moins 2 points de calcul**, valeurs aux bornes incluses.
- Les dates des relevés doivent être strictement croissantes.
- L'application n'impose pas de durée maximale entre deux relevés. Pour
  **Moyenne temporelle** et **Intégrale (heures)**, une longue coupure sans relevé
  est interpolée en ligne droite et peut fausser le résultat. Un relevé présent
  mais invalide ou de mauvaise qualité rend le calcul concerné indisponible.
  Le tableau **Couverture des sources** (nombre de relevés, début, fin) aide à
  repérer les problèmes, sans garantir l'absence de lacunes.

### Bornes et couverture de la période

Pour **Delta d'index**, **Moyenne temporelle** et **Intégrale (heures)**,
l'application utilise les valeurs aux bornes de la période. Si une borne ne
correspond pas à un relevé, elle est interpolée entre deux relevés voisins valides,
éventuellement situés en dehors de la période. Aucune valeur n'est extrapolée
au-delà des relevés disponibles.

L'**interpolation linéaire** suppose une évolution régulière entre deux relevés :
à mi-chemin entre les instants de mesure, la valeur estimée est la moyenne des deux valeurs.

Une carte peut calculer la portion disponible de chaque source et signaler une
couverture partielle. Les sources peuvent alors couvrir des durées différentes :
un ratio mérite d'être vérifié avant interprétation. Les courbes exigent une
couverture des bornes de chaque intervalle. Lorsqu'une source ne dispose pas
de données suffisantes sur un intervalle, sa contribution à la formule vaut **0**.
Un avertissement indique les sources et périodes concernées sur les courbes,
les cartes et l'aperçu ; il est propagé aux KPI dépendants. Un zéro réellement
mesuré ne produit pas d'avertissement. Les erreurs de lecture, les données de
mauvaise qualité et les formules invalides restent des erreurs.
Par exemple, sur une sélection de 24 h avec des mesures disponibles uniquement
de 10 h à 16 h, une carte peut intégrer ces 6 h ou calculer leur moyenne, avec une
couverture partielle. Une courbe demandant un point pour la journée entière ne
utilise zéro pour cette source sans couverture de ses bornes, avec un avertissement.

**Dernière valeur**, **Somme des relevés**, **Minimum** et **Maximum** utilisent
uniquement les relevés à partir du début inclus et avant la fin exclue de la période.
Le tableau d'exemple ci-dessus illustre les agrégations sur les trois points fournis ;
dans une sélection finissant exactement à 3 h, le relevé de 3 h est exclu de ces quatre modes.

## 5. Les formules

Il existe **deux endroits** où écrire une formule, avec le même langage.

| Champ | S'applique… | Variables disponibles |
|---|---|---|
| **Transformation des relevés (value)** | À chaque mesure d'une source Historian, avant l'agrégation. | `value` |
| **Formule** (du KPI) | Au résultat final, après agrégation des sources. | Les noms des variables des sources |

### Exemples

- **Formule du KPI** `energie / production`, avec les variables `energie` et `production` définies dans les sources. Résultat : kWh par pièce.
- **Transformation** `value * 1000` : conversion d'unité (kW → W, par exemple).
- **Transformation** `max(value, 0)` : remplace les valeurs négatives par zéro ; les relevés restent pris en compte dans l'agrégation.

### Opérateurs et fonctions

L'aide dépliable **Fonctions et exemples** de la fenêtre les liste.

| Syntaxe | Rôle |
|---|---|
| `+ - * / % ^ ( )` | Opérations, reste (`%`), puissance (`^`), parenthèses. |
| `pi`, `e` | Constantes. |
| `min(a, b, ...)`, `max(a, b, ...)` | Minimum, maximum. |
| `abs(x)`, `signum(x)` | Valeur absolue, signe (−1 ou 1). |
| `sqrt(x)`, `exp(x)`, `ln(x)` | Racine carrée, exponentielle, logarithme naturel. |
| `floor(x)`, `ceil(x)`, `round(x)` | Arrondi inférieur, supérieur, au plus proche. |
| `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y, x)` | Trigonométrie, en radians. |
| `sinh`, `cosh`, `tanh`, `asinh`, `acosh`, `atanh` | Fonctions hyperboliques et leurs inverses. |

Règles d'écriture :

- Utilisez un **point** comme séparateur décimal.
- Séparez les arguments par des **virgules**.
- Une formule est limitée à 2048 octets UTF-8 (soit 2048 caractères pour une expression ASCII).
- Une division par zéro ou un résultat non fini rend le KPI indisponible ;
  l'erreur n'est pas remplacée par zéro. **Aperçu** permet de vérifier le calcul
  sur les données de la période, au-delà de la seule validité syntaxique.

## 6. Exemple complet : les degrés-jours unifiés (DJU)

Pour calculer des DJU à partir d'une température extérieure :

1. Créez un KPI nommé **DJU base 18**, avec l'unité **°C·jour**, une périodicité
   **journalière** et le fuseau horaire du site, par exemple `Europe/Paris`.
2. Ajoutez une source de type **Historian**, nommez sa variable `dju` et renseignez
   le **Chemin** de la température extérieure en °C.
3. **Agrégation** : **Intégrale (heures)**.
4. **Transformation des relevés (value)** : `max(18 - value, 0)`.
5. **Facteur multiplicatif** : `0.041666666666666664` (soit 1/24).
6. **Formule** du KPI : `dju`.
7. Choisissez une période couverte par l'historique, vérifiez le résultat avec
   **Aperçu**, puis enregistrez.

Fonctionnement :

- La transformation garde l'écart sous 18 °C : 15 °C donne 3, 20 °C donne 0.
- L'intégrale cumule cet écart dans le temps, en °C·heure.
- Le facteur 1/24 convertit les °C·heure en °C·jour.

Ce calcul fournit des degrés-jours intégrés à partir des mesures disponibles,
avec interpolation linéaire des écarts transformés ; il ne reproduit pas
nécessairement une méthode conventionnelle fondée sur les températures minimales et maximales.

Pour calculer un ratio, créez un autre KPI avec une source **Autre KPI** nommée
`dju`, pointant vers **DJU base 18**, et une source **Compteur** nommée `energie`.
Utilisez la formule `energie / dju` et l'unité **kWh/DJU**. Les deux sources sont
recalculées sur la même période demandée. Si les DJU valent zéro, le ratio est indisponible.

## 7. Que faire en cas d'erreur ?

Un KPI en erreur n'empêche pas le calcul des autres. Il bloque seulement ceux qui en dépendent.

| Message | Cause probable |
|---|---|
| Aucune donnée sur la période | Aucune mesure dans la fenêtre choisie. |
| Au moins deux échantillons requis | Un mode à 2 relevés minimum avec moins de 2 relevés. |
| Dates strictement croissantes | Dates en double ou désordonnées dans l'historique. |
| Échantillon / transformation / agrégation non fini | Valeur invalide, ou formule donnant un nombre invalide (division par zéro, par exemple). |

Pour vérifier une formule, utilisez le bouton **Aperçu** avant d'enregistrer.
