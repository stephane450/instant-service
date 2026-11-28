# Importer et exporter les compteurs Energy en CSV

L’atelier CSV permet de créer plusieurs compteurs ou de modifier leur configuration
à partir d’un fichier ou d’un tableau copié depuis Excel. Chaque import passe par
une validation et un aperçu avant enregistrement. Les compteurs absents du fichier
restent dans le projet.

Ce guide concerne la **configuration des compteurs**. Le CSV ne transporte ni les
mesures historiques ni les événements d’alerte. Il peut créer les usages inconnus
saisis par nom avec l’option correspondante ; il ne crée pas les localisations.

## 1. Préparer son import

Avant de commencer :

- Créez les usages dans le projet cible, ou utilisez `usage_names` avec l’option
  **Créer les usages inconnus saisis par nom**. Créez au préalable les
  localisations nécessaires.
- Pour modifier des compteurs, exportez-les d’abord : leurs identifiants permettent
  de les retrouver sans les recréer. Conservez cet export pour pouvoir consulter
  les valeurs précédentes.
- Utilisez **Exporter les référentiels** pour retrouver les usages (`id;name`) et
  les localisations (`id;name;path`). Ces deux fichiers servent à la consultation ;
  ils ne s’importent pas comme des compteurs.
- Vérifiez les chemins de mesure dans votre projet. Les chemins des exemples
  ci-dessous doivent être adaptés à vos sources réelles.

La consultation et l’export CSV nécessitent le droit `energy.view` ; la validation
et l’application nécessitent `energy.edit_meters`. L’option de création des usages
exige aussi `energy.edit_usages`. L’accès à la seule vue publique
ne donne pas accès à l’export CSV.

### Choisir entre noms et identifiants

Le modèle, l’export CSV et la copie du tableau utilisent `usage_names` et
`location_name`. Vous pouvez modifier ces noms dans un tableur, puis réimporter
le fichier en conservant la colonne `id` des compteurs.

| Besoin | Colonne conseillée |
| --- | --- |
| Préparer un tableau lisible pour une première création | `usage_names` |
| Modifier un export du même projet | Utiliser `usage_names` et `location_name` |
| Distinguer deux usages portant le même nom | `usage_ids` |
| Affecter une localisation par son nom | `location_name` |
| Distinguer deux localisations portant le même nom | `location_id` |
| Transférer vers un projet ayant d’autres identifiants | `usage_names` et `location_name`, après vérification des noms dans le projet cible |

Pour plusieurs usages, séparez les valeurs par `|` : `Chauffage|Eclairage`.
Ces usages sont des étiquettes : ils ne répartissent pas la consommation en
pourcentages. Voir [Définir les usages](ENERGY_METERS.md#4-définir-les-usages).

Pour retrouver un usage existant, les noms doivent correspondre exactement : casse, accents et
espaces intérieurs comptent. Les espaces extérieurs des valeurs et des noms du
référentiel sont ignorés. Si deux usages correspondent au même nom, l’import
refuse de choisir : utilisez leurs identifiants.

**Renseignez une seule des deux colonnes par ligne.** Vous pouvez inclure les deux
dans le fichier, mais l’une doit rester vide sur chaque ligne. Si les deux sont
renseignées, même pour désigner le même usage, la ligne est refusée. Si une colonne
d’usage est présente et qu’aucune valeur d’usage n’est fournie, la ligne est aussi
refusée. Si les deux colonnes sont absentes, une mise à jour conserve les usages.

Les doublons sont retirés avec avertissement ; les éléments vides, comme dans
`Chauffage||Eclairage`, sont interdits. Le caractère `|` ne peut pas être utilisé
à l’intérieur d’un nom importé par `usage_names` ; utilisez alors `usage_ids`.
Les identifiants contenant `|` ne sont pas représentables dans ce format.

Les noms sont convertis en identifiants lors de la validation. Un renommage
ultérieur de l’usage conserve donc les rattachements déjà enregistrés. Un fichier
qui utilise l’ancien nom devra, lui, être corrigé avant un nouvel import.

Pour les localisations, `location_name` attend un nom exact et unique dans tout
le projet, et non le chemin hiérarchique du référentiel. La casse, les accents et
les espaces intérieurs comptent ; les espaces extérieurs sont ignorés. Deux
localisations de même nom dans des branches différentes restent ambiguës :
utilisez `location_id` à l’import pour les distinguer. Le CSV ne crée pas les
localisations inconnues.

Les anciennes colonnes `usage_ids` et `location_id` restent acceptées à l’import.
Ne renseignez pas à la fois `location_name` et `location_id` sur une même ligne.
Une cellule de localisation vide retire le rattachement si l’autre colonne ne
fournit pas de valeur ; omettre les deux colonnes conserve le rattachement existant.

## 2. Premier exemple : créer une branche

### Référentiel utilisé par tous les exemples

Les seize exemples CSV de ce guide sont validés automatiquement par le validateur
d’import de l’application avec les deux usages suivants, présents dans le projet :

| Nom exact | Identifiant |
| --- | --- |
| `Chauffage` | `a5b254fb-e6b3-4d29-b793-acf0e6f6308a` |
| `Eclairage` | `887c3448-7380-47e9-97f4-7bfb7ff5a944` |

Le premier exemple crée les trois compteurs ; les exemples de modification
s’appliquent ensuite à ces compteurs. Aucune localisation n’est nécessaire.
Dans un autre projet, utilisez les noms et identifiants de son propre référentiel.
Les chemins de mesure sont des exemples : l’import les accepte, mais leur présence
dans vos sources reste nécessaire pour obtenir des mesures.

### Fichier de création

Cet exemple utilise les usages **Chauffage** et **Eclairage** (sans accent initial)
du référentiel ci-dessus. Il crée un compteur général et deux sous-compteurs.
Les identifiants `csv-general`, `csv-chauffage` et `csv-eclairage` doivent être libres
pour obtenir trois créations.

```csv
id;name;parent_meter_id;usage_names;kind;unit;context_path
csv-general;Général bâtiment A;;Chauffage|Eclairage;cumulative;kWh;building.energy.total
csv-chauffage;Chauffage bâtiment A;csv-general;Chauffage;cumulative;kWh;building.energy.heating
csv-eclairage;Éclairage bâtiment A;csv-general;Eclairage;cumulative;kWh;building.energy.lighting
```

La cellule vide du général le place à la racine. Les deux autres lignes le
référencent par son **identifiant**, pas par son nom. Les lignes peuvent être dans
n’importe quel ordre. Un parent créé dans le même fichier doit avoir un identifiant
explicite pour que les enfants puissent le désigner.

Chaque chemin de cet exemple est supposé fournir un index déjà exprimé en kWh :
le facteur `unit_per_count`, omis, vaut donc `1`. Pour un index en impulsions,
renseignez le facteur de conversion adapté à votre compteur.

### Minimum pour un compteur cumulatif depuis QuestDB

Ce fichier contient uniquement les six colonnes nécessaires pour créer un compteur
cumulatif lisant une série déjà alimentée dans QuestDB :

```csv
name;usage_names;kind;unit;source;context_path
Chauffage depuis QuestDB;Chauffage;cumulative;kWh;questdb;building.energy.heating.external
```

`context_path` désigne ici le chemin exact de la série au format Historian, pas
une requête SQL ni un nom de table arbitraire. Le producteur externe doit fournir
un index cumulatif en kWh. Aucun abonnement de collecte du contexte n’est créé.
L’import configure le compteur ; il n’alimente pas la série.

### Minimum pour un compteur cumulatif depuis le contexte

La source `context` étant la valeur par défaut à la création, cinq colonnes suffisent :

```csv
name;usage_names;kind;unit;context_path
Chauffage depuis le contexte;Chauffage;cumulative;kWh;building.energy.heating.local
```

`context_path` désigne cette fois une variable du contexte fournissant un index
cumulatif en kWh. Si Historian est actif, l’application crée un abonnement de
collecte périodique. Pour rendre la source explicite, ajoutez la colonne `source`
avec la valeur `context` ; le résultat est identique.

Dans ces deux exemples minimaux, l’usage `Chauffage` doit déjà exister. Les champs
omis prennent les valeurs suivantes : identifiant généré, facteur `unit_per_count`
égal à `1`, compteur activé, intervalle `sampling_interval_ms` de `60000` ms,
aucun parent, aucune localisation et aucune règle d’alerte.

L’aperçu signale la génération de l’identifiant : cet avertissement est attendu.
Chaque nouvelle importation de ces fichiers minimaux crée un autre compteur.
Exportez après création pour récupérer les identifiants avant de faire des mises
à jour. Si l’index n’est pas déjà exprimé en kWh, ajoutez `unit_per_count` avec
le facteur approprié.

### Minimum pour une puissance ou un débit

Le mode `power` exige une colonne de plus que `cumulative` : `input_unit`.
`unit` désigne le résultat intégré, et non l'unité de la mesure instantanée.
Depuis le contexte, les six colonnes minimales sont :

```csv
name;usage_names;kind;unit;input_unit;context_path
Puissance chauffage;Chauffage;power;kWh;W;building.heating.power
```

Le facteur proposé est `0.001` : 2 000 W pendant une heure donnent 2 kWh.
Omettez `integration_factor` pour utiliser cette proposition, ou ajoutez cette
colonne avec une cellule vide. Les courbes instantanées
restent en W.

Pour lire un débit depuis QuestDB, ajoutez `source=questdb` : sept colonnes sont
alors nécessaires pour exprimer ce choix de source.

```csv
name;usage_names;kind;unit;input_unit;source;context_path
Débit circuit chauffage;Chauffage;power;m³;L/min;questdb;building.heating.flow.external
```

Le facteur proposé est `0.06` : 10 L/min pendant une heure donnent 0,6 m³.
Le producteur externe fournit les relevés en L/min. `source=questdb` ne fournit
ni les mesures ni un abonnement de collecte locale.

Si aucune proposition n'existe, ajoutez `integration_factor`. Une conversion
entre familles différentes est autorisée avec avertissement :

```csv
name;usage_names;kind;unit;input_unit;integration_factor;context_path
Volume depuis débit massique;Chauffage;power;m³;kg/h;0.001;building.heating.mass_flow
```

Cet exemple suppose une densité constante de 1 000 kg/m³ : 1 000 kg/h pendant
une heure donnent 1 m³. Le facteur est fourni explicitement, pas déduit par le
serveur. L'avertissement `UNIT_CONVERSION_WARNING` est attendu et ne bloque pas
l'import. Avec `source=questdb`, ce fichier compterait huit colonnes.
Un facteur explicite peut aussi remplacer une proposition entre unités reconnues.

### Minimum pour une estimation

Une estimation exige cinq colonnes, avec `formula` à la place de `context_path` :

```csv
name;usage_names;kind;unit;formula
Estimation chauffage;Chauffage;estimated;kWh;0
```

La formule est stockée ; elle ne rend pas ce compteur calculable dans les vues
de consommation, KPI ou dashboards. L'avertissement `ESTIMATED_LIMITATION` est attendu.

### Récapitulatif des fichiers minimaux de création

| Type et source | Colonnes minimales | Nombre |
| --- | --- | --- |
| `cumulative`, contexte | `name`, un champ d'usages, `kind`, `unit`, `context_path` | 5 |
| `cumulative`, QuestDB | Les précédentes + `source=questdb` | 6 |
| `power`, contexte, facteur proposé | `name`, un champ d'usages, `kind`, `unit`, `input_unit`, `context_path` | 6 |
| `power`, QuestDB, facteur proposé | Les précédentes + `source=questdb` | 7 |
| `power`, facteur explicite nécessaire | Ajouter `integration_factor` au minimum de la source choisie | 7 ou 8 |
| `estimated` | `name`, un champ d'usages, `kind`, `unit`, `formula` | 5 |

Un champ d'usages signifie **`usage_names` ou `usage_ids`**, pas les deux.
Ces minima concernent la création d'un compteur autonome : ajoutez `id` pour
le désigner depuis un enfant ou le modifier ultérieurement, et les rattachements
si nécessaire. Une mise à jour peut se limiter à `id` et au champ à modifier.
Une colonne `id` seule est acceptée pour des identifiants existants, mais ne
modifie aucun champ : l'aperçu indique des lignes inchangées.
Le fichier avec les seuls en-têtes du modèle n'est pas un import valide : au
moins une ligne de compteur est nécessaire.

### Valider puis appliquer

1. Dans Energy, ouvrez **Compteurs**, puis **Importer CSV / coller**.
2. Chargez un fichier UTF-8 ou collez le tableau, avec sa ligne d’en-tête.
3. Cliquez sur **Valider et prévisualiser**.
4. Vérifiez les créations, modifications et lignes inchangées, ainsi que les
   valeurs avant et après. Le fichier de création de branche doit produire trois
   créations sur des identifiants libres ; chaque fichier minimal en produit une.
5. Corrigez les erreurs et examinez les avertissements. Utilisez **Télécharger le
   rapport** si nécessaire, puis relancez la validation après chaque correction.
   Si des noms d’usages sont inconnus, cochez **Créer les usages inconnus saisis
   par nom** : l’aperçu est recalculé automatiquement avec cette option.
6. Cliquez sur **Appliquer l’import** pour enregistrer les modifications.
7. Exportez les compteurs créés pour conserver leurs identifiants et paramètres.

**Valider ne sauvegarde rien.** Une erreur bloque l’ensemble de l’import : aucune
ligne n’est appliquée tant que le fichier n’est pas valide. L’aperçu affiche au
plus 100 lignes de détail ; toutes les lignes sont néanmoins vérifiées et le
rapport contient tous les diagnostics.

Les avertissements seuls n’empêchent pas l’application. Le message de statut
indique si l’aperçu est prêt ou si l’import est bloqué, avec le nombre d’erreurs
et l’emplacement de la première. Un total de zéro création et zéro modification
ne signifie pas que le fichier est vide : des erreurs peuvent empêcher la
préparation de toutes ses lignes.

La fenêtre garde une hauteur adaptée à l’écran. Son contenu défile lorsque les
messages et les détails sont nombreux ; les boutons restent accessibles en bas.

Toute modification du texte nécessite un nouvel aperçu. Si la configuration des
compteurs, usages ou localisations change entre la validation et l’application,
l’aperçu devient périmé : relancez la validation et contrôlez les différences.

Le bouton **Modèle CSV** fournit uniquement les en-têtes, sans compteurs fictifs.
Il utilise `usage_names` et `location_name` pour saisir les noms exacts.
Il est possible de retirer les colonnes inutiles, en respectant les règles ci-dessous.

## 3. Modifier des compteurs existants

### Comprendre le rôle de l’identifiant

| Valeur de `id` | Résultat |
| --- | --- |
| Identifiant existant dans le projet | Mise à jour de ce compteur |
| Identifiant explicite inconnu | Création d’un compteur avec cet identifiant ; les champs de création sont requis |
| Cellule vide ou colonne absente | Création avec un identifiant généré |

Le nom ne sert jamais à retrouver un compteur. Modifier `id` ne renomme pas
l’identifiant existant : cela crée un autre compteur et conserve l’ancien.
Un identifiant ne peut apparaître qu’une fois dans le fichier.

Les identifiants générés sont stables entre un aperçu et son application.
**Réimporter après création un fichier dont les identifiants sont vides crée
d’autres compteurs.** Pour les modifications suivantes, partez d’un export.

### Colonne absente et cellule vide : deux intentions différentes

Pour une mise à jour, retirez une colonne du fichier si vous ne souhaitez pas
modifier ce champ. Une colonne présente s’applique à toutes les lignes : une
cellule vide ne signifie généralement pas « conserver ».

| Champ en mise à jour | Colonne absente | Cellule présente et vide |
| --- | --- | --- |
| `name`, `unit`, `kind`, `source`, `enabled`, `sampling_interval_ms` | Conserver | Erreur |
| `description` | Conserver | Effacer |
| `parent_meter_id` | Conserver | Retirer le rattachement |
| `location_name`, `location_id` | Conserver si les deux sont absentes | Retirer le rattachement si l’autre colonne ne fournit pas de valeur |
| `usage_ids`, `usage_names` | Conserver si les deux sont absentes | Erreur si aucun usage n’est fourni dans l’autre colonne |
| `context_path`, `formula`, `unit_per_count` | Conserver si le type reste identique et le champ est applicable | Erreur pour un champ applicable ; un champ inapplicable doit rester vide |
| `input_unit` | Conserver si le compteur reste de type `power` | Erreur pour `power` ; vide ou absent pour les autres types |
| `integration_factor` | Conserver le facteur explicite existant si le compteur reste de type `power` | Pour `power`, retirer le facteur explicite et utiliser la proposition ; erreur si aucune proposition n'existe. Pour les autres types : champ ignoré s'il est vide. |
| `alert_rules_json` | Conserver | Conserver |

À la création, les champs disposant d’une valeur par défaut peuvent être omis ou
laissés vides. Les autres champs obligatoires doivent être renseignés.

### Exemples de mises à jour ciblées

Les exemples suivants supposent que les compteurs de la section 2 existent.

**Renommer un compteur**, sans changer sa configuration de mesure :

```csv
id;name
csv-chauffage;Chauffage bureaux bâtiment A
```

**Remplacer tous les usages d’un compteur** par la liste fournie :

```csv
id;usage_names
csv-chauffage;Chauffage|Eclairage
```

La liste remplace les usages actuels ; elle ne vient pas s’y ajouter.
Avec les identifiants du référentiel de la section 2, la même opération s’écrit ainsi
(l’ordre des usages n’a pas d’incidence sur leur affectation) :

```csv
id;usage_ids
csv-chauffage;887c3448-7380-47e9-97f4-7bfb7ff5a944|a5b254fb-e6b3-4d29-b793-acf0e6f6308a
```

**Mélanger les deux modes dans un fichier**, avec une seule colonne remplie par
ligne. Le UUID ci-dessous désigne l’usage Eclairage du référentiel de la section 2 :

```csv
id;usage_ids;usage_names
csv-chauffage;;Chauffage|Eclairage
csv-general;887c3448-7380-47e9-97f4-7bfb7ff5a944;
```

**Rattacher un compteur, puis placer un autre à la racine** :

```csv
id;parent_meter_id
csv-chauffage;csv-general
csv-eclairage;
```

Le dernier `;` de la seconde ligne est nécessaire : il représente la cellule vide
qui retire le parent. Le même principe s’applique à `location_name` ou `location_id`.
Le rattachement à un parent ne transmet pas ses usages, sa localisation ou son
état d’activation à l’enfant. Un compteur ne peut être son propre parent ni avoir
un de ses descendants comme parent.

**Désactiver un compteur**, sans le supprimer :

```csv
id;enabled
csv-eclairage;false
```

**Retirer toutes les règles d’alerte d’un compteur** :

```csv
id;alert_rules_json
csv-chauffage;[]
```

Pour conserver les règles, omettez la colonne ou laissez la cellule vide. Pour
les transférer ou les modifier, partez du JSON fourni par un export : un tableau
non vide remplace toutes les règles, il ne les complète pas.

Un usage ne peut pas être supprimé tant qu’il est référencé par un compteur ou
un tableau de bord, y compris privé. Réaffectez d’abord les compteurs et les
sélections des tableaux de bord. Retirer un usage d’un compteur ne supprime pas
l’usage du référentiel.

## 4. Référence des colonnes

Les en-têtes sont sensibles à la casse, sans traduction, et leur ordre est libre.
Les colonnes inconnues ou répétées sont refusées. Voici l’en-tête du modèle et de
l’export ; `usage_ids` et `location_id` restent des alternatives à l’import :

```text
id;name;description;parent_meter_id;usage_names;location_name;kind;unit;input_unit;integration_factor;source;context_path;unit_per_count;formula;enabled;sampling_interval_ms;alert_rules_json
```

| Colonne | Règle à la création et valeurs autorisées |
| --- | --- |
| `id` | Facultatif ; identifiant explicite ou généré s’il est absent ou vide. |
| `name` | Obligatoire, non vide. Les homonymes sont autorisés avec avertissement. |
| `description` | Texte libre facultatif, vide par défaut. Colonne absente : conserver ; cellule vide : effacer. |
| `parent_meter_id` | Facultatif ; identifiant d’un compteur existant ou créé dans le fichier. Vide : racine. |
| `usage_ids` | Au moins un usage existant, ou utiliser `usage_names`. Plusieurs identifiants séparés par `\|`. |
| `usage_names` | Au moins un nom non ambigu, ou utiliser `usage_ids`. Les noms inconnus peuvent être créés avec l’option de création des usages. Plusieurs noms séparés par `\|`. |
| `location_name` | Facultatif ; nom exact et unique d’une localisation existante, sans chemin hiérarchique. Vide : aucune. Ne crée pas de localisation inconnue. |
| `location_id` | Alternative à `location_name` à l’import ; identifiant d’une localisation existante. Vide : aucune si aucun nom n’est fourni. |
| `kind` | Obligatoire : `cumulative`, `power` ou `estimated`. |
| `unit` | Obligatoire, non vide : unité du résultat. Respecter les conventions du projet et la casse des unités. |
| `input_unit` | Obligatoire pour `power` : unité mesurée (ex. `W`, `L/min`, `kg/s`). Vide ou absent pour les autres types. |
| `integration_factor` | Pour `power` uniquement : facteur fini strictement positif par heure intégrée. Facultatif pour remplacer une proposition ; obligatoire si aucune proposition n'existe, y compris entre familles différentes. À la création, absent ou vide : utiliser la proposition si elle existe. En mise à jour, colonne absente : conserver ; cellule vide : retirer le facteur explicite. |
| `source` | `context` ou `questdb`. Défaut : `context`. |
| `context_path` | Obligatoire pour `cumulative` et `power` ; vide ou absent pour `estimated`. |
| `unit_per_count` | Facteur fini strictement positif pour `cumulative`. Défaut : `1`. Vide ou absent pour les autres types. |
| `formula` | Obligatoire pour `estimated` ; vide ou absent pour les autres types. |
| `enabled` | `true` / `false` (casse indifférente), ou `1` / `0`. Défaut : `true`. |
| `sampling_interval_ms` | Entier en millisecondes, de `1000` à `18446744073709551615`. Défaut : `60000` (1 minute). |
| `alert_rules_json` | Tableau JSON des règles. Absent ou vide : aucune règle à la création, conservation en modification. `[]` : retirer les règles. Tableau non vide : remplacer toutes les règles. |

Les valeurs simples sont débarrassées de leurs espaces extérieurs. Les espaces
intérieurs et les chaînes contenues dans le JSON sont conservés. Les marqueurs
`NULL`, `DELETE` ou `#CLEAR` n’ont aucune signification particulière.

### Champs selon le type de compteur

| `kind` | Mesure attendue | Champs spécifiques |
| --- | --- | --- |
| `cumulative` | Index cumulatif | `context_path` requis ; `unit_per_count` pour convertir l’index vers l’unité du compteur |
| `power` | Puissance ou débit à intégrer | `context_path` et `input_unit` requis ; `unit` désigne le résultat ; `integration_factor` uniquement pour une conversion personnalisée ; ni `unit_per_count` ni `formula` |
| `estimated` | Compteur calculé | `formula` requise ; ni `context_path` ni `unit_per_count` |

Un champ incompatible avec le type doit être omis ou vide. Pour choisir la bonne
unité et configurer la source, consultez [Configurer la mesure d’un compteur](ENERGY_METERS.md#5-configurer-la-mesure-dun-compteur).

Pour `power`, les conversions reconnues sont automatiques : par exemple,
`input_unit=L/min` et `unit=m³` appliquent un facteur de `0.06` à l'intégrale
en heures si `integration_factor` est vide. Vous pouvez fournir un facteur
explicite pour remplacer cette proposition, y compris pour des unités reconnues.
Il remplace le facteur calculé ; il ne se multiplie pas avec lui. Des familles
différentes produisent l'avertissement non bloquant `UNIT_CONVERSION_WARNING` :
la conversion est autorisée avec un facteur explicite fini et strictement positif.
L'absence de facteur pour une conversion sans proposition automatique ou un
facteur invalide reste une erreur `UNIT_CONVERSION_INVALID` (ou `VALUE_INVALID`
si le nombre saisi est invalide).
Aucune conversion d'un ancien format n'est effectuée.
Les courbes instantanées restent dans `input_unit`, indépendamment de l'intégrale.

Changer `kind` retire les paramètres propres à l’ancien type. Fournissez dans le
fichier les paramètres requis par le nouveau type, même si l’ancien utilisait déjà
un chemin de mesure. Pour passer à `cumulative`, le facteur peut prendre le défaut
`1`. Les règles d’alerte conservées sont revalidées pour le nouveau type.
Pour passer à `power`, fournissez `context_path` et `input_unit`, ainsi que
`integration_factor` si aucune proposition n'existe. Si le type reste `power`,
changer les unités sans la colonne `integration_factor` conserve le facteur
explicite existant : vérifiez qu'il convient encore. Une cellule vide demande
le retour à la proposition, seulement si elle existe pour les nouvelles unités.

Les compteurs `estimated` produisent un avertissement : leur import ne lève pas
les limitations actuelles des calculs KPI et des fenêtres d’alerte.

## 5. Préparer le fichier dans un tableur

Vous pouvez importer un fichier **UTF-8**, avec ou sans BOM, ou coller directement
un tableau avec son en-tête. Le séparateur est détecté sur l’en-tête : point-virgule,
virgule ou tabulation. Les lignes entièrement vides sont ignorées ; les lignes de
commentaire ne sont pas prises en charge.

Dans Excel ou un autre tableur :

1. Conservez les identifiants et chemins au format texte pour éviter les conversions
   automatiques, notamment la suppression de zéros initiaux.
2. Gardez une seule ligne d’en-tête et le même nombre de cellules sur chaque ligne.
3. Enregistrez en CSV UTF-8, ou copiez les cellules avec leur en-tête et collez-les
   dans l’atelier.
4. Vérifiez l’aperçu avant d’appliquer : une valeur vide peut retirer un rattachement.

### Séparateurs, nombres et guillemets

Les cellules contenant le séparateur, un guillemet ou un retour à la ligne doivent
être entourées de guillemets doubles. Un guillemet à l’intérieur d’une cellule se
double. N’ajoutez pas d’espace entre le guillemet fermant et le séparateur.

Exemple de nom contenant un point-virgule et des guillemets, pour un compteur existant :

```csv
id;name
csv-general;"Général ; bâtiment ""A"""
```

Pour `unit_per_count`, le point et la virgule décimale sont acceptés. Si la virgule
sert aussi de séparateur de colonnes, entourez la valeur décimale de guillemets.
Les exposants, séparateurs de milliers, unités ajoutées, `NaN` et l’infini sont
refusés. Avec le séparateur `;`, une mise à jour de facteur peut s’écrire :

```csv
id;unit_per_count
csv-chauffage;0,1
```

Cet exemple suppose un compteur `cumulative`. Une valeur vide n’utilise le défaut
`1` qu’à la création ou lors du passage à ce type ; elle est invalide pour la mise
à jour d’un compteur déjà cumulatif.

Pour `integration_factor`, le point et la virgule décimale sont également acceptés.
La notation scientifique est acceptée, par exemple `1e-3`. Le nombre doit rester
fini et strictement positif ; zéro, les nombres négatifs, `NaN`, l'infini,
les unités ajoutées et les séparateurs de milliers sont refusés. Ces règles
diffèrent de celles de `unit_per_count`, qui refuse les exposants.

## 6. Exporter et transférer une configuration

Dans **Compteurs**, choisissez le périmètre : tous les compteurs du projet,
les résultats filtrés ou la sélection. Une sélection peut inclure des lignes
masquées par les filtres ; vérifiez son total affiché.

- **Exporter CSV** produit un fichier UTF-8 avec BOM, séparateur `;` et fins de
  ligne `CRLF`.
- **Copier le tableau** utilise une tabulation pour le collage dans un tableur.
- **Inclure les ancêtres** ajoute les compteurs parents nécessaires à la lecture
  de la branche, jusqu’à la racine. Cela n’ajoute pas tous leurs autres enfants.

L’ordre d’export est déterministe et place les parents avant leurs enfants.
Toutes les colonnes du modèle sont exportées, alertes comprises, avec `usage_names` et `location_name`.
Les nombres utilisent un point décimal. Sans inclusion des ancêtres, les références
aux parents hors du périmètre sont conservées et leur nombre distinct est affiché.

### Réimporter dans le même projet

Conservez les identifiants pour mettre à jour les compteurs exportés. Un export
réimporté sans modification, dans une configuration cohérente, conserve leurs
paramètres et règles d’alerte. Les compteurs absents du fichier ne sont pas supprimés.

Pour une modification de masse, conservez `id` et modifiez les cellules
`usage_names` et `location_name`. Plusieurs usages se séparent par `|` ; une seule
localisation est autorisée par compteur. Vous pouvez retirer les colonnes qui ne
doivent pas changer. Validez le tableau et vérifiez les affectations dans l’aperçu
avant d’appliquer. `parent_meter_id` continue à désigner le parent par identifiant.

L’export par noms est refusé si un usage ou une localisation référencés ont un nom
vide ou ambigu, ou si un nom d’usage contient `|`. Distinguez les noms dans les
référentiels avant d’exporter. À l’import, les colonnes par identifiants permettent
de désigner des homonymes sans ambiguïté.

### Importer dans un autre projet

1. Créez ou vérifiez les usages et les localisations dans le projet cible.
2. Vérifiez les noms de `usage_names` dans le projet cible et adaptez-les si
   nécessaire. Pour un ancien CSV avec `usage_ids`, remplacez les identifiants par
   ceux du projet cible, ou convertissez la colonne et ses valeurs en noms.
3. Vérifiez les noms de `location_name` dans le projet cible, ou laissez les cellules
   vides pour créer les compteurs sans localisation. Pour un ancien fichier avec
   `location_id`, adaptez les identifiants ou convertissez la colonne et ses valeurs.
4. Incluez les parents nécessaires, ou adaptez les `parent_meter_id` à la hiérarchie
   du projet cible.
5. Adaptez les chemins de mesure et vérifiez les formules et alertes transférées.
6. Contrôlez les actions de l’aperçu : un `id` déjà présent dans le projet cible
   déclenche une mise à jour, même si vous souhaitiez créer un compteur.

Les usages peuvent porter les mêmes noms dans deux projets sans avoir les mêmes
identifiants. Un changement de nom de colonne seul ne convertit pas les UUID en
noms : remplacez aussi les valeurs des cellules.

L’export ne contient ni mesures historiques ni événements d’alerte.

## 7. Résoudre les erreurs et avertissements

Les **erreurs** bloquent l’import entier. Les **avertissements** autorisent
l’application mais demandent une vérification. Le rapport téléchargeable contient
le niveau, le code, la ligne, la colonne, l’identifiant du compteur et le message.

| Diagnostic | Correction |
| --- | --- |
| Fichier illisible | Réenregistrer le fichier en UTF-8. |
| Colonne inconnue ou répétée (`HEADER_UNKNOWN`, `HEADER_DUPLICATE`) | Reprendre les noms exacts de la référence ; retirer les doublons et les colonnes personnelles du tableur. |
| Nombre de cellules incorrect (`CSV_COLUMN_COUNT`) | Vérifier le séparateur et les cellules finales vides : `csv-eclairage;` contient bien deux cellules. |
| Guillemets invalides (`CSV_SYNTAX`) | Fermer les cellules citées et doubler les guillemets internes. |
| Identifiant répété (`ID_DUPLICATE`) | Garder une seule ligne par identifiant de compteur. |
| Identifiant prévu (`GENERATED_IDS`, avertissement) | Un `id` vide ou absent prévoit la création d’un compteur. Rien n’est enregistré pendant l’aperçu. Conserver ensuite les identifiants en exportant les compteurs créés. |
| Valeur obligatoire ou invalide (`FIELD_REQUIRED`, `VALUE_INVALID`) | Renseigner le champ ; pour ne pas le modifier, retirer sa colonne plutôt que laisser une cellule vide. |
| Deux modes d’usage renseignés (`USAGE_COLUMNS_CONFLICT`) | Vider `usage_ids` ou `usage_names` sur la ligne concernée. |
| Nom d’usage ambigu (`USAGE_NAME_AMBIGUOUS`) | Utiliser `usage_ids`, ou distinguer les noms des usages dans le référentiel. |
| Deux modes de localisation renseignés (`LOCATION_COLUMNS_CONFLICT`) | Vider `location_id` ou `location_name` sur la ligne concernée. |
| Nom de localisation ambigu (`LOCATION_NAME_AMBIGUOUS`) | Utiliser `location_id`, ou distinguer les noms des localisations dans le référentiel, y compris entre branches différentes. |
| Référence inconnue (`REFERENCE_UNKNOWN`) | Vérifier l’identifiant ou le nom exact. Une localisation ou un usage fourni par identifiant doit exister avant l’import ; les usages inconnus fournis par nom peuvent être créés avec l’option correspondante ; un parent peut être créé dans le même fichier. |
| Champ incompatible (`FIELD_NOT_APPLICABLE`) | Retirer la valeur du champ propre à un autre type de compteur. |
| Filiation invalide (`PARENT_SELF`, `PARENT_CYCLE`) | Retirer la référence à soi-même ou le lien qui crée une boucle entre parents et enfants. |
| Alerte invalide (`ALERT_JSON_INVALID`, `ALERT_RULE_INVALID`) | Partir d’un export pour le format JSON ; vérifier sa compatibilité avec le type et l’échantillonnage du compteur. |
| Conversion invalide (`UNIT_CONVERSION_INVALID`) | Fournir un facteur explicite fini et strictement positif si aucune proposition n'existe ; vérifier les unités mesurée et de résultat. |
| Familles d'unités différentes (`UNIT_CONVERSION_WARNING`, avertissement) | Vérifier le facteur et son interprétation physique. L'import reste autorisé avec un facteur valide. |
| Aperçu périmé (`PREVIEW_STALE`) | Relancer la validation puis vérifier le nouvel aperçu avant application. |
| Configuration indisponible ou échec d’enregistrement | Consulter le message ; transmettre le rapport à l’administrateur si le problème persiste. |

Les avertissements peuvent signaler des noms de compteurs identiques, des usages
répétés retirés, la génération d’identifiants, les familles d'unités différentes
ou les limites des compteurs estimés.

Les numéros correspondent aux lignes physiques du texte, en comptant l’en-tête.
Si une cellule contient plusieurs lignes, le diagnostic désigne le début de son
enregistrement. Une anomalie globale, comme un cycle déjà présent, peut être
signalée sans ligne d’import correspondante.

## Voir aussi

- [Configurer les compteurs et leurs usages](ENERGY_METERS.md)
- [Organiser les compteurs en arborescence](ENERGY_TREE.md)
- [Configurer les tableaux de bord Energy](ENERGY_DASHBOARDS.md)

## Description des compteurs

Le champ `description` est un texte libre facultatif, modifiable dans le formulaire
du compteur et affiché sous son nom dans la grille et l’arborescence. Les anciennes
configurations restent compatibles : la description est vide par défaut.

La colonne CSV `description` figure dans le modèle et les exports.
Une colonne absente conserve la description existante ; une cellule vide
l’efface. Pour un nouveau compteur, elle est facultative. Les descriptions
contenant des séparateurs, guillemets ou retours à la ligne suivent les
règles CSV habituelles : champ entre guillemets, guillemets doublés.

## Créer des usages saisis par nom

Avec `usage_names`, les noms inconnus sont proposés dans l’aperçu. Cochez
**Créer les usages inconnus saisis par nom** : le changement de cette option
recalcule automatiquement l’aperçu lorsque du contenu CSV est présent.
L’application de l’import crée ces usages avec la couleur par défaut `#667eea`
et affecte leurs identifiants aux compteurs. Aucun usage n’est enregistré pendant
l’aperçu. Un même nom exact, même répété sur plusieurs lignes, ne crée qu’un usage.

La création exige le droit `energy.edit_usages` en plus de `energy.edit_meters`.
Sans l’option, les noms inconnus bloquent l’import. Les noms ambigus, cellules
vides et identifiants `usage_ids` inconnus restent des erreurs. Casse et accents
restent significatifs : une faute peut donc proposer un nouvel usage.

L’indication **Usage à créer** décrit une création prévue, pas un enregistrement
déjà effectué. Elle ne garantit pas que le reste du fichier est valide. Par
exemple, une ligne sans unité ou sans usage reste bloquante après avoir activé
la création des usages inconnus : corrigez les cellules concernées, puis cliquez
sur **Valider et prévisualiser**. Toutes les erreurs doivent être corrigées
avant de pouvoir appliquer l’import.
