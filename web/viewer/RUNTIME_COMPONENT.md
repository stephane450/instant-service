# Composant Runtime

## Description

Le composant **Runtime** permet de visualiser les vues InstantService en temps réel avec une interface intuitive comprenant :

- **Panneau latéral gauche** : Arborescence de toutes les vues disponibles
- **Zone centrale** : Visualisation de la vue sélectionnée
- **Barre d'informations** : Affichage du nom de la vue active

## Fonctionnalités

### Navigation dans les vues

- **Simple clic** : Sélectionne une vue dans l'arborescence
- **Double-clic** : Charge et affiche la vue dans la zone centrale
- **Bouton rafraîchir** : Recharge la liste des vues depuis le serveur

### Visualisation

- Affichage des vues en temps réel avec le `RuntimeViewer`
- Mise à jour automatique des données depuis l'API
- Support du canvas HTML5 pour le rendu graphique

## Architecture

### Fichiers

- `runtime-component.html` : Structure HTML du composant
- `runtime-component.css` : Styles visuels
- `runtime-component.js` : Logique du composant

### Classes JavaScript

#### `RuntimeComponent`

Classe principale qui gère :
- Le chargement de la liste des vues
- L'arborescence interactive
- L'affichage des vues sélectionnées
- L'intégration avec le `RuntimeViewer`

### API Endpoints utilisés

- `GET /api/views/list` : Récupère la liste des vues disponibles
- `GET /api/views/{filename}` : Charge les données d'une vue spécifique
- `GET /api/context/snapshot` : Récupère l'état actuel du contexte

## Utilisation

1. Accédez au composant depuis la page d'accueil : **Runtime**
2. La liste des vues disponibles s'affiche dans le panneau de gauche
3. Double-cliquez sur une vue pour la visualiser
4. La vue s'affiche dans la zone centrale avec rendu en temps réel

## Intégration

Le composant s'intègre avec les autres modules :

- **Designer** : Les vues créées dans le Designer sont accessibles dans le Runtime
- **API Client** : Utilise `InstantServiceAPI` pour la communication avec le serveur
- **Runtime Viewer** : Utilise `RuntimeViewer` pour le rendu des vues

## Style

Le composant utilise le thème sombre VS Code avec :
- Panneau latéral : `#252526`
- Zone principale : `#1e1e1e`
- Couleur d'accent : `#094771`
- Texte : `#cccccc`

## Développement futur

Fonctionnalités possibles :
- Filtrage et recherche dans la liste des vues
- Organisation hiérarchique des vues (dossiers)
- Favoris et vues récemment consultées
- Mode plein écran pour la visualisation
- Export de captures d'écran
