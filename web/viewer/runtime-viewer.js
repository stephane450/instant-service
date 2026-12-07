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
 * Runtime Viewer - Visualisation simple des vues SCADA/GTB
 * Mode lecture seule, capitalise sur ShapeRenderer
 */

const RuntimeDocumentTabs = typeof module !== 'undefined' && module.exports ? require('./view-tabs.js') : window.ViewTabs;
const RuntimeTabsController = typeof module !== 'undefined' && module.exports ? require('./runtime-view-tabs.js') : window.RuntimeViewTabs;
const RuntimeExpressionsApi = typeof module !== 'undefined' && module.exports ? require('./expression-evaluator.js') : window.ExpressionEvaluator;
const RuntimeSymbolPropertiesApi = typeof module !== 'undefined' && module.exports ? require('./symbol-properties.js') : window.SymbolProperties;
const RuntimeColorBindingsApi = typeof module !== 'undefined' && module.exports ? require('./color-bindings.js') : window.ColorBindings;

class RuntimeViewer {
    constructor(canvasId, options = {}) {
        this.canvas = document.getElementById(canvasId);
        this.shapes = [];
        this.viewData = null;
        this.fitWidth = false;
        this.renderer = new ShapeRenderer();
        this.renderer.runtimeMode = true;
        this.symbolEngine = new ViewSymbolEngine();
        this.renderedShapes = new Map();
        this.historianChartWidgets = [];
        this.drilldownWidgets = [];
        this.alarmBanners = window.AlarmBanner?.createLayer(window.InstantServiceAlarmFeed);
        if (this.alarmBanners) {
            window.addEventListener('pagehide', () => this.alarmBanners.setRoots([]));
            window.addEventListener('pageshow', () => this.renderAlarmBanners());
        }
        this.defs = null;
        this.animationFrame = null;
        this.isFullscreen = false;
        
        // Options de configuration (peuvent être surchargées par la config serveur)
        this.options = {
            debugBar: options.debugBar !== undefined ? options.debugBar : true
        };
        
        // Système de bindings avec WebSocket
        this.bindingsActive = false;
        
        // WebSocket + PubSub Manager
        const wsScheme = window.location.protocol === 'https:' ? 'wss' : 'ws';
        const wsUrl = `${wsScheme}://${window.location.host}/ws`;
        this.wsClient = new WebSocketClient(wsUrl);
        this.pubSubManager = new PubSubManager(this.wsClient);
        
        // Configurer les handlers de reconnexion
        this.pubSubManager.setupReconnectionHandlers();
        
        // Évaluateur d'expressions
        this.expressionEvaluator = new ExpressionEvaluator();
        
        this.init();
    }
    
    async init() {
        // Charger la configuration du serveur d'abord
        await this.loadServerConfig();
        
        this.setupCanvas();
        this.setupControls();
        this.setupDebugBar();
        
        const defaultView = 'main.json';
        this.loadView(defaultView).catch(err => {
            console.warn('Vue "main.json" non trouvée, en attente de sélection manuelle');
        });
    }
    
    async loadServerConfig() {
        try {
            const response = await fetch('/api/config/modules');
            if (response.ok) {
                const config = await response.json();
                // Surcharger l'option debugBar avec la config serveur si disponible
                if (config.runtime_debug_bar !== undefined) {
                    this.options.debugBar = config.runtime_debug_bar;
                    console.log(`Configuration serveur: barre de debug ${this.options.debugBar ? 'activée' : 'désactivée'}`);
                }
            } else {
                console.warn('Impossible de charger la configuration serveur, utilisation des valeurs par défaut');
            }
        } catch (error) {
            console.warn('Erreur lors du chargement de la configuration serveur:', error);
        }
    }
    
    setupCanvas() {
        // Créer l'élément defs pour les gradients
        this.defs = document.createElementNS('http://www.w3.org/2000/svg', 'defs');
        this.canvas.appendChild(this.defs);
    }
    
    setupControls() {
        // Event listeners pour les contrôles dans la navbar (si visible)
        const btnFullscreen = document.getElementById('btn-fullscreen');
        const btnRefresh = document.getElementById('btn-refresh');
        const viewSelector = document.getElementById('view-selector');
        
        if (btnFullscreen) {
            btnFullscreen.addEventListener('click', () => this.toggleFullscreen());
        }
        
        if (btnRefresh) {
            btnRefresh.addEventListener('click', () => this.refresh());
        }
        
        if (viewSelector) {
            viewSelector.addEventListener('change', (e) => {
                if (e.target.value) {
                    this.loadSelectedView();
                }
            });
        }
        
        // Réajuster le canvas lors du redimensionnement de la fenêtre
        window.addEventListener('resize', () => {
            this.fitCanvasToContainer();
        });
    }
    
    setupDebugBar() {
        if (!this.options.debugBar) {
            return;
        }
        
        this.errorCount = 0;
        
        // Écouter les erreurs d'écriture via WebSocket
        this.wsClient.on('write_ack', (message) => {
            if (!message.success && message.error) {
                this.showDebugError(`Erreur écriture variable '${message.path}': ${message.error}`);
            }
        });
        
        // Écouter les erreurs générales du WebSocket
        this.wsClient.on('error', (message) => {
            this.showDebugError(`Erreur WebSocket: ${message.message || 'Erreur inconnue'}`);
        });
        
        // Gérer le bouton de fermeture
        const closeBtn = document.querySelector('.debug-btn.close');
        if (closeBtn) {
            closeBtn.onclick = () => {
                const debugBar = document.getElementById('debug-status-bar');
                const debugBadge = document.getElementById('debug-badge');
                if (debugBar) debugBar.classList.remove('visible');
                if (debugBadge && this.errorCount > 0) debugBadge.classList.add('visible');
            };
        }
        
        // Gérer le bouton de nettoyage
        const clearBtn = document.querySelector('.debug-btn.clear');
        if (clearBtn) {
            clearBtn.onclick = () => {
                this.clearDebugMessages();
            };
        }
        
        // Gérer le clic sur le badge pour réafficher la barre
        const debugBadge = document.getElementById('debug-badge');
        if (debugBadge) {
            debugBadge.onclick = () => {
                const debugBar = document.getElementById('debug-status-bar');
                if (debugBar) {
                    debugBar.classList.add('visible');
                    debugBadge.classList.remove('visible');
                }
            };
        }
    }
    
    showDebugError(message) {
        if (!this.options.debugBar) {
            return;
        }
        
        const debugBar = document.getElementById('debug-status-bar');
        const debugMessages = document.getElementById('debug-messages');
        const debugBadge = document.getElementById('debug-badge');
        const debugCount = document.getElementById('debug-count');
        
        if (!debugBar || !debugMessages) {
            console.error('Barre de debug non trouvée');
            return;
        }
        
        // Créer le message avec timestamp
        const timestamp = new Date().toLocaleTimeString();
        const messageDiv = document.createElement('div');
        messageDiv.className = 'debug-message';
        messageDiv.innerHTML = `<span class="timestamp">[${timestamp}]</span>${this.escapeHtml(message)}`;
        
        // Ajouter le message (mode append)
        debugMessages.appendChild(messageDiv);
        
        // Incrémenter le compteur d'erreurs
        this.errorCount++;
        if (debugCount) {
            debugCount.textContent = this.errorCount;
        }
        
        // Afficher la barre et cacher le badge
        debugBar.classList.add('visible');
        if (debugBadge) {
            debugBadge.classList.remove('visible');
        }
        
        // Scroll vers le bas pour voir le dernier message
        debugMessages.scrollTop = debugMessages.scrollHeight;
        
        // Limiter le nombre de messages à 50 pour éviter la surcharge
        const messages = debugMessages.querySelectorAll('.debug-message');
        if (messages.length > 50) {
            messages[0].remove();
        }
    }
    
    clearDebugMessages() {
        const debugMessages = document.getElementById('debug-messages');
        const debugBadge = document.getElementById('debug-badge');
        const debugCount = document.getElementById('debug-count');
        
        if (debugMessages) {
            debugMessages.innerHTML = '';
        }
        
        // Réinitialiser le compteur
        this.errorCount = 0;
        if (debugCount) {
            debugCount.textContent = '0';
        }
        
        // Cacher le badge
        if (debugBadge) {
            debugBadge.classList.remove('visible');
        }
    }
    
    escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }
    
    fitCanvasToContainer() {
        if (!this.originalWidth || !this.originalHeight) return;
        
        const container = document.getElementById('viewer-container');
        if (!container) return;

        container.classList.toggle('fit-width', this.fitWidth);
        
        // Calculer l'espace disponible
        const containerRect = container.getBoundingClientRect();
        const availableWidth = Math.max(1, containerRect.width - (this.fitWidth ? 0 : 40));
        const availableHeight = containerRect.height - 40;
        
        // Calculer le ratio de redimensionnement en gardant les proportions
        const widthRatio = availableWidth / this.originalWidth;
        const heightRatio = availableHeight / this.originalHeight;
        const scale = this.fitWidth ? widthRatio : Math.min(widthRatio, heightRatio, 1);
        
        // Appliquer les nouvelles dimensions
        const newWidth = this.originalWidth * scale;
        const newHeight = this.originalHeight * scale;
        
        this.canvas.setAttribute('width', newWidth);
        this.canvas.setAttribute('height', newHeight);
    }
    
    async loadAvailableViews() {
        try {
            const response = await fetch('/api/views');
            const views = await response.json();
            
            const selector = document.getElementById('view-selector');
            if (!selector) return;
            selector.innerHTML = '<option value="">Sélectionner une vue...</option>';
            
            if (Array.isArray(views) && views.length > 0) {
                views.forEach(view => {
                    const option = document.createElement('option');
                    option.value = view.filename;
                    option.textContent = `${view.title} (${view.name})`;
                    selector.appendChild(option);
                });
            }
        } catch (error) {
            console.error('Erreur lors du chargement des vues:', error);
        }
    }
    
    async loadSelectedView() {
        const selector = document.getElementById('view-selector');
        const filename = selector.value;
        
        if (!filename) {
            await modal.error('Veuillez sélectionner une vue');
            return;
        }
        
        await this.loadView(filename);
    }
    
    async loadView(filename) {
        try {
            const response = await fetch(`/api/views/${filename}`);
            const data = await response.json();
            
            if (response.ok) {
                this.currentViewFilename = filename;
                this.viewData = data;
                const symbolEngine = new ViewSymbolEngine();
                await symbolEngine.loadSymbols(RuntimeDocumentTabs.allShapes(data));
                this.symbolEngine = symbolEngine;
                this.tabsController = new RuntimeTabsController(this);
                this.tabsController.load(data);
                
                // Configure canvas
                // Stocker les dimensions originales
                this.originalWidth = data.width || 1200;
                this.originalHeight = data.height || 800;
                this.fitWidth = data.fitWidth === true;
                
                this.canvas.setAttribute('viewBox', `0 0 ${this.originalWidth} ${this.originalHeight}`);
                this.canvas.setAttribute('preserveAspectRatio', 'xMidYMid meet');
                this.canvas.style.backgroundColor = data.background || '#ffffff';
                
                // Ajuster le canvas à l'espace disponible
                this.fitCanvasToContainer();
                
                // Rendu
                this.render();
                
                // Mettre à jour le sélecteur de vue dans la navbar
                const selector = document.getElementById('view-selector');
                if (selector) {
                    selector.value = filename;
                }
                
                console.log(`Vue "${data.title}" chargée avec ${this.shapes.length} éléments`);
                
                // Réinitialiser les bindings pour la nouvelle vue
                if (this.bindingsActive) {
                    // Se désabonner des anciennes variables
                    this.pubSubManager.unsubscribeAll();
                    console.log('🔄 Changement de vue : anciennes subscriptions supprimées');
                }
                
                // Démarrer avec les nouvelles subscriptions (snapshot initial inclus)
                this.startBindings();
            } else {
                throw new Error(data.error || 'Erreur inconnue');
            }
        } catch (error) {
            console.error('Erreur lors du chargement de la vue:', error);
            await modal.error(`Erreur lors du chargement de la vue: ${error.message}`);
        }
    }
    
    render() {
        const previousWidgets = new Map(this.historianChartWidgets.map(widget => [widget.shape.id, widget]));
        const nextWidgets = [];
        const previousDrilldownWidgets = new Map(this.drilldownWidgets.map(widget => [widget.shape.id, widget]));
        const nextDrilldownWidgets = [];

        const nextRenderedShapes = new Map();
        const orderedElements = [];
        for (const shape of this.shapes) {
            const signature = JSON.stringify(shape);
            const previous = this.renderedShapes.get(shape.id);
            let element;

            if (previous && previous.shape === shape && previous.signature === signature) {
                element = previous.element;
            } else {
                element = this.renderer.createShapeElement(shape, this.defs);
            }

            if (element) {
                if (element !== previous?.element) {
                    element.setAttribute('data-shape-id', shape.id);
                    element.setAttribute('data-shape-name', shape.name);
                    this.attachInteractivity(element, shape);
                }
                nextRenderedShapes.set(shape.id, { shape, signature, element });
                orderedElements.push(element);
            }
        }

        for (const [shapeId, previous] of this.renderedShapes) {
            if (nextRenderedShapes.get(shapeId)?.element !== previous.element) previous.element.remove();
        }

        let nextElement = null;
        for (let index = orderedElements.length - 1; index >= 0; index--) {
            const element = orderedElements[index];
            if (element.parentNode !== this.canvas || element.nextSibling !== nextElement) {
                this.canvas.insertBefore(element, nextElement);
            }
            nextElement = element;
        }
        this.renderedShapes = nextRenderedShapes;

        const usedGradientIds = new Set();
        this.canvas.querySelectorAll('[fill]').forEach(element => {
            const match = element.getAttribute('fill')?.match(/^url\(#([^)]*)\)$/);
            if (match) usedGradientIds.add(match[1]);
        });
        this.defs.querySelectorAll('linearGradient, radialGradient').forEach(gradient => {
            if (!usedGradientIds.has(gradient.id)) gradient.remove();
        });

        this.canvas.querySelectorAll('[data-historian-chart-root]').forEach(root => {
            const shape = root.parentElement?.__shape;
            if (!shape) return;
            const existing = previousWidgets.get(shape.id);
            if (existing && existing.matches(shape)) {
                existing.rebind(root, shape);
                nextWidgets.push(existing);
            } else {
                existing?.destroy();
                nextWidgets.push(new HistorianChartWidget(shape, root));
            }
            previousWidgets.delete(shape.id);
        });

        this.canvas.querySelectorAll('[data-drilldown-root]').forEach(root => {
            const shape = root.parentElement?.__shape;
            if (!shape) return;
            const existing = previousDrilldownWidgets.get(shape.id);
            if (existing && existing.matches(shape)) {
                existing.rebind(root, shape);
                nextDrilldownWidgets.push(existing);
            } else {
                existing?.destroy();
                nextDrilldownWidgets.push(new DrilldownWidget(shape, root));
            }
            previousDrilldownWidgets.delete(shape.id);
        });

        previousWidgets.forEach(widget => widget.destroy());
        previousDrilldownWidgets.forEach(widget => widget.destroy());
        this.historianChartWidgets = nextWidgets;
        this.drilldownWidgets = nextDrilldownWidgets;
        this.renderAlarmBanners();
    }
    
    renderAlarmBanners() {
        this.alarmBanners?.setRoots(this.canvas.querySelectorAll('[data-alarm-banner-root]'));
    }

    /**
     * Attache événements configurés ou interactivité par défaut, y compris aux formes
     * imbriquées dans des groupes.
     */
    attachInteractivity(element, shape) {
        if (shape.events && shape.events.length > 0) {
            this.attachShapeEvents(element, shape);
        } else if (shape.type === 'button') {
            this.makeButtonInteractive(element, shape);
        } else if (shape.type === 'checkbox') {
            this.makeCheckboxInteractive(element, shape);
        }
        
        if (shape.type === 'group') {
            for (const child of element.children) {
                if (child.__shape) {
                    this.attachInteractivity(child, child.__shape);
                }
            }
        }
    }
    
    makeButtonInteractive(element, shape) {
        element.style.cursor = 'pointer';
        
        element.addEventListener('mouseenter', () => {
            element.style.filter = 'brightness(1.1)';
        });
        
        element.addEventListener('mouseleave', () => {
            element.style.filter = '';
        });
        
        element.addEventListener('click', () => {
            console.log(`Button clicked: ${shape.name}`);
            this.onButtonClick(shape);
        });
    }
    
    makeCheckboxInteractive(element, shape) {
        element.style.cursor = 'pointer';
        
        element.addEventListener('click', () => {
            // Basculer l'état coché
            shape.checked = !shape.checked;
            
            // Re-render this shape
            const oldElement = this.canvas.querySelector(`[data-shape-id="${shape.id}"]`);
            if (oldElement) {
                const newElement = this.renderer.createShapeElement(shape, this.defs);
                newElement.setAttribute('data-shape-id', shape.id);
                newElement.setAttribute('data-shape-name', shape.name);
                
                // Réattacher l'interactivité
                if (shape.events && shape.events.length > 0) {
                    this.attachShapeEvents(newElement, shape);
                } else {
                    this.makeCheckboxInteractive(newElement, shape);
                }
                
                oldElement.replaceWith(newElement);
            }
            
            // TODO: Déclencher l'action basée sur shape.binding
            this.onCheckboxChange(shape);
        });
    }
    
    // Hooks pour l'intégration avec le backend/gestionnaire d'état
    onButtonClick(shape) {
        // Surcharger cette méthode pour gérer les clics de bouton
    }
    
    onCheckboxChange(shape) {
        // Surcharger cette méthode pour gérer les changements de case à cocher
    }
    
    /**
     * Attache les événements/actions configurés sur une forme
     */
    attachShapeEvents(element, shape) {
        // Rendre l'élément cliquable s'il a des événements
        element.style.cursor = 'pointer';
        
        for (const evt of shape.events) {
            element.addEventListener(evt.event, (e) => {
                // Empêcher le menu contextuel par défaut pour right-click
                if (evt.event === 'contextmenu') {
                    e.preventDefault();
                }

                this.executeAction(evt.action);
            });
        }
    }
    
    /**
     * Exécute une action configurée
     */
    async executeAction(action) {
        if (!action || !action.type) {
            console.warn('Action invalide:', action);
            return;
        }
        
        try {
            switch (action.type) {
                case 'set_variable':
                    await this.setVariable(action.variable, action.value);
                    break;
                    
                case 'toggle_variable':
                    // Récupérer la valeur actuelle d'abord
                    const currentValue = await this.getVariable(action.variable);
                    const newValue = !currentValue;
                    await this.setVariable(action.variable, newValue);
                    break;
                    
                case 'open_view':
                    await this.loadView(action.view);
                    break;
                    
                case 'close_view':
                    // Effacer la vue actuelle
                    this.shapes = [];
                    this.render();
                    break;
                    
                case 'show_dialog':
                    await modal.alert(action.message, action.title || 'Information');
                    break;
                    
                default:
                    console.warn('Type d\'action non supporté:', action.type);
            }
        } catch (error) {
            console.error('Erreur lors de l\'exécution de l\'action:', error);
            await modal.error(`Erreur: ${error.message}`);
        }
    }
    
    /**
     * Modifie la valeur d'une variable via WebSocket
     */
    async setVariable(path, value) {
        try {
            // Envoyer la commande via WebSocket
            const sent = this.wsClient.writeVariable(path, value);
            
            if (!sent) {
                // Fallback vers l'API REST si WebSocket n'est pas connecté
                console.warn('WebSocket non connecté, utilisation de l\'API REST en fallback');
                const response = await fetch('/api/context/set_variable', {
                    method: 'POST',
                    headers: {
                        'Content-Type': 'application/json',
                    },
                    body: JSON.stringify({
                        path: path,
                        value: value
                    })
                });
                
                if (!response.ok) {
                    const errorText = await response.text();
                    throw new Error(errorText || 'Erreur lors de la modification de la variable');
                }
                
                const result = await response.json();
                console.log('Variable modifiée (via REST):', result);
            } else {
                console.log('Variable modifiée (via WebSocket):', { path, value });
            }
            
            // Note: Pas besoin de forcer updateBindings, car le changement sera
            // automatiquement broadcasté via le système pub/sub WebSocket
        } catch (error) {
            console.error('Erreur setVariable:', error);
            throw error;
        }
    }
    
    /**
     * Récupère la valeur d'une variable
     */
    async getVariable(path) {
        try {
            const response = await fetch('/api/context/variable_values');
            const values = await response.json();
            
            const variable = values.find(v => v.path === path);
            return variable ? variable.value : null;
        } catch (error) {
            console.error('Erreur getVariable:', error);
            return null;
        }
    }
    
    toggleFullscreen() {
        if (!this.isFullscreen) {
            if (document.documentElement.requestFullscreen) {
                document.documentElement.requestFullscreen();
            }
            this.isFullscreen = true;
        } else {
            if (document.exitFullscreen) {
                document.exitFullscreen();
            }
            this.isFullscreen = false;
        }
    }
    
    refresh() {
        const selector = document.getElementById('view-selector');
        const filename = this.currentViewFilename || selector?.value || 'main.json';
        this.loadView(filename);
    }
    
    /**
     * Met à jour une forme par son nom (utile pour le binding avec des données)
     * @param {string} shapeName - Le nom de la forme
     * @param {Object} updates - Les propriétés à mettre à jour
     */
    updateShape(shapeName, updates) {
        const shape = this.findShapeByName(shapeName);
        if (shape) {
            Object.assign(shape, updates);
            
            // Re-render this shape
            const element = this.canvas.querySelector(`[data-shape-name="${shapeName}"]`);
            if (element) {
                const newElement = this.renderer.createShapeElement(shape, this.defs);
                newElement.setAttribute('data-shape-id', shape.id);
                newElement.setAttribute('data-shape-name', shape.name);
                this.attachInteractivity(newElement, shape);
                
                element.replaceWith(newElement);
            }
        }
    }
    
    findShapeByName(name, shapes = this.shapes) {
        for (const shape of shapes) {
            if (shape.name === name) {
                return shape;
            }
            if (shape.type === 'group' && shape.shapes) {
                const found = this.findShapeByName(name, shape.shapes);
                if (found) return found;
            }
        }
        return null;
    }
    
    /**
     * Met à jour le texte d'une forme texte
     */
    updateText(shapeName, text) {
        this.updateShape(shapeName, { text });
    }
    
    /**
     * Met à jour la couleur d'une forme
     */
    updateColor(shapeName, color) {
        this.updateShape(shapeName, { fill: color });
    }
    
    /**
     * Met à jour l'état d'une checkbox
     */
    updateCheckbox(shapeName, checked) {
        this.updateShape(shapeName, { checked });
    }
    
    // ========== Système de bindings ==========
    
    /**
     * Démarre le système de bindings avec WebSocket
     */
    startBindings() {
        this.applyBindingsToShapes(this.shapes, this.pubSubManager.getAllValues());
        this.render();
        // Collecter toutes les variables à surveiller
        const variablePaths = this.collectVariablePaths(this.shapes);
        
        if (variablePaths.length === 0) {
            console.log('⚠️ Aucune variable à surveiller dans cette vue');
            return;
        }
        
        if (!this.bindingsActive) {
            // Première fois : connecter le WebSocket
            this.wsClient.connect();
            this.bindingsActive = true;
        }
        
        console.log(`📡 Subscription à ${variablePaths.length} variables:`, variablePaths);
        
        // S'abonner à toutes les variables via PubSub
        this.pubSubManager.subscribeMultiple(variablePaths, (value, path) => {
            // Callback appelé à chaque changement de variable
            this.onVariableChanged(path, value);
        });
        
        console.log('✅ Système de bindings démarré (WebSocket)');
    }
    
    /**
     * Arrête le système de bindings
     */
    stopBindings() {
        if (!this.bindingsActive) {
            return;
        }
        
        // Se désabonner de toutes les variables
        this.pubSubManager.unsubscribeAll();
        
        // Déconnecter le WebSocket
        this.wsClient.disconnect();
        
        this.bindingsActive = false;
        console.log('❌ Système de bindings arrêté');
    }
    
    /**
     * Callback appelé quand une variable change
     */
    onVariableChanged(path, value) {
        // Construire un valueMap temporaire avec la nouvelle valeur
        // (on réutilise le cache du PubSubManager)
        const valueMap = this.pubSubManager.getAllValues();
        
        // Ré-appliquer les bindings et re-render
        const stateChanged = this.applyBindingsToShapes(this.shapes, valueMap);
        if (stateChanged) {
            this.pubSubManager.unsubscribeAll();
            this.startBindings();
        } else {
            this.render();
        }
    }
    
    /**
     * Collecte tous les paths de variables utilisés dans les bindings
     */
    collectVariablePaths(shapes) {
        const paths = new Set();
        
        for (const shape of shapes) {
            if (shape.bindings) {
                for (const binding of Object.values(shape.bindings)) {
                    for (const rule of binding.rules || []) {
                        this.extractVariablesFromExpression(rule.expression || '').filter(path => !path.startsWith('$')).forEach(path => paths.add(path));
                    }
                    if (binding.expression) {
                        // Parser l'expression pour extraire les variables
                        const variables = this.extractVariablesFromExpression(binding.expression);
                        variables.filter(v => !v.startsWith('$')).forEach(v => paths.add(v));
                    } else if (binding.variable) {
                        // Variable simple
                        if (!binding.variable.startsWith('$')) paths.add(binding.variable);
                    }
                }
            }
            
            // Récursif pour les groupes
            if (shape.shapes && shape.shapes.length > 0) {
                const childPaths = this.collectVariablePaths(shape.shapes);
                childPaths.forEach(p => paths.add(p));
            }
        }
        
        return Array.from(paths);
    }
    
    /**
     * Extrait les noms de variables d'une expression
     */
    extractVariablesFromExpression(expression) {
        const evaluator = this.expressionEvaluator || new RuntimeExpressionsApi();
        return evaluator.extractVariables(expression);
    }
    
    /**
     * Applique les bindings à un ensemble de formes
     */
    applyBindingsToShapes(shapes, valueMap, context = {}) {
        let stateChanged = false;
        for (const shape of shapes) {
            let localContext = context;
            if (shape.instanceType === 'symbol') {
                const view = this.symbolEngine?.views?.get(shape.sourceViewName);
                const tab = view?.tabs?.find(tab => tab.id === shape.sourceTabId);
                localContext = { ...context, ...shape.expressionContext, $state: tab?.name || '' };
            }
            const localValues = new Map([...valueMap, ...Object.entries(localContext)]);
            // Appliquer les bindings de cette forme
            if (shape.bindings) {
                for (const [property, binding] of Object.entries(shape.bindings)) {
                    let value = null;
                    if (binding.type === 'stateRules') {
                        value = '';
                        for (const rule of binding.rules || []) {
                            if (RuntimeSymbolPropertiesApi.tokens(rule.expression).includes('$state')) continue;
                            if (RuntimeSymbolPropertiesApi.evaluate({ expression: rule.expression }, this.expressionEvaluator, localValues) === true) {
                                value = rule.state;
                                break;
                            }
                        }
                    }
                    
                    if (binding.expression) {
                        // C'est une expression à évaluer
                        value = RuntimeSymbolPropertiesApi.evaluate(binding, this.expressionEvaluator, localValues);
                    } else if (binding.variable) {
                        // C'est une variable simple
                        const variablePath = binding.variable;
                        if (localValues.has(variablePath)) {
                            value = localValues.get(variablePath);
                        }
                    }
                    if (binding.type === 'colorSteps') {
                        value = RuntimeColorBindingsApi.isColorProperty(property)
                            ? RuntimeColorBindingsApi.resolve(binding, value) : null;
                    }
                    
                    // Appliquer la valeur si elle a été résolue
                    if (value !== null && value !== undefined) {
                        if (binding.type === 'colorSteps' && property === 'fill') shape.fillType = 'solid';
                        if (property === 'tabId' && shape.instanceType === 'symbol') {
                            if (typeof value === 'boolean') {
                                value = (value ? binding.stateWhenTrue : binding.stateWhenFalse) || '';
                            }
                            stateChanged = this.symbolEngine.setInstanceState(shape, value) || stateChanged;
                            const view = this.symbolEngine?.views?.get(shape.sourceViewName);
                            localContext.$state = view?.tabs?.find(tab => tab.id === shape.sourceTabId)?.name || localContext.$state;
                        } else {
                            this.applyBindingToProperty(shape, property, value);
                        }
                    }
                }
            }
            
            // Si c'est un groupe, appliquer récursivement
            if (shape.type === 'group' && shape.shapes) {
                stateChanged = this.applyBindingsToShapes(shape.shapes, valueMap, localContext) || stateChanged;
            }
        }
        return stateChanged;
    }
    
    /**
     * Applique une valeur bindée à une propriété de forme
     */
    applyBindingToProperty(shape, property, value) {
        switch (property) {
            case 'x':
            case 'y':
            case 'width':
            case 'height':
            case 'rx':
            case 'ry':
            case 'x1':
            case 'y1':
            case 'x2':
            case 'y2':
            case 'r':
            case 'startAngle':
            case 'endAngle':
            case 'rotationRpm':
            case 'fontSize':
                // Propriétés numériques
                shape[property] = Number(value);
                break;
            
            case 'fill':
            case 'stroke':
            case 'text':
                // Propriétés string
                shape[property] = String(value);
                break;
            
            case 'opacity':
            case 'fillOpacity':
            case 'strokeOpacity':
                // Opacités (entre 0 et 1)
                shape[property] = Math.max(0, Math.min(1, Number(value)));
                break;
            
            case 'visibility':
                // Visibilité : 0/false/'hidden' = hidden, sinon visible
                if (value === 0 || value === false || value === null || value === 'hidden') {
                    shape.visibility = 'hidden';
                } else if (value === 1 || value === true || value === 'visible') {
                    shape.visibility = 'visible';
                } else {
                    // Pour les nombres, 0 = hidden, > 0 = visible
                    shape.visibility = (Number(value) > 0) ? 'visible' : 'hidden';
                }
                break;
            
            case 'checked':
                // Pour les checkboxes
                shape.checked = Boolean(value);
                break;
            
            default:
                // Propriété inconnue, appliquer tel quel
                shape[property] = value;
                break;
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = RuntimeViewer;
