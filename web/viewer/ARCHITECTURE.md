# Architecture Modulaire - Designer & Runtime Viewer

## Vue d'ensemble

Cette architecture permet de partager le code de rendu entre le mode édition (designer) et le mode visualisation (runtime), garantissant que toute évolution du rendu profite automatiquement aux deux modes.

## Composants

### 1. **shape-renderer.js** (Module Partagé)
**Classe : `ShapeRenderer`**

Moteur de rendu SVG centralisé utilisé par designer.js ET runtime-viewer.js.

```javascript
class ShapeRenderer {
    createShapeElement(shape, defs)
    renderGrid(canvas, gridSize, width, height)
    getFillValue(shape, defs)
    createRectangle(shape, fillValue)
    createEllipse(shape, fillValue)
    createLine(shape)
    createPolygon(shape, fillValue)
    createText(shape)
    createImage(shape)
    createArc(shape)
    createButton(shape)
    createCheckbox(shape)
    createArcPath(shape)
}
```

### 2. **designer.js** (Mode Édition)
**Classe : `GraphicDesigner`**

Utilise ShapeRenderer pour le rendu, ajoute les fonctionnalités d'édition.

```javascript
class GraphicDesigner {
    constructor(canvasId) {
        this.renderer = new ShapeRenderer();
        this.defs = document.createElementNS(SVG_NS, 'defs');
        // ...
    }
    
    render() {
        // Utilise this.renderer.createShapeElement()
        for (const shape of this.shapes) {
            const element = this.renderer.createShapeElement(shape, this.defs);
            this.canvas.appendChild(element);
        }
    }
}
```

### 3. **runtime-viewer.js** (Mode Visualisation)
**Classe : `RuntimeViewer`**

Utilise ShapeRenderer pour le rendu, ajoute l'interactivité runtime.

```javascript
class RuntimeViewer {
    constructor(canvasId) {
        this.renderer = new ShapeRenderer();
        this.defs = document.createElementNS(SVG_NS, 'defs');
        // ...
    }
    
    render() {
        // Utilise this.renderer.createShapeElement()
        for (const shape of this.shapes) {
            const element = this.renderer.createShapeElement(shape, this.defs);
            this.canvas.appendChild(element);
        }
    }
    
    // API pour mise à jour dynamique
    updateShape(shapeName, updates)
    updateText(shapeName, text)
    updateColor(shapeName, color)
    updateCheckbox(shapeName, checked)
}
```

## Flux de Rendu

```
┌──────────────────────────────────────────────────────────┐
│                    SHAPE DATA (JSON)                      │
│   { type: 'rectangle', x: 100, y: 100, ... }            │
└─────────────────────┬────────────────────────────────────┘
                      │
                      ▼
┌──────────────────────────────────────────────────────────┐
│              ShapeRenderer (Partagé)                      │
│                                                           │
│  createShapeElement(shape, defs) {                       │
│      switch(shape.type) {                                │
│          case 'rectangle': return createRectangle()       │
│          case 'ellipse': return createEllipse()          │
│          // ...                                           │
│      }                                                    │
│  }                                                        │
└──────────────┬──────────────────────┬────────────────────┘
               │                      │
     ┌─────────▼─────────┐  ┌────────▼────────┐
     │  GraphicDesigner  │  │  RuntimeViewer   │
     │   (designer.js)   │  │(runtime-viewer.js)│
     │                   │  │                  │
     │  + Edition tools  │  │  + Interactivity │
     │  + Properties     │  │  + Data binding  │
     │  + History        │  │  + Updates       │
     └───────────────────┘  └──────────────────┘
```

## Avantages

### 1. Réutilisation du Code
- Un seul endroit pour le code de rendu
- Pas de duplication
- Maintenance simplifiée

### 2. Propagation Automatique
Ajout d'un nouveau type de forme :
```javascript
// Dans shape-renderer.js
createGauge(shape) {
    const element = document.createElementNS(SVG_NS, 'g');
    // ... logique de rendu ...
    return element;
}
```
→ Disponible automatiquement dans designer ET runtime !

### 3. Cohérence Visuelle
Le rendu est identique en mode édition et en mode visualisation.

### 4. Testabilité
ShapeRenderer peut être testé indépendamment.

## Utilisation

### Dans le Designer
```javascript
const designer = new GraphicDesigner('canvas');
// Le designer utilise automatiquement ShapeRenderer
```

### Dans le Runtime Viewer
```javascript
const viewer = new RuntimeViewer('canvas');

// Charger une vue
await viewer.loadView('ma_vue.json');

// Mettre à jour dynamiquement
viewer.updateText('temperature', '25.4°C');
viewer.updateColor('status_led', '#27ae60');
viewer.updateCheckbox('pump_enabled', true);

// Hooks personnalisés
viewer.onButtonClick = function(shape) {
    console.log('Button clicked:', shape.name);
    // Votre logique métier
};

viewer.onCheckboxChange = function(shape) {
    console.log('Checkbox changed:', shape.name, shape.checked);
    // Votre logique métier
};
```

## Évolutions Futures

Grâce à cette architecture, on peut facilement ajouter :

### Nouveaux Types de Formes
- Gauge (jauge)
- Slider (curseur)
- Graph (graphique)
- LED indicator
- Pipe (tuyauterie)

### Nouvelles Fonctionnalités
- Animations SVG
- Transformations (rotation, scale)
- Effets visuels (ombres, flou)
- Masques et clips
- Filtres SVG

### Intégration Données Temps Réel
```javascript
// WebSocket pour mises à jour live
viewer.connectWebSocket('ws://localhost:3000/ws');

viewer.onDataUpdate = function(data) {
    viewer.updateText('temp_sensor', data.temperature + '°C');
    viewer.updateColor('alarm_led', data.alarm ? '#e74c3c' : '#27ae60');
};
```

## Structure des Fichiers

```
web/viewer/
├── modal.js              # Système de fenêtres modales (partagé)
├── shape-renderer.js     # Moteur de rendu (partagé)
├── view-tabs.js          # Modèle partagé des états graphiques
├── view-tabs-bar.js      # Barre d'états partagée
├── runtime-view-tabs.js  # Sélection d'état et abonnements runtime
├── designer.html         # Page designer
├── designer/             # Scripts propres au designer
│   ├── designer.js       # Coordinateur (édition)
│   ├── designer-geometry.js # Géométrie pure
│   ├── designer-styles.js # Contrôles et calculs de styles
│   ├── designer-library.js # Client réseau et catalogue
│   ├── designer-library-panel.js # Interface de bibliothèque
│   ├── designer-properties.js # Panneaux et écouteurs de propriétés
│   ├── designer-view-tabs.js # Edition et historique des états
│   └── variable-autocomplete.js # Autocomplétion (édition)
├── runtime.html          # Page runtime viewer
└── runtime-viewer.js     # Logique runtime (visualisation)
```

## Inclusion des Scripts

### designer.html
```html
<script src="modal.js"></script>
<script src="shape-renderer.js"></script>
<script src="view-tabs.js"></script>
<script src="view-tabs-bar.js"></script>
<script src="symbol-engine.js"></script>
<script src="designer/variable-autocomplete.js"></script>
<script src="designer/designer-geometry.js"></script>
<script src="designer/designer-styles.js"></script>
<script src="designer/designer-library.js"></script>
<script src="designer/designer-library-panel.js"></script>
<script src="designer/designer-properties.js"></script>
<script src="designer/designer-view-tabs.js"></script>
<script src="designer/designer.js"></script>
```

### runtime.html
```html
<script src="modal.js"></script>
<script src="shape-renderer.js"></script>
<script src="view-tabs.js"></script>
<script src="symbol-engine.js"></script>
<script src="runtime-view-tabs.js"></script>
<script src="runtime-viewer.js"></script>
```

La barre d'etats est chargee uniquement par le designer. Le runtime affiche
l'etat par defaut a l'ouverture, sans navigation manuelle entre etats.

## Types de Formes Actuellement Supportés

| Type | Description | Propriétés Principales |
|------|-------------|------------------------|
| rectangle | Rectangle | x, y, width, height, fill, stroke |
| ellipse | Ellipse/Cercle | cx, cy, rx, ry, fill, stroke |
| line | Ligne | x1, y1, x2, y2, stroke |
| polygon | Polygone | points[], fill, stroke |
| text | Texte | x, y, text, fontSize, fontFamily |
| image | Image | x, y, width, height, imageData |
| arc | Arc de cercle | cx, cy, r, startAngle, endAngle |
| button | Bouton | x, y, width, height, text |
| checkbox | Case à cocher | x, y, width, height, label, checked |
| group | Groupe | shapes[] |

## Gradients

Les formes supportent des remplissages en dégradé :

```javascript
{
    "fillType": "linear-gradient",
    "fill": "#3498db",  // Couleur par défaut
    "gradientColor1": "#3498db",
    "gradientColor2": "#e74c3c",
    "gradientAngle": 45
}
```

Le gradient est géré automatiquement par ShapeRenderer via l'élément `<defs>`.
