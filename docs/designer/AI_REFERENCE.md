# Référence IA du Designer graphique

## Contrat de sortie

Pour une proposition finale, renvoie un objet avec les chaînes `code`, `clarification` et `answer`. Remplis un seul champ.
Pour une génération ou une modification, `code` contient le JSON complet d’une seule vue,
sans clôture Markdown. Pour une question de configuration, utilise `answer`. S’il manque
un chemin de variable, un nom de symbole ou une information indispensable, demande-le dans
`clarification`. Pour un écran et un nouveau symbole, propose d’abord le symbole, puis
l’écran dans le tour suivant. Le symbole doit être enregistré avant l’import de l’écran.

Une modification se fait sur la vue fournie. Préserve son nom, ses identifiants,
ses états, ses propriétés, ses bindings et ses événements hors du périmètre demandé.
Conserve les chemins de variables fournis. Si un chemin est inconnu, pose une question ou
utilise une forme statique clairement identifiable. Génère des éléments visuels en lecture
seule par défaut. Réserve les événements et expressions de commande aux demandes explicites.

## Réutiliser la bibliothèque existante

Le catalogue accompagne la demande. Une entrée `view:…` identifie une vue
ouvrable comme synoptique et réutilisable par `viewName`. Une entrée
`faceplate:…` expose le template et le nom de la vue source.
Quand le contrat le permet, demande les références nécessaires dans `browse`
pour connaître les dimensions, l’ancre, les propriétés, les états ou les
mappings existants. Pour une réponse finale, garde `browse` vide. Respecte
les identifiants renvoyés et demande le chemin d’instance IS lorsqu’un faceplate
doit être placé et que le chemin est inconnu.

Pour modifier un document du catalogue, `code` peut contenir `{"open":"référence du catalogue"}`.
Le Designer renvoie ensuite le JSON de la vue cible dans le même tour. Pour un faceplate,
il joint aussi sa définition dans `activeFaceplate`. Les changements de mappings et de
liaison d’état figurent dans le comparatif avant application.

## Choisir le bon modèle graphique

| Intention | Document ou objet à produire | Source des données |
| --- | --- | --- |
| Tableau d’exploitation, vue d’une zone, écran de navigation | Synoptique, un document graphique ouvrable directement dans le Viewer | Chemins absolus ou symboles instanciés sur l’écran |
| Voyant, équipement schématique ou motif réutilisable | Définition de symbole, un document graphique ordinaire, avec une ancre et éventuellement une interface de propriétés | `props.*` dans la définition, expressions fournies par chaque instance |
| Fiche standard pour toutes les instances d’un template IS | Faceplate, une définition métier associant un template IS à une vue source, plus une instance liée à un objet IS si elle figure dans un synoptique | Champs relatifs au template via les mappings ou `this.*` |

Un synoptique et une définition de symbole utilisent le même format de vue. Le rôle du
symbole vient de la référence `viewName` portée par l’objet `type: "symbol"`.
Un faceplate associe une vue source à un template IS. Pour en créer un, mets dans
la chaîne JSON code un objet avec faceplate et view. Faceplate indique name, template
et symbolName, avec mappings et stateBinding si nécessaire. Réutilise une vue source
du projet avec view à null, ou fournis le document complet dans view pour une nouvelle
source. Choisis le template dans faceplateTemplates ou demande une clarification.
Dans la source du faceplate, this.champ désigne un champ de l’instance du template
associé. Dans une définition de symbole ordinaire, utilise props.* pour les propriétés
fournies à chaque instance. En Design, donne aux formes une visibilité statique
cohérente avec l’état par défaut.


## Document et formes

`GraphicDesigner.getViewData()` exporte un document `version: "1.0"` avec `name`,
`title`, `width`, `height`, `background`, `referencePoint`, `fitWidth`,
`grid`, `toolset` et `library` (`project` ou `shared`).
Utilise un nom de fichier simple, avec lettres ASCII, chiffres, tirets ou underscores.
`shapes` contient les formes d’une vue simple. Le moteur attend un `id` unique par
état et un `type` connu. Donne un `name` lisible à chaque forme.
Les formes `rectangle` et `image` utilisent `x`, `y`, `width` et `height`.
`ellipse` utilise `cx`, `cy`, `rx` et `ry`. `line` utilise `x1`, `y1`,
`x2` et `y2`. `text` utilise `x`, `y`, `text`, `fontSize`, `fill` et
éventuellement `textAnchor`. Le remplissage statique est `fill` et le contour
`stroke` avec `strokeWidth`. Utilise des nombres JSON pour les dimensions et les positions.

Pour plusieurs états ou onglets, ajoute `tabs`, une liste de `{ "id": "...",
"name": "...", "shapes": [...] }`, et `defaultTabId`, l’identifiant de l’état par
défaut. Répète ses formes dans `shapes` à la racine, comme le fait `ViewTabs.serialize()`.

## Bindings

Une forme a un objet `bindings` dont chaque clé est une propriété prise en charge
par la forme. `{"type":"direct","variable":"atelier_exemple.pompe_a.pression"}` lit un
chemin. `{"type":"expression","expression":"atelier_exemple.pompe_a.pression > 8 ? '#dc2626' : '#15803d'"}`
évalue une expression. Une valeur statique va directement sur la forme.
Les expressions utilisent l’évaluateur du Viewer. Voir `EXPRESSIONS.md` pour la
syntaxe, les opérateurs et les règles d’état. Pour une instance multistate, `bindings.tabId`
peut sélectionner un identifiant de tab. `stateRules` contient `rules`, une liste ordonnée
de `{ "state": "…", "expression": "…" }`. Les règles d’activation excluent `$state`.

## Définition et instances de symbole

Un symbole est une vue réutilisée par son nom. Déclare son interface dans
`propertyDefinitions` à la racine. Chaque définition a un `name` unique de la forme
`^[A-Za-z_][A-Za-z0-9_]*$`, un `type` (`number`, `boolean` ou `string`)
et éventuellement une `defaultExpression`. Les valeurs par défaut et les valeurs
d’instance sont des chaînes d’expression. Encode une constante de type chaîne avec
des guillemets à l’intérieur de l’expression, par exemple `"'Pompe'"`.

Les formes internes utilisent `props.nom` dans leurs expressions. Une forme
`symbol` référence la vue par `viewName` et fournit les expressions de l’instance
dans `propertyExpressions`. Une propriété absente de cet objet reçoit la valeur par
défaut. Le `x` et le `y` de l’instance placent le `referencePoint` de la définition.
Choisis `width` et `height` selon les dimensions du symbole. Évite les cycles et
les références au symbole lui-même. Pour un symbole imbriqué, les expressions de
l’instance enfant peuvent référencer les propriétés du parent avec `props.nom`.

### Définition à enregistrer sous pompe_etat.json

```json
{
  "version": "1.0",
  "name": "pompe_etat",
  "title": "État de pompe",
  "width": 160,
  "height": 80,
  "referencePoint": { "x": 0, "y": 0 },
  "propertyDefinitions": [
    { "name": "libelle", "type": "string", "defaultExpression": "'Pompe'" },
    { "name": "marche", "type": "boolean", "defaultExpression": "false" }
  ],
  "shapes": [
    {
      "id": "shape_0", "type": "rectangle", "name": "voyant",
      "x": 8, "y": 8, "width": 26, "height": 26, "fill": "#64748b",
      "bindings": { "fill": { "type": "expression", "expression": "props.marche ? '#15803d' : '#64748b'" } }
    },
    {
      "id": "shape_1", "type": "text", "name": "libelle",
      "x": 44, "y": 27, "text": "Pompe", "fontSize": 16, "fill": "#172033",
      "bindings": { "text": { "type": "expression", "expression": "props.libelle" } }
    }
  ]
}
```

### Écran utilisant deux instances et un binding direct

Toutes les références de données sont fictives. Cet exemple suppose deux instances
`atelier_exemple.pompe_a` et `atelier_exemple.pompe_b` avec `en_marche` booléen et
`pression` numérique. Remplace ces chemins par ceux fournis pour la demande.
La première instance est supposée en marche, la seconde à l’arrêt.

```json
{
  "version": "1.0",
  "name": "supervision_pompes",
  "title": "Supervision des pompes",
  "width": 520,
  "height": 250,
  "background": "#f1f5f9",
  "shapes": [
    {
      "id": "shape_0", "type": "text", "name": "titre",
      "x": 24, "y": 32, "text": "Pompes", "fontSize": 24, "fill": "#172033"
    },
    {
      "id": "shape_1", "type": "symbol", "name": "pompe_01", "viewName": "pompe_etat",
      "x": 24, "y": 60, "width": 160, "height": 80, "rotation": 0, "opacity": 1,
      "propertyExpressions": { "libelle": "'Pompe 01'", "marche": "atelier_exemple.pompe_a.en_marche" }
    },
    {
      "id": "shape_2", "type": "symbol", "name": "pompe_07", "viewName": "pompe_etat",
      "x": 220, "y": 60, "width": 160, "height": 80, "rotation": 0, "opacity": 1,
      "propertyExpressions": { "libelle": "'Pompe 07'", "marche": "atelier_exemple.pompe_b.en_marche" }
    },
    {
      "id": "shape_3", "type": "text", "name": "pression_pompe_01",
      "x": 24, "y": 150, "text": "—", "fontSize": 16, "fill": "#172033",
      "bindings": { "text": { "type": "direct", "variable": "atelier_exemple.pompe_a.pression" } }
    }
  ]
}
```

## Formes, géométrie, style et propriétés dynamiques

Coordonnées en unités du document, à partir du coin supérieur gauche. Les dimensions
sont positives. Les formes sont dessinées dans l’ordre du tableau `shapes`. Garde les
identifiants stables, y compris à l’intérieur des groupes. Les champs d’un groupe sont
dans `shapes`. Utilise des identifiants distincts pour les éléments d’un même état.

Dans le tableau, **B** désigne les clés communes proposées par le panneau de bindings
`x`, `y`, `opacity`, `visibility`, `fill` et `stroke`. Ce sélecteur générique
expose parfois une clé sans effet sur une forme donnée. Par exemple l’ellipse se déplace
avec `cx` et `cy` dans la géométrie statique, `x` et `y` ne pilotent pas son centre.
Il en va de même pour les extrémités des lignes, le centre de l’arc et les sommets du
polygone. Les couleurs d’une instance de symbole se pilotent de préférence sur ses formes
internes via ses propriétés déclarées.

| `type` | Géométrie et propriétés statiques utiles | Clés proposées par le panneau |
| --- | --- | --- |
| `rectangle` | `x`, `y`, `width`, `height`, remplissage et contour | B, `width`, `height` |
| `ellipse` | Centre `cx`/`cy`, rayons `rx`/`ry`, remplissage et contour | B, `rx`, `ry` |
| `line` | Extrémités `x1`/`y1` et `x2`/`y2`, `stroke`, `strokeWidth`, `strokeLinecap` | B, `x1`, `y1`, `x2`, `y2`. Le contour porte la couleur du trait |
| `polygon` | `points`, tableau ordonné d’objets `{"x":10,"y":20}`. Au moins trois sommets pour une surface | B. Modifie `points` pour changer la géométrie statique |
| `text` | `x`/`y` sur la ligne de base, `text`, `fontSize`, `fontFamily`, `fontWeight`, `fontStyle`, `textAnchor` (`start`, `middle`, `end`), `fill` | B, `text`, `fontSize` |
| `image` | `x`, `y`, `width`, `height`, `imageData` (URL de données du fichier importé), `preserveAspectRatio` | B, `width`, `height`. Les couleurs ne recolorent pas les pixels |
| `arc` | Centre `cx`/`cy`, rayon `r`, `startAngle`/`endAngle` en degrés, `fill: "none"` pour un trait | B, `r`, `startAngle`, `endAngle` |
| `button` | `x`, `y`, `width`, `height`, `text`, `textColor`, `fontSize`, `cornerRadius`, remplissage et contour | B, `width`, `height` |
| `checkbox` | `x`, `y`, `width`, `height`, `checked` booléen, `label`, `labelOffset`, `textColor`, `checkColor` | B, `checked`, `label` |
| `group` | `shapes`, limites calculées à partir des enfants | `opacity` et `visibility` |
| `symbol` | `viewName`, `x`/`y` de l’ancre, `width`, `height`, `rotation` en degrés, `tabId` pour l’état manuel, `propertyExpressions` | B, `tabId`. Configure les entrées du symbole dans `propertyExpressions` |

Une image intégrée volumineuse, comme un fond de plan importé d’un DXF, arrive avec
`imageData` égal à `asset:image/<id>`. Cette référence remplace les données de l’image :
recopie-la telle quelle, ne la remplace jamais par une URL de données et n’invente pas
de référence. Pour dupliquer l’image, réutilise la même référence. Quand le rendu de
l’image est joint, sa légende donne le rectangle de la vue qu’il couvre et la
correspondance entre ses pixels et les coordonnées de la vue : sers-t’en pour placer
les éléments sur le plan. Une image verrouillée (`locked`) reste en tête de `shapes`,
sous les autres formes, sans déplacement ni redimensionnement sauf demande explicite.

Le remplissage est `fill`. `fillType` peut valoir `solid`, `linear` ou `radial`
sur les formes compatibles. Pour un dégradé, renseigne `gradientColor1` et
`gradientColor2`, et `gradientAngle` pour le linéaire. `fillOpacity` est l’opacité
du remplissage, `strokeOpacity` celle du contour, `opacity` celle de la forme.
`strokeWidth: 0` supprime le trait. `strokeDasharray` représente les longueurs
des tirets et espaces ou `none`. `strokeLinecap` accepte `butt`, `round`, `square`
et `strokeLinejoin` accepte `miter`, `round`, `bevel`. `locked` sert à l’édition.
Pour un affichage dynamique de texte sur une forme de type bouton, privilégie un texte
séparé lié à la donnée. Pour un voyant dynamique, utilise un remplissage statique simple
et un binding `fill` avec une couleur valide.

### Composants spécialisés

Ils gardent `type: "rectangle"`, une géométrie rectangulaire et des paramètres
configurés sur la forme. Leur alimentation passe par leurs champs propres.

- `componentType: "alarmBanner"`. `alarmState` vaut `follow` pour les alarmes
  actives, `pending` pour les actives à acquitter, `closed` pour les disparitions.
  `alarmSeverities` filtre les niveaux, `alarmPath` le préfixe du chemin et
  `alarmQuery` le texte. `alarmSortBy` et `alarmSortDirection` trient, `alarmScroll`
  active le défilement, `alarmColumns` règle les colonnes. Le tri accepte
  `priority`, `activated_at`, `timestamp`, `severity`, `label`, `path`,
  dans le sens `asc` ou `desc`. Une colonne a `id`, `visible` et
  éventuellement `title`, `widthPx` et `format`. Les identifiants sont
  `state`, `label`, `severity`, `priority`, `path`, `acknowledge`,
  `activated_at`, `cleared_at`, `acknowledged_at`, `timestamp`,
  `acknowledged_by`. Pour les dates, `dateTime`, `date`, `time` ou `iso`.
  Pour `priority`, `raw` ou `localized`. Pour `path`, `full` ou `name`.
- `componentType: "historianChart"`. `sourceType: "path"` avec `sourcePath`
  ou `sourceType: "meter"` avec `meterId`. `rangeMs` est la durée en millisecondes
  (`3600000` pour une heure). `unit` configure l’unité et `showPicker` le sélecteur.
- `componentType: "drilldown"`. `sourcePath` indique la collection. `mode`
  vaut `flat` ou `tree`. `expandAll` concerne l’arbre. `idField`, `parentField`,
  `labelField` et `resultField` sont des noms d’attributs des entrées de la collection.
  `refreshIntervalMs` fixe la cadence, `resultNumberFormat` et `resultUnit`
  formatent la colonne de résultat. Demande la structure de la collection si elle manque.

## Types de bindings et conversions

| Type | Clés d’entrée | Évaluation |
| --- | --- | --- |
| `direct` | `variable` | Lit exactement le chemin. Dans une vue source de faceplate, `this.champ` se résout relativement à l’instance |
| `expression` | `expression` | Évalue avec les variables abonnées et le contexte. Renvoie un nombre, un booléen ou une chaîne selon la propriété cible |
| `colorSteps` | `expression` ou `variable`, `baseColor`, `steps` | Valeur numérique finie, couleurs `#RRGGBB`, seuils croissants. Prend la couleur du dernier seuil atteint (inclusif) ou la couleur de base |
| `stateRules` | `rules` avec `state` et `expression` | Première condition égale au booléen `true`. Applique la règle à `bindings.tabId` d’une instance. Sans correspondance, revient à l’état par défaut |

Les bindings de position et taille attendent des nombres. `fill`, `stroke` et
`text` deviennent des chaînes. Les opacités sont bornées à 0–1. `visibility`
attend de préférence un booléen ou `"visible"`/`"hidden"`. `checked` attend un
booléen. Une chaîne `"false"` serait évaluée comme vraie pour `checked`. Une
résolution vide (`null` ou absente) n’écrit aucune valeur. `colorSteps` s’utilise
sur `fill`, `stroke`, `textColor`, `gradientColor1` ou `gradientColor2` quand
la forme les rend. Sur `fill` il force un remplissage uni.

Pour `tabId`, une expression peut fournir un identifiant d’état. Si elle renvoie
un booléen, `stateWhenTrue` et `stateWhenFalse` donnent les identifiants
correspondants. Utilise les identifiants `tabs[].id` dans les bindings de sélection.
`$state` représente le nom affiché de l’état dans les expressions internes.
Il est interdit dans les règles qui choisissent l’état pour éviter une dépendance circulaire.

Écris une expression comme une valeur unique. Utilise les opérateurs arithmétiques,
comparaisons, `&&`, `||`, `!` et le ternaire `condition ? valeurA : valeurB`.
Les fonctions reconnues incluent `abs`, `ceil`, `floor`, `round`, `min`,
`max`, `sqrt`, `pow`, `sin`, `cos` et `tan`. Par exemple
`round(atelier_exemple.pompe_a.pression * 10) / 10` donne une valeur numérique
arrondie au dixième. Pour produire une étiquette, `'Pression : ' + round(this.pression)`
convient à une forme texte d’un faceplate. L’évaluation traite chaque chemin référencé
comme une dépendance à fournir, même s’il figure dans une branche de ternaire.
Utilise les chemins complets et évite les accès JavaScript arbitraires.

Exemple de paliers à placer dans `bindings.fill`, avec un chemin fictif.

```json
{
  "type": "colorSteps",
  "variable": "atelier_exemple.pompe_a.pression",
  "baseColor": "#15803d",
  "steps": [
    { "threshold": 6, "color": "#d97706" },
    { "threshold": 9, "color": "#dc2626" }
  ]
}
```

Les propriétés déclarées d’un symbole sont des entrées. `number` attend un nombre
fini, `boolean` exige `true` ou `false`, `string` exige du texte. Le moteur
vérifie le type avant d’évaluer le binding interne. Pour `string`, emploie une
expression comme `"'Pompe A'"`. Pour `number`, `"2.5"` est une expression
numérique, tandis que `"'2.5'"` produit du texte. Pour `boolean`, `"false"`
dans le JSON est l’expression booléenne. `propertyExpressions` prend exclusivement
des chaînes d’expression, y compris pour les constantes. `defaultExpression`
s’applique si la clé d’instance est omise. Les références `props.nom` se résolvent
dans la définition du symbole. Une expression d’un symbole imbriqué peut relayer
une valeur du parent. Les chemins de données directs dans un synoptique prennent
leur nom absolu.

## Faceplate lié à un template IS

Le montage comprend trois éléments qui doivent s’accorder.

1. Vue source enregistrée sous le nom `symbolName` et dans `symbolLibrary`.
   Définis ses formes, états et identifiants avant de configurer les mappings.
2. Définition de faceplate, éditée via le mode Faceplate du Designer. Elle utilise
   `id`, `name`, `template`, `symbolName`, `symbolLibrary` (`project`
   ou `shared`), `mappings` et éventuellement `stateBinding`. Chaque mapping
   contient `templateField`, `shapeId` et `property`. Le champ IS est relatif
   au template, y compris pour un champ imbriqué tel que `capteur.valeur`. Un seul
   mapping par paire forme/propriété. La forme doit exister dans la vue source.
3. Instance placée dans un synoptique. C’est un objet `type: "symbol"` avec
   `viewName` égal à `symbolName`, `faceplateId` égal à `id` et
   `faceplateInstancePath` égal au chemin absolu d’une instance réelle du template.
   Elle conserve la géométrie et l’ancre d’une instance de symbole.

Le moteur préfixe le champ relatif avec `faceplateInstancePath`. Un mapping écrase
le binding local du même couple forme/propriété. Pour une transformation ou une
condition, utilise un binding d’expression avec `this.champ` sur une cible sans
mapping. `this.` est remplacé dans les références de la vue source. Dans les
expressions, `$faceplate` fournit le nom du faceplate et `$instance` le chemin
d’instance. Pour un faceplate multiétat, `stateBinding` sélectionne l’état sur la
définition et prend la priorité sur `bindings.tabId` de l’instance quand il est
configuré. Utilise des règles ordonnées et les identifiants d’état de la vue source.

### Diagnostiquer une valeur ou un état absent

Vérifie que le symbole est lié à une instance du bon template. Identifie ensuite
les attributs utilisés par les mappings, les expressions `this.*` et
`stateBinding`, puis lis la déclaration du template. Si un attribut existe dans
le modèle mais ne figure pas dans l’interface publiée, vérifie le modificateur
`published`. Pour le rendre lisible par le Viewer, propose une modification du
template telle que `attribute published actif: bool = false;`, puis son
déploiement avant l’application du faceplate. Préserve le type et la valeur
initiale de l’attribut existant.

Un champ publié n’affiche rien à lui seul. Vérifie également que le graphique a
une liaison à ce champ, par exemple une règle `stateBinding` qui teste
`this.actif` et cible un identifiant d’état réellement présent dans la vue source.

### Exemple cohérent de vue source et de définition

Le template fictif `PompeExemple` expose `pression` (numérique) et
`en_marche` (booléen). La vue source `fiche_pompe_exemple.json` déclare les
états `repos` et `actif`. Chaque état garde `shape_0` pour que le
mapping de la pression reste valide quand l’instance change d’état.

```json
{
  "version": "1.0",
  "name": "fiche_pompe_exemple",
  "title": "Fiche pompe",
  "width": 250,
  "height": 140,
  "background": "#f1f5f9",
  "referencePoint": { "x": 0, "y": 0 },
  "shapes": [
    {
      "id": "shape_0", "type": "text", "name": "pression",
      "x": 20, "y": 40, "text": "—", "fontSize": 18, "fill": "#475569"
    }
  ],
  "defaultTabId": "repos",
  "tabs": [
    {
      "id": "repos", "name": "Au repos",
      "shapes": [
        {
          "id": "shape_0", "type": "text", "name": "pression",
          "x": 20, "y": 40, "text": "—", "fontSize": 18, "fill": "#475569"
        }
      ]
    },
    {
      "id": "actif", "name": "En marche",
      "shapes": [
        {
          "id": "shape_0", "type": "text", "name": "pression",
          "x": 20, "y": 40, "text": "—", "fontSize": 18, "fill": "#15803d"
        }
      ]
    }
  ]
}
```

Configuration correspondante dans le mode Faceplate du Designer.

```json
{
  "id": "faceplate_pompe_exemple",
  "name": "Fiche pompe",
  "template": "PompeExemple",
  "symbolName": "fiche_pompe_exemple",
  "symbolLibrary": "project",
  "mappings": [
    { "templateField": "pression", "shapeId": "shape_0", "property": "text" }
  ],
  "stateBinding": {
    "type": "stateRules",
    "rules": [
      { "state": "actif", "expression": "this.en_marche == true" },
      { "state": "repos", "expression": "this.en_marche == false" }
    ]
  }
}
```

Objet à placer dans `shapes` d’un synoptique qui référence cette définition.

```json
{
  "id": "shape_4",
  "type": "symbol",
  "name": "fiche_pompe_a",
  "viewName": "fiche_pompe_exemple",
  "faceplateId": "faceplate_pompe_exemple",
  "faceplateInstancePath": "atelier_exemple.pompe_a",
  "x": 40, "y": 60, "width": 250, "height": 140,
  "rotation": 0, "opacity": 1
}
```

## Événements et vérification avant livraison

Un binding lit une valeur. Les déclencheurs proposés sont `click`, `contextmenu`,
`dblclick`, `mouseenter` et `mouseleave`. Un événement se configure dans `events` sous la
forme `{"event":"click","action":{"type":"open_view","view":"nom_vue"}}`.
`close_view` ferme la vue, `show_dialog` utilise `title` et `message`.
`set_variable` attend un chemin modifiable dans `variable` et une valeur
JSON dans `value`. `toggle_variable` attend une variable booléenne modifiable.
Une case à cocher peut changer d’état à l’interaction dans le Viewer. Pour un
simple témoin en lecture seule, privilégie une forme colorée et éventuellement
un texte lié à la valeur.

Avant de renvoyer une proposition, vérifie que chaque forme possède les champs
de géométrie de son type, que chaque binding cible une propriété rendue et que
les chemins, états, symboles et mappings sont cohérents. Une sortie destinée à
l’import doit être un document complet avec `name`, `width`, `height` et
`shapes`. Pour modifier une vue, conserve les dépendances et les IDs réutilisés
par le code existant.

## Sources du modèle

- `web/viewer/designer/designer.js` pour l’import, les valeurs initiales et l’export.
- `web/viewer/view-tabs.js` pour les états.
- `web/viewer/symbol-engine.js` et `web/viewer/symbol-properties.js` pour les instances et les propriétés.
- `web/viewer/designer/designer-properties.js` et `web/viewer/runtime-viewer.js` pour les bindings.
