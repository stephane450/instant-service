/*
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

/**
 * Composant Runtime - Visualisation des vues avec arborescence
 */

class RuntimeComponent {
    constructor() {
        this.api = new InstantServiceAPI();
        this.viewsTree = document.getElementById('views-tree');
        this.viewerContainer = document.getElementById('viewer-container');
        this.canvas = document.getElementById('runtime-canvas');
        this.emptyState = document.getElementById('empty-state');
        this.viewInfo = document.getElementById('current-view-name');
        
        this.currentView = null;
        this.views = [];
        this.runtimeViewer = null;

        this.init();
    }

    async init() {
        // Charger la liste des vues
        await this.loadViews();
        
        // Configurer les événements
        this.setupEventListeners();
        
        // Initialiser le viewer runtime
        this.initRuntimeViewer();
    }

    setupEventListeners() {
        // Bouton rafraîchir
        document.getElementById('btn-refresh').addEventListener('click', () => {
            this.loadViews();
        });
    }

    /**
     * Charge la liste des vues disponibles depuis le serveur
     */
    async loadViews() {
        this.viewsTree.innerHTML = '<div class="loading">Chargement des vues</div>';

        try {
            // Récupérer la liste des vues depuis l'API
            const response = await fetch('/api/views');
            
            if (!response.ok) {
                throw new Error('Impossible de charger les vues');
            }

            const data = await response.json();
            // L'API retourne directement un tableau
            this.views = Array.isArray(data) ? data : [];
            
            this.renderViewsTree();
        } catch (error) {
            console.error('Erreur lors du chargement des vues:', error);
            this.viewsTree.innerHTML = '<div class="error-message">Erreur: ' + error.message + '</div>';
        }
    }

    /**
     * Affiche l'arborescence des vues
     */
    renderViewsTree() {
        this.viewsTree.innerHTML = '';

        if (this.views.length === 0) {
            this.viewsTree.innerHTML = '<div class="loading">Aucune vue disponible</div>';
            return;
        }

        this.views.forEach(view => {
            const item = this.createTreeItem(view);
            this.viewsTree.appendChild(item);
        });
    }

    /**
     * Crée un élément de l'arborescence
     */
    createTreeItem(view) {
        const item = document.createElement('div');
        item.className = 'tree-item';
        item.dataset.filename = view.filename;

        // Icône de vue
        const icon = document.createElement('div');
        icon.className = 'tree-item-icon';
        icon.innerHTML = `
            <svg viewBox="0 0 16 16" fill="currentColor">
                <path d="M1.5 2A1.5 1.5 0 0 0 0 3.5v9A1.5 1.5 0 0 0 1.5 14h13a1.5 1.5 0 0 0 1.5-1.5v-9A1.5 1.5 0 0 0 14.5 2h-13zM1 3.5A.5.5 0 0 1 1.5 3h13a.5.5 0 0 1 .5.5V5H1V3.5zM1 6h14v6.5a.5.5 0 0 1-.5.5h-13a.5.5 0 0 1-.5-.5V6z"/>
            </svg>
        `;

        // Label
        const label = document.createElement('div');
        label.className = 'tree-item-label';
        label.textContent = view.title || view.name;

        item.appendChild(icon);
        item.appendChild(label);

        // Événements
        item.addEventListener('click', () => {
            this.selectView(view.filename);
        });

        item.addEventListener('dblclick', () => {
            this.loadView(view.filename);
        });

        return item;
    }

    /**
     * Sélectionne une vue dans l'arborescence
     */
    selectView(filename) {
        // Retirer la sélection précédente
        const previousSelected = this.viewsTree.querySelector('.tree-item.selected');
        if (previousSelected) {
            previousSelected.classList.remove('selected');
        }

        // Ajouter la nouvelle sélection
        const item = this.viewsTree.querySelector(`[data-filename="${filename}"]`);
        if (item) {
            item.classList.add('selected');
        }
    }

    /**
     * Charge et affiche une vue
     */
    async loadView(filename) {
        try {
            // Sélectionner la vue
            this.selectView(filename);

            // Masquer l'état vide
            this.emptyState.style.display = 'none';
            this.canvas.style.display = 'block';

            // Trouver le titre de la vue
            const view = this.views.find(v => v.filename === filename);
            this.viewInfo.textContent = view ? (view.title || view.name) : filename;

            // Utiliser le RuntimeViewer pour charger la vue (il gère le fetch)
            if (this.runtimeViewer) {
                await this.runtimeViewer.loadView(filename);
                this.currentView = this.runtimeViewer.viewData;
            }
        } catch (error) {
            console.error('Erreur lors du chargement de la vue:', error);
            alert('Erreur lors du chargement de la vue: ' + error.message);
            
            // Réafficher l'état vide en cas d'erreur
            this.emptyState.style.display = 'block';
            this.canvas.style.display = 'none';
            this.viewInfo.textContent = '';
        }
    }

    /**
     * Initialise le viewer runtime
     */
    initRuntimeViewer() {
        try {
            this.runtimeViewer = new RuntimeViewer('runtime-canvas');
            
            // Masquer les contrôles du RuntimeViewer car on a notre propre interface
            const runtimeControls = document.getElementById('runtime-controls');
            if (runtimeControls) {
                runtimeControls.style.display = 'none';
            }
        } catch (error) {
            console.error('Erreur lors de l\'initialisation du RuntimeViewer:', error);
        }
    }
}

// Initialiser le composant au chargement de la page
document.addEventListener('DOMContentLoaded', () => {
    new RuntimeComponent();
});
