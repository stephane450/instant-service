# Système de Visualisation SCADA/GTB

Système complet de création et visualisation d'interfaces graphiques pour supervision de systèmes industriels et GTB (Gestion Technique du Bâtiment).

## Architecture

```
web/viewer/
├── editor.html          # Éditeur WYSIWYG
├── runtime.html         # Visualiseur temps réel
├── editor.js           # Logique éditeur
├── runtime.js          # Moteur de rendu
├── bindings.js         # Système de liaisons données
├── api-client.js       # Client API REST
├── symbols/            # Bibliothèque symboles
│   ├── gauge.json
│   ├── pump.json
│   ├── valve.json
│   ├── temperature.json
│   ├── text.json
│   └── rectangle.json
└── views/              # Vues sauvegardées
    └── heating_demo.json
```

## Phase 1 : Runtime Viewer (✅ Complète)

### Fonctionnalités
- ✅ Affichage de vues SVG définies en JSON
- ✅ Bindings unidirectionnels (lecture seule)
- ✅ 6 symboles de base (gauge, pump, valve, temperature, text, rectangle)
- ✅ Mise à jour automatique par polling (configurable)
- ✅ Communication avec API REST InstantService

### Utilisation

1. **Démarrer le serveur InstantService**
   ```bash
   cargo run --server-only
   ```

2. **Ouvrir le runtime dans votre navigateur**
   ```
   http://localhost:3000/viewer/runtime.html
   ```

3. **Charger une vue**
   - Cliquer sur "Charger Vue"
   - Sélectionner un fichier JSON (ex: views/heating_demo.json)
   - Les symboles s'affichent et se mettent à jour automatiquement

### Format de vue JSON

```json
{
  "id": "ma_vue",
  "name": "Ma Vue",
  "width": 1200,
  "height": 800,
  "symbols": [
    {
      "id": "gauge1",
      "type": "gauge",
      "x": 100,
      "y": 100,
      "bindings": {
        "value": "MainScheduler.temperature",
        "min": 0,
        "max": 40,
        "label": "Température",
        "unit": "°C"
      }
    }
  ]
}
```

## Phase 2 : Éditeur WYSIWYG (✅ Complète)

### Fonctionnalités
- ✅ Interface drag & drop
- ✅ Palette de symboles organisée par catégories
- ✅ Panneau de propriétés avec autocomplétion
- ✅ Configuration des bindings vers instances globales
- ✅ Sauvegarde/chargement de vues
- ✅ Aperçu en temps réel

### Utilisation

1. **Ouvrir l'éditeur dans votre navigateur**
   ```
   http://localhost:3000/viewer/editor.html
   ```

2. **Créer une vue**
   - Glisser-déposer des symboles depuis la palette
   - Cliquer sur un symbole pour éditer ses propriétés
   - Configurer les bindings (autocomplétion disponible)
   - Sauvegarder la vue (bouton "Sauvegarder")

3. **Tester en temps réel**
   - Cliquer sur "Aperçu"
   - La vue s'ouvre dans le runtime viewer
   - Les bindings sont actifs et se mettent à jour

## Système de Bindings

### Types de bindings

1. **Valeurs statiques**
   ```json
   "label": "Ma Pompe"
   "fontSize": 16
   ```

2. **Valeurs du contexte**
   ```json
   "value": "MainScheduler.temperature"
   "state": "HeatingScheduler.pump_state"
   ```

3. **Actions (onClick)**
   ```json
   "onClick": "HeatingScheduler.toggle()"
   "onClick": "MainScheduler.set_temperature(22)"
   ```

### Chemins disponibles

Les chemins sont générés automatiquement depuis les instances globales :
- `NomScheduler.champ`
- `NomScheduler.sous_objet.champ`
- `NomGlobal.propriete`

L'autocomplétion dans l'éditeur suggère tous les chemins disponibles.

## Symboles Disponibles

### Indicateurs
- **Gauge** : Jauge circulaire avec valeur/min/max
- **Temperature** : Thermomètre visuel

### Équipements
- **Pump** : Pompe avec état on/off
- **Valve** : Vanne avec position (%)

### Basiques
- **Text** : Texte configurable
- **Rectangle** : Rectangle de décoration

## Personnalisation

### Créer un nouveau symbole

1. Créer `symbols/mon_symbole.json`:
```json
{
  "id": "mon_symbole",
  "name": "Mon Symbole",
  "category": "custom",
  "width": 100,
  "height": 100,
  "bindings": [
    {
      "name": "value",
      "type": "number",
      "default": 0,
      "description": "Valeur principale"
    }
  ],
  "svg": "<g class='mon-symbole'><!-- SVG ici --></g>"
}
```

2. Ajouter dans `runtime.js` et `editor.js`:
```javascript
const symbolFiles = [
  'gauge', 'pump', 'valve', 'text', 'rectangle', 'temperature',
  'mon_symbole'  // Ajouter ici
];
```

3. Ajouter la logique de mise à jour dans `runtime.js`:
```javascript
updateSymbol(symbolId, symbolType, values) {
  // ...
  case 'mon_symbole':
    this.updateMonSymbole(element, values);
    break;
}

updateMonSymbole(element, values) {
  // Logique de mise à jour
}
```

## Configuration

### Intervalle de rafraîchissement

Par défaut : 1 seconde

Modifier dans le runtime viewer :
- Sélecteur dans la toolbar
- Ou programmatiquement : `viewer.setRefreshRate(500)`

### URL du serveur

Par défaut : `http://localhost:3000`

Modifier dans les HTML :
```javascript
const api = new InstantServiceAPI('http://votre-serveur:port');
```

## API REST Utilisée

- `GET /context/snapshot` - Récupère l'état complet du contexte
- `GET /context/metadata` - Récupère les métadonnées (templates, builtins)
- `POST /schedulers/{name}/{method}` - Appelle une méthode sur un scheduler

## Prochaines Améliorations (Phase 3)

- [ ] WebSocket pour mise à jour temps réel (sans polling)
- [ ] Symboles composites (vues dans vues)
- [ ] Bindings bidirectionnels (contrôles)
- [ ] Animations et transitions
- [ ] Système d'alarmes et événements
- [ ] Historisation et graphiques
- [ ] Thèmes et styles personnalisables
- [ ] Export PDF/PNG
- [ ] Mode plein écran
- [ ] Multi-vues avec navigation

## Dépannage

### La vue ne s'affiche pas
- Vérifier que le serveur InstantService est démarré
- Vérifier l'URL dans la console navigateur
- Vérifier le format JSON de la vue

### Les bindings ne se mettent pas à jour
- Vérifier que les chemins existent dans le contexte
- Inspecter le snapshot dans la console : `api.getSnapshot()`
- Vérifier que le polling est actif

### Erreur CORS
- Le serveur doit autoriser les requêtes cross-origin
- Configuration CORS déjà active dans InstantService

## Exemples

Voir `views/heating_demo.json` pour un exemple complet d'utilisation.
