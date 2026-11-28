# 🎨 Designer Graphique - Guide d'utilisation

## Vue d'ensemble

Le Designer Graphique est un éditeur WYSIWYG complet permettant de créer des vues graphiques pour SCADA/GTB avec des formes géométriques de base. Toutes les vues sont sérialisées en JSON pour faciliter la sauvegarde et le chargement.

## Organisation du code

Le decoupage est progressif et conserve les methodes publiques de
`GraphicDesigner` pour ne pas changer les interactions ou le format JSON.

- `designer/designer.js` coordonne l'etat, la selection, les interactions et l'historique.
- `designer/designer-geometry.js` contient la validation des polygones et les
  dimensions des formes, groupes et arcs, sans DOM ni mutation des formes.
- `designer/designer-styles.js` construit les controles de styles, calcule les apercus et
  retourne les changements de proprietes ; seul le coordinateur les applique.
- `designer/designer-library.js` centralise le catalogue, l'arbre des toolsets et
  les requetes de vues/toolsets, avec un fetch injectable et sans DOM.
- `designer/designer-library-panel.js` affiche le catalogue, les dossiers, les
  destinations et le menu contextuel ; il recoit explicitement le coordinateur.
- `designer/designer-properties.js` affiche les proprietes simples, communes,
  les textes des symboles, les bindings et les evenements. Ses ecouteurs utilisent
  le coordinateur fourni, sans stocker une seconde selection ou un second historique.
- `designer/designer-view-tabs.js` coordonne les etats graphiques et leurs operations
  d'edition, avec integration dans l'historique du document.
- `view-tabs.js` contient le modele partage des etats et leurs identifiants stables.
- `view-tabs-bar.js` construit la barre d'etats du designer, sans logique d'enregistrement.
- `runtime-view-tabs.js` choisit l'etat affiche et renouvelle les abonnements du runtime.
- `designer/variable-autocomplete.js` fournit l'autocompletion propre au designer.
- `shape-renderer.js` reste responsable du rendu SVG partage avec le runtime.
- `symbol-engine.js` reste responsable des definitions et instances de symboles.
- `symbol-properties.js` valide les declarations, compose les expressions par
  instance et verifie leurs types, sans DOM ni acces reseau.
- `designer/designer-symbol-properties.js` affiche et edite les declarations et
  les expressions d'instance ; il utilise l'historique du coordinateur.
- `designer/designer-variable-picker.js` fournit le navigateur arborescent de
  variables partage par les proprietes de symboles et les bindings.
- `color-bindings.js` valide les seuils et choisit la couleur d'un palier,
  sans DOM ni acces reseau.
- `designer/designer-color-bindings.js` edite les modes de couleur et leurs
  paliers sans modifier le document avant validation du binding.

Les scripts propres au designer sont regroupes dans `web/viewer/designer/`.
Les modules de geometrie, styles, bibliotheque et panneaux se chargent avant `designer/designer.js` dans
`designer.html`. Ils s'exportent aussi en CommonJS pour les tests Node.
Les tests verifies dans `tests/graphic-designer.test.cjs` couvrent leur autonomie,
le chargement navigateur et les comportements existants du coordinateur.

`runtime.html` charge les modules partages d'etats a la racine de `web/viewer/`,
sans importer de code propre au designer. `modal.js`, `shape-renderer.js` et
`symbol-engine.js` restent egalement partages. La geometrie recoit explicitement le calcul des dimensions d'un
symbole ; elle n'importe pas le moteur de symboles ni le runtime.

Les prochaines extractions prevues sont les transformations geometriques,
l'historique et les gestes. Les confirmations de sauvegarde, les changements du
graphique ouvert et la conservation des modifications locales restent dans le
coordinateur ; le client reseau ne connait pas ces etats.
Chaque extraction doit conserver le comportement et passer les tests avant de
continuer ; les modules ne doivent pas acceder a l'etat global du designer.

## Etats graphiques

Toute vue ou definition de symbole possede au moins un **etat**. La barre au-dessus
du canvas permet de choisir l'etat a editer. Ses commandes permettent d'ajouter
un etat vide, dupliquer l'etat courant, le renommer, le definir par defaut ou le
supprimer. Le dernier etat ne peut pas etre supprime. Les operations de structure
et les modifications des formes participent au meme historique d'annulation.

Chaque etat possede ses propres formes. Les dimensions, l'ancre, le fond et la grille
restent communs au document. Changer l'etat affiche ne modifie pas le document
et ne cree pas une etape d'annulation. L'ouverture utilise l'etat par defaut.

**Nouvelle vue** repart avec un seul etat **Standard**, un canvas de 1200 x 800,
un fond blanc et une grille visible au pas de 20, independamment des reglages
de la vue precedente.

Une instance de symbole propose **Etat** dans ses proprietes. **Par defaut** suit
l'etat par defaut de la source ; un choix explicite reference son identifiant stable.
Renommer un etat ne casse donc pas les references. Si un etat reference est supprime,
le moteur affiche celui par defaut avec un avertissement, sans effacer la reference
enregistree. Les textes substituables correspondent a l'etat choisi ; conserver les
memes identifiants de textes entre etats facilite leur reutilisation.

La barre d'etats est reservee au designer. Au chargement, le runtime affiche
toujours l'etat par defaut de la vue, et l'etat configure pour chaque instance,
sans navigation visible entre etats. Un changement pendant l'execution devra
etre pilote par une animation ; le moteur prepare deja le remplacement du contenu
et le renouvellement des abonnements. Le raccordement aux animations reste a ajouter.

Les champs techniques JSON restent `tabs` (liste de `{ id, name, shapes }`),
`defaultTabId` (etat par defaut) et `tabId` (choix d'une instance). `shapes` a la
racine reste un miroir de l'etat par defaut pour la compatibilite. Une ancienne
vue sans `tabs` apparait avec un seul etat **Standard** et conserve son format
jusqu'a la creation d'un autre etat.

Les deux pompes principales de la bibliotheque SCADA proposent **Standard**,
**Bleue**, **Verte** et **Rouge**. Les anciens fichiers colores dans le sous-toolset
`Variantes` restent disponibles pour ne pas casser les references existantes.

## Proprietes des symboles

Sans selection, le panneau **Proprietes du symbole** declare les entrees publiques
de la vue : nom unique, type (nombre, booleen ou texte) et expression par defaut
facultative. Les declarations sont communes a tous les etats et participent a
l'annulation, la sauvegarde et l'export.

Pour une instance selectionnee, **Position & Dimensions** permet d'ajuster la
taille et la rotation. **Retablir taille et rotation** restaure les dimensions
declarees par la vue source et une rotation de zero, sans modifier l'ancre ni les
autres proprietes de l'instance. Cette action est annulable.

Les bindings internes referencent ces entrees avec `props.nom`. Dans la vue qui
embarque le symbole, selectionner une instance affiche une expression par entree.
La commande de retour annule une surcharge et retablit le defaut de la source.
Les champs de proprietes et de bindings n'ouvrent aucune liste automatique.
Le bouton dossier ouvre une arborescence de variables repliee, avec recherche par
chemin ou type. Les branches correspondantes se deploient pendant la recherche.
La selection s'insere au curseur pendant la saisie ou remplace le champ hors
edition active. Annuler ou fermer avec Echap ne modifie pas l'expression.
Pour un binding, le navigateur remplit seulement le brouillon ; la commande
Ajouter ou Mettre a jour reste necessaire pour enregistrer le binding.
Une expression vide explicite reste une surcharge non renseignee, pas un retour
au defaut. Les textes constants s'ecrivent entre guillemets, comme `"Pompe 1"`.

Exemple de declaration dans la vue source :

```json
"propertyDefinitions": [
  { "name": "marche", "type": "boolean", "defaultExpression": "false" },
  { "name": "valeur", "type": "number", "defaultExpression": "0" },
  { "name": "libelle", "type": "string", "defaultExpression": "\"Pompe\"" }
]
```

Dans une instance, `propertyExpressions` contient les expressions de la vue hote :

```json
"propertyExpressions": {
  "marche": "circuit.pompe1.commande > 0",
  "valeur": "circuit.pompe1.debit * 3.6",
  "libelle": "\"Pompe principale\""
}
```

Un binding `props.valeur * 2` est compose avec des parentheses pour conserver
les priorites. Les chaines citees ne sont jamais substituees. Chaque instance
possede son contexte ; la definition partagee n'est pas modifiee. Un symbole
imbrique peut transmettre `props.valeur` dans l'expression de son instance enfant.
Les defauts ne referencent pas les autres proprietes du meme symbole ; ils
peuvent utiliser des constantes ou des variables du contexte.

Le runtime s'abonne aux variables des expressions resolues et applique aussi les
constantes sans abonnement. Une propriete inconnue ou non renseignee desactive
seulement le binding concerne et produit un avertissement. Un resultat d'un type
incompatible, ou un nombre non fini, n'est pas applique. Les anciens champs
`textOverrides` restent prioritaires pour les textes qu'ils remplacent.
Renommer ou supprimer une declaration ne reecrit pas les bindings : leurs
references doivent etre adaptees dans les etats qui les utilisent.

Les anciennes vues sans proprietes gardent leur format. Les nouveaux champs
ne sont enregistres que lorsqu'ils sont utilises.

## Couleurs a paliers

Pour une propriete de couleur (`fill`, `stroke`), le formulaire de binding propose
**Expression** ou **Paliers**. Expression conserve les bindings directs et les
expressions renvoyant une couleur, par exemple `"#ff0000"` ou
`temperature.value >= 80 ? "#ff0000" : "#00ff00"`.

En mode Paliers, le champ de binding contient une variable ou expression
numerique. Une couleur de base couvre les valeurs sous le premier seuil ; chaque
ligne associe un seuil inclusif a une couleur. Les commandes permettent d'ajouter
ou supprimer autant de lignes que necessaire. Sans ligne, la couleur de base
couvre toutes les valeurs numeriques.

Les seuils peuvent etre **negatifs et decimaux**. Ils doivent etre finis et
strictement croissants ; un seuil vide, duplique ou hors ordre refuse la
validation sans modifier l'ancien binding. A la valeur exacte d'un seuil, la
couleur du nouveau palier s'applique.

```json
"fill": {
  "type": "colorSteps",
  "expression": "temperature.value",
  "baseColor": "#0000ff",
  "steps": [
    { "threshold": -10, "color": "#00ff00" },
    { "threshold": 20, "color": "#ff8800" },
    { "threshold": 80, "color": "#ff0000" }
  ]
}
```

Modifier un binding recharge ses paliers ; annuler abandonne le brouillon.
L'enregistrement, l'export et l'historique conservent l'ensemble de la palette.
Les paliers fonctionnent aussi dans les symboles avec une source `props.nom`.
Le runtime conserve la couleur precedente si la source n'est pas un nombre fini
ou si la palette est invalide. Un binding a paliers sur `fill` applique un fond
uni au runtime, meme si la forme source a un degrade ; le document source reste
inchange. Les bindings existants ne sont pas convertis automatiquement.

## Symboles introuvables

Une reference de symbole dont la vue source renvoie HTTP 404 n'empeche plus
l'ouverture du graphique. Le moteur partage avec le runtime affiche un rectangle
blanc barre d'une croix rouge avec le nom du symbole. L'instance reste selectionnable
et conserve sa position, ses dimensions et sa rotation.

Dans le designer, la barre d'etat indique les references manquantes a l'ouverture
ou a l'import. Les proprietes affichent **Symbole introuvable** et la commande
**Remplacer le symbole**, qui reutilise le dialogue de choix. Le remplacement
change la reference et ajuste les coordonnees de l'ancre pour conserver le meme
emplacement visible, meme si la nouvelle source utilise une ancre differente.
Les dimensions, la rotation et les substitutions de texte existantes sont
conservees. Le remplacement ajoute une seule etape d'annulation.

Le placeholder n'est jamais sauvegarde dans les formes de la vue. La reference
d'origine est conservee tant qu'elle n'est pas remplacee ; une source restauree
reapparait au prochain chargement. En l'absence de definition source, l'ancre
du placeholder est son coin superieur gauche. Les erreurs reseau, les acces
refuses, les definitions invalides et les references circulaires restent signales
comme des erreurs, et non comme des symboles supprimes.

## Fonds et contours

Le type de fond se choisit par apercu : couleur unie, degrade lineaire ou
radial. Le degrade lineaire propose quatre orientations illustrees ; **Angle
precis** conserve le reglage numerique. Le bouton a deux fleches inverse les
couleurs sans modifier l'orientation. L'apercu suit les changements de couleur.

Les styles de trait, jointures et extremites disposent aussi d'apercus.
**Sans trait** fixe l'epaisseur a zero sans effacer la couleur ni le motif.
La valeur zero reste conservee lors d'une nouvelle selection et a l'enregistrement.
Choisir ensuite un style visible (continu, tirets ou pointilles) retablit une
epaisseur de 2 ; elle reste ajustable dans le champ **Epaisseur**.
Les jointures sont disponibles pour rectangles et polygones ; les extremites
pour lignes et arcs. **Motif personnalise** conserve les sequences de tirets
SVG existantes. Ces commandes fonctionnent aussi sur les groupes et selections
multiples, uniquement pour les formes compatibles, avec une etape d'annulation
par commande. Le format JSON des styles reste inchange.

## Edition des polygones

Un polygone selectionne affiche une poignee sur chaque sommet et une poignee
verte au milieu de chaque arete, y compris l'arete de fermeture. Glissez un
sommet pour le deplacer ; l'aimantation a la grille reste applicable. Cliquez
sur une poignee verte pour ajouter un sommet, puis deplacez-le si necessaire.

Le clic droit sur un sommet propose **Supprimer ce sommet**. La touche Suppr
supprime aussi le dernier sommet selectionne. Une suppression ou un deplacement
qui cree des points confondus, une surface nulle ou un croisement est refuse.
Le polygone conserve au moins trois sommets ; les formes concaves sont autorisees.

Chaque operation est annulable et retablissable. Un glissement ne cree qu'une
etape d'historique ; Echap pendant le glissement restaure les points precedents.
Les poignees generales de redimensionnement restent disponibles.

## Toolsets

Le panneau Graphiques, sous le panneau Formes, affiche les graphiques en
dossiers dépliables, y compris les
toolsets vides. Les commandes de chaque dossier permettent de créer un
sous-toolset, de le renommer ou de le supprimer. La racine ne peut pas être
renommée ni supprimée ; un toolset doit être vide pour être supprimé.

Le séparateur horizontal entre Formes et Graphiques ajuste leurs hauteurs
relatives. Le ratio est mémorisé dans le navigateur ; le double-clic rétablit
50/50. Une fois le séparateur sélectionné, les flèches Haut/Bas ajustent ce
ratio, Maj accélère le réglage et Début/Fin atteignent les limites autorisées.

Le bouton dossier avec un « + » crée un toolset. Le bouton dossier avec une
flèche, à côté de chaque vue, ouvre le choix de destination ; la même commande
« Déplacer vers un toolset » est disponible par clic droit. Ce déplacement
conserve exactement le fichier enregistré et les modifications locales d'une
vue déjà ouverte. La destination Racine permet de sortir une vue d'un toolset.

Sans forme sélectionnée, choisissez le Toolset dans les propriétés du
synoptique, puis enregistrez. Une vue existante est alors déplacée, pas copiée.
Les dossiers correspondent à des sous-répertoires de `project/views`, sans
limite de profondeur prévue par le modèle. Déplacer ou renommer un toolset
ne change pas les noms des vues ni leurs références d'ouverture.

Les noms de vues sont uniques dans toute la bibliothèque. Une création avec
un nom déjà utilisé demande confirmation avant tout écrasement. Les anciennes
vues à la racine restent compatibles ; sauvegarder via un ancien client sans
indiquer de toolset conserve le dossier actuel.

L'API `GET /api/views` fournit le champ `toolset` de chaque vue, et
`GET /api/views/<nom>.json` reste indépendant de son dossier. La sauvegarde
`POST /api/views/<nom>.json` accepte `content`, `toolset` et `overwrite`.
Le rangement retourné par l'API est calculé depuis le système de fichiers,
pas stocké comme identité dans le JSON du graphique.

`/api/view-toolsets` accepte `GET` pour la liste des chemins, `POST` avec
`{"path":"Process/Pumps"}` pour créer, `PATCH` avec `path` et `new_path`
pour renommer, et `DELETE` avec `path` pour supprimer un dossier vide.
Ces opérations d'édition exigent le droit `designer.edit_views`.

`POST /api/view-toolsets/move-view` avec `filename` et `toolset` déplace une
vue existante vers un toolset existant sans réécrire son contenu.

## Bibliothèque partagée

Le panneau Graphiques sépare **Projet** (`project/views`) et **Bibliothèque**
(`lib/graphics`). Le dossier `lib` est situé à la racine, au même niveau que
`project` ; conserver `lib` et remplacer seulement `project` permet de réutiliser
les mêmes définitions dans un autre projet. La bibliothèque n'est pas un
catalogue cloud : chaque installation conserve ses fichiers locaux.

Par clic droit, **Publier dans la bibliothèque** déplace un graphique du projet
vers `lib/graphics`, sans changer son nom ni réécrire son contenu. La commande
inverse le ramène dans le projet. Le dialogue de déplacement permet de choisir
la bibliothèque et son toolset. Les noms sont uniques entre les deux racines ;
un doublon est refusé, sans sélection implicite d'une définition.

L'ouverture par nom via `/api/views/<nom>.json` résout les deux emplacements.
Les listes et ouvertures retournent `library: "project"` ou `"shared"`. Les
opérations de rangement acceptent ce même champ et la liste des toolsets
partagés est accessible par `GET /api/view-toolsets?library=shared`.
Les droits de lecture et `designer.edit_views` sont vérifiés côté serveur,
y compris pour la bibliothèque partagée. Modifier une définition partagée
concerne tous les projets qui l'utilisent après leur rechargement.

## Symboles

Le bouton Symbole ouvre immédiatement le choix des graphiques du projet et
de la bibliothèque. Un clic simple sélectionne une entrée sans fermer le
dialogue ; un double-clic ou le bouton OK confirme le choix. Seuls Annuler
et Échap ferment le dialogue sans retenir de symbole : les clics extérieurs
et le redimensionnement ne le ferment pas. Le dialogue est redimensionnable
et son filtre Toolset distingue Projet et Bibliothèque, avec leurs sous-dossiers.
Après confirmation, un aperçu suit la souris sans modifier
le synoptique ; le relâchement dans le canevas crée l'instance au point choisi.
Échap ou un autre outil annule ce placement. Glisser un graphique depuis
l'explorateur vers le canevas reste également possible.

Les formes de la source ne sont pas copiées dans le synoptique parent. Le
point de référence de la source correspond aux coordonnées de l'instance.
L'instance peut être déplacée, redimensionnée et tournée autour de ce point.
Dans le parent, elle est opaque : ses éléments internes ne sont ni
sélectionnables ni éditables. Le panneau ne présente que l'instance.

Le runtime résout les vues imbriquées, isole les identifiants de chaque
instance et collecte leurs bindings. Les références circulaires et les
imbrications excessives sont refusées. Pour modifier le graphisme interne,
ouvrez et éditez la vue source depuis la bibliothèque.

Les propriétés publiées et le contexte de bindings propre à chaque instance
ne sont pas encore pris en charge. Le panneau du parent permet toutefois de
substituer les textes source par des valeurs fixes stockées sur chaque
instance. Une substitution de texte neutralise son binding texte et évite
toute souscription à cette variable ; les autres bindings de la source
continuent d'utiliser le contexte global du runtime.

## ⚡ Démarrage rapide

1. **Démarrez le serveur**
   ```bash
   cargo run --server-only
   ```

2. **Ouvrez le designer**
   ```
   http://localhost:3000/viewer/designer.html
   ```

3. **Créez votre vue**
   - Sélectionnez un outil dans la palette de gauche
   - Dessinez sur le canvas
   - Ajustez les propriétés dans le panneau de droite
   - Sauvegardez au format JSON

## 🛠️ Outils disponibles

### 1. Sélection (V)
- Cliquez sur une forme pour la sélectionner
- Déplacez-la en glissant
- Redimensionnez avec les poignées aux coins et bords
- Éditez les propriétés dans le panneau de droite

### 2. Rectangle (R)
- Cliquez et glissez pour créer un rectangle
- Ajustez position, taille, couleurs de fond et contour
- Configurez l'épaisseur du contour et l'opacité

### 3. Ellipse (E)
- Cliquez et glissez pour créer une ellipse
- Ajustez les rayons X et Y indépendamment
- Personnalisez les couleurs et le style

### 4. Ligne (L)
- Cliquez et glissez pour tracer une ligne
- Ajustez les points de départ et d'arrivée
- Modifiez la couleur et l'épaisseur

### 5. Polygone (P)
- Cliquez pour ajouter chaque point du polygone
- Double-cliquez ou appuyez sur **Échap** pour terminer
- Minimum 3 points requis
- Redimensionnable après création

### 6. Texte (T)
- Cliquez pour placer un texte
- Entrez le contenu dans la boîte de dialogue
- Ajustez la police, la taille et la couleur
- Repositionnez librement

### Point de référence

Le point de référence est une position absolue dans le repère local de la vue.
Le bouton « Ancre », dans la barre supérieure à côté de Grille et des guides
magnétiques, affiche le repère et active son édition. Faites glisser
le repère pour le déplacer, ou cliquez sur le canevas pour le repositionner ;
l'aimantation est respectée lorsqu'elle est active. Cliquez à nouveau sur
« Ancre », choisissez un autre outil ou appuyez sur Échap pour masquer le repère.
Échap annule également un glissement en cours. Un glissement terminé correspond
à une seule étape d'annulation. La croix est un repère d'édition, pas une forme
du graphique ; elle reste masquée hors du mode Ancre.

Sans forme sélectionnée, les coordonnées X et Y restent modifiables dans le
panneau de propriétés, même lorsque le repère est masqué.

Les coordonnées peuvent être négatives ou décimales. Elles ne changent pas
lorsque les dimensions de la vue ou les formes sont modifiées. Le placement
est annulable et rétablissable. Le point est conservé lors de la sauvegarde,
de l'export et de l'import ; les anciennes vues utilisent `(0, 0)`.

Le champ JSON `referencePoint` prépare l'ancrage des futures instances de
symboles. Cette étape ne fournit pas encore l'insertion de vues dans des vues.

## ⌨️ Raccourcis clavier

### Outils
- **V** : Sélection
- **R** : Rectangle
- **E** : Ellipse
- **L** : Ligne
- **P** : Polygone
- **T** : Texte

### Actions
- **Suppr** ou **Backspace** : Supprimer la forme sélectionnée
- **Échap** : Désélectionner / Annuler polygone
- **Ctrl+Z** : Annuler
- **Ctrl+Y** ou **Ctrl+Shift+Z** : Rétablir

## 📋 Panneau de propriétés

Lorsqu'une forme est sélectionnée, le panneau de droite affiche ses propriétés modifiables :

### Rectangle / Ellipse
- Position (X, Y) ou centre (CX, CY)
- Dimensions (largeur, hauteur) ou rayons (RX, RY)
- Couleur de fond
- Couleur de contour
- Épaisseur du contour
- Opacité

### Ligne
- Points de départ (X1, Y1)
- Points d'arrivée (X2, Y2)
- Couleur
- Épaisseur
- Opacité

### Polygone
- Nombre de points (lecture seule)
- Couleur de fond
- Couleur de contour
- Épaisseur du contour
- Opacité

### Texte
- Position (X, Y)
- Contenu textuel
- Taille de police
- Police (Arial, Helvetica, Times New Roman, Courier New, Verdana)
- Couleur
- Opacité

## 💾 Format de sérialisation JSON

Les vues sont sauvegardées au format JSON avec la structure suivante :

```json
{
  "version": "1.0",
  "name": "Ma Vue",
  "width": 1200,
  "height": 800,
  "referencePoint": { "x": 40, "y": 80 },
  "shapes": [
    {
      "id": "shape_0",
      "type": "rectangle",
      "x": 100,
      "y": 100,
      "width": 200,
      "height": 150,
      "fill": "#3498db",
      "stroke": "#2c3e50",
      "strokeWidth": 2,
      "opacity": 1
    },
    {
      "id": "shape_1",
      "type": "ellipse",
      "cx": 500,
      "cy": 175,
      "rx": 100,
      "ry": 75,
      "fill": "#2ecc71",
      "stroke": "#27ae60",
      "strokeWidth": 2,
      "opacity": 1
    },
    {
      "id": "shape_2",
      "type": "line",
      "x1": 150,
      "y1": 300,
      "x2": 400,
      "y2": 450,
      "stroke": "#e74c3c",
      "strokeWidth": 3,
      "opacity": 1
    },
    {
      "id": "shape_3",
      "type": "polygon",
      "points": [
        { "x": 700, "y": 100 },
        { "x": 800, "y": 200 },
        { "x": 750, "y": 300 }
      ],
      "fill": "#9b59b6",
      "stroke": "#8e44ad",
      "strokeWidth": 2,
      "opacity": 1
    },
    {
      "id": "shape_4",
      "type": "text",
      "x": 100,
      "y": 550,
      "text": "Mon Texte",
      "fontSize": 48,
      "fontFamily": "Arial",
      "fill": "#2c3e50",
      "opacity": 1
    }
  ]
}
```

### Structure des formes

#### Rectangle
- `type`: "rectangle"
- `x`, `y`: Coin supérieur gauche
- `width`, `height`: Dimensions
- `fill`: Couleur de fond (hex)
- `stroke`: Couleur de contour (hex)
- `strokeWidth`: Épaisseur du contour
- `opacity`: Opacité (0-1)

#### Ellipse
- `type`: "ellipse"
- `cx`, `cy`: Centre
- `rx`, `ry`: Rayons
- `fill`, `stroke`, `strokeWidth`, `opacity`: Mêmes propriétés

#### Ligne
- `type`: "line"
- `x1`, `y1`: Point de départ
- `x2`, `y2`: Point d'arrivée
- `stroke`, `strokeWidth`, `opacity`: Propriétés de style

#### Polygone
- `type`: "polygon"
- `points`: Tableau d'objets `{x, y}`
- `fill`, `stroke`, `strokeWidth`, `opacity`: Propriétés de style

#### Texte
- `type`: "text"
- `x`, `y`: Position
- `text`: Contenu
- `fontSize`: Taille en pixels
- `fontFamily`: Police
- `fill`: Couleur
- `opacity`: Opacité

## 🎯 Workflow recommandé

1. **Planification** : Esquissez votre vue sur papier
2. **Création** : Utilisez les outils pour dessiner les formes de base
3. **Positionnement** : Ajustez précisément avec le mode sélection
4. **Stylisation** : Personnalisez les couleurs et styles via le panneau de propriétés
5. **Sauvegarde** : Exportez au format JSON
6. **Test** : Ouvrez dans le runtime viewer (à venir)

## 🔄 Historique et annulation

- Le designer maintient un historique de 50 actions
- Utilisez **Ctrl+Z** pour annuler
- Utilisez **Ctrl+Y** pour rétablir
- L'historique est réinitialisé lors du chargement d'une nouvelle vue

## 🎨 Conseils de design

- **Grille** : Utilisez les coordonnées du curseur (en bas à droite) pour aligner
- **Couleurs** : Privilégiez les couleurs cohérentes pour un design professionnel
- **Contraste** : Assurez-vous que le contour et le fond ont suffisamment de contraste
- **Tailles** : Les formes trop petites peuvent être difficiles à manipuler
- **Nommage** : Donnez un nom explicite à votre vue pour faciliter l'organisation

## 🚀 Prochaines fonctionnalités

- [ ] Grille d'alignement magnétique
- [ ] Groupement de formes
- [ ] Copier/Coller
- [ ] Verrouillage des formes
- [ ] Calques
- [ ] Import d'images SVG
- [ ] Animation de propriétés
- [ ] Bindings temps réel vers les données

## 📝 Exemple d'utilisation

Un exemple complet est disponible dans `views/exemple_designer.json`. Pour le charger :

1. Ouvrez le designer
2. Cliquez sur **📂 Ouvrir**
3. Sélectionnez `exemple_designer.json`
4. Explorez les différentes formes et leurs propriétés

## 🐛 Résolution de problèmes

### La vue ne se charge pas
- Vérifiez que le JSON est valide
- Assurez-vous que tous les champs requis sont présents
- Vérifiez la console du navigateur pour les erreurs

### Les couleurs ne s'affichent pas correctement
- Utilisez le format hexadécimal (#RRGGBB)
- Vérifiez que l'opacité est entre 0 et 1

### Le redimensionnement ne fonctionne pas
- Assurez-vous d'être en mode **Sélection (V)**
- Cliquez sur les petits carrés aux coins et bords
- Les lignes ne peuvent pas être redimensionnées (modifiez leurs coordonnées)
