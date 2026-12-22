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
 * Designer Graphique pour créer des vues SCADA/GTB
 * Support des formes de base : rectangle, ellipse, ligne, polygone, texte
 * avec redimensionnement et sérialisation JSON
 */

// SVG_NS est défini dans shape-renderer.js

const DesignerGeometryApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-geometry.js') : window.DesignerGeometry;
const DesignerStylesApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-styles.js') : window.DesignerStyles;
const DesignerLibraryApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-library.js') : window.DesignerLibrary;
const DesignerCatalogSearchApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-catalog-search.js') : window.DesignerCatalogSearch;
const DesignerRubberBandApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-rubber-band.js') : window.DesignerRubberBand;
const DesignerLibraryPanelApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-library-panel.js') : window.DesignerLibraryPanel;
const DesignerPropertiesApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-properties.js') : window.DesignerPropertiesPanel;
const DesignerViewTabsApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-view-tabs.js') : window.DesignerViewTabs;
const DesignerViewTabsModel = typeof module !== 'undefined' && module.exports
    ? require('../view-tabs.js') : window.ViewTabs;
const DesignerFaceplatesApi = typeof module !== 'undefined' && module.exports
    ? require('../faceplates.js') : window.Faceplates;
const DesignerFaceplateEditorApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-faceplate-editor.js') : window.DesignerFaceplateEditor;

class GraphicDesigner {
    constructor(canvasId) {
        this.canvas = document.getElementById(canvasId);
        this.currentTool = 'select';
        this.pendingSymbol = null;
        this.symbolPlacementPressed = false;
        this.symbolPlacementGeneration = 0;
        this.shapes = [];
        this.selectedShape = null;
        this.shapeCounter = 0;
        
        // Moteur de rendu partagé
        this.renderer = new ShapeRenderer();
        this.symbolEngine = new ViewSymbolEngine();
        this.defs = null;
        
        // État du dessin
        this.isDrawing = false;
        this.startPoint = null;
        this.tempShape = null;
        this.polygonPoints = [];
        this.polygonVertexIndex = null;
        this.polygonVertexDrag = null;
        this.currentMousePoint = null;
        
        // État du redimensionnement
        this.isResizing = false;
        this.resizeHandle = null;
        this.resizeStartPoint = null;
        this.originalBounds = null;
        this.isRotating = false;
        
        // État du déplacement
        this.isMoving = false;
        this.moveStartPoint = null;
        this.originalPosition = null;
        
        // Historique
        this.history = [];
        this.historyIndex = -1;
        this.maxHistory = 50;
        
        // Propriétés de la vue
        this.viewName = 'ma_vue';
        this.viewTitle = 'Ma Vue';
        this.viewToolset = '';
        this.viewLibrary = 'project';
        this.viewThumbnail = null;
        this.activeFaceplate = null;
        this.faceplateEditor = null;
        this.viewWidth = 1200;
        this.viewHeight = 800;
        this.referencePoint = { x: 0, y: 0 };
        this.referenceDrag = null;
        this.fitWidth = false;
        this.viewBackground = '#ffffff';
        this.loadedViewFilename = null; // Suivre le fichier actuellement chargé
        this.savedViewSnapshot = null;
        this.isReplacingView = false;
        
        // Propriétés de la grille
        this.showGrid = true;
        this.gridSize = 20;
        this.snapToGrid = true;
        
        // Sélection multiple
        this.selectedShapes = [];
        this.isSelecting = false;
        this.selectionStart = null;
        this.selectionRect = null;
        
        // Presse-papiers
        this.clipboard = [];
        
        // Guides magnétiques (alignement magnétique)
        this.snapGuidesEnabled = true;
        this.snapTolerance = 5;
        this.activeGuides = [];
        
        // Compteurs de noms de formes
        this.shapeNameCounters = {
            rectangle: 0,
            ellipse: 0,
            line: 0,
            polygon: 0,
            text: 0,
            group: 0,
            image: 0,
            arc: 0,
            button: 0,
            checkbox: 0,
            historianChart: 0,
            alarmBanner: 0,
            drilldown: 0,
            symbol: 0
        };
        
        // Variables bindables depuis le contexte (pour l'autocomplétion)
        this.bindableVariables = [];
        
        // Liste des vues disponibles (pour l'action open_view)
        this.availableViews = [];
        this.availableToolsets = [];
        this.availableSharedToolsets = [];
        
        // Instances d'autocomplétion actives
        this.activeAutocompletes = [];
        
        this.init();
        // Entry point used by the template editor's associated faceplate links.
        const faceplateId = new URLSearchParams(window.location.search).get('faceplate');
        if (faceplateId) this.openFaceplateDefinition(faceplateId).catch(error => modal.error(error.message));
    }
    
    init() {
        this.setupCanvas();
        this.setupToolPalette();
        this.setupToolbar();
        this.setupPropertiesTabs();
        this.setupPanelSplitters();
        this.setupExplorerHeightSplitter();
        this.setupKeyboardShortcuts();
        this.getTabsController().renderBar();
        this.render();
        this.updatePropertiesPanel();
        this.updateExplorer();
        this.saveState();
        this.savedViewSnapshot = this.getViewSnapshot();
        this.loadBindableVariables();
        this.updateViewsList();
        window.addEventListener('instantservice:languagechange', () => this.updatePropertiesPanel());
        window.addEventListener('beforeunload', event => {
            if (this.hasUnsavedChanges()) {
                event.preventDefault();
                event.returnValue = '';
            }
        });
    }
    
    setupPanelSplitters() {
        const content = document.getElementById('main-content');
        const tools = document.getElementById('tool-palette');
        const panels = [
            { id: 'explorer', initial: 250, minimum: 200, direction: 1 },
            { id: 'properties', initial: 300, minimum: 240, direction: -1 }
        ].map(config => ({
            ...config,
            panel: document.getElementById(`${config.id}-panel`),
            splitter: document.getElementById(`${config.id}-splitter`),
            key: `designer.${config.id}Width`
        }));
        if (!content || !tools || panels.some(config => !config.panel || !config.splitter)) return;

        const budget = () => {
            const width = content.getBoundingClientRect().width;
            return Math.max(0, width - tools.getBoundingClientRect().width - 12 - Math.min(240, width * 0.25));
        };
        const apply = (config, requested) => {
            const available = budget();
            const other = panels.find(candidate => candidate !== config);
            const minimum = Math.min(config.minimum, available * config.minimum / 440);
            const maximum = Math.max(minimum, available - other.panel.getBoundingClientRect().width);
            const width = Math.max(minimum, Math.min(requested, maximum));
            config.panel.style.width = `${width}px`;
            config.splitter.setAttribute('aria-valuemin', Math.round(minimum));
            config.splitter.setAttribute('aria-valuemax', Math.round(maximum));
            config.splitter.setAttribute('aria-valuenow', Math.round(width));
            return width;
        };
        const persist = config => {
            try {
                localStorage.setItem(config.key, String(config.panel.getBoundingClientRect().width));
            } catch {}
        };
        const fit = () => {
            const available = budget();
            const [left, right] = panels;
            const leftMinimum = Math.min(left.minimum, available * left.minimum / 440);
            const rightMinimum = Math.min(right.minimum, available * right.minimum / 440);
            const leftWidth = Math.max(leftMinimum, Math.min(left.panel.getBoundingClientRect().width, available - rightMinimum));
            const rightWidth = Math.max(rightMinimum, Math.min(right.panel.getBoundingClientRect().width, available - leftWidth));
            left.panel.style.width = `${leftWidth}px`;
            right.panel.style.width = `${rightWidth}px`;
            panels.forEach(config => apply(config, config.panel.getBoundingClientRect().width));
        };

        panels.forEach(config => {
            try {
                const saved = Number(localStorage.getItem(config.key));
                if (Number.isFinite(saved) && saved > 0) config.panel.style.width = `${saved}px`;
            } catch {}
            let drag = null;
            config.splitter.addEventListener('pointerdown', event => {
                if (event.button !== 0) return;
                event.preventDefault();
                drag = { pointerId: event.pointerId, x: event.clientX, width: config.panel.getBoundingClientRect().width };
                config.splitter.setPointerCapture(event.pointerId);
                config.splitter.classList.add('dragging');
                document.body.classList.add('panel-resizing');
            });
            config.splitter.addEventListener('pointermove', event => {
                if (!drag || event.pointerId !== drag.pointerId) return;
                apply(config, drag.width + config.direction * (event.clientX - drag.x));
            });
            const finish = event => {
                if (!drag || event.pointerId !== drag.pointerId) return;
                drag = null;
                config.splitter.classList.remove('dragging');
                document.body.classList.remove('panel-resizing');
                if (config.splitter.hasPointerCapture(event.pointerId)) config.splitter.releasePointerCapture(event.pointerId);
                persist(config);
            };
            ['pointerup', 'pointercancel', 'lostpointercapture'].forEach(type => config.splitter.addEventListener(type, finish));
            config.splitter.addEventListener('dblclick', () => {
                apply(config, config.initial);
                persist(config);
            });
            config.splitter.addEventListener('keydown', event => {
                const step = event.shiftKey ? 50 : 10;
                const width = config.panel.getBoundingClientRect().width;
                let requested;
                if (event.key === 'ArrowLeft') requested = width - step * config.direction;
                else if (event.key === 'ArrowRight') requested = width + step * config.direction;
                else if (event.key === 'Home') requested = 0;
                else if (event.key === 'End') requested = budget();
                else return;
                event.preventDefault();
                apply(config, requested);
                persist(config);
            });
        });
        fit();
        window.addEventListener('resize', fit);
    }

    setupExplorerHeightSplitter() {
        const panel = document.getElementById('explorer-panel');
        const shapes = document.getElementById('explorer-shapes');
        const graphics = document.getElementById('explorer-graphics');
        const splitter = document.getElementById('explorer-height-splitter');
        if (!panel || !shapes || !graphics || !splitter) return;
        const key = 'designer.explorerShapesRatio';
        let ratio = 0.5;
        try {
            const saved = localStorage.getItem(key);
            const value = Number(saved);
            if (saved !== null && Number.isFinite(value) && value > 0 && value < 1) ratio = value;
        } catch {}
        const available = () => {
            const style = getComputedStyle(panel);
            return Math.max(0, panel.clientHeight
                - (parseFloat(style.paddingTop) || 0) - (parseFloat(style.paddingBottom) || 0)
                - 2 * (parseFloat(style.rowGap) || 0) - splitter.getBoundingClientRect().height);
        };
        const limits = height => {
            const minimum = height > 0 ? Math.min(96, height / 2) / height : 0.5;
            return { minimum, maximum: 1 - minimum };
        };
        const apply = () => {
            const height = available();
            const { minimum, maximum } = limits(height);
            const actual = Math.max(minimum, Math.min(ratio, maximum));
            const shapesHeight = Math.round(height * actual);
            shapes.style.flex = `0 0 ${shapesHeight}px`;
            graphics.style.flex = `0 0 ${height - shapesHeight}px`;
            const percent = Math.round(actual * 100);
            splitter.setAttribute('aria-valuemin', Math.round(minimum * 100));
            splitter.setAttribute('aria-valuemax', Math.round(maximum * 100));
            splitter.setAttribute('aria-valuenow', percent);
            splitter.setAttribute('aria-valuetext', `Formes ${percent} %, Graphiques ${100 - percent} %`);
        };
        const setRatio = requested => {
            const { minimum, maximum } = limits(available());
            ratio = Math.max(minimum, Math.min(requested, maximum));
            apply();
        };
        const persist = () => {
            try { localStorage.setItem(key, String(ratio)); } catch {}
        };
        let drag = null;
        splitter.addEventListener('pointerdown', event => {
            if (event.button !== 0) return;
            event.preventDefault();
            const height = available();
            drag = { pointerId: event.pointerId, y: event.clientY, ratio: height > 0 ? shapes.getBoundingClientRect().height / height : 0.5 };
            splitter.setPointerCapture(event.pointerId);
            splitter.classList.add('dragging');
            document.body.classList.add('explorer-height-resizing');
        });
        splitter.addEventListener('pointermove', event => {
            if (!drag || event.pointerId !== drag.pointerId) return;
            const height = available();
            if (height > 0) setRatio(drag.ratio + (event.clientY - drag.y) / height);
        });
        const finish = event => {
            if (!drag || event.pointerId !== drag.pointerId) return;
            drag = null;
            splitter.classList.remove('dragging');
            document.body.classList.remove('explorer-height-resizing');
            if (splitter.hasPointerCapture(event.pointerId)) splitter.releasePointerCapture(event.pointerId);
            persist();
        };
        ['pointerup', 'pointercancel', 'lostpointercapture'].forEach(type => splitter.addEventListener(type, finish));
        splitter.addEventListener('dblclick', () => { setRatio(0.5); persist(); });
        splitter.addEventListener('keydown', event => {
            const step = event.shiftKey ? 0.1 : 0.02;
            let requested;
            if (event.key === 'ArrowUp') requested = ratio - step;
            else if (event.key === 'ArrowDown') requested = ratio + step;
            else if (event.key === 'Home') requested = 0;
            else if (event.key === 'End') requested = 1;
            else return;
            event.preventDefault();
            setRatio(requested);
            persist();
        });
        apply();
        window.addEventListener('resize', apply);
    }

    setupCanvas() {
        this.canvas.setAttribute('width', this.viewWidth);
        this.canvas.setAttribute('height', this.viewHeight);
        this.canvas.setAttribute('viewBox', `0 0 ${this.viewWidth} ${this.viewHeight}`);
        
        // Créer l'élément defs pour les gradients
        this.defs = document.createElementNS(SVG_NS, 'defs');
        this.canvas.appendChild(this.defs);
        
        // Événements de la souris
        this.canvas.addEventListener('mousedown', (e) => this.onMouseDown(e));
        this.canvas.addEventListener('mousemove', (e) => this.onMouseMove(e));
        this.canvas.addEventListener('mouseup', (e) => this.onMouseUp(e));
        // Le relâchement peut avoir lieu sur une palette qui intercepte l'événement.
        // Conserver la dernière position valide du canevas, sans appliquer celle de la palette.
        document.addEventListener('mouseup', event => {
            if (event.button === 0 && !this.canvas.contains(event.target)) this.finishShapeTransform();
        }, true);
        window.addEventListener('blur', () => this.finishShapeTransform());
        this.canvas.addEventListener('dblclick', (e) => this.onDoubleClick(e));
        this.canvas.addEventListener('contextmenu', (e) => this.onContextMenu(e));
        this.canvas.addEventListener('dragover', event => {
            if (!event.dataTransfer) return;
            event.preventDefault();
            event.dataTransfer.dropEffect = 'copy';
            this.canvas.classList.add('symbol-drop-target');
        });
        this.canvas.addEventListener('dragleave', event => {
            if (!this.canvas.contains(event.relatedTarget)) this.canvas.classList.remove('symbol-drop-target');
        });
        this.canvas.addEventListener('drop', event => this.dropViewOnCanvas(event));
        this.canvas.addEventListener('mouseleave', () => {
            const preview = this.canvas.querySelector('.symbol-placement-preview');
            if (preview) preview.style.visibility = 'hidden';
        });
        
        // Mettre à jour la position du curseur
        this.canvas.addEventListener('mousemove', (e) => {
            const rect = this.canvas.getBoundingClientRect();
            const x = Math.round((e.clientX - rect.left) * (this.viewWidth / rect.width));
            const y = Math.round((e.clientY - rect.top) * (this.viewHeight / rect.height));
            document.getElementById('cursor-pos').textContent = `X: ${x}, Y: ${y}`;
        });
        
        // Mettre à jour le curseur du canvas
        this.updateCanvasCursor();
    }
    
    setupToolPalette() {
        const toolButtons = document.querySelectorAll('.tool-btn');
        toolButtons.forEach(btn => {
            btn.addEventListener('click', () => {
                const tool = btn.getAttribute('data-tool');
                if (tool === 'symbol') this.beginSymbolPlacement();
                else if (tool === 'faceplate') this.beginFaceplatePlacement();
                // Pas de tracé à la souris : l'outil ouvre directement le choix du fichier.
                else if (tool === 'dxfPlan') DesignerDxfImport.open(this);
                else this.selectTool(tool);
            });
        });
    }
    
    setupToolbar() {
        document.getElementById('btn-new').addEventListener('click', () => this.newView());
        document.getElementById('btn-create-faceplate')?.addEventListener('click', () => this.createFaceplateFromView());
        document.getElementById('btn-import').addEventListener('click', () => this.importView());
        document.getElementById('btn-export').addEventListener('click', () => this.exportView());
        document.getElementById('btn-open').addEventListener('click', () => this.openView());
        document.getElementById('btn-save').addEventListener('click', () => this.saveView());
        document.getElementById('btn-insert-faceplate').addEventListener('click', () => this.beginFaceplatePlacement());
        document.getElementById('btn-exit-faceplate').addEventListener('click', () => this.newView());
        document.getElementById('btn-undo').addEventListener('click', () => this.undo());
        document.getElementById('btn-redo').addEventListener('click', () => this.redo());
        document.getElementById('btn-group').addEventListener('click', () => this.groupShapes());
        document.getElementById('btn-ungroup').addEventListener('click', () => this.ungroupShapes());
        document.getElementById('btn-bring-to-front').addEventListener('click', () => this.bringToFront());
        document.getElementById('btn-bring-forward').addEventListener('click', () => this.bringForward());
        document.getElementById('btn-send-backward').addEventListener('click', () => this.sendBackward());
        document.getElementById('btn-send-to-back').addEventListener('click', () => this.sendToBack());
        document.getElementById('btn-align-left').addEventListener('click', () => this.alignLeft());
        document.getElementById('btn-align-center').addEventListener('click', () => this.alignCenter());
        document.getElementById('btn-align-right').addEventListener('click', () => this.alignRight());
        document.getElementById('btn-align-top').addEventListener('click', () => this.alignTop());
        document.getElementById('btn-align-middle').addEventListener('click', () => this.alignMiddle());
        document.getElementById('btn-align-bottom').addEventListener('click', () => this.alignBottom());
        document.getElementById('btn-grid').addEventListener('click', () => this.toggleGrid());
        document.getElementById('btn-snap-grid').addEventListener('click', () => this.toggleSnapToGrid());
        document.getElementById('btn-snap-guides').addEventListener('click', () => this.toggleSnapGuides());
        document.getElementById('btn-anchor').addEventListener('click', () => this.selectTool('referencePoint'));
        const animationPreview = document.getElementById('btn-animation-preview');
        animationPreview?.addEventListener('click', () => {
            const active = !this.renderer.previewAnimations;
            this.renderer.previewAnimations = active;
            animationPreview.classList.toggle('active', active);
            animationPreview.setAttribute('aria-pressed', String(active));
            this.render();
        });
    }
    
    setupPropertiesTabs() {
        const tabs = document.querySelectorAll('.properties-tab');
        tabs.forEach(tab => {
            tab.addEventListener('click', () => {
                // Retirer la classe active de tous les onglets et contenus
                document.querySelectorAll('.properties-tab').forEach(t => t.classList.remove('active'));
                document.querySelectorAll('.properties-tab-content').forEach(c => c.classList.remove('active'));
                
                // Ajouter la classe active à l'onglet cliqué
                tab.classList.add('active');
                
                // Afficher le contenu correspondant
                const tabName = tab.dataset.tab;
                document.getElementById(`properties-tab-${tabName}`).classList.add('active');
            });
        });
    }
    
    setupKeyboardShortcuts() {
        document.addEventListener('keydown', (e) => {
            if (e.target.closest?.('#editor-assistant, .designer-assistant-review')) return;
            // Ignorer les raccourcis lors de la saisie dans les champs de saisie
            const isTyping = e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA' || e.target.isContentEditable;
            
            // Raccourcis presse-papiers avec Ctrl+Touche (priorité sur les raccourcis d'outils)
            if ((e.ctrlKey || e.metaKey) && !isTyping) {
                switch(e.key.toLowerCase()) {
                    case 'c':
                        if (!e.shiftKey) {
                            this.copyShapes();
                            e.preventDefault();
                            return;
                        }
                        break;
                    case 'x':
                        this.cutShapes();
                        e.preventDefault();
                        return;
                    case 'v':
                        if (!e.shiftKey) {
                            this.pasteShapes();
                            e.preventDefault();
                            return;
                        }
                        break;
                    case 'z':
                        if (!e.shiftKey) {
                            this.undo();
                        } else {
                            this.redo();
                        }
                        e.preventDefault();
                        return;
                    case 'y':
                        this.redo();
                        e.preventDefault();
                        return;
                }
            }
            
            // Raccourcis d'outils avec Ctrl+Shift+Touche (pour éviter les conflits avec le presse-papiers)
            if ((e.ctrlKey || e.metaKey) && e.shiftKey && !isTyping) {
                switch(e.key.toLowerCase()) {
                    case 'v': this.selectTool('select'); e.preventDefault(); break;
                    case 'r': this.selectTool('rectangle'); e.preventDefault(); break;
                    case 'e': this.selectTool('ellipse'); e.preventDefault(); break;
                    case 'l': this.selectTool('line'); e.preventDefault(); break;
                    case 'p': this.selectTool('polygon'); e.preventDefault(); break;
                    case 't': this.selectTool('text'); e.preventDefault(); break;
                    case 'i': this.selectTool('image'); e.preventDefault(); break;
                    case 'a': this.selectTool('arc'); e.preventDefault(); break;
                    case 'b': this.selectTool('button'); e.preventDefault(); break;
                    case 'c': this.selectTool('checkbox'); e.preventDefault(); break;
                }
            }
            
            // Raccourcis sans Ctrl (uniquement lorsqu'on ne tape pas)
            if (!isTyping && !e.ctrlKey && !e.metaKey) {
                switch(e.key.toLowerCase()) {
                    case 'delete':
                    case 'backspace':
                        if (this.selectedShape?.type === 'polygon' && Number.isInteger(this.polygonVertexIndex)) {
                            if (this.deletePolygonPoint(this.selectedShape, this.polygonVertexIndex)) this.polygonVertexIndex = null;
                            e.preventDefault();
                        } else if (this.selectedShape) {
                            this.deleteShape();
                            e.preventDefault();
                        }
                        break;
                    case 'escape':
                        if (this.polygonVertexDrag) {
                            this.finishPolygonVertexDrag(false);
                        } else if (this.currentTool === 'polygon' && this.polygonPoints.length > 0) {
                            this.cancelPolygon();
                        } else {
                            this.selectShape(null);
                            this.selectTool('select');
                        }
                        e.preventDefault();
                        break;
                    case 'arrowup':
                    case 'arrowdown':
                    case 'arrowleft':
                    case 'arrowright':
                        if (this.selectedShapes.length > 0) {
                            this.moveSelectedShapesWithKey(e.key.toLowerCase());
                            e.preventDefault();
                        }
                        break;
                }
            }
        });
    }
    
    // ========== Chargement des variables bindables ==========
    
    async loadBindableVariables() {
        try {
            const response = await fetch('/api/context/bindable_variables');
            if (response.ok) {
                this.bindableVariables = await response.json();
                console.log(`Chargé ${this.bindableVariables.length} variables bindables`);
            } else {
                console.warn('Impossible de charger les variables bindables');
                this.bindableVariables = [];
            }
        } catch (error) {
            console.error('Erreur lors du chargement des variables bindables:', error);
            this.bindableVariables = [];
        }
    }

    async loadHistorianMeterOptions() {
        const datalist = document.getElementById('historian-meter-options');
        if (!datalist) return;

        if (!this.historianMetersPromise) {
            this.historianMetersPromise = fetch('/api/energy/meters', { credentials: 'include' })
                .then(response => response.ok ? response.json() : [])
                .catch(() => []);
        }

        const meters = await this.historianMetersPromise;
        const currentList = document.getElementById('historian-meter-options');
        if (!currentList) return;
        currentList.replaceChildren(...meters.map(meter => {
            const option = document.createElement('option');
            option.value = meter.id;
            option.label = meter.name;
            return option;
        }));
    }

    async loadPublishedCollectionOptions() {
        const input = document.getElementById('prop-sourcePath');
        const list = document.getElementById('drilldown-source-options');
        if (!input || !list) return;

        if (!this.publishedCollectionPathsPromise) {
            this.publishedCollectionPathsPromise = fetch('/api/context/published_collections', { credentials: 'include' })
                .then(response => response.ok ? response.json() : [])
                .catch(() => []);
        }

        const paths = await this.publishedCollectionPathsPromise;
        if (!input.isConnected || !list.isConnected) return;

        const renderOptions = () => {
            const query = input.value.trim().toLocaleLowerCase('fr-FR');
            const matches = paths.filter(path => path.toLocaleLowerCase('fr-FR').includes(query));
            list.replaceChildren(...matches.map(path => {
                const option = document.createElement('button');
                option.type = 'button';
                option.className = 'drilldown-source-option';
                option.setAttribute('role', 'option');
                option.textContent = path;
                option.addEventListener('mousedown', event => event.preventDefault());
                option.addEventListener('click', () => {
                    input.value = path;
                    input.dispatchEvent(new Event('input', { bubbles: true }));
                    input.dispatchEvent(new Event('change', { bubbles: true }));
                    list.hidden = true;
                    input.focus();
                });
                return option;
            }));
            list.hidden = matches.length === 0;
            input.setAttribute('aria-expanded', String(matches.length > 0));
        };

        input.addEventListener('focus', renderOptions);
        input.addEventListener('input', renderOptions);
        input.addEventListener('keydown', event => {
            if (event.key === 'Escape') {
                list.hidden = true;
                input.setAttribute('aria-expanded', 'false');
            } else if (event.key === 'ArrowDown' && !list.hidden) {
                event.preventDefault();
                list.querySelector('button')?.focus();
            }
        });
        list.addEventListener('keydown', event => {
            const options = [...list.querySelectorAll('button')];
            const currentIndex = options.indexOf(document.activeElement);
            if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                event.preventDefault();
                const step = event.key === 'ArrowDown' ? 1 : -1;
                options[Math.max(0, Math.min(options.length - 1, currentIndex + step))]?.focus();
            } else if (event.key === 'Escape') {
                list.hidden = true;
                input.setAttribute('aria-expanded', 'false');
                input.focus();
            }
        });
        input.addEventListener('blur', () => {
            list.hidden = true;
            input.setAttribute('aria-expanded', 'false');
        });
    }
    
    // ========== Noms de formes ==========
    
    generateShapeName(type) {
        this.shapeNameCounters[type]++;
        const typeName = {
            rectangle: 'rectangle',
            ellipse: 'ellipse',
            line: 'line',
            polygon: 'polygon',
            text: 'text',
            group: 'group',
            image: 'image',
            arc: 'arc',
            button: 'button',
            checkbox: 'checkbox',
            historianChart: 'courbe',
            alarmBanner: 'alarmes',
            drilldown: 'drilldown',
            symbol: 'symbol'
        }[type] || type;
        
        // Générer des noms d'identifiants JavaScript valides (pas d'espaces, pas de caractères spéciaux)
        return `${typeName}_${this.shapeNameCounters[type]}`;
    }
    
    isShapeNameUnique(name, excludeId = null) {
        return !this.getAllShapesFlat().some(shape => 
            shape.name === name && shape.id !== excludeId
        );
    }
    
    getAllShapesFlat(shapes = this.shapes) {
        let result = [];
        for (const shape of shapes) {
            result.push(shape);
            if (shape.type === 'group' && shape.shapes) {
                result = result.concat(this.getAllShapesFlat(shape.shapes));
            }
        }
        return result;
    }
    
    validateAndSetShapeName(shape, newName) {
        if (!newName || newName.trim() === '') {
            return { success: false, error: 'Le nom ne peut pas être vide' };
        }
        
        newName = newName.trim();
        
        // Valider le format du nom (comme une variable JavaScript)
        const validationResult = this.validateIdentifierName(newName);
        if (!validationResult.success) {
            return validationResult;
        }
        
        if (!this.isShapeNameUnique(newName, shape.id)) {
            return { success: false, error: 'Ce nom est déjà utilisé par une autre forme' };
        }
        
        shape.name = newName;
        return { success: true };
    }
    
    validateIdentifierName(name) {
        // Vérifier que le nom suit les règles des identifiants JavaScript
        // - Doit commencer par une lettre, $ ou _
        // - Peut contenir des lettres, chiffres, $ et _
        // - Pas d'espaces ni de caractères spéciaux
        
        const identifierRegex = /^[a-zA-Z_$][a-zA-Z0-9_$]*$/;
        
        if (!identifierRegex.test(name)) {
            return { 
                success: false, 
                error: 'Le nom doit être un identifiant valide (lettres, chiffres, _ et $, sans espace ni caractères spéciaux, ne doit pas commencer par un chiffre)' 
            };
        }
        
        // Vérifier que ce n'est pas un mot réservé JavaScript
        const reservedWords = [
            'break', 'case', 'catch', 'class', 'const', 'continue', 'debugger', 'default',
            'delete', 'do', 'else', 'export', 'extends', 'finally', 'for', 'function',
            'if', 'import', 'in', 'instanceof', 'new', 'return', 'super', 'switch',
            'this', 'throw', 'try', 'typeof', 'var', 'void', 'while', 'with', 'yield',
            'let', 'static', 'enum', 'await', 'implements', 'interface', 'package',
            'private', 'protected', 'public', 'abstract', 'boolean', 'byte', 'char',
            'double', 'final', 'float', 'goto', 'int', 'long', 'native', 'short',
            'synchronized', 'throws', 'transient', 'volatile'
        ];
        
        if (reservedWords.includes(name.toLowerCase())) {
            return { 
                success: false, 
                error: `Le nom "${name}" est un mot réservé JavaScript` 
            };
        }
        
        return { success: true };
    }
    
    rebuildNameCounters() {
        // Réinitialiser les compteurs
        for (const type in this.shapeNameCounters) {
            this.shapeNameCounters[type] = 0;
        }
        
        // Trouver le compteur maximum pour chaque type
        const allShapes = this.getAllShapesFlat();
        for (const shape of allShapes) {
            if (!shape.name) continue;
            
            // Essayer d'extraire le numéro du nom comme "rectangle_1", "ellipse_2", etc. (nouveau format)
            // ou "Rectangle 1", "Ellipse 2", etc. (ancien format pour rétrocompatibilité)
            const typeNames = {
                // Nouveau format avec underscores
                'rectangle_': 'rectangle',
                'ellipse_': 'ellipse',
                'line_': 'line',
                'polygon_': 'polygon',
                'text_': 'text',
                'group_': 'group',
                'image_': 'image',
                'arc_': 'arc',
                'button_': 'button',
                'checkbox_': 'checkbox',
                'courbe_': 'historianChart',
                'alarmes_': 'alarmBanner',
                'drilldown_': 'drilldown',
                'symbol_': 'symbol',
                // Ancien format avec espaces (rétrocompatibilité)
                'Rectangle ': 'rectangle',
                'Ellipse ': 'ellipse',
                'Ligne ': 'line',
                'Polygone ': 'polygon',
                'Texte ': 'text',
                'Groupe ': 'group'
            };
            
            for (const [prefix, type] of Object.entries(typeNames)) {
                if (shape.name.startsWith(prefix)) {
                    const numPart = shape.name.substring(prefix.length);
                    const num = parseInt(numPart);
                    if (!isNaN(num)) {
                        this.shapeNameCounters[type] = Math.max(this.shapeNameCounters[type], num);
                    }
                    break;
                }
            }
        }
    }
    
    selectTool(tool) {
        this.closeContextMenus();
        if (this.isSelecting) this.endRubberBand(false);
        const previousTool = this.currentTool;
        if (tool !== 'symbol') {
            this.pendingSymbol = null;
            this.symbolPlacementPressed = false;
            this.symbolPreviewVisible = false;
            this.symbolPlacementGeneration = (this.symbolPlacementGeneration || 0) + 1;
        }
        if (tool === 'referencePoint' && previousTool === 'referencePoint') tool = 'select';
        if (this.referenceDrag) this.finishReferenceDrag(false);
        if (this.polygonVertexDrag) this.finishPolygonVertexDrag(false);
        this.currentTool = tool;
        
        // Mettre à jour l'interface
        document.querySelectorAll('.tool-btn').forEach(btn => {
            btn.classList.toggle('active', btn.getAttribute('data-tool') === tool);
        });
        const anchorButton = document.getElementById('btn-anchor');
        if (anchorButton) {
            anchorButton.classList.toggle('active', tool === 'referencePoint');
            anchorButton.setAttribute('aria-pressed', String(tool === 'referencePoint'));
        }
        
        // Annuler le polygone lors du changement d'outil
        if (tool !== 'polygon' && this.polygonPoints.length > 0) {
            this.cancelPolygon();
        }

        if (tool === 'referencePoint') {
            this.selectedShape = null;
            this.selectedShapes = [];
            this.updateGroupButtons();
            this.updatePropertiesPanel();
        }
        if (tool === 'referencePoint' || previousTool === 'referencePoint' || previousTool === 'symbol') this.render();
        
        this.updateCanvasCursor();
        this.updateStatus(`Outil: ${this.getToolName(tool)}`);
    }
    
    updateCanvasCursor() {
        this.canvas.classList.toggle('select-mode', this.currentTool === 'select');
    }
    
    getToolName(tool) {
        const names = {
            select: 'Sélection',
            rectangle: 'Rectangle',
            ellipse: 'Ellipse',
            line: 'Ligne',
            polygon: 'Polygone',
            text: 'Texte',
            image: 'Image',
            arc: 'Arc de cercle',
            button: 'Bouton',
            checkbox: 'Case à cocher',
            symbol: 'Symbole',
            referencePoint: 'Ancre',
            historianChart: 'Courbe Historian',
            alarmBanner: 'Bandeau d’alarmes'
        };
        return names[tool] || tool;
    }
    
    updateStatus(text) {
        document.getElementById('status-text').textContent = text;
    }
    
    // ========== Événements de la souris ==========
    
    onMouseDown(e) {
        this.closeContextMenus();
        if (e.button !== 0) return; // Seulement le bouton gauche
        
        const point = this.getMousePoint(e);

        if (this.currentTool === 'symbol') {
            if (this.pendingSymbol) {
                this.updateSymbolPlacement(point);
                this.symbolPlacementPressed = true;
            }
            return;
        }

        if (this.currentTool === 'referencePoint') {
            if (e.target?.closest?.('[data-reference-point]')) {
                e.preventDefault();
                this.startReferenceDrag(point);
                return;
            }
            const snapped = this.snapPointToGrid(point.x, point.y);
            this.selectedShape = null;
            this.selectedShapes = [];
            if (!this.setReferencePoint(snapped.x, snapped.y)) {
                this.render();
                this.updatePropertiesPanel();
            }
            return;
        }
        
        // Vérifier si on clique sur une poignée de redimensionnement
        if (this.currentTool === 'select' && this.selectedShape) {
            const vertex = e.target?.closest?.('[data-polygon-vertex]');
            const edge = e.target?.closest?.('[data-polygon-edge]');
            if (vertex || edge) {
                e.preventDefault();
                e.stopPropagation();
                if (vertex) this.startPolygonVertexDrag(Number(vertex.getAttribute('data-polygon-vertex')), point);
                else this.insertPolygonPoint(this.selectedShape, Number(edge.getAttribute('data-polygon-edge')));
                return;
            }
            const handle = this.getResizeHandle(e.target);
            if (handle) {
                e.preventDefault();
                e.stopPropagation();
                this.startResize(handle, point);
                return;
            }
        }
        
        // Vérifier si on clique sur une forme
        const shape = this.getShapeFromElement(e.target);
        
        if (this.currentTool === 'select') {
            if (shape) {
                if (this.isShapeLocked(shape)) return;
                // Sélection avec Ctrl pour multi-sélection
                if (e.ctrlKey || e.metaKey) {
                    this.toggleShapeSelection(shape);
                } else if (!(this.selectedShapes.length > 1 && this.selectedShapes.some(selected => selected.id === shape.id))) {
                    // Un drag commencé sur un membre déjà sélectionné doit déplacer tout le
                    // groupe, quel que soit le membre utilisé comme point de départ.
                    this.selectShape(shape);
                } else {
                    this.selectedShape = shape;
                }
                this.startMove(point);
            } else {
                // Démarrer rubber band selection
                if (!e.ctrlKey && !e.metaKey) {
                    this.selectShape(null);
                }
                this.startRubberBand(point);
            }
        } else if (this.currentTool === 'polygon') {
            // Ne pas ajouter de point sur double-clic (detail === 2 signifie second clic du double-clic)
            if (e.detail === 1) {
                this.addPolygonPoint(point);
            }
        } else {
            // Commencer à dessiner une nouvelle forme
            this.startDrawing(point);
        }
    }
    
    onMouseMove(e) {
        // Si le relâchement a eu lieu hors de la fenêtre, le premier survol suffit
        // à terminer le geste. Il ne doit jamais fournir une nouvelle position.
        if ((this.isMoving || this.isResizing || this.isRotating)
            && ((e.buttons !== undefined && !(e.buttons & 1)) || this.isShapeLocked(this.selectedShape))) {
            this.finishShapeTransform();
            return;
        }
        const point = this.getMousePoint(e);
        if (this.polygonVertexDrag) {
            if (e.currentTarget === this.canvas) return;
            if (e.buttons === 0) this.finishPolygonVertexDrag();
            else this.updatePolygonVertexDrag(point);
            return;
        }
        if (this.pendingSymbol && this.currentTool === 'symbol') {
            if (e.buttons === 0) this.symbolPlacementPressed = false;
            this.updateSymbolPlacement(point);
            return;
        }

        if (this.referenceDrag) {
            if (e.currentTarget === this.canvas) return;
            if (e.buttons === 0) this.finishReferenceDrag();
            else this.updateReferenceDrag(point);
            return;
        }
        
        // Suivre la position de la souris pour l'aperçu du polygone
        if (this.currentTool === 'polygon' && this.polygonPoints.length > 0) {
            this.currentMousePoint = this.snapPointToGrid(point.x, point.y);
            this.renderTempShape();
        }
        
        // Mettre à jour le rectangle de sélection
        if (this.isSelecting) {
            if (this.rubberBandGesture) return;
            this.updateRubberBand(point);
        } else if (this.isRotating) {
            this.updateRotation(point, e.shiftKey);
        } else if (this.isResizing) {
            this.updateResize(point, e.shiftKey);
        } else if (this.isMoving) {
            this.updateMove(point);
        } else if (this.isDrawing) {
            this.updateDrawing(point, e.shiftKey);
        }
    }
    
    onMouseUp(e) {
        const point = this.getMousePoint(e);
        if (this.polygonVertexDrag) {
            this.updatePolygonVertexDrag(point);
            this.finishPolygonVertexDrag();
            return;
        }
        if (this.pendingSymbol && this.currentTool === 'symbol' && this.symbolPlacementPressed) {
            this.symbolPlacementPressed = false;
            this.placePendingSymbol(point);
            return;
        }

        if (this.referenceDrag) {
            this.updateReferenceDrag(point);
            this.finishReferenceDrag();
            return;
        }
        
        if (this.isSelecting) {
            this.updateRubberBand(point);
            this.endRubberBand();
        } else if (this.isRotating) {
            this.endRotation();
        } else if (this.isResizing) {
            this.endResize();
        } else if (this.isMoving) {
            this.endMove();
        } else if (this.isDrawing) {
            if (this.currentTool === 'line') this.updateDrawing(point, e.shiftKey);
            this.endDrawing(point);
        }
    }
    
    onDoubleClick(e) {
        if (this.currentTool === 'polygon' && this.polygonPoints.length >= 3) {
            this.finishPolygon();
        }
    }
    
    getMousePoint(e) {
        const rect = this.canvas.getBoundingClientRect();
        return {
            x: (e.clientX - rect.left) * (this.viewWidth / rect.width),
            y: (e.clientY - rect.top) * (this.viewHeight / rect.height)
        };
    }
    
    // ========== Dessin ==========
    
    startDrawing(point) {
        this.isDrawing = true;
        this.startPoint = this.snapPointToGrid(point.x, point.y);
        
        const id = `shape_${this.shapeCounter++}`;
        
        switch(this.currentTool) {
            case 'rectangle':
                this.tempShape = {
                    id,
                    type: 'rectangle',
                    name: this.generateShapeName('rectangle'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 0,
                    height: 0,
                    fill: '#3498db',
                    fillOpacity: 1,
                    fillType: 'solid',
                    gradientColor1: '#3498db',
                    gradientColor2: '#e74c3c',
                    gradientAngle: 0,
                    stroke: '#2c3e50',
                    strokeWidth: 2,
                    strokeDasharray: 'none',
                    strokeLinecap: 'butt',
                    strokeLinejoin: 'miter',
                    opacity: 1
                };
                break;
                
            case 'ellipse':
                this.tempShape = {
                    id,
                    type: 'ellipse',
                    name: this.generateShapeName('ellipse'),
                    cx: this.startPoint.x,
                    cy: this.startPoint.y,
                    rx: 0,
                    ry: 0,
                    fill: '#2ecc71',
                    fillOpacity: 1,
                    fillType: 'solid',
                    gradientColor1: '#2ecc71',
                    gradientColor2: '#e74c3c',
                    gradientAngle: 0,
                    stroke: '#27ae60',
                    strokeWidth: 2,
                    strokeDasharray: 'none',
                    strokeLinecap: 'butt',
                    strokeLinejoin: 'miter',
                    opacity: 1
                };
                break;
                
            case 'line':
                this.tempShape = {
                    id,
                    type: 'line',
                    name: this.generateShapeName('line'),
                    x1: this.startPoint.x,
                    y1: this.startPoint.y,
                    x2: this.startPoint.x,
                    y2: this.startPoint.y,
                    stroke: '#e74c3c',
                    strokeWidth: 2,
                    strokeDasharray: 'none',
                    strokeLinecap: 'round',
                    opacity: 1
                };
                break;
                
            case 'text':
                // Créer directement un texte de taille 10 sans dialogue
                this.tempShape = {
                    id,
                    type: 'text',
                    name: this.generateShapeName('text'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    text: 'Texte',
                    fontSize: 10,
                    fontFamily: 'Arial',
                    fontWeight: 'normal',
                    fontStyle: 'normal',
                    textAnchor: 'start',
                    fill: '#2c3e50',
                    opacity: 1
                };
                this.shapes.push(this.tempShape);
                this.saveState();
                this.render();
                this.selectShape(this.tempShape);
                // Retour automatique en mode sélection
                this.selectTool('select');
                this.isDrawing = false;
                this.tempShape = null;
                break;
                
            case 'image':
                // Ouvrir un dialogue de sélection d'image
                this.openImageDialog((imageData) => {
                    if (imageData) {
                        this.tempShape = {
                            id,
                            type: 'image',
                            name: this.generateShapeName('image'),
                            x: this.startPoint.x,
                            y: this.startPoint.y,
                            width: 100,
                            height: 100,
                            imageData: imageData,  // Base64 encoded
                            opacity: 1,
                            preserveAspectRatio: 'xMidYMid meet'
                        };
                        this.shapes.push(this.tempShape);
                        this.saveState();
                        this.render();
                        this.selectShape(this.tempShape);
                    }
                    // Retour automatique en mode sélection
                    this.selectTool('select');
                });
                this.isDrawing = false;
                this.tempShape = null;
                break;
                
            case 'arc':
                this.tempShape = {
                    id,
                    type: 'arc',
                    name: this.generateShapeName('arc'),
                    cx: this.startPoint.x,
                    cy: this.startPoint.y,
                    r: 0,
                    startAngle: 0,
                    endAngle: 90,
                    fill: 'none',
                    fillOpacity: 1,
                    stroke: '#f39c12',
                    strokeWidth: 2,
                    strokeDasharray: 'none',
                    strokeLinecap: 'butt',
                    opacity: 1
                };
                break;
                
            case 'button':
                this.tempShape = {
                    id,
                    type: 'button',
                    name: this.generateShapeName('button'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 0,
                    height: 0,
                    text: 'Bouton',
                    fontSize: 14,
                    fontFamily: 'Arial',
                    fontWeight: 'normal',
                    fill: '#3498db',
                    fillOpacity: 1,
                    textColor: '#ffffff',
                    stroke: '#2980b9',
                    strokeWidth: 2,
                    cornerRadius: 4,
                    opacity: 1
                };
                break;
                
            case 'checkbox':
                this.tempShape = {
                    id,
                    type: 'checkbox',
                    name: this.generateShapeName('checkbox'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 20,
                    height: 20,
                    checked: true,
                    label: 'Case à cocher',
                    fontSize: 14,
                    fontFamily: 'Arial',
                    fontWeight: 'normal',
                    fill: '#ffffff',
                    stroke: '#2c3e50',
                    strokeWidth: 2,
                    checkColor: '#27ae60',
                    textColor: '#2c3e50',
                    labelOffset: 8,
                    opacity: 1
                };
                this.shapes.push(this.tempShape);
                this.saveState();
                this.render();
                this.selectShape(this.tempShape);
                // Retour automatique en mode sélection
                this.selectTool('select');
                this.isDrawing = false;
                this.tempShape = null;
                break;

            case 'alarmBanner':
                this.tempShape = {
                    id,
                    type: 'rectangle',
                    componentType: 'alarmBanner',
                    name: this.generateShapeName('alarmBanner'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 0,
                    height: 0,
                    opacity: 1,
                    ...window.AlarmBanner.defaults
                };
                break;

            case 'historianChart':
                this.tempShape = {
                    id,
                    type: 'rectangle',
                    componentType: 'historianChart',
                    name: this.generateShapeName('historianChart'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 0,
                    height: 0,
                    sourceType: 'path',
                    sourcePath: '',
                    meterId: '',
                    unit: '',
                    rangeMs: 3600000,
                    showPicker: true,
                    fill: '#181c24',
                    stroke: '#667eea',
                    strokeWidth: 1,
                    opacity: 1
                };
                break;

            case 'drilldown':
                this.tempShape = {
                    id,
                    type: 'rectangle',
                    componentType: 'drilldown',
                    name: this.generateShapeName('drilldown'),
                    x: this.startPoint.x,
                    y: this.startPoint.y,
                    width: 0,
                    height: 0,
                    mode: 'flat',
                    expandAll: false,
                    sourcePath: '',
                    refreshIntervalMs: 5000,
                    idField: 'id',
                    parentField: 'parent_id',
                    labelField: 'label',
                    resultField: '',
                    resultNumberFormat: 'auto',
                    resultUnit: '',
                    parentFontFamily: 'Segoe UI',
                    childFontFamily: 'Segoe UI',
                    parentFontSize: 14,
                    childFontSize: 14,
                    parentFontWeight: 'normal',
                    childFontWeight: 'normal',
                    parentFontStyle: 'normal',
                    childFontStyle: 'normal',
                    parentTextAnchor: 'start',
                    childTextAnchor: 'start',
                    parentTextColor: '#e0e0e0',
                    childTextColor: '#e0e0e0',
                    rootParentValue: '',
                    title: 'Navigation',
                    showHeader: true,
                    fill: '#181c24',
                    stroke: '#667eea',
                    strokeWidth: 1,
                    opacity: 1
                };
                break;
        }
        
        if (this.tempShape && this.currentTool !== 'text' && this.currentTool !== 'image' && this.currentTool !== 'checkbox') {
            this.renderTempShape();
        }
    }
    
    updateDrawing(point, constrainLine = false) {
        if (!this.isDrawing || !this.tempShape) return;
        
        // Appliquer l'accrochage à la grille
        point = this.currentTool === 'line' && constrainLine
            ? this.constrainLinePoint(this.startPoint, point)
            : this.snapPointToGrid(point.x, point.y);
        
        switch(this.currentTool) {
            case 'rectangle':
                this.tempShape.x = Math.min(this.startPoint.x, point.x);
                this.tempShape.y = Math.min(this.startPoint.y, point.y);
                this.tempShape.width = Math.abs(point.x - this.startPoint.x);
                this.tempShape.height = Math.abs(point.y - this.startPoint.y);
                break;
                
            case 'ellipse':
                this.tempShape.cx = (this.startPoint.x + point.x) / 2;
                this.tempShape.cy = (this.startPoint.y + point.y) / 2;
                this.tempShape.rx = Math.abs(point.x - this.startPoint.x) / 2;
                this.tempShape.ry = Math.abs(point.y - this.startPoint.y) / 2;
                break;
                
            case 'line':
                this.tempShape.x2 = point.x;
                this.tempShape.y2 = point.y;
                break;
                
            case 'arc':
                this.tempShape.r = Math.sqrt(
                    Math.pow(point.x - this.startPoint.x, 2) + 
                    Math.pow(point.y - this.startPoint.y, 2)
                );
                break;
                
            case 'button':
                this.tempShape.x = Math.min(this.startPoint.x, point.x);
                this.tempShape.y = Math.min(this.startPoint.y, point.y);
                this.tempShape.width = Math.abs(point.x - this.startPoint.x);
                this.tempShape.height = Math.abs(point.y - this.startPoint.y);
                break;

            case 'alarmBanner':
            case 'historianChart':
                this.tempShape.x = Math.min(this.startPoint.x, point.x);
                this.tempShape.y = Math.min(this.startPoint.y, point.y);
                this.tempShape.width = Math.abs(point.x - this.startPoint.x);
                this.tempShape.height = Math.abs(point.y - this.startPoint.y);
                break;

            case 'drilldown':
                this.tempShape.x = Math.min(this.startPoint.x, point.x);
                this.tempShape.y = Math.min(this.startPoint.y, point.y);
                this.tempShape.width = Math.abs(point.x - this.startPoint.x);
                this.tempShape.height = Math.abs(point.y - this.startPoint.y);
                break;
                
            case 'checkbox':
                // La checkbox a une taille fixe, mais on peut ajuster la position
                this.tempShape.x = point.x;
                this.tempShape.y = point.y;
                break;
        }
        
        this.renderTempShape();
    }
    
    endDrawing(point) {
        if (!this.isDrawing || !this.tempShape) return;
        
        this.isDrawing = false;
        
        // Ajouter la forme seulement si elle a une certaine taille
        let hasSize = false;
        switch(this.currentTool) {
            case 'rectangle':
                hasSize = this.tempShape.width > 5 && this.tempShape.height > 5;
                break;
            case 'ellipse':
                hasSize = this.tempShape.rx > 2 && this.tempShape.ry > 2;
                break;
            case 'line':
                const dx = this.tempShape.x2 - this.tempShape.x1;
                const dy = this.tempShape.y2 - this.tempShape.y1;
                hasSize = Math.sqrt(dx*dx + dy*dy) > 5;
                break;
            case 'arc':
                hasSize = this.tempShape.r > 5;
                break;
            case 'button':
                hasSize = this.tempShape.width > 20 && this.tempShape.height > 10;
                break;
            case 'alarmBanner':
            case 'historianChart':
                hasSize = this.tempShape.width > 80 && this.tempShape.height > 50;
                break;
            case 'drilldown':
                hasSize = this.tempShape.width > 100 && this.tempShape.height > 60;
                break;
            case 'checkbox':
                hasSize = true; // Toujours valide
                break;
        }
        
        if (hasSize) {
            this.shapes.push(this.tempShape);
            this.saveState();
            this.selectShape(this.tempShape);
        }
        
        this.tempShape = null;
        this.render();
        
        // Retour automatique en mode sélection après avoir dessiné
        this.selectTool('select');
    }
    
    renderTempShape() {
        // Supprimer les formes temporaires précédentes
        const tempElements = this.canvas.querySelectorAll('.temp-shape, .polygon-guide');
        tempElements.forEach(el => el.remove());
        
        if (!this.tempShape) return;
        
        const element = this.renderer.createShapeElement(this.tempShape, this.defs);
        element.classList.add('temp-shape');
        element.style.opacity = '0.7';
        this.canvas.appendChild(element);
        
        // Pour le polygone : ajouter les lignes de construction et le guide vers la souris
        if (this.currentTool === 'polygon' && this.polygonPoints.length > 0) {
            // Dessiner les lignes entre les points existants
            for (let i = 0; i < this.polygonPoints.length - 1; i++) {
                const line = document.createElementNS(SVG_NS, 'line');
                line.setAttribute('x1', this.polygonPoints[i].x);
                line.setAttribute('y1', this.polygonPoints[i].y);
                line.setAttribute('x2', this.polygonPoints[i + 1].x);
                line.setAttribute('y2', this.polygonPoints[i + 1].y);
                line.setAttribute('stroke', '#3498db');
                line.setAttribute('stroke-width', '2');
                line.setAttribute('stroke-dasharray', '5,5');
                line.classList.add('polygon-guide');
                line.style.pointerEvents = 'none';
                this.canvas.appendChild(line);
            }
            
            // Dessiner les points comme des cercles
            for (const point of this.polygonPoints) {
                const circle = document.createElementNS(SVG_NS, 'circle');
                circle.setAttribute('cx', point.x);
                circle.setAttribute('cy', point.y);
                circle.setAttribute('r', '5');
                circle.setAttribute('fill', '#3498db');
                circle.setAttribute('stroke', 'white');
                circle.setAttribute('stroke-width', '2');
                circle.classList.add('polygon-guide');
                circle.style.pointerEvents = 'none';
                this.canvas.appendChild(circle);
            }
            
            // Dessiner une ligne guide vers la position actuelle de la souris
            if (this.currentMousePoint) {
                const guideLine = document.createElementNS(SVG_NS, 'line');
                const lastPoint = this.polygonPoints[this.polygonPoints.length - 1];
                guideLine.setAttribute('x1', lastPoint.x);
                guideLine.setAttribute('y1', lastPoint.y);
                guideLine.setAttribute('x2', this.currentMousePoint.x);
                guideLine.setAttribute('y2', this.currentMousePoint.y);
                guideLine.setAttribute('stroke', '#3498db');
                guideLine.setAttribute('stroke-width', '1');
                guideLine.setAttribute('stroke-dasharray', '3,3');
                guideLine.classList.add('polygon-guide');
                guideLine.style.opacity = '0.5';
                guideLine.style.pointerEvents = 'none';
                this.canvas.appendChild(guideLine);
                
                // Dessiner un aperçu de la ligne de fermeture si nous avons au moins 3 points
                if (this.polygonPoints.length >= 2) {
                    const closeLine = document.createElementNS(SVG_NS, 'line');
                    closeLine.setAttribute('x1', this.currentMousePoint.x);
                    closeLine.setAttribute('y1', this.currentMousePoint.y);
                    closeLine.setAttribute('x2', this.polygonPoints[0].x);
                    closeLine.setAttribute('y2', this.polygonPoints[0].y);
                    closeLine.setAttribute('stroke', '#e74c3c');
                    closeLine.setAttribute('stroke-width', '1');
                    closeLine.setAttribute('stroke-dasharray', '3,3');
                    closeLine.classList.add('polygon-guide');
                    closeLine.style.opacity = '0.3';
                    closeLine.style.pointerEvents = 'none';
                    this.canvas.appendChild(closeLine);
                }
            }
        }
    }
    
    // ========== Polygone ==========
    
    isValidPolygon(points) {
        return DesignerGeometryApi.isValidPolygon(points);
    }

    changePolygonPoints(shape, points, commit = true) {
        if (shape?.type !== 'polygon' || !this.isValidPolygon(points)) return false;
        if (JSON.stringify(shape.points) === JSON.stringify(points)) return false;
        shape.points = points;
        if (commit) {
            this.polygonVertexIndex = null;
            this.saveState();
        }
        this.render();
        this.updatePropertiesPanel();
        return true;
    }

    insertPolygonPoint(shape, index) {
        if (shape?.type !== 'polygon' || !Number.isInteger(index) || index < 0 || index >= shape.points.length) return false;
        const start = shape.points[index];
        const end = shape.points[(index + 1) % shape.points.length];
        const points = shape.points.map(point => ({ ...point }));
        points.splice(index + 1, 0, { x: (start.x + end.x) / 2, y: (start.y + end.y) / 2 });
        return this.changePolygonPoints(shape, points);
    }

    deletePolygonPoint(shape, index) {
        if (shape?.type !== 'polygon' || !Number.isInteger(index) || index < 0 || index >= shape.points.length) return false;
        const changed = this.changePolygonPoints(shape, shape.points.filter((point, pointIndex) => pointIndex !== index));
        if (!changed) this.updateStatus('Suppression impossible : le polygone doit conserver une surface et au moins trois sommets sans croisement');
        return changed;
    }

    startPolygonVertexDrag(index, point) {
        const shape = this.selectedShape;
        if (shape?.type !== 'polygon' || !Number.isInteger(index) || !shape.points[index] || this.polygonVertexDrag) return;
        this.polygonVertexIndex = index;
        this.polygonVertexDrag = {
            shape, index, start: { ...point }, points: shape.points.map(vertex => ({ ...vertex })),
            move: event => this.onMouseMove(event), up: event => this.onMouseUp(event),
            blur: () => this.finishPolygonVertexDrag(false)
        };
        document.addEventListener('mousemove', this.polygonVertexDrag.move);
        document.addEventListener('mouseup', this.polygonVertexDrag.up);
        window.addEventListener('blur', this.polygonVertexDrag.blur);
        this.render();
    }

    updatePolygonVertexDrag(point) {
        const drag = this.polygonVertexDrag;
        if (!drag || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return;
        const original = drag.points[drag.index];
        const points = drag.points.map(vertex => ({ ...vertex }));
        points[drag.index] = point.x === drag.start.x && point.y === drag.start.y ? { ...original } :
            this.snapPointToGrid(original.x + point.x - drag.start.x, original.y + point.y - drag.start.y);
        if (!this.isValidPolygon(points)) {
            this.updateStatus('Position refusée : le polygone ne doit pas être dégénéré ni croisé');
            return;
        }
        this.changePolygonPoints(drag.shape, points, false);
    }

    finishPolygonVertexDrag(commit = true) {
        const drag = this.polygonVertexDrag;
        if (!drag) return;
        document.removeEventListener('mousemove', drag.move);
        document.removeEventListener('mouseup', drag.up);
        window.removeEventListener('blur', drag.blur);
        this.polygonVertexDrag = null;
        if (!commit) drag.shape.points = drag.points;
        else if (JSON.stringify(drag.shape.points) !== JSON.stringify(drag.points)) this.saveState();
        this.render();
        this.updatePropertiesPanel();
    }

    addPolygonPoint(point) {
        // Appliquer l'accrochage à la grille
        point = this.snapPointToGrid(point.x, point.y);
        this.polygonPoints.push(point);
        
        if (this.polygonPoints.length === 1) {
            const id = `shape_${this.shapeCounter++}`;
            this.tempShape = {
                id,
                type: 'polygon',
                name: this.generateShapeName('polygon'),
                points: [...this.polygonPoints],
                fill: '#9b59b6',
                fillOpacity: 1,
                fillType: 'solid',
                gradientColor1: '#9b59b6',
                gradientColor2: '#e74c3c',
                gradientAngle: 0,
                stroke: '#8e44ad',
                strokeWidth: 2,
                strokeDasharray: 'none',
                strokeLinecap: 'butt',
                strokeLinejoin: 'miter',
                opacity: 1
            };
        } else {
            this.tempShape.points = [...this.polygonPoints];
        }
        
        this.renderTempShape();
        this.updateStatus(`Polygone: ${this.polygonPoints.length} points (double-clic ou Echap pour terminer)`);
    }
    
    finishPolygon() {
        if (this.polygonPoints.length >= 3 && this.tempShape) {
            this.shapes.push(this.tempShape);
            this.saveState();
            this.selectShape(this.tempShape);
        }
        
        this.polygonPoints = [];
        this.tempShape = null;
        this.currentMousePoint = null;
        this.render();
        this.updateStatus('Polygone créé');
        
        // Retour automatique en mode sélection après avoir dessiné
        this.selectTool('select');
    }
    
    cancelPolygon() {
        this.polygonPoints = [];
        this.tempShape = null;
        this.currentMousePoint = null;
        this.render();
        this.updateStatus('Polygone annulé');
    }
    
    // ========== Image Management ==========
    
    openImageDialog(callback) {
        // Créer un input file invisible
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = 'image/*';
        input.style.display = 'none';
        
        input.addEventListener('change', (e) => {
            const file = e.target.files[0];
            if (file) {
                const reader = new FileReader();
                reader.onload = (event) => {
                    callback(event.target.result);
                };
                reader.onerror = () => {
                    this.updateStatus('Erreur lors du chargement de l\'image');
                    callback(null);
                };
                reader.readAsDataURL(file);
            } else {
                callback(null);
            }
        });
        
        // Déclencher le dialogue
        document.body.appendChild(input);
        input.click();
        
        // Nettoyer après un délai
        setTimeout(() => {
            document.body.removeChild(input);
        }, 1000);
    }
    
    // ========== Sélection ==========
    
    selectShape(shape) {
        // Le clic dans l'arborescence change la sélection, jamais la cible d'un geste en cours.
        this.finishShapeTransform();
        this.closeContextMenus();
        if (this.polygonVertexDrag) this.finishPolygonVertexDrag(false);
        this.polygonVertexIndex = null;
        this.selectedShape = shape;
        this.selectedShapes = shape ? [shape] : [];
        this.render();
        this.updatePropertiesPanel();
        this.updateGroupButtons();
    }
    
    toggleShapeSelection(shape) {
        this.finishShapeTransform();
        this.closeContextMenus();
        if (this.polygonVertexDrag) this.finishPolygonVertexDrag(false);
        this.polygonVertexIndex = null;
        const index = this.selectedShapes.findIndex(s => s.id === shape.id);
        if (index >= 0) {
            this.selectedShapes.splice(index, 1);
        } else {
            this.selectedShapes.push(shape);
        }
        
        // Définir selectedShape pour le panneau de propriétés (afficher le premier sélectionné)
        this.selectedShape = this.selectedShapes.length > 0 ? this.selectedShapes[0] : null;
        
        this.render();
        this.updatePropertiesPanel();
        this.updateGroupButtons();
    }
    
    startRubberBand(point) {
        this.closeContextMenus();
        if (this.isSelecting) this.endRubberBand(false);
        this.isSelecting = true;
        this.selectionStart = point;
        this.selectionRect = null;
        this.rubberBandGesture = new DesignerRubberBandApi(this);
    }
    
    updateRubberBand(point) {
        if (!this.isSelecting) return;
        
        const x = Math.min(this.selectionStart.x, point.x);
        const y = Math.min(this.selectionStart.y, point.y);
        const width = Math.abs(point.x - this.selectionStart.x);
        const height = Math.abs(point.y - this.selectionStart.y);
        
        this.selectionRect = { x, y, width, height };
        this.renderRubberBand();
    }
    
    endRubberBand(commit = true) {
        if (!this.isSelecting) return;
        this.rubberBandGesture?.dispose();
        this.rubberBandGesture = null;
        
        if (commit && this.selectionRect && this.selectionRect.width > 5 && this.selectionRect.height > 5) {
            // Sélectionner toutes les formes dans le rectangle
            this.selectedShapes = this.shapes.filter(shape => {
                const bounds = this.getShapeBounds(shape);
                // Convertir selectionRect au format {left, top, right, bottom}
                const selection = {
                    left: this.selectionRect.x,
                    top: this.selectionRect.y,
                    right: this.selectionRect.x + this.selectionRect.width,
                    bottom: this.selectionRect.y + this.selectionRect.height
                };
                return !this.isShapeLocked(shape) && this.rectanglesIntersect(selection, bounds);
            });
            
            this.selectedShape = this.selectedShapes.length > 0 ? this.selectedShapes[0] : null;
            this.updatePropertiesPanel();
        }
        
        this.isSelecting = false;
        this.selectionStart = null;
        this.selectionRect = null;
        this.render();
        this.updateGroupButtons();
    }
    
    rectanglesIntersect(r1, r2) {
        // r1 et r2 au format {left, top, right, bottom}
        return !(r1.right < r2.left || 
                 r2.right < r1.left || 
                 r1.bottom < r2.top || 
                 r2.bottom < r1.top);
    }
    
    renderRubberBand() {
        // Effacer l'élastique de sélection précédent
        const existing = this.canvas.querySelector('#rubber-band');
        if (existing) existing.remove();
        
        if (!this.selectionRect) return;
        
        const rect = document.createElementNS(SVG_NS, 'rect');
        rect.setAttribute('id', 'rubber-band');
        rect.setAttribute('x', this.selectionRect.x);
        rect.setAttribute('y', this.selectionRect.y);
        rect.setAttribute('width', this.selectionRect.width);
        rect.setAttribute('height', this.selectionRect.height);
        rect.setAttribute('fill', 'rgba(0, 123, 255, 0.1)');
        rect.setAttribute('stroke', '#007bff');
        rect.setAttribute('stroke-width', '1');
        rect.setAttribute('stroke-dasharray', '5,5');
        
        this.canvas.appendChild(rect);
    }
    
    updateGroupButtons() {
        const groupBtn = document.getElementById('btn-group');
        const ungroupBtn = document.getElementById('btn-ungroup');
        
        if (groupBtn) {
            groupBtn.disabled = this.selectedShapes.length < 2;
        }
        
        if (ungroupBtn) {
            const hasGroup = this.selectedShapes.length > 0 && this.selectedShapes.some(s => s.type === 'group');
            ungroupBtn.disabled = !hasGroup;
        }
        
        // Mettre à jour les boutons d'ordre z
        const hasSelection = this.selectedShapes.length > 0;
        const bringToFrontBtn = document.getElementById('btn-bring-to-front');
        const bringForwardBtn = document.getElementById('btn-bring-forward');
        const sendBackwardBtn = document.getElementById('btn-send-backward');
        const sendToBackBtn = document.getElementById('btn-send-to-back');
        
        if (bringToFrontBtn) bringToFrontBtn.disabled = !hasSelection;
        if (bringForwardBtn) bringForwardBtn.disabled = !hasSelection;
        if (sendBackwardBtn) sendBackwardBtn.disabled = !hasSelection;
        if (sendToBackBtn) sendToBackBtn.disabled = !hasSelection;
        
        // Mettre à jour les boutons d'alignement (nécessite au moins 2 formes)
        const hasMultipleSelection = this.selectedShapes.length >= 2;
        const alignLeftBtn = document.getElementById('btn-align-left');
        const alignCenterBtn = document.getElementById('btn-align-center');
        const alignRightBtn = document.getElementById('btn-align-right');
        const alignTopBtn = document.getElementById('btn-align-top');
        const alignMiddleBtn = document.getElementById('btn-align-middle');
        const alignBottomBtn = document.getElementById('btn-align-bottom');
        
        if (alignLeftBtn) alignLeftBtn.disabled = !hasMultipleSelection;
        if (alignCenterBtn) alignCenterBtn.disabled = !hasMultipleSelection;
        if (alignRightBtn) alignRightBtn.disabled = !hasMultipleSelection;
        if (alignTopBtn) alignTopBtn.disabled = !hasMultipleSelection;
        if (alignMiddleBtn) alignMiddleBtn.disabled = !hasMultipleSelection;
        if (alignBottomBtn) alignBottomBtn.disabled = !hasMultipleSelection;
    }
    
    getShapeFromElement(element) {
        while (element && element !== this.canvas) {
            const shapeId = element.getAttribute('data-shape-id');
            if (shapeId) {
                return this.shapes.find(s => s.id === shapeId);
            }
            element = element.parentElement;
        }
        return null;
    }

    isShapeLocked(shape) {
        return Boolean(shape?.locked || (shape?.type === 'group'
            && shape.shapes?.some(child => this.isShapeLocked(child))));
    }
    
    // ========== Déplacement ==========
    
    finishShapeTransform() {
        if (this.isMoving) this.endMove();
        if (this.isResizing) this.endResize();
        if (this.isRotating) this.endRotation();
    }

    startMove(point) {
        if (!this.selectedShape || this.selectedShapes.some(shape => this.isShapeLocked(shape))) return;
        
        this.isMoving = true;
        this.moveStartPoint = point;
        
        // Stocker les positions de toutes les formes sélectionnées
        if (this.selectedShapes.length > 1) {
            this.originalPosition = this.selectedShapes.map(shape => this.getShapePosition(shape));
        } else {
            this.originalPosition = this.getShapePosition(this.selectedShape);
        }
    }
    
    updateMove(point) {
        if (!this.isMoving) return;
        // Un verrou posé pendant le geste protège aussi les groupes et la sélection multiple.
        if (this.isShapeLocked(this.selectedShape) || this.selectedShapes.some(shape => this.isShapeLocked(shape))) {
            this.endMove();
            return;
        }
        
        const dx = point.x - this.moveStartPoint.x;
        const dy = point.y - this.moveStartPoint.y;
        
        // Déplacer toutes les formes sélectionnées
        if (this.selectedShapes.length > 1) {
            for (let i = 0; i < this.selectedShapes.length; i++) {
                const shape = this.selectedShapes[i];
                const origPos = this.originalPosition[i];
                let newPos = { x: origPos.x + dx, y: origPos.y + dy };
                
                // Appliquer l'accrochage à la grille
                if (this.snapToGrid) {
                    newPos = this.snapPointToGrid(newPos.x, newPos.y);
                }
                
                this.moveShape(shape, newPos.x, newPos.y);
            }
        } else if (this.selectedShape) {
            let newPos = {
                x: this.originalPosition.x + dx,
                y: this.originalPosition.y + dy
            };
            
            // Appliquer l'accrochage à la grille
            if (this.snapToGrid) {
                newPos = this.snapPointToGrid(newPos.x, newPos.y);
            }
            
            this.moveShape(this.selectedShape, newPos.x, newPos.y);
            
            // Vérifier les guides d'accrochage
            if (this.snapGuidesEnabled) {
                this.activeGuides = this.findSnapGuides(this.selectedShape);
                const snap = this.snapToGuides(this.selectedShape, this.activeGuides);
                if (snap.dx !== 0 || snap.dy !== 0) {
                    this.moveShapeBy(this.selectedShape, snap.dx, snap.dy);
                }
            }

            // Les guides ne doivent pas annuler l'aimantation à la grille : la grille est
            // la contrainte finale quand son bouton est activé.
            if (this.snapToGrid) {
                const position = this.getShapePosition(this.selectedShape);
                const snappedPosition = this.snapPointToGrid(position.x, position.y);
                if (snappedPosition.x !== position.x || snappedPosition.y !== position.y) {
                    this.moveShape(this.selectedShape, snappedPosition.x, snappedPosition.y);
                }
                this.activeGuides = this.findSnapGuides(this.selectedShape);
            }
        }
        
        this.render();
    }
    
    endMove() {
        if (this.isMoving) {
            this.saveState();
        }
        this.isMoving = false;
        this.activeGuides = [];
        this.render();
    }
    
    getShapePosition(shape) {
        switch(shape.type) {
            case 'symbol':
                return { x: shape.x, y: shape.y };
            case 'rectangle':
            case 'text':
            case 'image':
            case 'button':
            case 'checkbox':
                return { x: shape.x, y: shape.y };
            case 'ellipse':
            case 'arc':
                return { x: shape.cx, y: shape.cy };
            case 'line':
                return { x: shape.x1, y: shape.y1 };
            case 'polygon':
                const bounds = this.getPolygonBounds(shape);
                return { x: bounds.x, y: bounds.y };
            case 'group':
                const groupBounds = this.getShapeBounds(shape);
                return { x: groupBounds.x, y: groupBounds.y };
        }
        return { x: 0, y: 0 };
    }
    
    moveShape(shape, x, y) {
        const oldPos = this.getShapePosition(shape);
        const dx = x - oldPos.x;
        const dy = y - oldPos.y;
        
        switch(shape.type) {
            case 'symbol':
                shape.x = x;
                shape.y = y;
                break;
            case 'rectangle':
            case 'text':
            case 'image':
            case 'button':
            case 'checkbox':
                shape.x = x;
                shape.y = y;
                break;
            case 'ellipse':
            case 'arc':
                shape.cx = x;
                shape.cy = y;
                break;
            case 'line':
                shape.x1 += dx;
                shape.y1 += dy;
                shape.x2 += dx;
                shape.y2 += dy;
                break;
            case 'polygon':
                shape.points = shape.points.map(p => ({
                    x: p.x + dx,
                    y: p.y + dy
                }));
                break;
            case 'group':
                // Déplacer récursivement tous les enfants du groupe
                for (const child of shape.shapes) {
                    const childPos = this.getShapePosition(child);
                    this.moveShape(child, childPos.x + dx, childPos.y + dy);
                }
                break;
        }
    }
    
    // ========== Redimensionnement ==========
    
    startResize(handle, point) {
        if (handle === 'rotate' && this.selectedShape?.type === 'symbol') {
            this.startRotation(point);
            return;
        }
        this.isResizing = true;
        this.resizeHandle = handle;
        this.resizeStartPoint = point;
        this.originalBounds = this.getShapeBounds(this.selectedShape);
        
        // Stocker l'état original de la forme pour un redimensionnement correct
        this.originalShapeState = JSON.parse(JSON.stringify(this.selectedShape));
    }

    startRotation(point) {
        const shape = this.selectedShape;
        if (!shape || shape.type !== 'symbol') return;
        this.isRotating = true;
        this.rotationStartPoint = point;
        this.rotationStartAngle = Math.atan2(point.y - shape.y, point.x - shape.x) * 180 / Math.PI;
        this.rotationOriginalAngle = Number.isFinite(shape.rotation) ? shape.rotation : 0;
    }

    updateRotation(point, snapToFifteenDegrees = false) {
        if (!this.isRotating || this.selectedShape?.type !== 'symbol') return;
        const shape = this.selectedShape;
        const angle = Math.atan2(point.y - shape.y, point.x - shape.x) * 180 / Math.PI;
        let delta = angle - this.rotationStartAngle;
        while (delta > 180) delta -= 360;
        while (delta < -180) delta += 360;
        let rotation = this.rotationOriginalAngle + delta;
        if (snapToFifteenDegrees) rotation = Math.round(rotation / 15) * 15;
        shape.rotation = ((rotation % 360) + 360) % 360;
        this.render();
    }

    endRotation() {
        if (!this.isRotating) return;
        const changed = this.selectedShape?.rotation !== this.rotationOriginalAngle;
        this.isRotating = false;
        this.rotationStartPoint = null;
        if (changed) this.saveState();
        this.updatePropertiesPanel();
    }
    
    constrainLinePoint(anchor, point) {
        const dx = point.x - anchor.x, dy = point.y - anchor.y;
        const angle = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * Math.PI / 4;
        const sx = Math.round(Math.cos(angle)), sy = Math.round(Math.sin(angle));
        // Project onto one of eight directions; quantize the distance so
        // grid-aligned anchors keep both endpoints on the grid.
        let distance = (dx * sx + dy * sy) / (sx * sx + sy * sy);
        if (this.snapToGrid) distance = Math.round(distance / this.gridSize) * this.gridSize;
        return { x: anchor.x + sx * distance, y: anchor.y + sy * distance };
    }

    updateResize(point, constrainLine = false) {
        if (!this.isResizing || !this.selectedShape) return;
        if (this.selectedShape.type === 'line') {
            const end = this.resizeHandle === 'line-start' ? '1' : '2';
            if (constrainLine) {
                const other = end === '1' ? '2' : '1';
                const anchor = { x: this.selectedShape[`x${other}`], y: this.selectedShape[`y${other}`] };
                point = this.constrainLinePoint(anchor, point);
            } else {
                point = this.snapPointToGrid(point.x, point.y);
            }
            this.selectedShape[`x${end}`] = point.x;
            this.selectedShape[`y${end}`] = point.y;
            this.render();
            this.updatePropertiesPanel();
            return;
        }
        
        // Traitement spécial pour l'arc
        if (this.selectedShape.type === 'arc') {
            if (this.resizeHandle === 'arc-start' || this.resizeHandle === 'arc-end') {
                const cx = this.selectedShape.cx;
                const cy = this.selectedShape.cy;
                
                // Calculer l'angle du point de la souris par rapport au centre
                const dx = point.x - cx;
                const dy = point.y - cy;
                let angle = Math.atan2(dy, dx) * 180 / Math.PI;
                
                // Normaliser l'angle à [0, 360[
                if (angle < 0) angle += 360;
                
                // Arrondir à un multiple de 5 pour faciliter l'ajustement
                angle = Math.round(angle / 5) * 5;
                
                if (this.resizeHandle === 'arc-start') {
                    this.selectedShape.startAngle = angle;
                } else {
                    this.selectedShape.endAngle = angle;
                }
                
                this.render();
                return;
            }
        }
        
        const dx = point.x - this.resizeStartPoint.x;
        const dy = point.y - this.resizeStartPoint.y;
        
        const bounds = { ...this.originalBounds };
        
        // Mettre à jour les limites en fonction de la poignée
        if (this.resizeHandle.includes('n')) bounds.y += dy, bounds.height -= dy;
        if (this.resizeHandle.includes('s')) bounds.height += dy;
        if (this.resizeHandle.includes('w')) bounds.x += dx, bounds.width -= dx;
        if (this.resizeHandle.includes('e')) bounds.width += dx;
        
        // Appliquer une taille minimale
        bounds.width = Math.max(10, bounds.width);
        bounds.height = Math.max(10, bounds.height);

        if (this.snapToGrid) {
            const grid = this.gridSize;
            const originalRight = this.originalBounds.x + this.originalBounds.width;
            const originalBottom = this.originalBounds.y + this.originalBounds.height;

            if (this.resizeHandle.includes('n')) {
                bounds.y = Math.min(originalBottom - 10, Math.round(bounds.y / grid) * grid);
                bounds.height = originalBottom - bounds.y;
            } else if (this.resizeHandle.includes('s')) {
                const bottom = Math.max(this.originalBounds.y + 10, Math.round((bounds.y + bounds.height) / grid) * grid);
                bounds.height = bottom - this.originalBounds.y;
            }

            if (this.resizeHandle.includes('w')) {
                bounds.x = Math.min(originalRight - 10, Math.round(bounds.x / grid) * grid);
                bounds.width = originalRight - bounds.x;
            } else if (this.resizeHandle.includes('e')) {
                const right = Math.max(this.originalBounds.x + 10, Math.round((bounds.x + bounds.width) / grid) * grid);
                bounds.width = right - this.originalBounds.x;
            }
        }
        
        this.applyBoundsToShape(this.selectedShape, bounds);
        this.render();
    }
    
    endResize() {
        if (this.isResizing) {
            this.saveState();
        }
        this.isResizing = false;
        this.resizeHandle = null;
    }
    
    getResizeHandle(element) {
        if (element.classList.contains('resize-handle')) {
            return element.getAttribute('data-handle');
        }
        return null;
    }
    
    // Note: getShapeBounds() est définie plus loin dans le fichier (section Alignment)
    // pour supporter le nouveau format avec left/top/right/bottom + alias x/y
    
    getPolygonBounds(shape) {
        return DesignerGeometryApi.getPolygonBounds(shape);
    }
    
    getArcBounds(shape) {
        return DesignerGeometryApi.getArcBounds(shape);
    }
    
    applyBoundsToShape(shape, bounds) {
        switch(shape.type) {
            case 'symbol': {
                this.symbolEngine.resizeInstanceToBounds(shape, bounds);
                break;
            }
            case 'rectangle':
                shape.x = bounds.x;
                shape.y = bounds.y;
                shape.width = bounds.width;
                shape.height = bounds.height;
                break;
                
            case 'ellipse':
                shape.cx = bounds.x + bounds.width / 2;
                shape.cy = bounds.y + bounds.height / 2;
                shape.rx = bounds.width / 2;
                shape.ry = bounds.height / 2;
                break;
                
            case 'line':
                const oldBounds = this.originalBounds;
                const scaleX = bounds.width / oldBounds.width || 1;
                const scaleY = bounds.height / oldBounds.height || 1;
                
                // Utiliser l'état d'origine, pas les valeurs actuelles de la forme
                const origLine = this.originalShapeState;
                shape.x1 = bounds.x + (origLine.x1 - oldBounds.x) * scaleX;
                shape.y1 = bounds.y + (origLine.y1 - oldBounds.y) * scaleY;
                shape.x2 = bounds.x + (origLine.x2 - oldBounds.x) * scaleX;
                shape.y2 = bounds.y + (origLine.y2 - oldBounds.y) * scaleY;
                break;
                
            case 'polygon':
                const oldPolyBounds = this.originalBounds;
                const polyScaleX = bounds.width / oldPolyBounds.width || 1;
                const polyScaleY = bounds.height / oldPolyBounds.height || 1;
                
                // Utiliser les points d'origine, pas les points actuels de la forme
                const origPolygon = this.originalShapeState;
                shape.points = origPolygon.points.map(p => ({
                    x: bounds.x + (p.x - oldPolyBounds.x) * polyScaleX,
                    y: bounds.y + (p.y - oldPolyBounds.y) * polyScaleY
                }));
                break;
                
            case 'image':
                shape.x = bounds.x;
                shape.y = bounds.y;
                shape.width = bounds.width;
                shape.height = bounds.height;
                break;
                
            case 'arc':
                shape.cx = bounds.x + bounds.width / 2;
                shape.cy = bounds.y + bounds.height / 2;
                shape.r = Math.min(bounds.width, bounds.height) / 2;
                break;
                
            case 'button':
                shape.x = bounds.x;
                shape.y = bounds.y;
                shape.width = bounds.width;
                shape.height = bounds.height;
                break;
                
            case 'checkbox':
                shape.x = bounds.x;
                shape.y = bounds.y;
                // Maintenir la case carr\u00e9e en prenant la plus petite dimension
                const size = Math.min(bounds.width, bounds.height);
                shape.width = size;
                shape.height = size;
                break;
                
            case 'group':
                // Redimensionner tous les enfants du groupe
                const oldGroupBounds = this.originalBounds;
                const groupScaleX = bounds.width / oldGroupBounds.width || 1;
                const groupScaleY = bounds.height / oldGroupBounds.height || 1;
                
                const origGroup = this.originalShapeState;
                
                for (let i = 0; i < shape.shapes.length; i++) {
                    const child = shape.shapes[i];
                    const origChild = origGroup.shapes[i];
                    const childBounds = this.getShapeBounds(origChild);
                    
                    // Calculer les nouvelles limites de l'enfant
                    const newChildBounds = {
                        x: bounds.x + (childBounds.x - oldGroupBounds.x) * groupScaleX,
                        y: bounds.y + (childBounds.y - oldGroupBounds.y) * groupScaleY,
                        width: childBounds.width * groupScaleX,
                        height: childBounds.height * groupScaleY
                    };
                    
                    // Créer un backup temporaire pour l'enfant
                    const tempOriginalShapeState = this.originalShapeState;
                    const tempOriginalBounds = this.originalBounds;
                    
                    this.originalShapeState = origChild;
                    this.originalBounds = childBounds;
                    
                    this.applyBoundsToShape(child, newChildBounds);
                    
                    // Restaurer
                    this.originalShapeState = tempOriginalShapeState;
                    this.originalBounds = tempOriginalBounds;
                }
                break;
        }
    }
    
    // ========== Rendu ==========
    
    render() {
        this.closeContextMenus();
        this.updateSnapGridButton();
        // Effacer complètement le canvas
        this.canvas.innerHTML = '';
        
        // Recréer et ajouter defs comme premier élément
        this.defs = document.createElementNS(SVG_NS, 'defs');
        this.canvas.appendChild(this.defs);
        this.renderer.gradientCounter = 0;
        
        // Rendre la grille si activée (sera insérée après defs)
        if (this.showGrid) {
            this.renderer.renderGrid(this.canvas, this.gridSize, this.viewWidth, this.viewHeight);
        }
        
        // Rendre toutes les formes en utilisant le moteur de rendu partagé
        for (const shape of this.shapes) {
            const renderShape = shape.type === 'symbol'
                ? this.symbolEngine.expandShapes([shape], { interactive: true })[0]
                : shape;
            const element = this.renderer.createShapeElement(renderShape, this.defs);
            element.setAttribute('data-shape-id', shape.id);
            if (this.isShapeLocked(shape)) element.setAttribute('pointer-events', 'none');
            
            // Mettre en surbrillance les formes sélectionnées
            if (this.selectedShapes.some(s => s.id === shape.id)) {
                element.style.filter = 'drop-shadow(0 0 3px #3498db)';
            }
            
            // Rendre cliquable en mode sélection
            if (this.currentTool === 'select') {
                element.style.cursor = 'move';
            }
            
            this.canvas.appendChild(element);
        }
        
        // Rendre les poignées de sélection pour une sélection unique
        if (this.selectedShape && !this.isShapeLocked(this.selectedShape)
            && this.selectedShapes.length === 1 && this.currentTool === 'select') {
            this.renderSelectionHandles();
        }
        
        // Rendre les limites de sélection multiple
        if (this.selectedShapes.length > 1 && this.currentTool === 'select'
            && this.selectedShapes.every(shape => !this.isShapeLocked(shape))) {
            this.renderMultiSelectionBounds();
        }
        
        // Rendre les guides d'accrochage
        if (this.activeGuides.length > 0) {
            this.renderSnapGuides();
        }

        this.renderReferencePoint();
        
        // Mettre à jour l'explorateur
        this.updateExplorer();
        this.renderSymbolPlacement();
    }
    
    // ========== Explorateur ==========

    renderReferencePoint() {
        if (this.currentTool !== 'referencePoint') return;
        const point = this.normalizeReferencePoint(this.referencePoint);
        const marker = document.createElementNS(SVG_NS, 'g');
        marker.setAttribute('data-reference-point', 'true');
        marker.setAttribute('transform', `translate(${point.x} ${point.y})`);
        marker.style.cursor = this.referenceDrag ? 'grabbing' : 'grab';
        const title = document.createElementNS(SVG_NS, 'title');
        title.textContent = `Ancre (${point.x}, ${point.y})`;
        marker.appendChild(title);
        const image = document.createElementNS(SVG_NS, 'image');
        image.setAttribute('href', 'icons/reference-point.svg');
        image.setAttribute('x', -14);
        image.setAttribute('y', -14);
        image.setAttribute('width', 28);
        image.setAttribute('height', 28);
        image.setAttribute('pointer-events', 'all');
        marker.appendChild(image);
        this.canvas.appendChild(marker);
    }

    startReferenceDrag(point) {
        if (this.referenceDrag) return;
        this.referenceDrag = {
            reference: this.normalizeReferencePoint(this.referencePoint),
            start: { ...point },
            move: event => this.onMouseMove(event),
            up: event => this.onMouseUp(event)
        };
        document.addEventListener('mousemove', this.referenceDrag.move);
        document.addEventListener('mouseup', this.referenceDrag.up);
        this.render();
    }

    updateReferenceDrag(point) {
        const drag = this.referenceDrag;
        if (!drag || !Number.isFinite(point.x) || !Number.isFinite(point.y)) return;
        this.referencePoint = point.x === drag.start.x && point.y === drag.start.y
            ? { ...drag.reference }
            : this.snapPointToGrid(
                drag.reference.x + point.x - drag.start.x,
                drag.reference.y + point.y - drag.start.y
            );
        this.render();
        this.updatePropertiesPanel();
    }

    finishReferenceDrag(commit = true) {
        const drag = this.referenceDrag;
        if (!drag) return;
        document.removeEventListener('mousemove', drag.move);
        document.removeEventListener('mouseup', drag.up);
        this.referenceDrag = null;
        if (!commit) this.referencePoint = { ...drag.reference };
        else if (this.referencePoint.x !== drag.reference.x || this.referencePoint.y !== drag.reference.y) {
            this.saveState();
        }
        this.render();
        this.updatePropertiesPanel();
    }

    setReferencePoint(x, y) {
        if (!Number.isFinite(x) || !Number.isFinite(y)) return false;
        const previous = this.normalizeReferencePoint(this.referencePoint);
        if (previous.x === x && previous.y === y) return false;
        this.referencePoint = { x, y };
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        return true;
    }
    
    updateExplorer() {
        const tree = document.getElementById('shapes-tree');
        if (!tree) return;
        
        tree.innerHTML = '';
        
        for (const shape of this.shapes) {
            tree.appendChild(this.createTreeItem(shape));
        }
    }
    
    getLibraryPanel() {
        if (!this.libraryPanel) this.libraryPanel = new DesignerLibraryPanelApi(this);
        return this.libraryPanel;
    }

    async updateViewsList() {
        return this.getLibraryPanel().updateViewsList();
    }

    getSymbolToolsetFilters(candidates) {
        const filters = new Map();
        for (const view of candidates) {
            const library = view.library || 'project';
            const root = library === 'shared' ? 'Bibliothèque' : 'Projet';
            const parts = typeof view.toolset === 'string' ? view.toolset.split('/').filter(Boolean) : [];
            for (let depth = 0; depth <= parts.length; depth++) {
                const path = parts.slice(0, depth).join('/');
                const value = JSON.stringify({ library, path });
                filters.set(value, { value, library, path, label: path ? `${root} / ${path}` : `${root} / Racine` });
            }
        }
        return [
            { value: '', label: 'Tous les toolsets', library: null, path: null },
            ...[...filters.values()].sort((left, right) => left.label.localeCompare(right.label))
        ];
    }

    matchesSymbolToolset(view, filter) {
        if (!filter || filter.library === null) return true;
        const path = view.toolset || '';
        return (view.library || 'project') === filter.library
            && (!filter.path || path === filter.path || path.startsWith(`${filter.path}/`));
    }

    async chooseSymbolView({ faceplatesOnly = false } = {}) {
        await this.updateViewsList();
        const candidates = (this.availableViews || []).filter(view => view.name !== this.viewName
            && (faceplatesOnly ? Boolean(view.faceplate) : !view.faceplate));
        if (!candidates.length) {
            await modal.error(faceplatesOnly
                ? 'Aucun faceplate disponible pour ce projet.'
                : 'Aucune autre vue disponible pour servir de symbole.');
            return null;
        }
        return new Promise(resolve => {
            const dialog = modal.createModal();
            const content = modal.createContent(faceplatesOnly ? 'Insérer une instance faceplate' : 'Insérer un symbole');
            content.className = 'symbol-picker-dialog';
            content.setAttribute('role', 'dialog');
            content.setAttribute('aria-modal', 'true');
            content.setAttribute('aria-label', faceplatesOnly ? 'Insérer une instance faceplate' : 'Insérer un symbole');
            Object.assign(content.style, {
                width: 'min(880px, calc(100vw - 32px))',
                height: 'min(620px, calc(100vh - 32px))',
                minWidth: 'min(320px, calc(100vw - 32px))',
                minHeight: 'min(280px, calc(100vh - 32px))',
                maxWidth: 'calc(100vw - 32px)', maxHeight: 'calc(100vh - 32px)',
                display: 'flex', flexDirection: 'column', resize: 'both', overflow: 'hidden', borderRadius: '6px'
            });
            const body = content._bodyDiv || content;
            Object.assign(body.style, { flex: '1', minHeight: '0', display: 'flex', flexDirection: 'column', overflow: 'hidden', padding: '16px' });
            const filters = this.getSymbolToolsetFilters(candidates);
            const filterRow = document.createElement('div');
            filterRow.className = 'symbol-picker-filter';
            const filterLabel = document.createElement('label');
            filterLabel.htmlFor = 'symbol-toolset-filter';
            filterLabel.textContent = 'Toolset';
            const filterSelect = document.createElement('select');
            filterSelect.id = 'symbol-toolset-filter';
            for (const filter of filters) {
                const option = document.createElement('option');
                option.value = filter.value;
                option.textContent = filter.label;
                filterSelect.appendChild(option);
            }
            filterSelect.value = '';
            filterRow.append(filterLabel, filterSelect);
            const list = document.createElement('div');
            list.className = 'symbol-choice-list';
            const entries = [];
            const search = DesignerCatalogSearchApi.createInput('symbol-search',
                faceplatesOnly ? 'Rechercher un faceplate' : 'Rechercher un symbole', () => applyFilters());
            let selected = null;
            let settled = false;
            const confirm = modal.createButton('OK', '#3498db');
            confirm.disabled = true;
            const finish = view => {
                if (settled) return;
                settled = true;
                document.removeEventListener('keydown', dialog._escHandler);
                modal.closeModal(dialog);
                resolve(view);
            };
            const select = (view, button) => {
                selected = view;
                for (const item of list.querySelectorAll('.symbol-choice')) {
                    item.classList.toggle('selected', item === button);
                    item.setAttribute('aria-pressed', String(item === button));
                }
                confirm.disabled = false;
            };
            for (const view of candidates) {
                const button = document.createElement('button');
                button.type = 'button';
                button.className = `symbol-choice${view.thumbnail ? '' : ' without-thumbnail'}`;
                button.setAttribute('aria-pressed', 'false');
                if (view.thumbnail) {
                    const thumbnail = document.createElement('img');
                    thumbnail.className = 'symbol-choice-thumbnail';
                    thumbnail.src = view.thumbnail;
                    thumbnail.alt = '';
                    thumbnail.loading = 'lazy';
                    button.appendChild(thumbnail);
                }
                const title = document.createElement('span');
                title.className = 'symbol-choice-title';
                title.textContent = view.faceplateLabel || view.title;
                const name = document.createElement('span');
                name.className = 'symbol-choice-name';
                name.textContent = [view.name, view.library === 'shared' ? 'Bibliothèque' : 'Projet', view.toolset].filter(Boolean).join(' · ');
                button.append(title, name);
                button.addEventListener('click', () => select(view, button));
                button.addEventListener('dblclick', () => {
                    select(view, button);
                    finish(view);
                });
                list.appendChild(button);
                entries.push({ view, button, element: button });
            }
            const empty = document.createElement('p');
            empty.className = 'symbol-picker-empty';
            empty.textContent = faceplatesOnly ? 'Aucun faceplate correspondant.' : 'Aucun symbole correspondant.';
            empty.hidden = true;
            empty.setAttribute('role', 'status');
            list.appendChild(empty);
            const applyFilters = () => {
                const filter = filters.find(item => item.value === filterSelect.value);
                const visible = DesignerCatalogSearchApi.filterEntries(entries, search.value,
                    view => this.matchesSymbolToolset(view, filter));
                empty.hidden = visible > 0;
                if (selected && entries.find(entry => entry.view === selected)?.button.hidden) {
                    selected = null;
                    confirm.disabled = true;
                    for (const entry of entries) {
                        entry.button.classList.toggle('selected', false);
                        entry.button.setAttribute('aria-pressed', 'false');
                    }
                }
                list.scrollTop = 0;
            };
            filterSelect.addEventListener('change', applyFilters);
            const cancel = modal.createButton('Annuler', '#7f8c8d');
            cancel.addEventListener('click', () => finish(null));
            confirm.addEventListener('click', () => {
                if (selected) finish(selected);
            });
            dialog.addEventListener('keydown', event => {
                if (event.key === 'Escape') {
                    event.preventDefault();
                    cancel.click();
                }
                event.stopPropagation();
            });
            dialog.addEventListener('click', event => {
                if (event.target !== dialog) return;
                event.stopImmediatePropagation();
            }, true);
            document.removeEventListener('keydown', dialog._escHandler);
            dialog._escHandler = event => {
                if (event.key === 'Escape') {
                    event.preventDefault();
                    cancel.click();
                }
            };
            document.addEventListener('keydown', dialog._escHandler);
            const buttons = document.createElement('div');
            buttons.className = 'symbol-choice-buttons';
            buttons.append(cancel, confirm);
            body.append(search, filterRow, list, buttons);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            search.focus();
        });
    }

    async beginSymbolPlacement({ faceplatesOnly = false } = {}) {
        if (this.isChoosingSymbol || this.isReplacingView) return false;
        this.isChoosingSymbol = true;
        this.pendingSymbol = null;
        this.symbolPreviewVisible = false;
        this.symbolPlacementPressed = false;
        this.selectTool('symbol');
        const generation = this.symbolPlacementGeneration;
        try {
            const placement = faceplatesOnly ? await this.getFaceplateEditor().choosePlacement() : null;
            const view = faceplatesOnly ? placement?.view : await this.chooseSymbolView();
            if (generation !== this.symbolPlacementGeneration || this.currentTool !== 'symbol') return false;
            if (!view || view.name === this.viewName) {
                this.selectTool('select');
                return false;
            }
            const faceplateInstancePath = placement?.instancePath || null;
            if (faceplatesOnly && !faceplateInstancePath) {
                this.selectTool('select');
                return false;
            }
            if (faceplatesOnly) await this.symbolEngine.loadFaceplates();
            const definition = await this.symbolEngine.loadView(view.name);
            if (generation !== this.symbolPlacementGeneration || this.currentTool !== 'symbol') return false;
            this.selectedShape = null;
            this.selectedShapes = [];
            this.pendingSymbol = {
                id: 'symbol_placement_preview', type: 'symbol',
                viewName: definition.name || view.name,
                width: Number(definition.width) > 0 ? Number(definition.width) : 1200,
                height: Number(definition.height) > 0 ? Number(definition.height) : 800,
                x: 0, y: 0, rotation: 0, opacity: 0.65,
                ...(faceplatesOnly ? { faceplateId: view.faceplate.id, faceplateInstancePath } : {})
            };
            this.render();
            this.updatePropertiesPanel();
            return true;
        } catch (error) {
            await modal.error(`Impossible de charger le symbole: ${error.message}`);
            this.selectTool('select');
            return false;
        } finally {
            this.isChoosingSymbol = false;
        }
    }

    async beginFaceplatePlacement() {
        return this.beginSymbolPlacement({ faceplatesOnly: true });
    }

    renderSymbolPlacement() {
        if (!this.pendingSymbol) return;
        const expanded = this.symbolEngine.expandShapes([this.pendingSymbol])[0];
        const element = this.renderer.createShapeElement(expanded, this.defs);
        element.classList.add('symbol-placement-preview');
        element.setAttribute('pointer-events', 'none');
        element.style.pointerEvents = 'none';
        element.style.visibility = this.symbolPreviewVisible ? 'visible' : 'hidden';
        this.canvas.appendChild(element);
    }

    updateSymbolPlacement(point) {
        if (!this.pendingSymbol) return;
        this.symbolPreviewVisible = true;
        const anchor = this.snapPointToGrid(point.x, point.y);
        this.pendingSymbol.x = anchor.x;
        this.pendingSymbol.y = anchor.y;
        const element = this.canvas.querySelector('.symbol-placement-preview');
        const view = this.symbolEngine.views.get(this.pendingSymbol.viewName);
        if (element && view) {
            element.style.visibility = 'visible';
            element.setAttribute('transform', this.symbolEngine.getInstanceTransform(this.pendingSymbol, view).transform);
        }
    }

    placePendingSymbol(point) {
        if (!this.pendingSymbol) return false;
        const pending = this.pendingSymbol;
        this.pendingSymbol = null;
        return this.insertSymbolAt(point, {
            name: pending.viewName,
            faceplateId: pending.faceplateId,
            faceplateInstancePath: pending.faceplateInstancePath
        });
    }

    async insertSymbolAt(point, selectedView = null) {
        const view = typeof selectedView === 'string'
            ? (this.availableViews || []).find(candidate => candidate.name === selectedView) || { name: selectedView }
            : selectedView || await this.chooseSymbolView();
        if (!view) {
            this.selectTool('select');
            return false;
        }
        if (view.name === this.viewName) {
            this.selectTool('select');
            return false;
        }
        try {
            const faceplateId = view.faceplateId || view.faceplate?.id;
            const faceplateInstancePath = view.faceplateInstancePath;
            if (faceplateId && !faceplateInstancePath) throw new Error('L’instance IS du faceplate n’est pas définie.');
            if (faceplateId) await this.symbolEngine.loadFaceplates();
            const definition = await this.symbolEngine.loadView(view.name);
            const anchor = this.snapPointToGrid(point.x, point.y);
            const shape = {
                id: `shape_${this.shapeCounter++}`,
                type: 'symbol',
                name: this.generateShapeName('symbol'),
                viewName: definition.name || view.name,
                x: anchor.x,
                y: anchor.y,
                width: Number(definition.width) > 0 ? definition.width : 1200,
                height: Number(definition.height) > 0 ? definition.height : 800,
                rotation: 0,
                opacity: 1,
                bindings: {},
                events: [],
                ...(faceplateId ? { faceplateId, faceplateInstancePath } : {})
            };
            this.shapes.push(shape);
            this.saveState();
            this.selectShape(shape);
            this.render();
            this.selectTool('select');
            return true;
        } catch (error) {
            await modal.error(`Impossible d'insérer le symbole: ${error.message}`);
            this.selectTool('select');
            return false;
        }
    }

    startViewDrag(event, view) {
        if (view.faceplate || view.name === this.viewName || !event.dataTransfer) {
            event.preventDefault();
            return false;
        }
        event.dataTransfer.setData('application/x-instant-service-view', view.name);
        event.dataTransfer.effectAllowed = 'copy';
        event.currentTarget?.classList.add('dragging');
        return true;
    }

    dropViewOnCanvas(event) {
        this.canvas.classList.remove('symbol-drop-target');
        const viewName = event.dataTransfer?.getData('application/x-instant-service-view');
        if (!viewName) return false;
        event.preventDefault();
        return this.insertSymbolAt(this.getMousePoint(event), viewName);
    }

    buildToolsetTree(views, folders) {
        return DesignerLibraryApi.buildToolsetTree(views, folders);
    }

    toolsetButton(icon, label, action) {
        return this.getLibraryPanel().toolsetButton(icon, label, action);
    }

    renderToolsetFolders(viewsList, root) {
        return this.getLibraryPanel().renderToolsetFolders(viewsList, root);
    }

    refreshToolsetSelector() {
        return this.getLibraryPanel().refreshToolsetSelector();
    }

    getLibraryClient() {
        if (!this.libraryClient) this.libraryClient = new DesignerLibraryApi();
        return this.libraryClient;
    }

    getFaceplateClient() {
        if (!this.faceplateClient) this.faceplateClient = new DesignerFaceplatesApi();
        return this.faceplateClient;
    }

    getFaceplateEditor() {
        if (!this.faceplateEditor) this.faceplateEditor = new DesignerFaceplateEditorApi(this);
        return this.faceplateEditor;
    }

    createFaceplateFromView(view) {
        return this.getFaceplateEditor().createFromView(view);
    }

    openFaceplateDefinition(id) {
        return this.getFaceplateEditor().open(id);
    }

    disassociateFaceplate(definition) {
        return this.getFaceplateEditor().disassociate(definition);
    }

    updateFaceplateModeIndicator() {
        if (typeof document === 'undefined') return;
        const indicator = document.getElementById('faceplate-mode-indicator');
        const exitButton = document.getElementById('btn-exit-faceplate');
        const active = this.activeFaceplate;
        if (indicator) {
            indicator.hidden = !active;
            indicator.textContent = active ? `Faceplate : ${active.name} : ${active.template}` : '';
        }
        if (exitButton) exitButton.hidden = !active;
    }

    async readToolsetResponse(response) {
        return this.getLibraryClient().readToolsetResponse(response);
    }

    async changeToolset(method, path, newPath, library = 'project') {
        return this.getLibraryClient().changeToolset(method, path, newPath, library);
    }

    async createToolset(parent = '', library = 'project') {
        const name = await modal.prompt('Nom du toolset', '', 'Créer un toolset');
        if (!name?.trim()) return;
        try {
            await this.changeToolset('POST', parent ? `${parent}/${name.trim()}` : name.trim(), undefined, library);
            await this.updateViewsList();
            this.updateStatus('Toolset créé');
        } catch (error) { await modal.error(error.message); }
    }

    remapToolsetPaths(oldPath, newPath, library = 'project') {
        if ((this.viewLibrary || 'project') !== library) return;
        const remap = path => path === oldPath || path.startsWith(`${oldPath}/`) ? newPath + path.slice(oldPath.length) : path;
        this.viewToolset = remap(this.viewToolset || '');
        if (this.savedViewSnapshot) {
            const saved = JSON.parse(this.savedViewSnapshot);
            saved.toolset = remap(saved.toolset || '');
            this.savedViewSnapshot = JSON.stringify(saved);
        }
        for (const state of this.history || []) state.viewToolset = remap(state.viewToolset || '');
    }

    async renameToolset(path, library = 'project') {
        const separator = path.lastIndexOf('/');
        const name = await modal.prompt('Nouveau nom du toolset', path.slice(separator + 1), 'Renommer le toolset');
        if (!name?.trim() || name.trim() === path.slice(separator + 1)) return;
        const newPath = separator < 0 ? name.trim() : `${path.slice(0, separator)}/${name.trim()}`;
        try {
            await this.changeToolset('PATCH', path, newPath, library);
            this.remapToolsetPaths(path, newPath, library);
            await this.updateViewsList();
            this.updateStatus('Toolset renommé');
        } catch (error) { await modal.error(error.message); }
    }

    async deleteToolset(path, library = 'project') {
        if (!await modal.confirm(`Supprimer le toolset « ${path} » ?`, 'Supprimer le toolset')) return;
        try {
            await this.changeToolset('DELETE', path, undefined, library);
            if ((this.viewLibrary || 'project') === library && this.viewToolset === path) this.viewToolset = '';
            await this.updateViewsList();
            this.updateStatus('Toolset supprimé');
        } catch (error) { await modal.error(error.message); }
    }

    chooseViewToolset(view) {
        return this.getLibraryPanel().chooseViewToolset(view);
    }

    async moveView(view, target = null) {
        const chosen = target || await this.chooseViewToolset(view);
        if (chosen === null) return false;
        const destination = typeof chosen === 'string' ? { toolset: chosen, library: view.library || 'project' } : chosen;
        if (destination.toolset === (view.toolset || '') && destination.library === (view.library || 'project')) return false;
        try {
            await this.getLibraryClient().moveView(view.filename, destination);
            if (this.loadedViewFilename === view.filename) {
                this.viewToolset = destination.toolset;
                this.viewLibrary = destination.library;
                const saved = JSON.parse(this.savedViewSnapshot);
                saved.toolset = destination.toolset;
                saved.library = destination.library;
                this.savedViewSnapshot = JSON.stringify(saved);
                for (const state of this.history || []) {
                    state.viewToolset = destination.toolset;
                    state.viewLibrary = destination.library;
                }
                this.updatePropertiesPanel();
            }
            await this.updateViewsList();
            this.updateStatus(`Graphique déplacé vers ${destination.library === 'shared' ? 'Bibliothèque' : 'Projet'} / ${destination.toolset || 'Racine'}`);
            return true;
        } catch (error) {
            await modal.error(error.message);
            return false;
        }
    }
    
    async publishView(view) {
        const library = view.library === 'shared' ? 'project' : 'shared';
        const label = library === 'shared' ? 'la bibliothèque partagée' : 'le projet';
        if (!await modal.confirm(`Déplacer « ${view.title} » vers ${label} ?`, 'Déplacer le graphique')) return false;
        return this.moveView(view, { library, toolset: '' });
    }

    showViewContextMenu(event, view) {
        return this.getLibraryPanel().showViewContextMenu(event, view);
    }
    
    async renameView(view) {
        const newName = await modal.prompt('Nouveau nom (identifiant, sans espaces):', view.name, 'Renommer le graphique');
        if (!newName || newName.trim() === '' || newName === view.name) {
            return;
        }
        
        // Valider l'identifiant
        if (!this.validateIdentifierName(newName)) {
            await modal.error('Le nom doit être un identifiant valide (lettres, chiffres, underscore, pas d\'espaces ni de caractères spéciaux)');
            return;
        }
        
        try {
            const response = await this.getLibraryClient().renameView(view.filename, newName);
            
            const result = await response.json();
            
            if (response.ok && result.success) {
                if (this.loadedViewFilename === view.filename) {
                    this.loadedViewFilename = `${newName}.json`;
                    this.viewName = newName;
                    const saved = JSON.parse(this.savedViewSnapshot);
                    saved.name = newName;
                    this.savedViewSnapshot = JSON.stringify(saved);
                    this.updatePropertiesPanel();
                }
                this.updateStatus(`Vue renommée: ${view.name} → ${newName}`);
                await this.updateViewsList();
            } else {
                await modal.error(`Erreur: ${result.error || result.message}`);
            }
        } catch (error) {
            console.error('Erreur lors du renommage:', error);
            await modal.error(`Erreur lors du renommage: ${error.message}`);
        }
    }
    
    async deleteView(view) {
        if (!await modal.confirm(`Voulez-vous vraiment supprimer la vue "${view.title}" ?`, 'Supprimer la vue')) {
            return;
        }
        
        try {
            const response = await this.getLibraryClient().deleteView(view.filename);
            
            const result = await response.json();
            
            if (response.ok && result.success) {
                this.updateStatus(`Vue supprimée: ${view.title}`);
                this.updateViewsList();
            } else {
                await modal.error(`Erreur: ${result.error || result.message}`);
            }
        } catch (error) {
            console.error('Erreur lors de la suppression:', error);
            await modal.error(`Erreur lors de la suppression: ${error.message}`);
        }
    }
    
    createTreeItem(shape, level = 0) {
        const item = document.createElement('div');
        item.className = 'tree-item';
        item.dataset.shapeId = shape.id;
        
        // Mettre en surbrillance si sélectionné
        if (this.selectedShapes.some(s => s.id === shape.id)) {
            item.classList.add('selected');
        }
        
        // Icône selon le type
        const icon = document.createElement('span');
        icon.className = 'tree-item-icon';
        icon.textContent = this.getShapeIcon(shape);
        item.appendChild(icon);
        
        // Name
        const name = document.createElement('span');
        name.className = 'tree-item-name';
        name.textContent = shape.name || shape.id;
        name.title = shape.name || shape.id;
        item.appendChild(name);

        if (shape.locked) {
            const lock = document.createElement('img');
            lock.className = 'tree-item-lock';
            lock.src = 'icons/lock.svg';
            lock.alt = 'Verrouillée';
            lock.title = 'Verrouillée';
            item.appendChild(lock);
        }
        
        // Cliquer pour sélectionner
        item.addEventListener('click', (e) => {
            e.stopPropagation();
            this.selectShape(shape);
        });
        
        const container = document.createElement('div');
        container.appendChild(item);
        
        // If group, add toggle and children
        if (shape.type === 'group' && shape.shapes && shape.shapes.length > 0) {
            const toggle = document.createElement('span');
            toggle.className = 'tree-item-toggle expanded';
            item.insertBefore(toggle, icon);
            
            const children = document.createElement('div');
            children.className = 'tree-item-children';
            
            for (const child of shape.shapes) {
                children.appendChild(this.createTreeItem(child, level + 1));
            }
            
            container.appendChild(children);
            
            // Basculer déplié/replié
            toggle.addEventListener('click', (e) => {
                e.stopPropagation();
                toggle.classList.toggle('collapsed');
                toggle.classList.toggle('expanded');
                children.classList.toggle('collapsed');
            });
        }
        
        return container;
    }
    
    getShapeIcon(shapeOrType) {
        const shape = typeof shapeOrType === 'string' ? null : shapeOrType;
        const type = shape ? shape.type : shapeOrType;
        if (shape?.componentType === 'alarmBanner') return '!';
        if (shape?.componentType === 'historianChart') return '∿';
        if (shape?.componentType === 'drilldown') return '↳';
        const icons = {
            rectangle: '▭',
            ellipse: '○',
            line: '╱',
            polygon: '⬡',
            text: 'T',
            group: '📁'
        };
        return icons[type] || '◆';
    }
    
    toggleGrid() {
        this.showGrid = !this.showGrid;
        this.render();
    }

    updateSnapGridButton() {
        if (typeof document === 'undefined') return;
        const button = document.getElementById?.('btn-snap-grid');
        if (!button) return;
        button.classList.toggle('active', this.snapToGrid);
        button.setAttribute('aria-pressed', String(this.snapToGrid));
    }

    toggleSnapToGrid() {
        this.snapToGrid = !this.snapToGrid;
        this.updateSnapGridButton();
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        this.updateStatus(this.snapToGrid ? 'Aimantation à la grille activée' : 'Aimantation à la grille désactivée');
    }
    
    snapPointToGrid(x, y) {
        if (!this.snapToGrid) {
            return { x, y };
        }
        
        return {
            x: Math.round(x / this.gridSize) * this.gridSize,
            y: Math.round(y / this.gridSize) * this.gridSize
        };
    }
    
    moveSelectedShapesWithKey(key) {
        if (this.selectedShapes.length === 0) return;
        
        let dx = 0;
        let dy = 0;
        
        switch(key) {
            case 'arrowup': dy = -this.gridSize; break;
            case 'arrowdown': dy = this.gridSize; break;
            case 'arrowleft': dx = -this.gridSize; break;
            case 'arrowright': dx = this.gridSize; break;
        }
        
        // Déplacer toutes les formes sélectionnées
        for (const shape of this.selectedShapes) {
            const pos = this.getShapePosition(shape);
            this.moveShape(shape, pos.x + dx, pos.y + dy);
        }
        
        this.render();
        this.saveState();
    }
    
    // Les fonctions de rendu sont maintenant dans ShapeRenderer
    // Délégation pour compatibilité
    createShapeElement(shape) {
        return this.renderer.createShapeElement(shape, this.defs);
    }
    
    createArcPath(shape) {
        return this.renderer.createArcPath(shape);
    }
    
    renderSelectionHandles() {
        const shape = this.selectedShape;
        if (shape.type === 'line') {
            for (const [name, x, y] of [['line-start', shape.x1, shape.y1], ['line-end', shape.x2, shape.y2]]) {
                const handle = document.createElementNS(SVG_NS, 'rect');
                handle.setAttribute('x', x - 5);
                handle.setAttribute('y', y - 5);
                handle.setAttribute('width', 10);
                handle.setAttribute('height', 10);
                handle.setAttribute('fill', '#fff');
                handle.setAttribute('stroke', '#3498db');
                handle.setAttribute('data-handle', name);
                handle.classList.add('resize-handle');
                handle.style.cursor = 'crosshair';
                this.canvas.appendChild(handle);
            }
            return;
        }

        // Traitement spécial pour l'arc : handles aux extrémités
        if (shape.type === 'arc') {
            this.renderArcHandles(shape);
            return;
        }
        
        const bounds = this.getShapeBounds(shape);
        if (shape.type === 'polygon') {
            const gap = 14 * this.viewWidth / (this.canvas.getBoundingClientRect().width || this.viewWidth);
            bounds.left -= gap;
            bounds.right += gap;
            bounds.top -= gap;
            bounds.bottom += gap;
            bounds.width += 2 * gap;
            bounds.height += 2 * gap;
        }
        
        // Selection rectangle
        const selRect = document.createElementNS(SVG_NS, 'rect');
        selRect.setAttribute('x', bounds.left - 2);
        selRect.setAttribute('y', bounds.top - 2);
        selRect.setAttribute('width', bounds.width + 4);
        selRect.setAttribute('height', bounds.height + 4);
        selRect.setAttribute('fill', 'none');
        selRect.setAttribute('stroke', '#3498db');
        selRect.setAttribute('stroke-width', '2');
        selRect.setAttribute('stroke-dasharray', '5,5');
        selRect.style.pointerEvents = 'none';
        this.canvas.appendChild(selRect);
        
        // Poignées de redimensionnement (pas pour les lignes)
        if (shape.type !== 'line') {
            const handleSize = 8;
            const handles = [
                { name: 'nw', x: bounds.left, y: bounds.top },
                { name: 'n', x: bounds.centerX, y: bounds.top },
                { name: 'ne', x: bounds.right, y: bounds.top },
                { name: 'e', x: bounds.right, y: bounds.centerY },
                { name: 'se', x: bounds.right, y: bounds.bottom },
                { name: 's', x: bounds.centerX, y: bounds.bottom },
                { name: 'sw', x: bounds.left, y: bounds.bottom },
                { name: 'w', x: bounds.left, y: bounds.centerY }
            ];
            
            for (const handle of handles) {
                const rect = document.createElementNS(SVG_NS, 'rect');
                rect.setAttribute('x', handle.x - handleSize / 2);
                rect.setAttribute('y', handle.y - handleSize / 2);
                rect.setAttribute('width', handleSize);
                rect.setAttribute('height', handleSize);
                rect.setAttribute('fill', 'white');
                rect.setAttribute('stroke', '#3498db');
                rect.setAttribute('stroke-width', '2');
                rect.classList.add('resize-handle');
                rect.classList.add(`resize-handle-${handle.name}`);
                rect.setAttribute('data-handle', handle.name);
                rect.style.cursor = this.getResizeCursor(handle.name);
                this.canvas.appendChild(rect);
            }
        }

        if (shape.type === 'symbol') {
            const stem = document.createElementNS(SVG_NS, 'line');
            stem.setAttribute('x1', bounds.centerX);
            stem.setAttribute('y1', bounds.top);
            stem.setAttribute('x2', bounds.centerX);
            stem.setAttribute('y2', bounds.top - 24);
            stem.setAttribute('stroke', '#3498db');
            stem.setAttribute('stroke-width', '2');
            stem.style.pointerEvents = 'none';
            this.canvas.appendChild(stem);

            const rotationHandle = document.createElementNS(SVG_NS, 'circle');
            rotationHandle.setAttribute('cx', bounds.centerX);
            rotationHandle.setAttribute('cy', bounds.top - 30);
            rotationHandle.setAttribute('r', '7');
            rotationHandle.setAttribute('fill', '#ffffff');
            rotationHandle.setAttribute('stroke', '#3498db');
            rotationHandle.setAttribute('stroke-width', '2');
            rotationHandle.classList.add('resize-handle', 'rotate-handle');
            rotationHandle.setAttribute('data-handle', 'rotate');
            rotationHandle.style.cursor = this.getResizeCursor('rotate');
            this.canvas.appendChild(rotationHandle);
        }
        if (shape.type === 'polygon') this.renderPolygonHandles(shape);
    }

    renderPolygonHandles(shape) {
        const scale = this.viewWidth / (this.canvas.getBoundingClientRect().width || this.viewWidth);
        const handle = (point, attribute, index, radius, color, titleText) => {
            const circle = document.createElementNS(SVG_NS, 'circle');
            circle.setAttribute('cx', point.x);
            circle.setAttribute('cy', point.y);
            circle.setAttribute('r', radius * scale);
            circle.setAttribute('fill', color);
            circle.setAttribute('stroke', '#ffffff');
            circle.setAttribute('stroke-width', 2 * scale);
            circle.setAttribute(attribute, index);
            circle.setAttribute('data-shape-id', shape.id);
            circle.style.cursor = attribute === 'data-polygon-vertex' ? 'grab' : 'copy';
            const title = document.createElementNS(SVG_NS, 'title');
            title.textContent = titleText;
            circle.appendChild(title);
            this.canvas.appendChild(circle);
        };
        shape.points.forEach((point, index) => {
            const next = shape.points[(index + 1) % shape.points.length];
            handle({ x: (point.x + next.x) / 2, y: (point.y + next.y) / 2 },
                'data-polygon-edge', index, 4, '#16845b', 'Ajouter un sommet');
        });
        shape.points.forEach((point, index) => handle(point, 'data-polygon-vertex', index, 6,
            index === this.polygonVertexIndex ? '#d35b28' : '#1676b8', `Sommet ${index + 1}`));
    }
    
    renderArcHandles(shape) {
        const cx = shape.cx;
        const cy = shape.cy;
        const r = shape.r;
        const startAngle = (shape.startAngle || 0) * Math.PI / 180;
        const endAngle = (shape.endAngle || 90) * Math.PI / 180;
        
        // Calculer les points de début et fin
        const x1 = cx + r * Math.cos(startAngle);
        const y1 = cy + r * Math.sin(startAngle);
        const x2 = cx + r * Math.cos(endAngle);
        const y2 = cy + r * Math.sin(endAngle);
        
        // Ligne du centre au début
        const line1 = document.createElementNS(SVG_NS, 'line');
        line1.setAttribute('x1', cx);
        line1.setAttribute('y1', cy);
        line1.setAttribute('x2', x1);
        line1.setAttribute('y2', y1);
        line1.setAttribute('stroke', '#3498db');
        line1.setAttribute('stroke-width', '1');
        line1.setAttribute('stroke-dasharray', '3,3');
        line1.style.pointerEvents = 'none';
        this.canvas.appendChild(line1);
        
        // Ligne du centre à la fin
        const line2 = document.createElementNS(SVG_NS, 'line');
        line2.setAttribute('x1', cx);
        line2.setAttribute('y1', cy);
        line2.setAttribute('x2', x2);
        line2.setAttribute('y2', y2);
        line2.setAttribute('stroke', '#3498db');
        line2.setAttribute('stroke-width', '1');
        line2.setAttribute('stroke-dasharray', '3,3');
        line2.style.pointerEvents = 'none';
        this.canvas.appendChild(line2);
        
        // Handle au centre pour déplacement
        const handleSize = 8;
        const centerHandle = document.createElementNS(SVG_NS, 'circle');
        centerHandle.setAttribute('cx', cx);
        centerHandle.setAttribute('cy', cy);
        centerHandle.setAttribute('r', handleSize / 2);
        centerHandle.setAttribute('fill', '#3498db');
        centerHandle.setAttribute('stroke', 'white');
        centerHandle.setAttribute('stroke-width', '2');
        centerHandle.style.cursor = 'move';
        this.canvas.appendChild(centerHandle);
        
        // Handle au début de l'arc (angle de début)
        const startHandle = document.createElementNS(SVG_NS, 'circle');
        startHandle.setAttribute('cx', x1);
        startHandle.setAttribute('cy', y1);
        startHandle.setAttribute('r', handleSize / 2);
        startHandle.setAttribute('fill', 'white');
        startHandle.setAttribute('stroke', '#3498db');
        startHandle.setAttribute('stroke-width', '2');
        startHandle.classList.add('resize-handle');
        startHandle.classList.add('arc-handle-start');
        startHandle.setAttribute('data-handle', 'arc-start');
        startHandle.style.cursor = 'crosshair';
        this.canvas.appendChild(startHandle);
        
        // Handle à la fin de l'arc (angle de fin)
        const endHandle = document.createElementNS(SVG_NS, 'circle');
        endHandle.setAttribute('cx', x2);
        endHandle.setAttribute('cy', y2);
        endHandle.setAttribute('r', handleSize / 2);
        endHandle.setAttribute('fill', 'white');
        endHandle.setAttribute('stroke', '#e74c3c');
        endHandle.setAttribute('stroke-width', '2');
        endHandle.classList.add('resize-handle');
        endHandle.classList.add('arc-handle-end');
        endHandle.setAttribute('data-handle', 'arc-end');
        endHandle.style.cursor = 'crosshair';
        this.canvas.appendChild(endHandle);
    }
    
    renderMultiSelectionBounds() {
        if (this.selectedShapes.length === 0) return;
        
        // Calculer les limites combinées
        let minX = Infinity, minY = Infinity;
        let maxX = -Infinity, maxY = -Infinity;
        
        for (const shape of this.selectedShapes) {
            const bounds = this.getShapeBounds(shape);
            minX = Math.min(minX, bounds.left);
            minY = Math.min(minY, bounds.top);
            maxX = Math.max(maxX, bounds.right);
            maxY = Math.max(maxY, bounds.bottom);
        }
        
        const x = minX;
        const y = minY;
        const width = maxX - minX;
        const height = maxY - minY;
        
        // Dessiner le rectangle de sélection
        const selRect = document.createElementNS(SVG_NS, 'rect');
        selRect.setAttribute('x', x - 2);
        selRect.setAttribute('y', y - 2);
        selRect.setAttribute('width', width + 4);
        selRect.setAttribute('height', height + 4);
        selRect.setAttribute('fill', 'none');
        selRect.setAttribute('stroke', '#3498db');
        selRect.setAttribute('stroke-width', '2');
        selRect.setAttribute('stroke-dasharray', '5,5');
        selRect.style.pointerEvents = 'none';
        this.canvas.appendChild(selRect);
        
        // Ajouter le badge de comptage
        const text = document.createElementNS(SVG_NS, 'text');
        text.setAttribute('x', x + width / 2);
        text.setAttribute('y', y - 10);
        text.setAttribute('text-anchor', 'middle');
        text.setAttribute('font-size', '12');
        text.setAttribute('font-weight', 'bold');
        text.setAttribute('fill', '#3498db');
        text.textContent = `${this.selectedShapes.length} éléments`;
        text.style.pointerEvents = 'none';
        this.canvas.appendChild(text);
    }
    
    getResizeCursor(handle) {
        const cursors = {
            nw: 'nwse-resize',
            n: 'ns-resize',
            ne: 'nesw-resize',
            e: 'ew-resize',
            se: 'nwse-resize',
            s: 'ns-resize',
            sw: 'nesw-resize',
            w: 'ew-resize'
        };
        return handle === 'rotate' ? 'grab' : cursors[handle] || 'default';
    }
    
    // ========== Properties Panel ==========
    
    getPropertiesPanel() {
        if (!this.propertiesPanel) this.propertiesPanel = new DesignerPropertiesApi(this);
        return this.propertiesPanel;
    }

    updatePropertiesPanel() {
        if (typeof document !== 'undefined') document.dispatchEvent(new Event('designer-assistant-view-change'));
        return this.getPropertiesPanel().updatePropertiesPanel();
    }
    
    updatePropertiesTab(panel) {
        return this.getPropertiesPanel().updatePropertiesTab(panel);
    }

    getSymbolTextFields(viewName, tabId) {
        const view = this.symbolEngine.views.get(viewName);
        if (!view || view.missingSymbol || typeof view.then === 'function') return [];
        const fields = [];
        const visit = shapes => {
            for (const shape of shapes || []) {
                if (shape.type === 'symbol') continue;
                if (shape.type === 'text') {
                    const id = String(shape.id || shape.name || `text_${fields.length}`);
                    fields.push({ id, label: String(shape.name || id), text: String(shape.text ?? '') });
                } else if (shape.type === 'group') {
                    visit(shape.shapes);
                }
            }
        };
        visit(this.symbolEngine.resolveTab(view, tabId).shapes);
        return fields;
    }

    renderSymbolTextProperties(panel, instance) {
        return this.getPropertiesPanel().renderSymbolTextProperties(panel, instance);
    }
    
    updateBindingsTab(panel) {
        return this.getPropertiesPanel().updateBindingsTab(panel);
    }
    
    getBindableProperties(shape) {
        return this.getPropertiesPanel().getBindableProperties(shape);
    }
    
    setupBindingsListeners() {
        return this.getPropertiesPanel().setupBindingsListeners();
    }
    
    updateEventActionParams(actionType) {
        return this.getPropertiesPanel().updateEventActionParams(actionType);
    }
    
    clearAutocompletes() {
        return this.getPropertiesPanel().clearAutocompletes();
    }
    
    updateCommonPropertiesPanel() {
        return this.getPropertiesPanel().updateCommonPropertiesPanel();
    }
    
    getCommonProperties(shapes) {
        if (shapes.length === 0) return {};
        
        const firstShape = shapes[0];
        const commonProps = {};
        
        // Vérifier chaque propriété pour voir si toutes les formes ont la même valeur
        const propsToCheck = ['fill', 'fillOpacity', 'fillType', 'gradientColor1', 'gradientColor2', 
                               'gradientAngle', 'stroke', 'strokeWidth', 'strokeDasharray', 'strokeLinecap', 'strokeLinejoin', 'opacity'];
        
        for (const prop of propsToCheck) {
            if (firstShape[prop] !== undefined) {
                const allSame = shapes.every(s => s[prop] === firstShape[prop]);
                if (allSame) {
                    commonProps[prop] = firstShape[prop];
                } else {
                    // Utiliser la valeur de la première forme par défaut
                    commonProps[prop] = firstShape[prop];
                }
            }
        }
        
        return commonProps;
    }
    
    getAllShapesInGroup(group) {
        const shapes = [];
        if (group.type === 'group') {
            for (const child of group.shapes) {
                if (child.type === 'group') {
                    shapes.push(...this.getAllShapesInGroup(child));
                } else {
                    shapes.push(child);
                }
            }
        }
        return shapes;
    }
    
    applyPropertyToSelection(prop, value) {
        let shapesToUpdate = [];
        
        if (this.selectedShape.type === 'group') {
            shapesToUpdate = this.getAllShapesInGroup(this.selectedShape);
        } else {
            shapesToUpdate = this.selectedShapes;
        }
        
        for (const shape of shapesToUpdate) {
            if (shape[prop] !== undefined) {
                shape[prop] = value;
            }
        }
    }
    
    propertyRow(label, prop, value, type = 'number', min = null, max = null, step = null) {
        return this.getPropertiesPanel().propertyRow(label, prop, value, type, min, max, step);
    }
    
    propertyColorRow(label, prop, value) {
        return this.getPropertiesPanel().propertyColorRow(label, prop, value);
    }
    
    propertySelectRow(label, prop, value, options, useObjects = false) {
        return this.getPropertiesPanel().propertySelectRow(label, prop, value, options, useObjects);
    }

    propertyStyleChoices(label, prop, value, options) {
        return DesignerStylesApi.propertyStyleChoices(label, prop, value, options);
    }

    getFillStyleOptions() {
        return DesignerStylesApi.getFillStyleOptions();
    }

    propertyGradientControls(shape, prefix = '') {
        return DesignerStylesApi.propertyGradientControls(shape, prefix, (...args) => this.propertyRow(...args));
    }

    propertyStrokeStyleControls(value, prefix = '', strokeWidth) {
        return DesignerStylesApi.propertyStrokeStyleControls(value, prefix, (...args) => this.propertyRow(...args), strokeWidth);
    }

    refreshStylePreviews() {
        return this.getPropertiesPanel().refreshStylePreviews();
    }

    getStrokeStyleOptions(prop) {
        return DesignerStylesApi.getStrokeStyleOptions(prop);
    }

    applyStylePreset(prop, value) {
        const selection = this.selectedShapes?.length ? this.selectedShapes : this.selectedShape ? [this.selectedShape] : [];
        const targets = selection.flatMap(shape => shape.type === 'group' ? this.getAllShapesInGroup(shape) : [shape]);
        let changed = false;
        for (const shape of targets) {
            const patch = DesignerStylesApi.getPresetPatch(shape, prop, value);
            if (!patch) continue;
            Object.assign(shape, patch);
            changed = true;
        }
        if (!changed) return false;
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        return true;
    }
    
    propertyCheckboxRow(label, prop, value) {
        return this.getPropertiesPanel().propertyCheckboxRow(label, prop, value);
    }
    
    setupPropertyListeners() {
        return this.getPropertiesPanel().setupPropertyListeners();
    }
    
    getShapeTypeName(type) {
        const names = {
            rectangle: 'Rectangle',
            ellipse: 'Ellipse',
            line: 'Ligne',
            polygon: 'Polygone',
            text: 'Texte'
        };
        return names[type] || type;
    }
    
    // ========== Shape Operations ==========
    
    deleteShape() {
        if (this.selectedShapes.length === 0) return;
        
        const idsToDelete = this.selectedShapes.filter(shape => !this.isShapeLocked(shape)).map(s => s.id);
        if (idsToDelete.length === 0) return;
        this.shapes = this.shapes.filter(s => !idsToDelete.includes(s.id));
        this.selectedShapes = this.selectedShapes.filter(shape => this.isShapeLocked(shape));
        this.selectedShape = this.selectedShapes[0] || null;
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        this.updateGroupButtons();
        this.updateStatus(`${idsToDelete.length} forme(s) supprimée(s)`);
    }
    
    copyShapes() {
        if (this.selectedShapes.length === 0) return;
        
        this.clipboard = JSON.parse(JSON.stringify(this.selectedShapes));
        this.updateStatus(`${this.clipboard.length} forme(s) copiée(s)`);
    }
    
    cutShapes() {
        if (this.selectedShapes.length === 0) return;
        
        const shapesToCut = this.selectedShapes.filter(shape => !this.isShapeLocked(shape));
        if (shapesToCut.length === 0) return;
        this.clipboard = JSON.parse(JSON.stringify(shapesToCut));
        this.deleteShape();
        this.updateStatus(`${this.clipboard.length} forme(s) coupée(s)`);
    }
    
    async pasteShapes() {
        if (this.clipboard.length === 0 || this.isReplacingView) return false;
        const newShapes = JSON.parse(JSON.stringify(this.clipboard));
        const targetEngine = this.symbolEngine;
        const targetShapes = this.shapes;
        const targetView = this.viewName;
        try {
            await targetEngine.loadSymbols(newShapes, [targetView]);
        } catch (error) {
            if (this.symbolEngine === targetEngine && this.shapes === targetShapes) {
                this.updateStatus(`Impossible de coller les formes : ${error.message}`);
            }
            return false;
        }
        if (this.isReplacingView || this.symbolEngine !== targetEngine ||
            this.shapes !== targetShapes || this.viewName !== targetView) return false;
        
        // Offset pour éviter de coller exactement au même endroit
        const offset = 20;
        const usedIds = new Set();
        const collectIds = shapes => shapes.forEach(shape => {
            usedIds.add(shape.id);
            if (shape.type === 'group') collectIds(shape.shapes || []);
        });
        collectIds(this.shapes);
        const assignIds = shape => {
            do { shape.id = `shape_${this.shapeCounter++}`; } while (usedIds.has(shape.id));
            usedIds.add(shape.id);
            if (shape.type === 'group') (shape.shapes || []).forEach(assignIds);
        };
        for (const newShape of newShapes) {
            assignIds(newShape);
            this.moveShapeBy(newShape, offset, offset);
        }
        this.shapes.push(...newShapes);
        
        // Sélectionner les formes collées
        this.selectedShapes = newShapes;
        this.selectedShape = newShapes[0];
        
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        this.updateStatus(`${newShapes.length} forme(s) collée(s)`);
        return true;
    }
    
    bringToFront() {
        if (this.selectedShapes.length === 0) return;
        
        // Retirer les formes sélectionnées
        const idsToMove = this.selectedShapes.map(s => s.id);
        const otherShapes = this.shapes.filter(s => !idsToMove.includes(s.id));
        
        // Remettre les formes sélectionnées à la fin (dessus)
        this.shapes = [...otherShapes, ...this.selectedShapes];
        
        this.saveState();
        this.render();
        this.updateStatus('Formes amenées au premier plan');
    }
    
    sendToBack() {
        if (this.selectedShapes.length === 0) return;
        
        // Retirer les formes sélectionnées
        const idsToMove = this.selectedShapes.map(s => s.id);
        const otherShapes = this.shapes.filter(s => !idsToMove.includes(s.id));
        
        // Remettre les formes sélectionnées au début (dessous)
        this.shapes = [...this.selectedShapes, ...otherShapes];
        
        this.saveState();
        this.render();
        this.updateStatus('Formes envoyées à l\'arrière-plan');
    }
    
    bringForward() {
        if (this.selectedShapes.length === 0) return;
        
        // Pour chaque forme sélectionnée, échanger avec la suivante
        for (const shape of this.selectedShapes) {
            const index = this.shapes.findIndex(s => s.id === shape.id);
            if (index < this.shapes.length - 1) {
                [this.shapes[index], this.shapes[index + 1]] = [this.shapes[index + 1], this.shapes[index]];
            }
        }
        
        this.saveState();
        this.render();
        this.updateStatus('Formes avancées d\'un plan');
    }
    
    sendBackward() {
        if (this.selectedShapes.length === 0) return;
        
        // Pour chaque forme sélectionnée, échanger avec la précédente
        for (const shape of this.selectedShapes) {
            const index = this.shapes.findIndex(s => s.id === shape.id);
            if (index > 0) {
                [this.shapes[index], this.shapes[index - 1]] = [this.shapes[index - 1], this.shapes[index]];
            }
        }
        
        this.saveState();
        this.render();
        this.updateStatus('Formes reculées d\'un plan');
    }
    
    // ========== Alignment ==========
    
    getShapeBounds(shape) {
        return DesignerGeometryApi.getShapeBounds(shape, symbol => this.symbolEngine.getInstanceBounds(symbol));
    }
    
    alignLeft() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const minLeft = Math.min(...bounds.map(b => b.left));
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dx = minLeft - currentBounds.left;
            this.moveShapeBy(shape, dx, 0);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes alignées à gauche');
    }
    
    alignCenter() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const avgCenterX = bounds.reduce((sum, b) => sum + b.centerX, 0) / bounds.length;
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dx = avgCenterX - currentBounds.centerX;
            this.moveShapeBy(shape, dx, 0);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes centrées horizontalement');
    }
    
    alignRight() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const maxRight = Math.max(...bounds.map(b => b.right));
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dx = maxRight - currentBounds.right;
            this.moveShapeBy(shape, dx, 0);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes alignées à droite');
    }
    
    alignTop() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const minTop = Math.min(...bounds.map(b => b.top));
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dy = minTop - currentBounds.top;
            this.moveShapeBy(shape, 0, dy);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes alignées en haut');
    }
    
    alignMiddle() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const avgCenterY = bounds.reduce((sum, b) => sum + b.centerY, 0) / bounds.length;
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dy = avgCenterY - currentBounds.centerY;
            this.moveShapeBy(shape, 0, dy);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes centrées verticalement');
    }
    
    alignBottom() {
        if (this.selectedShapes.length < 2) return;
        
        const bounds = this.selectedShapes.map(s => this.getShapeBounds(s));
        const maxBottom = Math.max(...bounds.map(b => b.bottom));
        
        this.selectedShapes.forEach((shape, i) => {
            const currentBounds = bounds[i];
            const dy = maxBottom - currentBounds.bottom;
            this.moveShapeBy(shape, 0, dy);
        });
        
        this.saveState();
        this.render();
        this.updateStatus('Formes alignées en bas');
    }
    
    moveShapeBy(shape, dx, dy) {
        switch(shape.type) {
            case 'symbol':
            case 'rectangle':
            case 'text':
            case 'image':
            case 'button':
            case 'checkbox':
                shape.x += dx;
                shape.y += dy;
                break;
            case 'ellipse':
            case 'arc':
                shape.cx += dx;
                shape.cy += dy;
                break;
            case 'line':
                shape.x1 += dx;
                shape.y1 += dy;
                shape.x2 += dx;
                shape.y2 += dy;
                break;
            case 'polygon':
                if (shape.points) {
                    shape.points = shape.points.map(p => ({ x: p.x + dx, y: p.y + dy }));
                }
                break;
            case 'group':
                // Déplacer récursivement tous les enfants du groupe
                if (shape.shapes) {
                    shape.shapes.forEach(child => this.moveShapeBy(child, dx, dy));
                }
                break;
        }
    }
    
    // ========== Snap Guides ==========
    
    toggleSnapGuides() {
        this.snapGuidesEnabled = !this.snapGuidesEnabled;
        const btn = document.getElementById('btn-snap-guides');
        if (btn) {
            btn.classList.toggle('active', this.snapGuidesEnabled);
        }
        this.updateStatus(this.snapGuidesEnabled ? 'Guides magnétiques activés' : 'Guides magnétiques désactivés');
    }
    
    findSnapGuides(movingShape) {
        if (!this.snapGuidesEnabled) return [];
        
        const guides = [];
        const movingBounds = this.getShapeBounds(movingShape);
        
        // Vérifier par rapport à toutes les autres formes
        for (const otherShape of this.shapes) {
            if (otherShape.id === movingShape.id) continue;
            if (this.selectedShapes.some(s => s.id === otherShape.id)) continue;
            
            const otherBounds = this.getShapeBounds(otherShape);
            
            // Vérifier l'alignement horizontal (gauche, centre, droite)
            if (Math.abs(movingBounds.left - otherBounds.left) < this.snapTolerance) {
                guides.push({ type: 'vertical', position: otherBounds.left, align: 'left' });
            }
            if (Math.abs(movingBounds.centerX - otherBounds.centerX) < this.snapTolerance) {
                guides.push({ type: 'vertical', position: otherBounds.centerX, align: 'center' });
            }
            if (Math.abs(movingBounds.right - otherBounds.right) < this.snapTolerance) {
                guides.push({ type: 'vertical', position: otherBounds.right, align: 'right' });
            }
            
            // Vérifier l'alignement vertical (haut, milieu, bas)
            if (Math.abs(movingBounds.top - otherBounds.top) < this.snapTolerance) {
                guides.push({ type: 'horizontal', position: otherBounds.top, align: 'top' });
            }
            if (Math.abs(movingBounds.centerY - otherBounds.centerY) < this.snapTolerance) {
                guides.push({ type: 'horizontal', position: otherBounds.centerY, align: 'middle' });
            }
            if (Math.abs(movingBounds.bottom - otherBounds.bottom) < this.snapTolerance) {
                guides.push({ type: 'horizontal', position: otherBounds.bottom, align: 'bottom' });
            }
        }
        
        return guides;
    }
    
    snapToGuides(movingShape, guides) {
        if (guides.length === 0) return { dx: 0, dy: 0 };
        
        const movingBounds = this.getShapeBounds(movingShape);
        let dx = 0;
        let dy = 0;
        
        for (const guide of guides) {
            if (guide.type === 'vertical') {
                if (guide.align === 'left') {
                    dx = guide.position - movingBounds.left;
                } else if (guide.align === 'center') {
                    dx = guide.position - movingBounds.centerX;
                } else if (guide.align === 'right') {
                    dx = guide.position - movingBounds.right;
                }
                break; // Appliquer uniquement la première correspondance
            }
        }
        
        for (const guide of guides) {
            if (guide.type === 'horizontal') {
                if (guide.align === 'top') {
                    dy = guide.position - movingBounds.top;
                } else if (guide.align === 'middle') {
                    dy = guide.position - movingBounds.centerY;
                } else if (guide.align === 'bottom') {
                    dy = guide.position - movingBounds.bottom;
                }
                break; // Appliquer uniquement la première correspondance
            }
        }
        
        return { dx, dy };
    }
    
    renderSnapGuides() {
        // Rendre les guides actifs sous forme de lignes pointillées
        for (const guide of this.activeGuides) {
            const line = document.createElementNS('http://www.w3.org/2000/svg', 'line');
            if (guide.type === 'vertical') {
                line.setAttribute('x1', guide.position);
                line.setAttribute('y1', 0);
                line.setAttribute('x2', guide.position);
                line.setAttribute('y2', this.viewHeight);
            } else {
                line.setAttribute('x1', 0);
                line.setAttribute('y1', guide.position);
                line.setAttribute('x2', this.viewWidth);
                line.setAttribute('y2', guide.position);
            }
            line.setAttribute('stroke', '#FF00FF');
            line.setAttribute('stroke-width', '1');
            line.setAttribute('stroke-dasharray', '5,3');
            line.setAttribute('pointer-events', 'none');
            this.canvas.appendChild(line);
        }
    }
    
    closeContextMenus() {
        if (this.contextMenuCleanup) {
            this.contextMenuCleanup();
            this.contextMenuCleanup = null;
        }
        if (typeof document === 'undefined') return;
        for (const id of ['shape-context-menu', 'view-context-menu']) {
            document.getElementById?.(id)?.remove();
        }
    }

    trackContextMenu(menu) {
        const outside = event => {
            if (!menu.contains(event.target)) this.closeContextMenus();
        };
        const key = event => {
            if (event.key === 'Escape') this.closeContextMenus();
        };
        const blur = () => this.closeContextMenus();
        document.addEventListener('pointerdown', outside, true);
        document.addEventListener('keydown', key, true);
        window.addEventListener('blur', blur);
        this.contextMenuCleanup = () => {
            document.removeEventListener('pointerdown', outside, true);
            document.removeEventListener('keydown', key, true);
            window.removeEventListener('blur', blur);
            menu.remove();
        };
    }

    onContextMenu(e) {
        e.preventDefault();
        
        // Obtenir la forme à partir de l'élément cliqué
        const shape = this.getShapeFromElement(e.target);
        
        // Si on clique sur une forme non sélectionnée, la sélectionner
        if (shape && !this.selectedShapes.some(s => s.id === shape.id)) {
            this.selectShape(shape);
        }
        
        // Afficher le menu contextuel seulement s'il y a des formes sélectionnées
        if (this.selectedShapes.length > 0) {
            this.showShapeContextMenu(e);
        }
    }
    
    showShapeContextMenu(event) {
        this.closeContextMenus();
        const polygonVertex = event.target?.closest?.('[data-polygon-vertex]');
        const polygonEdge = event.target?.closest?.('[data-polygon-edge]');
        const polygon = this.selectedShapes.length === 1 && this.selectedShape?.type === 'polygon' ? this.selectedShape : null;
        const vertexIndex = polygonVertex ? Number(polygonVertex.getAttribute('data-polygon-vertex')) : null;
        const edgeIndex = polygonEdge ? Number(polygonEdge.getAttribute('data-polygon-edge')) : null;
        
        // Créer le menu contextuel
        const menu = document.createElement('div');
        menu.id = 'shape-context-menu';
        menu.style.cssText = `
            position: fixed;
            left: ${event.clientX}px;
            top: ${event.clientY}px;
            background: #2c3e50;
            border: 1px solid #34495e;
            border-radius: 6px;
            padding: 4px;
            box-shadow: 0 4px 12px rgba(0,0,0,0.3);
            z-index: 10000;
            min-width: 180px;
        `;
        
        // Menu items
        const items = [
            {
                label: polygon && polygonVertex ? 'Supprimer ce sommet' : null,
                icon: 'delete.svg',
                enabled: polygon && polygonVertex ? this.isValidPolygon(polygon.points.filter((point, index) => index !== vertexIndex)) : false,
                action: () => this.deletePolygonPoint(polygon, vertexIndex)
            },
            {
                label: polygon && polygonEdge ? 'Ajouter un sommet' : null,
                icon: 'new.svg',
                action: () => this.insertPolygonPoint(polygon, edgeIndex)
            },
            {
                label: 'Copier',
                shortcut: 'Ctrl+C',
                icon: 'copy.svg',
                action: () => this.copyShapes()
            },
            {
                label: 'Couper',
                shortcut: 'Ctrl+X',
                icon: 'cut.svg',
                action: () => this.cutShapes()
            },
            {
                label: 'Coller',
                shortcut: 'Ctrl+V',
                icon: 'paste.svg',
                action: () => this.pasteShapes(),
                enabled: this.clipboard.length > 0
            },
            {
                label: 'Supprimer',
                shortcut: 'Del',
                icon: 'delete.svg',
                action: () => this.deleteShape()
            },
            { separator: true },
            {
                label: 'Amener au premier plan',
                icon: 'bring-to-front.svg',
                action: () => this.bringToFront()
            },
            {
                label: 'Avancer d\'un plan',
                icon: 'bring-forward.svg',
                action: () => this.bringForward()
            },
            {
                label: 'Reculer d\'un plan',
                icon: 'send-backward.svg',
                action: () => this.sendBackward()
            },
            {
                label: 'Envoyer à l\'arrière-plan',
                icon: 'send-to-back.svg',
                action: () => this.sendToBack()
            },
            { separator: true },
            {
                label: this.selectedShapes.length > 1 ? 'Grouper' : null,
                icon: 'group.svg',
                action: () => this.groupShapes()
            },
            {
                label: this.selectedShapes.some(s => s.type === 'group') ? 'Dégrouper' : null,
                icon: 'ungroup.svg',
                action: () => this.ungroupShapes()
            }
        ];
        
        items.forEach(itemConfig => {
            if (itemConfig.separator) {
                const separator = document.createElement('div');
                separator.style.cssText = 'height: 1px; background: #34495e; margin: 4px 0;';
                menu.appendChild(separator);
                return;
            }
            
            // Ignorer les éléments avec label null
            if (!itemConfig.label) return;
            
            const menuItem = document.createElement('div');
            const isDisabled = itemConfig.enabled === false;
            menuItem.style.cssText = `
                padding: 8px 12px;
                cursor: ${isDisabled ? 'default' : 'pointer'};
                color: ${isDisabled ? '#7f8c8d' : '#ecf0f1'};
                font-size: 13px;
                border-radius: 4px;
                display: flex;
                align-items: center;
                gap: 8px;
                transition: background 0.2s;
                opacity: ${isDisabled ? 0.5 : 1};
            `;
            
            // Créer l'icône si présente
            const iconHtml = itemConfig.icon ? 
                `<img src="icons/${itemConfig.icon}" alt="" style="width:16px;height:16px;filter:brightness(0) invert(1);">` : '';
            
            const content = `
                <span style="display:flex;align-items:center;">${iconHtml}</span>
                <span style="flex:1;">${itemConfig.label}</span>
                ${itemConfig.shortcut ? `<span style="font-size:11px;color:#95a5a6;">${itemConfig.shortcut}</span>` : ''}
            `;
            menuItem.innerHTML = content;
            
            if (!isDisabled) {
                menuItem.addEventListener('mouseenter', () => {
                    menuItem.style.background = '#34495e';
                });
                menuItem.addEventListener('mouseleave', () => {
                    menuItem.style.background = 'transparent';
                });
                menuItem.addEventListener('click', () => {
                    this.closeContextMenus();
                    itemConfig.action();
                });
            }
            
            menu.appendChild(menuItem);
        });
        
        document.body.appendChild(menu);
        
        this.trackContextMenu(menu);
    }
    
    groupShapes() {
        if (this.selectedShapes.length < 2) return;
        
        // Créer un groupe
        const group = {
            id: `group-${this.shapeCounter++}`,
            type: 'group',
            name: this.generateShapeName('group'),
            shapes: JSON.parse(JSON.stringify(this.selectedShapes))
        };
        
        // Retirer les formes du tableau principal
        const idsToRemove = this.selectedShapes.map(s => s.id);
        this.shapes = this.shapes.filter(s => !idsToRemove.includes(s.id));
        
        // Ajouter le groupe
        this.shapes.push(group);
        
        this.selectedShapes = [group];
        this.selectedShape = group;
        
        this.saveState();
        this.render();
        this.updatePropertiesPanel();
        this.updateGroupButtons();
        this.updateStatus(`${idsToRemove.length} formes groupées`);
    }
    
    ungroupShapes() {
        if (this.selectedShapes.length === 0) return;
        
        let ungroupedCount = 0;
        const newShapes = [];
        
        for (const shape of this.selectedShapes) {
            if (shape.type === 'group') {
                // Extraire les formes du groupe
                newShapes.push(...shape.shapes);
                ungroupedCount++;
                
                // Retirer le groupe
                this.shapes = this.shapes.filter(s => s.id !== shape.id);
            }
        }
        
        if (ungroupedCount > 0) {
            // Ajouter les formes dégroupées
            this.shapes.push(...newShapes);
            
            this.selectedShapes = newShapes;
            this.selectedShape = newShapes.length > 0 ? newShapes[0] : null;
            
            this.saveState();
            this.render();
            this.updatePropertiesPanel();
            this.updateGroupButtons();
            this.updateStatus(`${ungroupedCount} groupe(s) dégroupé(s)`);
        }
    }
    
    // ========== History ==========
    
    getTabsController() {
        if (!this.tabsController) this.tabsController = new DesignerViewTabsApi(this);
        return this.tabsController;
    }

    saveState() {
        // Supprimer tous les états après l'index actuel
        this.history = this.history.slice(0, this.historyIndex + 1);
        
        // Ajouter l'état actuel
        this.history.push(this.captureHistoryState());
        this.historyIndex++;
        
        // Limit history size
        if (this.history.length > this.maxHistory) {
            this.history.shift();
            this.historyIndex--;
        }
    }
    
    captureHistoryState() {
        return {
            ...this.getTabsController().snapshot(),
            viewToolset: this.viewToolset || '',
            viewLibrary: this.viewLibrary || 'project',
            referencePoint: this.normalizeReferencePoint(this.referencePoint),
            selectedShapeId: this.selectedShape?.id ?? null,
            viewSettings: this.captureViewSettings(),
            symbolEngine: this.symbolEngine
        };
    }

    captureViewSettings() {
        return {
            viewTitle: this.viewTitle,
            viewWidth: this.viewWidth,
            viewHeight: this.viewHeight,
            viewBackground: this.viewBackground,
            fitWidth: this.fitWidth,
            showGrid: this.showGrid,
            gridSize: this.gridSize,
            snapToGrid: this.snapToGrid
        };
    }

    syncCanvasSize() {
        this.canvas?.setAttribute('width', this.viewWidth);
        this.canvas?.setAttribute('height', this.viewHeight);
        this.canvas?.setAttribute('viewBox', '0 0 ' + this.viewWidth + ' ' + this.viewHeight);
        if (this.canvas?.style) this.canvas.style.backgroundColor = this.viewBackground;
    }

    async applyAssistantView(view, symbolEngine, context) {
        if (this.isReplacingView || !this.matchesAssistantView(context)) return false;
        this.isReplacingView = true;
        try {
            if (!context.editing && !await this.confirmViewReplacement()) return false;
            if (!context.editing && (this.symbolEngine !== context.engine || this.viewName !== context.name)) return false;

            const tabs = this.getTabsController();
            const activeTab = context.editing ? tabs.model.activeTabId : undefined;
            if (context.editing && this.historyIndex >= 0) {
                this.history[this.historyIndex] = this.captureHistoryState();
            }
            if (!context.editing) {
                this.viewName = view.name;
                this.viewToolset = typeof view.toolset === 'string' ? view.toolset : '';
                this.viewLibrary = view.library === 'shared' ? 'shared' : 'project';
                this.viewThumbnail = null;
                this.loadedViewFilename = null;
                this.savedViewSnapshot = null;
                this.activeFaceplate = null;
                if (this.faceplateEditor) {
                    this.faceplateEditor.definition = null;
                    this.faceplateEditor.fields = [];
                }
                this.history = [];
                this.historyIndex = -1;
                this.shapeCounter = 0;
                this.updateFaceplateModeIndicator();
            }
            const previous = context.editing ? this.captureViewSettings() : {};
            Object.assign(this, {
                viewTitle: view.title || previous.viewTitle || view.name,
                viewWidth: view.width,
                viewHeight: view.height,
                viewBackground: view.background ?? previous.viewBackground ?? '#ffffff',
                fitWidth: view.fitWidth ?? previous.fitWidth ?? false,
                showGrid: view.grid?.showGrid ?? previous.showGrid ?? true,
                gridSize: view.grid?.gridSize ?? previous.gridSize ?? 20,
                snapToGrid: view.grid?.snapToGrid ?? previous.snapToGrid ?? true,
                referencePoint: this.normalizeReferencePoint(view.referencePoint ?? (context.editing ? this.referencePoint : null))
            });
            this.symbolEngine = symbolEngine;
            tabs.load(view, view.tabs?.some(tab => tab.id === activeTab) ? activeTab : undefined);
            this.syncCanvasSize();
            this.saveState();
            this.render();
            this.updatePropertiesPanel();
            return true;
        } finally {
            this.isReplacingView = false;
        }
    }

    matchesAssistantView(context) {
        return this.symbolEngine === context.engine && this.loadedViewFilename === context.filename
            && this.getViewSnapshot() === context.snapshot;
    }

    undo() {
        if (this.polygonVertexDrag) this.finishPolygonVertexDrag(false);
        if (this.historyIndex > 0) {
            this.historyIndex--;
            this.restoreState();
            this.updateStatus('Annulation');
        }
    }
    
    redo() {
        if (this.polygonVertexDrag) this.finishPolygonVertexDrag(false);
        if (this.historyIndex < this.history.length - 1) {
            this.historyIndex++;
            this.restoreState();
            this.updateStatus('Rétablir');
        }
    }
    
    restoreState() {
        const state = this.history[this.historyIndex];
        this.polygonVertexIndex = null;
        this.getTabsController().load(state, state.activeTabId);
        this.viewToolset = state.viewToolset || '';
        this.viewLibrary = state.viewLibrary || 'project';
        this.referencePoint = this.normalizeReferencePoint(state.referencePoint);
        if (state.symbolEngine) this.symbolEngine = state.symbolEngine;
        if (state.viewSettings) {
            Object.assign(this, state.viewSettings);
            this.syncCanvasSize();
        }
        
        if (state.selectedShapeId) {
            this.selectedShape = this.shapes.find(s => s.id === state.selectedShapeId);
        } else {
            this.selectedShape = null;
        }
        this.selectedShapes = this.selectedShape ? [this.selectedShape] : [];
        
        this.render();
        this.updatePropertiesPanel();
    }
    
    // ========== File Operations ==========
    
    async newView() {
        if (this.isReplacingView) return false;
        this.isReplacingView = true;
        try {
            if (!await this.confirmViewReplacement()) return false;
        
        this.shapes = [];
        this.getTabsController().load({ shapes: [] });
        this.selectedShape = null;
        this.selectedShapes = [];
        this.shapeCounter = 0;
        this.viewName = 'ma_vue';
        this.viewTitle = 'Ma Vue';
        this.viewToolset = '';
        this.viewLibrary = 'project';
        this.viewThumbnail = null;
        this.activeFaceplate = null;
        if (this.faceplateEditor) {
            this.faceplateEditor.definition = null;
            this.faceplateEditor.fields = [];
        }
        this.updateFaceplateModeIndicator();
        this.viewWidth = 1200;
        this.viewHeight = 800;
        this.referencePoint = { x: 0, y: 0 };
        this.fitWidth = false;
        this.viewBackground = '#ffffff';
        this.showGrid = true;
        this.gridSize = 20;
        this.snapToGrid = true;
        this.loadedViewFilename = null;
        this.canvas.setAttribute('width', this.viewWidth);
        this.canvas.setAttribute('height', this.viewHeight);
        this.canvas.setAttribute('viewBox', `0 0 ${this.viewWidth} ${this.viewHeight}`);
        this.canvas.style.backgroundColor = this.viewBackground;
        
        this.history = [];
        this.historyIndex = -1;
        
        this.render();
        this.updatePropertiesPanel();
        this.saveState();
        this.savedViewSnapshot = this.getViewSnapshot();
        this.updateStatus('Nouvelle vue créée');
        return true;
        } finally {
            this.isReplacingView = false;
        }
    }
    
    exportView() {
        const data = this.getViewData();
        
        const json = JSON.stringify(data, null, 2);
        const blob = new Blob([json], { type: 'application/json' });
        const url = URL.createObjectURL(blob);
        
        const a = document.createElement('a');
        a.href = url;
        a.download = `${this.viewName.toLowerCase().replace(/\s+/g, '_')}.json`;
        a.click();
        
        URL.revokeObjectURL(url);
        this.updateStatus('Vue exportée');
    }
    
    normalizeShape(shape) {
        // Ajouter les propriétés SVG manquantes avec les valeurs par défaut
        const defaults = {
            locked: false,
            opacity: 1,
            fillOpacity: 1,
            fillType: 'solid',
            gradientColor1: '#3498db',
            gradientColor2: '#e74c3c',
            gradientAngle: 0,
            strokeDasharray: 'none',
            strokeLinecap: shape.type === 'line' ? 'round' : 'butt',
            strokeLinejoin: 'miter',
            fontWeight: 'normal',
            fontStyle: 'normal',
            textAnchor: 'start'
        };
        
        // Appliquer les valeurs par défaut pour les propriétés manquantes
        for (const [key, value] of Object.entries(defaults)) {
            if (shape[key] === undefined) {
                shape[key] = value;
            }
        }
        
        // Ajouter un nom s'il manque
        if (!shape.name) {
            const nameType = ['historianChart', 'drilldown', 'alarmBanner'].includes(shape.componentType)
                ? shape.componentType : shape.type;
            shape.name = this.generateShapeName(nameType);
        }

        if (shape.componentType === 'alarmBanner') {
            for (const [key, value] of Object.entries(window.AlarmBanner.defaults)) {
                if (shape[key] === undefined) shape[key] = value;
            }
        }

        if (shape.componentType === 'historianChart') {
            if (shape.sourceType === undefined) shape.sourceType = 'path';
            if (shape.sourcePath === undefined) shape.sourcePath = '';
            if (shape.meterId === undefined) shape.meterId = '';
            if (shape.unit === undefined) shape.unit = '';
            if (shape.rangeMs === undefined) shape.rangeMs = 3600000;
            if (shape.showPicker === undefined) shape.showPicker = true;
        }

        if (shape.componentType === 'drilldown') {
            if (shape.sourcePath === undefined) shape.sourcePath = '';
            if (shape.mode === undefined) shape.mode = 'flat';
            if (shape.expandAll === undefined) shape.expandAll = false;
            if (shape.refreshIntervalMs === undefined) shape.refreshIntervalMs = 5000;
            if (shape.idField === undefined) shape.idField = 'id';
            if (shape.parentField === undefined) shape.parentField = 'parent_id';
            if (shape.labelField === undefined) shape.labelField = 'label';
            if (shape.resultField === undefined) shape.resultField = '';
            if (shape.resultNumberFormat === undefined) shape.resultNumberFormat = 'auto';
            if (shape.resultUnit === undefined) shape.resultUnit = '';
            if (shape.parentFontFamily === undefined) shape.parentFontFamily = 'Segoe UI';
            if (shape.childFontFamily === undefined) shape.childFontFamily = 'Segoe UI';
            if (shape.parentFontSize === undefined) shape.parentFontSize = 14;
            if (shape.childFontSize === undefined) shape.childFontSize = 14;
            if (shape.parentFontWeight === undefined) shape.parentFontWeight = 'normal';
            if (shape.childFontWeight === undefined) shape.childFontWeight = 'normal';
            if (shape.parentFontStyle === undefined) shape.parentFontStyle = 'normal';
            if (shape.childFontStyle === undefined) shape.childFontStyle = 'normal';
            if (shape.parentTextAnchor === undefined) shape.parentTextAnchor = 'start';
            if (shape.childTextAnchor === undefined) shape.childTextAnchor = 'start';
            if (shape.parentTextColor === undefined) shape.parentTextColor = '#e0e0e0';
            if (shape.childTextColor === undefined) shape.childTextColor = '#e0e0e0';
            if (shape.rootParentValue === undefined) shape.rootParentValue = '';
            if (shape.title === undefined) shape.title = 'Navigation';
            if (shape.showHeader === undefined) shape.showHeader = true;
        }
        
        // Assurer les propriétés spécifiques au type
        if (['rectangle', 'ellipse', 'polygon'].includes(shape.type)) {
            if (shape.fill === undefined) shape.fill = '#3498db';
            if (shape.fillOpacity === undefined) shape.fillOpacity = 1;
        }
        
        if (['rectangle', 'ellipse', 'line', 'polygon'].includes(shape.type)) {
            if (shape.stroke === undefined) shape.stroke = '#2c3e50';
            if (shape.strokeWidth === undefined) shape.strokeWidth = 2;
        }
        
        // Normaliser les enfants pour les groupes
        if (shape.type === 'group' && shape.shapes) {
            shape.shapes = shape.shapes.map(child => this.normalizeShape(child));
        }
        
        return shape;
    }
    
    importView() {
        const input = document.createElement('input');
        input.type = 'file';
        input.accept = '.json';
        
        input.addEventListener('change', (e) => {
            const file = e.target.files[0];
            if (!file) return;
            
            const reader = new FileReader();
            reader.onload = async (e) => {
                if (this.isReplacingView) return;
                this.isReplacingView = true;
                try {
                    const data = JSON.parse(e.target.result);
                    if (!await this.confirmViewReplacement()) return;

                    const symbolEngine = new ViewSymbolEngine();
                    await symbolEngine.loadSymbols(DesignerViewTabsModel.allShapes(data));
                    this.symbolEngine = symbolEngine;
                    
                    this.viewName = data.name || 'vue_chargee';
                    this.viewTitle = data.title || data.name || 'Vue Chargée';
                    this.viewToolset = typeof data.toolset === 'string' ? data.toolset : '';
                    this.viewLibrary = data.library === 'shared' ? 'shared' : 'project';
                    this.viewThumbnail = typeof data.thumbnail === 'string' ? data.thumbnail : null;
                    this.viewWidth = data.width || 1200;
                    this.viewHeight = data.height || 800;
                    this.referencePoint = this.normalizeReferencePoint(data.referencePoint);
                    this.fitWidth = data.fitWidth === true;
                    this.viewBackground = data.background || '#ffffff';
                    
                    // Charger les propriétés de la grille
                    if (data.grid) {
                        this.showGrid = data.grid.showGrid !== undefined ? data.grid.showGrid : true;
                        this.gridSize = data.grid.gridSize || 20;
                        this.snapToGrid = data.grid.snapToGrid !== undefined ? data.grid.snapToGrid : true;
                    } else {
                        // Default grid properties
                        this.showGrid = true;
                        this.gridSize = 20;
                        this.snapToGrid = true;
                    }
                    
                    this.getTabsController().load(data, undefined, true);
                    
                    // Reconstruire les compteurs de noms depuis les noms existants
                    this.rebuildNameCounters();
                    
                    this.selectedShape = null;
                    this.selectedShapes = [];
                    
                    this.canvas.setAttribute('width', this.viewWidth);
                    this.canvas.setAttribute('height', this.viewHeight);
                    this.canvas.setAttribute('viewBox', `0 0 ${this.viewWidth} ${this.viewHeight}`);
                    this.canvas.style.backgroundColor = this.viewBackground;
                    
                    // Trouver le compteur de formes maximum
                    this.shapeCounter = 0;
                    for (const shape of this.shapes) {
                        const match = shape.id.match(/shape_(\d+)/);
                        if (match) {
                            this.shapeCounter = Math.max(this.shapeCounter, parseInt(match[1]) + 1);
                        }
                    }
                    
                    this.history = [];
                    this.historyIndex = -1;
                    this.saveState();
                    this.loadedViewFilename = null;
                    
                    this.render();
                    this.updatePropertiesPanel();
                    this.updateStatus(symbolEngine.getLoadStatus('Vue chargée'));
                } catch (error) {
                    await modal.error('Erreur lors du chargement du fichier:\n' + error.message);
                } finally {
                    this.isReplacingView = false;
                }
            };
            reader.readAsText(file);
        });
        
        input.click();
    }
    
    // ========== API REST - Save/Open Views ==========

    normalizeReferencePoint(point) {
        return {
            x: Number.isFinite(point?.x) ? point.x : 0,
            y: Number.isFinite(point?.y) ? point.y : 0
        };
    }

    getViewData() {
        return {
            version: '1.0',
            name: this.viewName,
            title: this.viewTitle,
            toolset: this.viewToolset || '',
            library: this.viewLibrary || 'project',
            width: this.viewWidth,
            height: this.viewHeight,
            referencePoint: this.normalizeReferencePoint(this.referencePoint),
            fitWidth: this.fitWidth,
            background: this.viewBackground,
            grid: {
                showGrid: this.showGrid,
                gridSize: this.gridSize,
                snapToGrid: this.snapToGrid
            },
            ...this.getTabsController().serialize(),
            ...(this.viewThumbnail ? { thumbnail: this.viewThumbnail } : {})
        };
    }

    async createViewThumbnail() {
        if (typeof document === 'undefined' || typeof XMLSerializer === 'undefined' || typeof Image === 'undefined') return null;
        const width = Number(this.viewWidth) > 0 ? Number(this.viewWidth) : 1200;
        const height = Number(this.viewHeight) > 0 ? Number(this.viewHeight) : 800;
        const svg = document.createElementNS(SVG_NS, 'svg');
        svg.setAttribute('xmlns', SVG_NS);
        svg.setAttribute('width', width);
        svg.setAttribute('height', height);
        svg.setAttribute('viewBox', `0 0 ${width} ${height}`);
        const defs = document.createElementNS(SVG_NS, 'defs');
        svg.appendChild(defs);
        const background = document.createElementNS(SVG_NS, 'rect');
        background.setAttribute('width', width);
        background.setAttribute('height', height);
        background.setAttribute('fill', this.viewBackground || '#ffffff');
        svg.appendChild(background);
        const renderer = new ShapeRenderer();
        renderer.thumbnailMode = true;
        for (const shape of this.getViewData().shapes) {
            const renderShape = shape.type === 'symbol'
                ? this.symbolEngine.expandShapes([shape])[0]
                : shape;
            const element = renderer.createShapeElement(renderShape, defs);
            if (element) svg.appendChild(element);
        }

        const objectUrl = URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(svg)], { type: 'image/svg+xml;charset=utf-8' }));
        try {
            const image = new Image();
            await new Promise((resolve, reject) => {
                image.onload = resolve;
                image.onerror = () => reject(new Error('Le navigateur n’a pas pu rasteriser la vue'));
                image.src = objectUrl;
            });
            const thumbnailWidth = 240;
            const thumbnailHeight = 160;
            const canvas = document.createElement('canvas');
            canvas.width = thumbnailWidth;
            canvas.height = thumbnailHeight;
            const context = canvas.getContext('2d');
            if (!context) return null;
            context.fillStyle = this.viewBackground || '#ffffff';
            context.fillRect(0, 0, thumbnailWidth, thumbnailHeight);
            const scale = Math.min(thumbnailWidth / width, thumbnailHeight / height);
            const drawWidth = width * scale;
            const drawHeight = height * scale;
            context.drawImage(image, (thumbnailWidth - drawWidth) / 2, (thumbnailHeight - drawHeight) / 2, drawWidth, drawHeight);
            return canvas.toDataURL('image/png');
        } catch (error) {
            console.warn('Miniature indisponible, sauvegarde de la vue sans aperçu:', error);
            return null;
        } finally {
            URL.revokeObjectURL(objectUrl);
        }
    }

    getViewSnapshot() {
        return JSON.stringify(this.getViewData());
    }

    hasUnsavedChanges() {
        return this.getViewSnapshot() !== this.savedViewSnapshot;
    }

    async confirmViewReplacement() {
        if (!this.hasUnsavedChanges()) return true;

        const choice = await new Promise(resolve => {
            const dialog = modal.createModal();
            const content = modal.createContent('Modifications non enregistrées');
            const message = document.createElement('div');
            message.style.cssText = 'padding:20px 30px;white-space:pre-wrap;';
            message.textContent = `Enregistrer les modifications de la vue « ${this.viewTitle} » ?`;
            content.appendChild(message);
            const buttons = document.createElement('div');
            buttons.style.cssText = 'display:flex;flex-wrap:wrap;justify-content:flex-end;gap:10px;padding:0 30px 20px;';
            for (const [label, value, color] of [
                ['Annuler', 'cancel', '#7f8c8d'],
                ['Ne pas enregistrer', 'discard', '#c0392b'],
                ['Enregistrer', 'save', '#3498db']
            ]) {
                const button = modal.createButton(label, color);
                button.addEventListener('click', () => {
                    modal.closeModal(dialog);
                    resolve(value);
                });
                buttons.appendChild(button);
            }
            content.appendChild(buttons);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            buttons.firstChild.focus();
        });

        if (choice === 'cancel') return false;
        if (choice === 'discard') return true;
        return await this.saveView() && !this.hasUnsavedChanges();
    }

    async openListedView(filename) {
        if (!(this.availableViews || []).length) await this.updateViewsList();
        const view = (this.availableViews || []).find(candidate => candidate.filename === filename);
        if (view?.faceplate) return this.getFaceplateEditor().open(view.faceplate.id);
        return this.loadViewFromServer(filename);
    }
    
    async saveView() {
        // Valider que viewName est défini
        if (!this.viewName || this.viewName.trim() === '') {
            await modal.error('Veuillez définir un nom pour la vue dans les propriétés');
            return false;
        }
        
        this.viewThumbnail = await this.createViewThumbnail();
        const snapshot = this.getViewSnapshot();
        const data = JSON.parse(snapshot);
        
        const filename = `${this.viewName}.json`;
        
        try {
            const write = async overwrite => {
                if (this.activeFaceplate) {
                    if (this.viewName !== this.activeFaceplate.symbolName
                        || this.viewLibrary !== this.activeFaceplate.symbolLibrary) {
                        throw new Error('Le mode Faceplate ne peut enregistrer que son graphique associé.');
                    }
                    return this.getFaceplateClient().saveSymbol(this.activeFaceplate.id, data);
                }
                const response = await this.getLibraryClient().saveView(filename, data, overwrite);
                return response.json();
            };
            let result = await write(this.loadedViewFilename === filename);
            if (!result.success && result.exists) {
                if (!await modal.confirm(`La vue "${data.title}" existe déjà dans la bibliothèque. Voulez-vous l'écraser ?`, 'Écraser la vue')) return false;
                result = await write(true);
            }
            if (!result.success) {
                await modal.error(`Erreur lors de l'enregistrement: ${result.message || result.error}`);
                return false;
            }
            this.loadedViewFilename = filename;
            this.savedViewSnapshot = snapshot;
            this.updateStatus('Vue enregistrée avec succès');
            await this.updateViewsList();
            return true;
        } catch (error) {
            console.error('Erreur lors de l\'enregistrement:', error);
            await modal.error(`Erreur lors de l'enregistrement: ${error.message}`);
        }
        return false;
    }
    
    async openView() {
        return this.getLibraryPanel().openView();
    }
    
    async loadViewFromServer(filename, faceplateDefinition = null) {
        if (this.isReplacingView) return false;
        if (filename === this.loadedViewFilename) return true;
        this.isReplacingView = true;
        try {
            const response = await this.getLibraryClient().getView(filename);
            const data = await response.json();
            
            if (response.ok) {
                const definitions = faceplateDefinition ? null : this.availableFaceplates || [];
                const associatedFaceplate = faceplateDefinition || DesignerFaceplatesApi.forView({
                    name: data.name || filename.replace(/\.json$/i, ''),
                    ...(data.library ? { library: data.library } : {})
                }, definitions);
                if (associatedFaceplate && associatedFaceplate.symbolName !== (data.name || filename.replace(/\.json$/i, ''))) {
                    throw new Error('Le graphique chargé ne correspond pas au faceplate associé.');
                }
                if (!await this.confirmViewReplacement()) return false;
                this.activeFaceplate = associatedFaceplate;
                const faceplateEditor = this.getFaceplateEditor();
                faceplateEditor.definition = associatedFaceplate;
                faceplateEditor.fields = associatedFaceplate
                    ? DesignerFaceplatesApi.fieldsForTemplate(await this.getFaceplateClient().metadata(), associatedFaceplate.template)
                    : [];
                const symbolEngine = new ViewSymbolEngine();
                await symbolEngine.loadSymbols(DesignerViewTabsModel.allShapes(data));
                this.symbolEngine = symbolEngine;
                this.viewName = data.name || 'vue_chargee';
                this.viewTitle = data.title || data.name || 'Vue Chargée';
                this.viewToolset = typeof data.toolset === 'string' ? data.toolset : '';
                this.viewLibrary = data.library === 'shared' ? 'shared' : 'project';
                this.viewThumbnail = typeof data.thumbnail === 'string' ? data.thumbnail : null;
                this.viewWidth = data.width || 1200;
                this.viewHeight = data.height || 800;
                this.referencePoint = this.normalizeReferencePoint(data.referencePoint);
                this.fitWidth = data.fitWidth === true;
                this.viewBackground = data.background || '#ffffff';
                
                // Charger les propriétés de la grille
                if (data.grid) {
                    this.showGrid = data.grid.showGrid !== undefined ? data.grid.showGrid : true;
                    this.gridSize = data.grid.gridSize || 20;
                    this.snapToGrid = data.grid.snapToGrid !== undefined ? data.grid.snapToGrid : true;
                } else {
                    this.showGrid = true;
                    this.gridSize = 20;
                    this.snapToGrid = true;
                }
                
                this.getTabsController().load(data, undefined, true);
                this.rebuildNameCounters();
                
                this.selectedShape = null;
                this.selectedShapes = [];
                
                this.canvas.setAttribute('width', this.viewWidth);
                this.canvas.setAttribute('height', this.viewHeight);
                this.canvas.setAttribute('viewBox', `0 0 ${this.viewWidth} ${this.viewHeight}`);
                this.canvas.style.backgroundColor = this.viewBackground;
                
                this.shapeCounter = 0;
                for (const shape of this.shapes) {
                    const match = shape.id.match(/shape_(\d+)/);
                    if (match) {
                        this.shapeCounter = Math.max(this.shapeCounter, parseInt(match[1]) + 1);
                    }
                }
                
                this.history = [];
                this.historyIndex = -1;
                this.saveState();
                
                // Suivre le fichier chargé
                this.loadedViewFilename = filename;
                this.savedViewSnapshot = this.getViewSnapshot();
                
                this.render();
                this.updatePropertiesPanel();
                this.updateExplorer();
                this.updateFaceplateModeIndicator();
                this.updateStatus(symbolEngine.getLoadStatus(`Vue "${this.viewTitle}" chargée`));
                return true;
            } else {
                throw new Error(data.error || 'Erreur inconnue');
            }
        } catch (error) {
            console.error('Erreur lors du chargement de la vue:', error);
            await modal.error(`Erreur lors du chargement de la vue: ${error.message}`);
            return false;
        } finally {
            this.isReplacingView = false;
        }
    }
}

// Export
if (typeof module !== 'undefined' && module.exports) {
    module.exports = GraphicDesigner;
}
