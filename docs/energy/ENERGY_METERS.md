# compteurs, usages et localisations

L'Energy Manager transforme des historiques de mesures en consommations et les
organise pour les consulter par bâtiment, usage ou périmètre de comptage. Ce guide
accompagne la configuration et explique comment lire les résultats.

## 1. Comprendre les trois dimensions

| Notion | Question | Exemple |
|---|---|---|
| **Localisation** | Où se trouve le compteur ? | Site Lyon → Bâtiment A → Étage 1 |
| **Usage** | À quoi correspond sa consommation ? | Électricité, Chauffage, Éclairage |
| **Compteur parent** | Dans quel comptage est-il inclus ? | Général bâtiment → Général étage → Éclairage |

Ces dimensions sont indépendantes. Déplacer un compteur sous un autre ne change
ni sa localisation ni ses usages. Une localisation ne crée pas automatiquement
un compteur général. Un usage ne crée pas de relation parent/enfant.

Un compteur possède au moins un usage, une localisation facultative et au plus
un compteur parent. Plusieurs compteurs racines et plusieurs localisations
racines sont possibles.

### Partir du besoin

| Je veux… | Configuration |
|---|---|
| Suivre un index électrique en kWh | Compteur cumulatif, coefficient 1 |
| Convertir des impulsions en volume | Compteur cumulatif, coefficient en volume par impulsion |
| Calculer une énergie depuis une puissance | Puissance ou débit, unité mesurée W/kW/MW et résultat en Wh/kWh/MWh/J… |
| Calculer un volume depuis un débit | Puissance ou débit, par exemple L/min vers m³ |
| Lire une série déjà alimentée dans QuestDB | Source QuestDB, chemin de la série Historian |
| Regrouper les mesures d'un bâtiment | Localisation et ses descendants |
| Comparer chauffage et éclairage | Usages distincts affectés aux compteurs concernés |
| Décrire le sous-comptage | Compteurs parents et enfants |
| Calculer kWh/m² ou un coût | [KPI](KPI.md), à partir du compteur et de constantes |

## 2. Configurer un premier bâtiment

Exemple : un bâtiment dispose d'un index général électrique et de deux
sous-compteurs, éclairage et chauffage.

1. Dans les **Localisations**, créez **Site Lyon**, puis **Bâtiment A** avec
   **Site Lyon** comme parent. Le type décrit le niveau : site, bâtiment, étage, zone…
2. Dans les **Usages**, créez ou vérifiez **Électricité**, **Éclairage** et **Chauffage**.
   Choisissez des couleurs pour faciliter la lecture.
3. Dans les **Compteurs**, créez **Général bâtiment A** : unité `kWh`, type
   cumulatif, coefficient `1`, localisation **Bâtiment A**, usage **Électricité**.
4. Choisissez la source **Contexte** si l'application collecte la variable.
   Renseignez son chemin, par exemple `batiment_a.general.index`, et une cadence
   de 60 secondes. Ce chemin est un exemple : la variable doit exister dans votre projet.
5. Créez **Éclairage bâtiment A** et **Chauffage bâtiment A**, avec leurs propres
   chemins et **Général bâtiment A** comme compteur parent.
6. Affectez **Électricité + Éclairage** au premier enfant et
   **Électricité + Chauffage** au second. Les usages multiples sont des étiquettes,
   pas une répartition en pourcentages (section 4).
7. Enregistrez, puis vérifiez les courbes et une période disposant de plusieurs
   relevés. Créer un compteur ne reconstitue pas un historique passé.

Avec un général à 1 000 kWh, un éclairage à 200 kWh et un chauffage à 600 kWh
sur la même période, le reste à compter est **200 kWh**. Le total Électricité
de la vue de consommation retient le général, sans lui ajouter ces deux enfants.

## 3. Organiser les localisations

Une localisation possède un nom, un type et éventuellement une localisation
parente. Les types sont des libellés libres : le projet choisit ses niveaux.

```text
Site Lyon
├── Bâtiment A
│   ├── Étage 1
│   └── Étage 2
└── Bâtiment B
```

Un compteur est rattaché à un seul nœud, généralement le niveau le plus précis
utile. Le filtre de localisation de la liste des compteurs comprend ses
descendants. Les dashboards permettent de choisir l'inclusion des descendants.
Un compteur sans localisation n'appartient à aucun sous-arbre de localisation.
L'option **Sans localisation** est autorisée à la création et à la modification,
y compris lors des affectations groupées. La localisation n'est pas héritée du
compteur parent.

**Comprendre le calcul.** Les rattachements utilisent des identifiants, pas les noms.
Renommer une localisation conserve son identité. Modifier sa parenté change les
périmètres fondés sur ses ancêtres, sans déplacer les compteurs dans l'arbre de comptage.
La localisation parente doit exister. Le serveur interdit de déplacer une
localisation sous elle-même ou sous l'une de ses descendantes.

Avant de supprimer une localisation, réaffectez les compteurs et vérifiez les
dashboards qui la sélectionnent. Le serveur refuse une suppression lorsqu'elle
possède des localisations filles ou qu'un compteur la référence, même désactivé.
En présence de compteurs affectés, le message indique leur nombre et demande de
les réaffecter. Vous pouvez choisir une autre localisation ou **Sans localisation**.
Aucun compteur n'est déplacé automatiquement. Les sélections des dashboards
restent à vérifier manuellement : ce contrôle ne bloque pas leurs références
à une localisation.

**Comprendre le calcul.** À la création et à la modification d'un compteur,
`location_id` peut être absent ou `null`. S'il est renseigné, il doit désigner
une localisation existante. La suppression d'une localisation utilisée renvoie
`409 Conflict`, comme celle d'une localisation ayant des filles.

## 4. Définir les usages

Un usage est une catégorie nommée, avec une couleur facultative. Vous pouvez
adapter les catégories au projet : chauffage, ECS, ventilation, prises, eau,
production, etc. Dans l’onglet **Usages**, le tableau présente le nom, la couleur
et les actions de modification et de suppression. La création demande un nom
et permet de choisir une couleur ; il n’existe pas de type « suggéré » ou
« personnalisé » à renseigner. Tous les usages suivent les mêmes règles.

### Usages multiples

Un compteur peut porter plusieurs usages. Sa consommation appartient alors
entièrement à chacun : **100 kWh** étiquetés Électricité et Éclairage restent
**100 kWh dans chaque catégorie**, jamais 50 + 50.

Les catégories peuvent donc se recouvrir. Additionner tous leurs totaux peut
compter plusieurs fois la même consommation. Pour une répartition par usage
dans un dashboard, choisissez des catégories métier non recouvrantes et vérifiez
les [règles de répartition des dashboards](ENERGY_DASHBOARDS.md).

**Comprendre le calcul — vue de consommation par usage.** Un sous-compteur n'est pas
ajouté au total de son usage si son parent porte déjà cet usage avec la même unité
et appartient au périmètre de localisation retenu. Il reste visible comme détail.
Un parent hors périmètre ou dans une autre unité n’exclut pas l’enfant du total ;
son activation n'intervient pas dans cette exclusion.
Cette règle repose sur le parent direct ; elle ne justifie pas de sommer arbitrairement toutes les
lignes d'une hiérarchie. Les dashboards appliquent leurs propres règles de
sélection des ancêtres et descendants (section 6).

Renommer un usage conserve son identifiant et les rattachements existants.
Avant de le supprimer, remplacez-le sur les compteurs concernés et vérifiez les
sélections des dashboards. Le serveur refuse la suppression tant qu'un compteur
ou un dashboard, y compris privé, référence cet usage. Il indique le nombre de
références à réaffecter ; aucun rattachement n'est retiré automatiquement.
Les compteurs désactivés sont également pris en compte. Contrairement à la
localisation, un usage ne peut pas simplement être retiré si c'est le dernier :
le compteur doit conserver au moins un usage existant, sans doublon.

**Comprendre le calcul.** La création et la modification d'un compteur vérifient
que `usage_ids` contient au moins un identifiant et que chaque usage existe.
La suppression d'un usage référencé renvoie `409 Conflict`.
Le contrôle inclut les usages sélectionnés dans les paramètres du dashboard
et dans les réglages propres à ses widgets. Le nombre affiché correspond aux
compteurs et aux dashboards concernés, chaque dashboard étant compté une fois.

## 5. Configurer la mesure d'un compteur

### Champs communs

| Champ | Rôle |
|---|---|
| **Nom** | Libellé affiché ; l'identifiant distingue les compteurs homonymes. |
| **Unité du résultat** | Unité de consommation : énergie, volume ou masse. |
| **Unité mesurée** | Pour une puissance ou un débit : unité des relevés instantanés. |
| **Usages** | Au moins une catégorie existante. |
| **Localisation** | Rattachement géographique facultatif. |
| **Compteur parent** | Rattachement de sous-comptage facultatif. |
| **Source** | Contexte collecté localement ou série QuestDB alimentée ailleurs. |
| **Type** | Index cumulatif, puissance ou estimation. |
| **Activé** | Active le compteur ; l'état ne se propage pas aux descendants. |
| **Cadence** | Intervalle de collecte locale, ou cadence attendue d'une source externe. |

Pour un index cumulatif, changer le libellé d'unité ne convertit pas les valeurs :
adaptez le coefficient d'index. Pour une puissance ou un débit, la conversion
entre unité mesurée et unité du résultat est automatique pour les unités reconnues.
La vue de consommation sépare les résultats par couple **usage + unité** et
compare les libellés exactement, casse comprise : `mWh` et `MWh` sont distincts.
Le nom et l'unité doivent être non vides ; le chemin de mesure est obligatoire
pour un compteur cumulatif ou de puissance.

### Source Contexte ou QuestDB

**Historian** est le stockage des mesures historiques dans **QuestDB**.

| Source | Chemin | Collecte |
|---|---|---|
| **Contexte** | Variable du contexte de l'application | Abonnement Historian périodique créé pour le compteur. |
| **QuestDB** | Série existante au format Historian | Aucun abonnement local ; un autre producteur fournit les mesures. |

Dans les deux cas, les calculs lisent les historiques dans QuestDB. Choisir
QuestDB ne permet pas de saisir une requête SQL ni de lire une table arbitraire.
La configuration Historian du serveur doit être disponible.

La cadence vaut **60 secondes par défaut**. L'IHM la saisit en secondes ; la
configuration la stocke en millisecondes. En source QuestDB, elle décrit la
cadence attendue, notamment pour les alertes, sans piloter le producteur externe.
La cadence minimale acceptée à l'enregistrement est **1 seconde** (`1000` ms).

**Comprendre le calcul.** Les abonnements locaux sont indexés par chemin. Deux
compteurs utilisant la même variable ne disposent pas de collectes indépendantes
à des cadences différentes. Préférez une définition de collecte cohérente par chemin.

### Index cumulatif

Pour un index énergétique, un total de volume ou un nombre d'impulsions.
Le coefficient **unité par comptage** convertit la progression de l'index.

| Mesure brute | Unité souhaitée | Coefficient |
|---|---|---|
| Index en kWh | kWh | `1` |
| Index en Wh | kWh | `0.001` |
| Impulsions de 10 litres | m³ | `0.01` |

**Comprendre le calcul.** Pour chaque paire d'index consécutifs :

```text
si index_suivant >= index_précédent : progression = index_suivant - index_précédent
sinon : progression = index_suivant
consommation = somme des progressions × coefficient
```

Les index `95, 100, 5` donnent **10 unités** avec un coefficient de 1 :
5 avant la baisse, puis 5 après le redémarrage supposé à zéro.
Toute baisse est interprétée ainsi, y compris une mesure erronée. Le moteur ne
connaît pas la capacité maximale du compteur et ne peut pas retrouver une
consommation non observée avant un débordement. Vérifiez les baisses avec les
[alertes d'index](ENERGY_ALERTS.md).

### Puissance ou débit à intégrer

Ce mode transforme une mesure instantanée en quantité cumulée : énergie, volume
ou masse. Choisissez l'**unité mesurée**, puis l'**unité du résultat**. L'éditeur
propose un résultat par défaut et affiche la conversion pour une valeur de 1
pendant une heure. Vous pouvez choisir une autre unité de résultat et, au besoin,
fournir un facteur explicite ; les familles différentes produisent un avertissement.
Les relevés stockés dans Historian restent dans l'unité mesurée.

L'application relie les mesures par des segments de droite et additionne les
surfaces sous la courbe, puis applique le facteur de conversion :

```text
quantité = Σ [((mesure_i + mesure_(i+1)) / 2) × durée_entre_relevés_en_heures] × facteur
```

Une puissance constante de 2 kW pendant 3 h donne **6 kWh**. Une puissance passant
de 2 à 4 kW en 1 h donne **3 kWh**.

| Unités mesurées reconnues | Unités de résultat avec proposition automatique |
|---|---|
| `W`, `kW`, `MW` | `Wh`, `kWh`, `MWh`, `J`, `kJ`, `MJ`, `GJ` |
| `L/s`, `L/min`, `L/h`, `m³/s`, `m³/min`, `m³/h` | `L`, `m³` |
| `Nm³/s`, `Nm³/min`, `Nm³/h` | `Nm³` |
| `kg/s`, `kg/min`, `kg/h`, `t/s`, `t/min`, `t/h` | `kg`, `t` |

Par exemple, **2 000 W pendant 1 h = 2 kWh**, **10 L/min pendant 1 h = 0,6 m³**
et **2 kg/s pendant 1 h = 7,2 t**. La base seconde, minute ou heure et les
préfixes sont pris en compte automatiquement. Respectez exactement la casse
et les symboles du catalogue (`m³`, pas `m3`).

Les conversions entre familles sont autorisées avec un facteur explicite et un
avertissement non bloquant. Par exemple, `kg/h` vers `m³` nécessite de prendre
en compte une densité ; `m³/h` vers `Nm³` dépend des conditions physiques.
Le serveur applique le facteur fourni sans déduire ces paramètres physiques.
Aucun facteur n'est proposé automatiquement entre familles différentes.

Si l'une des unités est hors catalogue, renseignez un **facteur personnalisé
par heure intégrée**, fini et strictement positif. Il correspond à la quantité
obtenue pour une valeur mesurée de 1 pendant une heure. Exemple : `pièces/min`
vers `pièces` exige un facteur de `60`. Pour deux unités reconnues compatibles,
le facteur calculé est une proposition : vous pouvez saisir un facteur différent
pour un cas particulier. Le champ reste modifiable ; laissez-le vide pour utiliser
la proposition automatique. Le facteur saisi remplace entièrement le facteur
proposé, il ne se multiplie pas avec lui. Il doit être fini et strictement positif.

Les consommations par usage, les sources compteur des KPI, les dashboards et les
alertes appliquent le même facteur et utilisent l'unité du résultat. Les débits
d'alerte sont exprimés dans cette unité par heure, par exemple `m³/h`.
Une longue absence de relevés peut fausser l'intégrale : les variations pendant
la coupure restent inconnues.

**Tracer la mesure sans intégration.** Ouvrez les courbes du compteur et choisissez
**Mesure instantanée / index (sans intégration)**. Une source en `W` reste affichée
en `W`, une source en `L/min` en `L/min`, sans facteur de conversion. Les modes
**Consommation cumulée** et **Consommation journalière** affichent l'intégrale
convertie. Une comparaison avec un KPI impose son mode par période ; retirez le
KPI de la sélection pour revenir à la mesure instantanée.

### Estimation

Le modèle et l'éditeur permettent de renseigner une formule d'estimation.
Ce mode n'est toutefois pas une source calculable équivalente à un compteur mesuré :
la vue de consommation l'ignore, les KPI ne le proposent pas comme source compteur,
les courbes mesurées ne sont pas disponibles et les dashboards refusent une
sélection contenant un compteur estimé. Pour une formule exploitable, créez un KPI.

## 6. Sous-comptage et lecture des résultats

Le compteur parent représente une mesure qui inclut physiquement ses enfants.
Renseignez ce lien à partir du schéma réel de distribution.
Le parent doit être un compteur existant. Le serveur interdit de choisir le
compteur lui-même ou un de ses descendants comme parent. Le rattachement ne
vérifie pas que les mesures correspondent physiquement au même périmètre.

```text
Général bâtiment A          1 000 kWh
├── Éclairage                 200 kWh
└── Chauffage                 600 kWh
Reste à compter               200 kWh
```

Le **reste à compter** vaut la consommation du parent moins celle de ses enfants
directs. Il représente un écart de comptage, pas nécessairement une perte : des
départs non instrumentés, des périodes différentes ou une mauvaise configuration
peuvent l'expliquer. Il n'est pas calculé en soustrayant aussi les petits-enfants.

Un reste négatif est conservé pour montrer que les enfants dépassent le parent.
Dans la vue de consommation, le reste est omis si un enfant concerné n'a pas de
mesure calculée ou si son unité diffère de celle du parent.
Seuls les enfants directs présents dans le filtre de localisation participent
à ce reste, quels que soient leurs usages. Un filtre peut donc exclure un enfant
et modifier le reste affiché ; vérifiez le périmètre avant de l'interpréter.

**Comprendre le calcul.** Les compteurs sont distingués par leur identifiant. Deux
compteurs lisant le même chemin restent deux objets distincts et peuvent donc
dupliquer une mesure dans un calcul. Le moteur ne déduit pas leur équivalence.

Les widgets agrégés des dashboards écartent les descendants lorsqu'un ancêtre
est déjà retenu automatiquement. Une sélection explicite contenant à la fois
un parent et ses descendants est refusée pour ces agrégats. Les tableaux et
courbes par compteur peuvent les présenter côte à côte comme séries indépendantes.

### Période, couverture et absence de données

Un index est une valeur cumulée à un instant ; la consommation est une variation
sur une période. Comparez les compteurs avec les mêmes bornes et vérifiez leur
couverture avant d'interpréter les écarts.

Les calculs de fenêtres des KPI et dashboards utilisent des valeurs aux bornes,
exactes ou interpolées entre voisins valides, sans extrapoler au-delà des données.
Une borne traversant une baisse d'index ne peut pas être interpolée de façon
fiable. Les indicateurs de couverture et d'indisponibilité dépendent de la vue :
les [KPI](KPI.md) et les [dashboards](ENERGY_DASHBOARDS.md) détaillent leurs règles.

La vue de consommation par usage calcule, elle, les variations entre les seuls
relevés présents dans l'intervalle demandé, bornes incluses, sans interpolation
aux bornes. Moins de deux relevés donnent un total nul. Sa requête ne filtre pas
la qualité des relevés et ne limite pas la durée entre deux points ; ses
résultats peuvent donc différer de ceux des KPI et des dashboards.

Une absence de mesure ne prouve pas une consommation nulle. Vérifiez les courbes
brutes, la qualité des relevés et la disponibilité de QuestDB.

## 7. Exploiter et maintenir la configuration

### Grille, arborescence et modifications groupées

La **Grille** permet de comparer et filtrer les compteurs ; l'**Arborescence**
montre leur filiation. Les filtres de nom, localisation, usage, état et rôle
sont communs. Un ancêtre hors filtre peut rester visible pour situer un résultat.

Le guide [Arborescence des compteurs](ENERGY_TREE.md) décrit le déplacement de
branches, l'isolation d'un sous-arbre, les affectations groupées et l'annulation.
Le guide [CSV](ENERGY_CSV.md) décrit l'import, l'export et les contrôles de cohérence.

Pour modifier les affectations en masse dans un tableur, exportez les compteurs :
les colonnes `usage_names` et `location_name` contiennent les noms lisibles des
usages et des localisations. Conservez `id`, modifiez les noms, puis réimportez et
vérifiez l’aperçu. Les noms doivent correspondre exactement à des références
uniques ; plusieurs usages sont séparés par `|`. Une localisation vide retire le
rattachement. Les anciens CSV utilisant `usage_ids` et `location_id` restent
acceptés à l’import ; ces colonnes permettent aussi de distinguer les homonymes.

Désactiver un compteur ne désactive pas ses enfants et n'efface pas les mesures
déjà enregistrées. Pour une source externe, cette action n'arrête pas le
producteur QuestDB. Supprimer un compteur retire sa configuration ; cette
opération n'est pas une purge de son historique. Vérifiez auparavant ses enfants,
les KPI qui le référencent et les sélections des dashboards.
La suppression est refusée tant que des compteurs enfants lui sont rattachés ;
réaffectez-les si vous souhaitez les conserver.
Les références des KPI et des dashboards ne bloquent pas cette suppression :
mettez leurs sélections à jour avant de supprimer le compteur.

**Portée de la désactivation.** Pour une source Contexte, elle désactive
l'abonnement local associé au compteur. Les KPI refusent un compteur désactivé
et les dashboards l'excluent par défaut, sauf option d'inclusion. La vue de
consommation par usage continue de calculer ses historiques disponibles, même
si le compteur est désactivé. Les contrôles de suppression des usages et des
localisations continuent également de le prendre en compte.

### Droits et stockage

| Action | Droit |
|---|---|
| Consulter la liste complète des compteurs | `energy.view` |
| Créer ou modifier les compteurs | `energy.edit_meters` |
| Gérer les localisations | `energy.edit_locations` |
| Gérer les usages | `energy.edit_usages` |

Le droit `energy.view_public` ouvre les consultations prévues pour la vue
occupant ; il ne donne pas accès à l'édition des référentiels.

Si une localisation ou un usage ne peut pas être supprimé, réaffecter les compteurs concernés et vérifier les localisations filles. En cas d’erreur persistante, contacter l’administrateur.

### Diagnostic rapide

| Symptôme | Vérification |
|---|---|
| Aucune courbe | Chemin exact, Historian actif, mesures présentes dans QuestDB, type mesuré. |
| Consommation trop grande ou trop petite | Unité mesurée, unité du résultat, facteur personnalisé ou coefficient d'index, baisses erronées. |
| Compteur absent d'un filtre bâtiment | Localisation affectée et parenté géographique. |
| Total par usage supérieur au total physique | Usages qui se recouvrent, doublons de sources, filiation. |
| Reste négatif | Périmètres des enfants, unités, couverture et mesures dupliquées. |
| Parent, usage ou localisation introuvable à l'enregistrement | Référence supprimée ou modification concurrente ; actualiser et réaffecter. |
| Suppression d'une localisation refusée | Réaffecter les compteurs concernés et supprimer ou déplacer ses localisations filles. |
| Suppression d'un usage refusée | Remplacer l'usage dans les compteurs et les dashboards, y compris privés. |
| Impossible de vérifier les compteurs lors d'une suppression | Vérifier l'accès à `energy_meters.json` et la validité de son JSON. |
| Valeur manquante dans un KPI ou dashboard | Couverture des bornes, qualité des données et limites du mode estimé. |

Pour surveiller les consommations, les écarts et les baisses d'index, consultez
les [alertes Energy](ENERGY_ALERTS.md). Pour les ratios et conversions avancées,
consultez les [KPI](KPI.md).

## Description des compteurs

Le champ `description` est un texte libre facultatif, modifiable dans le formulaire
du compteur et affiché sous son nom dans la grille et l’arborescence. Les anciennes
configurations restent compatibles : la description est vide par défaut.

La colonne CSV `description` figure dans le modèle et les exports.
Une colonne absente conserve la description existante ; une cellule vide
l’efface. Pour un nouveau compteur, elle est facultative. Les descriptions
contenant des séparateurs, guillemets ou retours à la ligne suivent les
règles CSV habituelles : champ entre guillemets, guillemets doublés.

Lors d’un import CSV avec `usage_names`, l’aperçu propose les noms d’usages
inconnus. L’option de création permet de les enregistrer lors de l’application
avec la couleur par défaut `#667eea`. Le droit `energy.edit_usages` est requis.
Voir [le guide CSV](ENERGY_CSV.md) pour le détail.

## Consommation par période

Le mode **Consommation par période** représente une quantité déjà consommée
(kWh, m³, etc.), issue par exemple d'une facture ou d'un import externe.
Choisissez une périodicité (jour, mois, année), un fuseau horaire et un chemin
de série QuestDB. Aucun abonnement périodique au contexte n'est créé.
Les valeurs peuvent être importées depuis l'onglet Relevés.

Chaque quantité peut être horodatée **à n'importe quel instant de sa période civile**
dans le fuseau configuré. Ainsi, 1 200 kWh datés du 15 janvier en Europe/Paris
représentent la consommation de tout janvier. La date doit appartenir au mois
concerné, même si la facture arrive en février.
Une seule valeur est attendue par période ; une valeur nulle est valide, une
période absente rend le résultat indisponible.

Les KPI et widgets de dashboard additionnent les périodes complètes. Pour comparer
avec d'autres compteurs, sélectionnez les mêmes bornes et le même fuseau ; les
index sont différenciés et les puissances intégrées sur cette même fenêtre.
Un widget à courbes ou barres par compteur peut présenter les sources côte à côte.
Une formule KPI peut aussi calculer leur écart.
Une valeur mensuelle ne peut pas être découpée par jour : aucun prorata n'est appliqué.
Cette version couvre les périodes civiles ; les factures couvrant des intervalles
libres (par exemple du 15 au 15) ne sont pas représentées par ce mode.

Le compteur doit utiliser la source `questdb`. En configuration CSV, utiliser
`kind=period_consumption`, `source=questdb` et les colonnes `context_path`,
`period` (`daily`, `monthly`, `yearly`) et `timezone`.
