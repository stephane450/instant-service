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

const DesignerPanelStylesApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-styles.js') : window.DesignerStyles;
const DesignerSymbolPanelApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-symbol-properties.js') : window.DesignerSymbolProperties;
const DesignerBindingPickerApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-variable-picker.js') : window.DesignerVariablePicker;
const DesignerColorEditorApi = typeof module !== 'undefined' && module.exports
    ? require('./designer-color-bindings.js') : window.DesignerColorBindings;

class DesignerPropertiesPanel {
    constructor(designer) {
        this.designer = designer;
        this.symbolProperties = new DesignerSymbolPanelApi(designer);
        this.colorBindings = new DesignerColorEditorApi();
    }

    updatePropertiesPanel() {
        const designer = this.designer;
        const panelProperties = document.getElementById('properties-tab-properties');
        const panelBindings = document.getElementById('properties-tab-bindings');
        
        // Si les éléments des onglets n'existent pas (vue ancienne), ne rien faire
        if (!panelProperties || !panelBindings) {
            console.warn('Les onglets de propriétés ne sont pas présents dans cette vue. Veuillez recharger la page.');
            return;
        }
        
        // Si aucune forme sélectionnée, afficher les propriétés du synoptique
        if (!designer.selectedShape) {
            let html = '';
            html += `<div class="property-group"><h4>Synoptique</h4>`;
            html += designer.propertyRow('Nom', 'viewName', designer.viewName, 'text');
            html += designer.propertyRow('Titre', 'viewTitle', designer.viewTitle, 'text');
            html += `<div class="property-row"><label>Emplacement</label><span>${designer.viewLibrary === 'shared' ? 'Bibliothèque partagée' : 'Projet'}</span></div>`;
            html += '<div class="property-row"><label for="prop-viewToolset">Toolset</label><select id="prop-viewToolset"></select></div>';
            html += designer.propertyRow('Largeur', 'viewWidth', designer.viewWidth, 'number', 100, 5000, 10);
            html += designer.propertyRow('Hauteur', 'viewHeight', designer.viewHeight, 'number', 100, 5000, 10);
            html += designer.propertyCheckboxRow('Adapter à la largeur de l’écran', 'fitWidth', designer.fitWidth);
            html += designer.propertyColorRow('Fond', 'viewBackground', designer.viewBackground || '#ffffff');
            html += `</div>`;

            const reference = designer.normalizeReferencePoint(designer.referencePoint);
            html += `<div class="property-group"><h4>Point de référence</h4>`;
            for (const [axis, value] of [['X', reference.x], ['Y', reference.y]]) {
                html += `<div class="property-row">
                    <label for="prop-reference${axis}">${axis}</label>
                    <input type="number" id="prop-reference${axis}" value="${value}" step="any">
                </div>`;
            }
            html += `</div>`;
            
            // Grid properties
            html += `<div class="property-group"><h4>Grille</h4>`;
            html += designer.propertyCheckboxRow('Afficher la grille', 'showGrid', designer.showGrid);
            html += designer.propertyRow('Pas de la grille', 'gridSize', designer.gridSize, 'number', 5, 100, 5);
            html += designer.propertyCheckboxRow('Aimantation', 'snapToGrid', designer.snapToGrid);
            html += `</div>`;
            
            panelProperties.innerHTML = html;
            this.symbolProperties.renderDefinitions(panelProperties);
            panelBindings.innerHTML = `<p class="empty-state">Aucun binding disponible<br>pour le synoptique</p>`;
            designer.setupPropertyListeners();
            designer.refreshToolsetSelector();
            if (designer.activeFaceplate) {
                const group = document.createElement('div');
                group.className = 'property-group';
                const title = document.createElement('h4');
                title.textContent = DesignerSymbolPanelApi.tr('title', 'Pilotage de l’état de la faceplate');
                group.appendChild(title);
                const editor = designer.getFaceplateEditor();
                const draft = { viewName: designer.viewName, bindings: { tabId: editor.definition.stateBinding } };
                this.symbolProperties.renderStateBinding(group, draft, async binding => {
                    const definition = { ...editor.definition, stateBinding: binding || null };
                    try {
                        await editor.api.save(definition);
                        editor.definition = definition;
                        designer.activeFaceplate = definition;
                    } catch (error) { modal.alert(error.message); }
                }, { tabs: designer.getTabsController().model.tabs });
                const help = document.createElement('p');
                help.textContent = DesignerSymbolPanelApi.tr('contextHelp', 'Utilisez this.champ pour le contexte de chaque instance. Sans règle, le binding à l’incorporation reste disponible.');
                group.appendChild(help);
                panelBindings.replaceChildren(group);
            }
            return;
        }
        
        // Sélection multiple uniquement (pas pour un groupe unique)
        if (designer.selectedShapes.length > 1 && designer.selectedShape.type !== 'group') {
            designer.updateCommonPropertiesPanel();
            return;
        }
        
        // Mettre à jour l'onglet Propriétés
        designer.updatePropertiesTab(panelProperties);
        
        // Mettre à jour l'onglet Bindings/Évènements
        designer.updateBindingsTab(panelBindings);
    }

    updatePropertiesTab(panel) {
        const designer = this.designer;
        const shape = designer.selectedShape;
        let html = '';
        
        // === Général ===
        html += `<div class="property-group"><h4>Général</h4>`;
        html += designer.propertyRow('Nom', 'name', shape.name, 'text');
        html += designer.propertyCheckboxRow('Verrouillée', 'locked', shape.locked);
        html += `</div>`;
        
        // === Position & Dimensions ===
        html += `<div class="property-group"><h4>Position & Dimensions</h4>`;
        
        switch(shape.type) {
            case 'symbol':
                if (shape.faceplateId) {
                    html += `<div class="property-row faceplate-instance-row">
                        <label>Instance IS</label>
                        <span id="faceplate-instance-name"></span>
                        <button type="button" id="faceplate-change-instance" title="Changer l’instance IS">Changer</button>
                    </div>`;
                }
                html += '<div class="property-row"><label>Vue source</label><span id="symbol-source-name"></span></div>';
                html += '<div id="symbol-source-state" class="symbol-source-state"></div>';
                html += designer.propertyRow('Ancre X', 'x', shape.x, 'number', null, null, 'any');
                html += designer.propertyRow('Ancre Y', 'y', shape.y, 'number', null, null, 'any');
                html += designer.propertyRow('Largeur', 'width', shape.width, 'number', 1);
                html += designer.propertyRow('Hauteur', 'height', shape.height, 'number', 1);
                html += designer.propertyRow('Rotation', 'rotation', shape.rotation || 0, 'number', null, null, 'any');
                html += `<div class="property-row">
                    <label>Transformation</label>
                    <button type="button" id="reset-symbol-transform" class="symbol-replace-command"
                        title="Rétablir la taille et la rotation d’origine">
                        <img src="icons/undo.svg" alt="">
                        <span>Rétablir taille et rotation</span>
                    </button>
                </div>`;
                html += '<div id="symbol-text-properties"></div>';
                break;
            case 'rectangle':
                html += designer.propertyRow('Left', 'x', shape.x, 'number');
                html += designer.propertyRow('Top', 'y', shape.y, 'number');
                html += designer.propertyRow('Width', 'width', shape.width, 'number', 1);
                html += designer.propertyRow('Height', 'height', shape.height, 'number', 1);
                break;
                
            case 'ellipse':
                const bounds = designer.getShapeBounds(shape);
                html += designer.propertyRow('Left', 'cx', shape.cx, 'number');
                html += designer.propertyRow('Top', 'cy', shape.cy, 'number');
                html += designer.propertyRow('Width (RX)', 'rx', shape.rx, 'number', 1);
                html += designer.propertyRow('Height (RY)', 'ry', shape.ry, 'number', 1);
                break;
                
            case 'line':
                html += designer.propertyRow('X1', 'x1', shape.x1, 'number');
                html += designer.propertyRow('Y1', 'y1', shape.y1, 'number');
                html += designer.propertyRow('X2', 'x2', shape.x2, 'number');
                html += designer.propertyRow('Y2', 'y2', shape.y2, 'number');
                break;
                
            case 'polygon':
                const polyBounds = designer.getShapeBounds(shape);
                html += `<div class="property-row">
                    <label>Points</label>
                    <span>${shape.points.length} sommets</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Left</label>
                    <span>${Math.round(polyBounds.x)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Top</label>
                    <span>${Math.round(polyBounds.y)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Width</label>
                    <span>${Math.round(polyBounds.width)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Height</label>
                    <span>${Math.round(polyBounds.height)}</span>
                </div>`;
                break;
                
            case 'text':
                html += designer.propertyRow('Left', 'x', shape.x, 'number');
                html += designer.propertyRow('Top', 'y', shape.y, 'number');
                break;
                
            case 'image':
                html += designer.propertyRow('Left', 'x', shape.x, 'number');
                html += designer.propertyRow('Top', 'y', shape.y, 'number');
                html += designer.propertyRow('Width', 'width', shape.width, 'number', 1);
                html += designer.propertyRow('Height', 'height', shape.height, 'number', 1);
                break;
                
            case 'arc':
                html += designer.propertyRow('Centre X', 'cx', shape.cx, 'number');
                html += designer.propertyRow('Centre Y', 'cy', shape.cy, 'number');
                html += designer.propertyRow('Rayon', 'r', shape.r, 'number', 1);
                html += designer.propertyRow('Angle d\u00e9but', 'startAngle', shape.startAngle || 0, 'number', 0, 360, 5);
                html += designer.propertyRow('Angle fin', 'endAngle', shape.endAngle || 90, 'number', 0, 360, 5);
                break;
                
            case 'button':
                html += designer.propertyRow('Left', 'x', shape.x, 'number');
                html += designer.propertyRow('Top', 'y', shape.y, 'number');
                html += designer.propertyRow('Width', 'width', shape.width, 'number', 1);
                html += designer.propertyRow('Height', 'height', shape.height, 'number', 1);
                break;
                
            case 'checkbox':
                html += designer.propertyRow('Left', 'x', shape.x, 'number');
                html += designer.propertyRow('Top', 'y', shape.y, 'number');
                html += designer.propertyRow('Taille case', 'width', shape.width, 'number', 10, 50, 1);
                break;
                
            case 'group':
                const groupBounds = designer.getShapeBounds(shape);
                html += `<div class="property-row">
                    <label>Éléments</label>
                    <span>${shape.shapes ? shape.shapes.length : 0} forme(s)</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Left</label>
                    <span>${Math.round(groupBounds.x)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Top</label>
                    <span>${Math.round(groupBounds.y)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Width</label>
                    <span>${Math.round(groupBounds.width)}</span>
                </div>`;
                html += `<div class="property-row">
                    <label>Height</label>
                    <span>${Math.round(groupBounds.height)}</span>
                </div>`;
                break;
        }
        html += `</div>`;

        html += this.rotationAnimationControls(shape);

        if (shape.componentType === 'alarmBanner') {
            html += `<div class="property-group"><h4>Filtres des alarmes</h4>`;
            const state = ['closed', 'normal'].includes(shape.alarmState) ? 'closed'
                : shape.alarmState === 'pending' ? 'pending' : 'follow';
            html += designer.propertySelectRow('État', 'alarmState', state, [
                { value: 'follow', label: 'Actives' },
                { value: 'pending', label: 'Actives à acquitter' },
                { value: 'closed', label: 'Historique des disparitions' }
            ], true);
            html += `<div class="property-row">
                <label for="prop-alarmSeverities">Gravités (une par ligne)</label>
                <textarea id="prop-alarmSeverities" rows="3" placeholder="Toutes les gravités"></textarea>
            </div>`;
            html += designer.propertyRow('Préfixe du chemin', 'alarmPath', '', 'text');
            html += designer.propertyRow('Texte dans le libellé ou le chemin', 'alarmQuery', '', 'text');
            html += '</div><div class="property-group"><h4>Affichage du bandeau</h4>';
            html += designer.propertySelectRow('Classer les actives par', 'alarmSortBy', shape.alarmSortBy ?? 'priority',
                window.AlarmBanner.sortOptions, true);
            html += designer.propertySelectRow('Sens du classement', 'alarmSortDirection', shape.alarmSortDirection ?? 'desc', [
                { value: 'desc', label: 'Décroissant' },
                { value: 'asc', label: 'Croissant' }
            ], true);
            html += designer.propertyCheckboxRow('Autoriser le défilement du tableau', 'alarmScroll', shape.alarmScroll !== false);
            html += '</div><div class="property-group"><h4>Colonnes du bandeau</h4><div id="alarm-banner-columns"></div></div>';
        }

        if (shape.componentType === 'historianChart') {
            html += `<div class="property-group"><h4>Courbe Historian</h4>`;
            html += designer.propertySelectRow('Source', 'sourceType', shape.sourceType || 'path', [
                { value: 'path', label: 'Chemin Historian' },
                { value: 'meter', label: 'EnergyMeter' }
            ], true);
            if (shape.sourceType === 'meter') {
                html += `<div class="property-row">
                    <label>EnergyMeter</label>
                    <input type="text" id="prop-meterId" list="historian-meter-options" value="${shape.meterId || ''}" placeholder="Nom ou ID">
                    <datalist id="historian-meter-options"></datalist>
                </div>`;
            } else {
                html += designer.propertyRow('Chemin du contexte', 'sourcePath', shape.sourcePath || '', 'text');
            }
            html += designer.propertyRow('Unité', 'unit', shape.unit || '', 'text');
            html += designer.propertySelectRow('Période', 'rangeMs', String(shape.rangeMs || 3600000), [
                { value: '3600000', label: '1 heure' },
                { value: '21600000', label: '6 heures' },
                { value: '86400000', label: '24 heures' },
                { value: '604800000', label: '7 jours' }
            ], true);
            html += designer.propertyCheckboxRow('Afficher le picker', 'showPicker', shape.showPicker !== false);
            html += `</div>`;
        }

        if (shape.componentType === 'drilldown') {
            html += `<div class="property-group"><h4>Navigation drill-down</h4>`;
            html += designer.propertySelectRow('Structure', 'mode', shape.mode || 'flat', [
                { value: 'flat', label: 'Drill-down pas à pas' },
                { value: 'tree', label: 'Arborescence complète' }
            ], true);
            if (shape.mode === 'tree') {
                html += designer.propertyCheckboxRow('Étendre tout par défaut', 'expandAll', shape.expandAll === true);
            }
            html += `<div class="property-row drilldown-source-row">
                <label for="prop-sourcePath">Source</label>
                <div class="drilldown-source-control">
                    <input type="text" id="prop-sourcePath" value="${shape.sourcePath || ''}" placeholder="navigation.items" role="combobox" aria-autocomplete="list" aria-expanded="false" aria-controls="drilldown-source-options">
                    <div id="drilldown-source-options" class="drilldown-source-options" role="listbox" hidden></div>
                </div>
            </div>`;
            html += designer.propertyRow('Rafraîchissement (ms, 0 = désactivé)', 'refreshIntervalMs', shape.refreshIntervalMs ?? 5000, 'number', 0, 60000, 500);
            html += designer.propertyRow('Champ identifiant', 'idField', shape.idField || 'id', 'text');
            html += designer.propertyRow('Champ parent', 'parentField', shape.parentField || 'parent_id', 'text');
            html += designer.propertyRow('Valeur racine', 'rootParentValue', shape.rootParentValue || '', 'text');
            html += designer.propertyRow('Champ libellé', 'labelField', shape.labelField || 'label', 'text');
            html += designer.propertyRow('Attribut résultat (optionnel)', 'resultField', shape.resultField || '', 'text');
            html += designer.propertySelectRow('Format numérique du résultat', 'resultNumberFormat', String(shape.resultNumberFormat || 'auto'), [
                { value: 'auto', label: 'Automatique' },
                { value: '0', label: 'Entier' },
                { value: '1', label: '1 décimale' },
                { value: '2', label: '2 décimales' },
                { value: '3', label: '3 décimales' },
                { value: '4', label: '4 décimales' }
            ], true);
            html += designer.propertyRow('Unité du résultat (optionnel)', 'resultUnit', shape.resultUnit || '', 'text');
            const fontOptions = [
                { value: 'Arial', label: 'Arial' },
                { value: 'Helvetica', label: 'Helvetica' },
                { value: 'Times New Roman', label: 'Times New Roman' },
                { value: 'Verdana', label: 'Verdana' },
                { value: 'Georgia', label: 'Georgia' },
                { value: 'monospace', label: 'Monospace' }
            ];
            const weightOptions = [
                { value: 'normal', label: 'Normal' },
                { value: 'bold', label: 'Gras' },
                { value: '300', label: 'Léger' },
                { value: '500', label: 'Moyen' },
                { value: '700', label: 'Semi-gras' },
                { value: '900', label: 'Extra-gras' }
            ];
            const styleOptions = [
                { value: 'normal', label: 'Normal' },
                { value: 'italic', label: 'Italique' },
                { value: 'oblique', label: 'Oblique' }
            ];
            const anchorOptions = [
                { value: 'start', label: 'Gauche' },
                { value: 'middle', label: 'Centré' },
                { value: 'end', label: 'Droite' }
            ];
            html += `<h4>Textes - Parents</h4>`;
            html += designer.propertyRow('Taille (px)', 'parentFontSize', shape.parentFontSize || 14, 'number', 8, 72, 1);
            html += designer.propertySelectRow('Police', 'parentFontFamily', shape.parentFontFamily || 'Segoe UI', fontOptions, true);
            html += designer.propertySelectRow('Graisse', 'parentFontWeight', shape.parentFontWeight || 'normal', weightOptions, true);
            html += designer.propertySelectRow('Style', 'parentFontStyle', shape.parentFontStyle || 'normal', styleOptions, true);
            html += designer.propertySelectRow('Alignement', 'parentTextAnchor', shape.parentTextAnchor || 'start', anchorOptions, true);
            html += designer.propertyColorRow('Couleur', 'parentTextColor', shape.parentTextColor || '#e0e0e0');
            html += `<h4>Textes - Enfants</h4>`;
            html += designer.propertyRow('Taille (px)', 'childFontSize', shape.childFontSize || 14, 'number', 8, 72, 1);
            html += designer.propertySelectRow('Police', 'childFontFamily', shape.childFontFamily || 'Segoe UI', fontOptions, true);
            html += designer.propertySelectRow('Graisse', 'childFontWeight', shape.childFontWeight || 'normal', weightOptions, true);
            html += designer.propertySelectRow('Style', 'childFontStyle', shape.childFontStyle || 'normal', styleOptions, true);
            html += designer.propertySelectRow('Alignement', 'childTextAnchor', shape.childTextAnchor || 'start', anchorOptions, true);
            html += designer.propertyColorRow('Couleur', 'childTextColor', shape.childTextColor || '#e0e0e0');
            html += designer.propertyRow('Titre', 'title', shape.title || '', 'text');
            html += designer.propertyCheckboxRow('Afficher le bandeau', 'showHeader', shape.showHeader !== false);
            html += `</div>`;
        }
        
        // === Fill (for shapes that have fill) ===
        if (['rectangle', 'ellipse', 'polygon'].includes(shape.type) && !['historianChart', 'alarmBanner'].includes(shape.componentType)) {
            html += `<div class="property-group"><h4>Fond</h4>`;
            
            // Fill type selector
            const fillType = (shape.fillType || 'solid').replace('-gradient', '');
            html += designer.propertyStyleChoices('Type', 'fillType', fillType, designer.getFillStyleOptions());
            
            if (fillType === 'solid') {
                html += designer.propertyColorRow('Couleur', 'fill', shape.fill || '#3498db');
            } else {
                html += designer.propertyGradientControls(shape);
                // Gradient properties
                html += designer.propertyColorRow('Couleur 1', 'gradientColor1', shape.gradientColor1 || '#3498db');
                html += designer.propertyColorRow('Couleur 2', 'gradientColor2', shape.gradientColor2 || '#e74c3c');
                
            }
            
            const fillOp = shape.fillOpacity !== undefined ? shape.fillOpacity : 1;
            html += designer.propertyRow('Opacité fond', 'fillOpacity', fillOp, 'range', 0, 1, 0.1);
            html += `</div>`;
        }
        
        // === Stroke ===
        if (['rectangle', 'ellipse', 'line', 'polygon'].includes(shape.type) && !['historianChart', 'alarmBanner'].includes(shape.componentType)) {
            html += `<div class="property-group"><h4>Contour</h4>`;
            html += designer.propertyColorRow('Couleur', 'stroke', shape.stroke || '#2c3e50');
            html += designer.propertyRow('Épaisseur', 'strokeWidth', shape.strokeWidth ?? 2, 'number', 0, 50, 0.5);
            
            // Stroke style
            const dashValue = shape.strokeDasharray || 'none';
            html += designer.propertyStrokeStyleControls(dashValue, '', shape.strokeWidth);
            
            // Fin de ligne (pour les lignes et chemins ouverts)
            if (['line'].includes(shape.type)) {
                const capValue = shape.strokeLinecap || 'round';
                html += designer.propertyStyleChoices('Extrémités', 'strokeLinecap', capValue, designer.getStrokeStyleOptions('strokeLinecap'));
            }
            
            // Jointure de ligne (pour les formes avec coins)
            if (['rectangle', 'polygon'].includes(shape.type)) {
                const joinValue = shape.strokeLinejoin || 'miter';
                html += designer.propertyStyleChoices('Jointures', 'strokeLinejoin', joinValue, designer.getStrokeStyleOptions('strokeLinejoin'));
            }
            html += `</div>`;
        }
        
        // === Text properties ===
        if (shape.type === 'text') {
            html += `<div class="property-group"><h4>Texte</h4>`;
            html += `<div class="property-row">
                <label>Contenu</label>
                <textarea id="prop-text" class="flex-1">${shape.text}</textarea>
            </div>`;
            html += designer.propertyRow('Taille', 'fontSize', shape.fontSize || 24, 'number', 8, 144, 1);
            html += designer.propertySelectRow('Police', 'fontFamily', shape.fontFamily || 'Arial', [
                { value: 'Arial', label: 'Arial' },
                { value: 'Helvetica', label: 'Helvetica' },
                { value: 'Times New Roman', label: 'Times New Roman' },
                { value: 'Courier New', label: 'Courier New' },
                { value: 'Verdana', label: 'Verdana' },
                { value: 'Georgia', label: 'Georgia' },
                { value: 'monospace', label: 'Monospace' }
            ], true);
            html += designer.propertySelectRow('Graisse', 'fontWeight', shape.fontWeight || 'normal', [
                { value: 'normal', label: 'Normal' },
                { value: 'bold', label: 'Gras' },
                { value: '100', label: 'Très fin' },
                { value: '300', label: 'Léger' },
                { value: '500', label: 'Moyen' },
                { value: '700', label: 'Semi-gras' },
                { value: '900', label: 'Extra-gras' }
            ], true);
            html += designer.propertySelectRow('Style', 'fontStyle', shape.fontStyle || 'normal', [
                { value: 'normal', label: 'Normal' },
                { value: 'italic', label: 'Italique' },
                { value: 'oblique', label: 'Oblique' }
            ], true);
            html += designer.propertySelectRow('Alignement', 'textAnchor', shape.textAnchor || 'start', [
                { value: 'start', label: 'Gauche' },
                { value: 'middle', label: 'Centré' },
                { value: 'end', label: 'Droite' }
            ], true);
            html += designer.propertyColorRow('Couleur', 'fill', shape.fill || '#2c3e50');
            html += `</div>`;
        }
        
        // === Image properties ===
        if (shape.type === 'image') {
            html += `<div class="property-group"><h4>Image</h4>`;
            html += `<div class="property-row">
                <label>Changer l'image</label>
                <button id="change-image-btn" class="flex-1">Sélectionner...</button>
            </div>`;
            // Un fond issu d'un import DXF garde sa recette : on peut le refaire avec d'autres
            // réglages ou depuis un nouvel indice du plan, au même cadre.
            if (shape.dxfImport) {
                html += `<div class="property-row">
                    <label>Plan DXF</label>
                    <button id="reimport-dxf-btn" class="flex-1">Réimporter...</button>
                </div>`;
            }
            html += designer.propertySelectRow('Aspect', 'preserveAspectRatio', shape.preserveAspectRatio || 'xMidYMid meet', [
                { value: 'none', label: 'Étirer' },
                { value: 'xMidYMid meet', label: 'Ajuster (garder proportions)' },
                { value: 'xMidYMid slice', label: 'Remplir (rogner)' }
            ], true);
            html += `</div>`;
            if (shape.dxfImport && DesignerDxfExport.canExport(shape)) {
                html += `<section class="property-group">
                    <h4>Export du fond DXF</h4>
                    <div class="dxf-export-actions">
                        <button type="button" id="export-dxf-svg">Exporter en SVG</button>
                        <button type="button" id="export-dxf-png">Exporter en PNG…</button>
                    </div>
                </section>`;
            }
        }
        
        // === Arc properties ===
        if (shape.type === 'arc') {
            html += `<div class="property-group"><h4>Arc</h4>`;
            html += designer.propertyRow('Angle début', 'startAngle', shape.startAngle || 0, 'number', 0, 360, 5);
            html += designer.propertyRow('Angle fin', 'endAngle', shape.endAngle || 90, 'number', 0, 360, 5);
            html += designer.propertyColorRow('Couleur fond', 'fill', shape.fill || 'none');
            const fillOp = shape.fillOpacity !== undefined ? shape.fillOpacity : 1;
            html += designer.propertyRow('Opacité fond', 'fillOpacity', fillOp, 'range', 0, 1, 0.1);
            html += designer.propertyColorRow('Couleur contour', 'stroke', shape.stroke || '#f39c12');
            html += designer.propertyRow('Épaisseur', 'strokeWidth', shape.strokeWidth ?? 2, 'number', 0, 50, 0.5);
            
            const dashValue = shape.strokeDasharray || 'none';
            html += designer.propertyStrokeStyleControls(dashValue, '', shape.strokeWidth);
            
            const capValue = shape.strokeLinecap || 'butt';
            html += designer.propertyStyleChoices('Extrémités', 'strokeLinecap', capValue, designer.getStrokeStyleOptions('strokeLinecap'));
            html += `</div>`;
        }
        
        // === Button properties ===
        if (shape.type === 'button') {
            html += `<div class="property-group"><h4>Bouton</h4>`;
            html += `<div class="property-row">
                <label>Texte</label>
                <input type="text" id="prop-text" value="${shape.text}" class="flex-1">
            </div>`;
            html += designer.propertyRow('Taille texte', 'fontSize', shape.fontSize || 14, 'number', 8, 72, 1);
            html += designer.propertySelectRow('Police', 'fontFamily', shape.fontFamily || 'Arial', [
                { value: 'Arial', label: 'Arial' },
                { value: 'Helvetica', label: 'Helvetica' },
                { value: 'Verdana', label: 'Verdana' },
                { value: 'sans-serif', label: 'Sans-serif' }
            ], true);
            html += designer.propertySelectRow('Graisse', 'fontWeight', shape.fontWeight || 'normal', [
                { value: 'normal', label: 'Normal' },
                { value: 'bold', label: 'Gras' }
            ], true);
            html += designer.propertyColorRow('Couleur fond', 'fill', shape.fill || '#3498db');
            const fillOp2 = shape.fillOpacity !== undefined ? shape.fillOpacity : 1;
            html += designer.propertyRow('Opacité fond', 'fillOpacity', fillOp2, 'range', 0, 1, 0.1);
            html += designer.propertyColorRow('Couleur texte', 'textColor', shape.textColor || '#ffffff');
            html += designer.propertyColorRow('Contour', 'stroke', shape.stroke || '#2980b9');
            html += designer.propertyRow('Épaisseur contour', 'strokeWidth', shape.strokeWidth ?? 2, 'number', 0, 10, 0.5);
            html += designer.propertyRow('Coins arrondis', 'cornerRadius', shape.cornerRadius || 4, 'number', 0, 50, 1);
            html += `</div>`;
        }
        
        // === Checkbox properties ===
        if (shape.type === 'checkbox') {
            html += `<div class="property-group"><h4>Case à cocher</h4>`;
            html += designer.propertyCheckboxRow('Cochée', 'checked', shape.checked || false);
            html += `<div class="property-row">
                <label>Libellé</label>
                <input type="text" id="prop-label" value="${shape.label}" class="flex-1">
            </div>`;
            html += designer.propertyRow('Taille texte', 'fontSize', shape.fontSize || 14, 'number', 8, 72, 1);
            html += designer.propertySelectRow('Police', 'fontFamily', shape.fontFamily || 'Arial', [
                { value: 'Arial', label: 'Arial' },
                { value: 'Helvetica', label: 'Helvetica' },
                { value: 'Verdana', label: 'Verdana' },
                { value: 'sans-serif', label: 'Sans-serif' }
            ], true);
            html += designer.propertySelectRow('Graisse', 'fontWeight', shape.fontWeight || 'normal', [
                { value: 'normal', label: 'Normal' },
                { value: 'bold', label: 'Gras' }
            ], true);
            html += designer.propertyColorRow('Fond case', 'fill', shape.fill || '#ffffff');
            html += designer.propertyColorRow('Contour case', 'stroke', shape.stroke || '#2c3e50');
            html += designer.propertyRow('Épaisseur contour', 'strokeWidth', shape.strokeWidth ?? 2, 'number', 0, 10, 0.5);
            html += designer.propertyColorRow('Couleur coche', 'checkColor', shape.checkColor || '#27ae60');
            html += designer.propertyColorRow('Couleur texte', 'textColor', shape.textColor || '#2c3e50');
            html += designer.propertyRow('Espacement libellé', 'labelOffset', shape.labelOffset || 8, 'number', 0, 50, 1);
            html += `</div>`;
        }
        
        // === Affichage ===
        html += `<div class="property-group"><h4>Affichage</h4>`;
        const visibility = ['hidden', 'collapse'].includes(shape.visibility) ? 'hidden' : 'visible';
        html += designer.propertySelectRow('Visibilité statique', 'visibility', visibility, [
            { value: 'visible', label: 'Visible' },
            { value: 'hidden', label: 'Masquée' }
        ], true);
        html += designer.propertyRow('Opacité', 'opacity', shape.opacity || 1, 'range', 0, 1, 0.05);
        html += `</div>`;
        
        // Bouton de suppression
        html += `<button id="delete-shape-btn"><img src="icons/delete.svg" alt=""> Supprimer</button>`;
        
        panel.innerHTML = html;

        const symbolSourceName = panel.querySelector('#symbol-source-name');
        if (symbolSourceName) symbolSourceName.textContent = shape.viewName;
        if (shape.type === 'symbol') {
            this.renderSymbolTransformReset(panel, shape);
            this.renderSymbolSourceState(panel, shape);
            designer.renderSymbolTextProperties(panel, shape);
            this.symbolProperties.renderInstance(panel, shape);
            if (shape.faceplateId) {
                const instanceName = panel.querySelector('#faceplate-instance-name');
                if (instanceName) instanceName.textContent = shape.faceplateInstancePath || 'Aucune instance';
                panel.querySelector('#faceplate-change-instance')?.addEventListener('click', () => {
                    designer.getFaceplateEditor().changeInstance(shape);
                });
            }
        }

        if (shape.componentType === 'alarmBanner') {
            for (const key of ['alarmSeverities', 'alarmPath', 'alarmQuery']) {
                panel.querySelector(`#prop-${key}`).value = shape[key] ?? '';
            }
            window.DesignerAlarmColumns.mount(panel.querySelector('#alarm-banner-columns'), shape, () => {
                designer.saveState();
                designer.render();
            });
        }

        if (shape.componentType === 'drilldown') {
            document.getElementById('prop-sourcePath').value = shape.sourcePath || '';
        }
        
        // Configurer les écouteurs d'événements
        designer.setupPropertyListeners();
        if (shape.componentType === 'historianChart' && shape.sourceType === 'meter') {
            designer.loadHistorianMeterOptions();
        }
        if (shape.componentType === 'drilldown') {
            designer.loadPublishedCollectionOptions();
        }
        

        document.getElementById('delete-shape-btn').disabled = designer.isShapeLocked(shape);
        document.getElementById('delete-shape-btn').addEventListener('click', () => {
            designer.deleteShape();
        });
        
        const reimportDxfBtn = document.getElementById('reimport-dxf-btn');
        document.getElementById('export-dxf-svg')?.addEventListener('click', () => DesignerDxfExport.svg(shape));
        document.getElementById('export-dxf-png')?.addEventListener('click', () => DesignerDxfExport.png(shape));
        if (reimportDxfBtn) {
            reimportDxfBtn.title = `Dernier import : ${shape.dxfImport.sourceFile || 'fichier inconnu'}`;
            reimportDxfBtn.addEventListener('click', () => DesignerDxfImport.reimport(designer, designer.selectedShape));
        }

        // Gestionnaire pour le bouton de changement d'image
        const changeImageBtn = document.getElementById('change-image-btn');
        if (changeImageBtn) {
            changeImageBtn.addEventListener('click', () => {
                designer.openImageDialog((imageData) => {
                    if (imageData) {
                        designer.selectedShape.imageData = imageData;
                        // Une image choisie manuellement ne provient plus de la recette DXF.
                        delete designer.selectedShape.dxfImport;
                        designer.render();
                        designer.saveState();
                        designer.updatePropertiesPanel();
                    }
                });
            });
        }
    }

    renderSymbolTransformReset(panel, instance) {
        const button = panel.querySelector('#reset-symbol-transform');
        if (!button) return;
        const designer = this.designer;
        const view = designer.symbolEngine.views.get(instance.viewName);
        if (!view || typeof view.then === 'function' || view.missingSymbol) {
            button.disabled = true;
            button.title = 'Vue source indisponible';
            return;
        }

        const transform = designer.symbolEngine.getInstanceTransform(instance, view);
        const hasValidSourceSize = Number.isFinite(transform.sourceWidth) && transform.sourceWidth > 0
            && Number.isFinite(transform.sourceHeight) && transform.sourceHeight > 0;
        if (!hasValidSourceSize) {
            button.disabled = true;
            button.title = 'Dimensions de la vue source invalides';
            return;
        }

        button.disabled = false;
        button.addEventListener('click', () => {
            if (designer.selectedShape !== instance) return;
            instance.width = transform.sourceWidth;
            instance.height = transform.sourceHeight;
            instance.rotation = 0;
            designer.saveState();
            designer.render();
            designer.updatePropertiesPanel();
        });
    }

    renderSymbolSourceState(panel, instance) {
        const container = panel.querySelector('#symbol-source-state');
        if (!container) return;
        const view = this.designer.symbolEngine.views.get(instance.viewName);
        if (!view) return;
        if (!view.missingSymbol) {
            this.renderSymbolTabSelector(container, instance, view);
            return;
        }
        const status = document.createElement('p');
        status.className = 'symbol-missing-status';
        status.textContent = 'Symbole introuvable';
        status.setAttribute('role', 'status');
        const replace = document.createElement('button');
        replace.type = 'button';
        replace.className = 'symbol-replace-command';
        replace.title = 'Choisir un symbole de remplacement';
        const icon = document.createElement('img');
        icon.src = 'icons/symbol.svg';
        icon.alt = '';
        const label = document.createElement('span');
        label.textContent = 'Remplacer le symbole';
        replace.append(icon, label);
        replace.addEventListener('click', async () => {
            replace.disabled = true;
            try {
                await this.replaceMissingSymbol(instance);
            } finally {
                replace.disabled = false;
            }
        });
        container.append(status, replace);
    }

    renderSymbolTabSelector(container, instance, view) {
        const designer = this.designer;
        const tabs = view.tabs || [{ id: 'main', name: 'Standard', shapes: view.shapes }];
        const row = document.createElement('div');
        row.className = 'property-row';
        const label = document.createElement('label');
        label.htmlFor = 'symbol-tab-choice';
        label.textContent = 'État';
        const select = document.createElement('select');
        select.id = 'symbol-tab-choice';
        for (const tab of [{ id: '', name: `Par défaut (${designer.symbolEngine.resolveTab(view).name})` }, ...tabs]) {
            const option = document.createElement('option');
            option.value = tab.id;
            option.textContent = tab.name;
            select.appendChild(option);
        }
        const missing = instance.tabId && !tabs.some(tab => tab.id === instance.tabId);
        select.value = missing ? '' : instance.tabId || '';
        select.addEventListener('change', () => {
            if ((instance.tabId || '') === select.value) return;
            if (select.value) instance.tabId = select.value;
            else delete instance.tabId;
            designer.saveState();
            designer.render();
            designer.updatePropertiesPanel();
        });
        row.append(label, select);
        container.appendChild(row);
        const definition = (designer.availableFaceplates || []).find(item => item.id === instance.faceplateId);
        const inherited = definition?.stateBinding;
        if (inherited?.rules?.length || (inherited?.expression || inherited?.variable)?.trim()) {
            select.disabled = true;
            const notice = document.createElement('p');
            notice.textContent = DesignerSymbolPanelApi.tr('inherited', 'État piloté par la faceplate : {rules}', { rules: inherited.rules?.length ? inherited.rules.map(rule => `${rule.state} : ${rule.expression}`).join(' ; ') : inherited.expression || inherited.variable });
            const open = document.createElement('a');
            open.href = `/viewer/designer.html?faceplate=${encodeURIComponent(definition.id)}`;
            open.textContent = DesignerSymbolPanelApi.tr('edit', 'Modifier la faceplate');
            container.append(notice, open);
        } else {
            this.symbolProperties.renderStateBinding(container, instance, null, view);
        }
        if (missing) {
            const warning = document.createElement('p');
            warning.className = 'symbol-missing-status';
            warning.setAttribute('role', 'status');
            warning.textContent = 'État introuvable : affichage par défaut';
            container.appendChild(warning);
        }
    }

    async replaceMissingSymbol(instance) {
        const designer = this.designer;
        const engine = designer.symbolEngine;
        const originalName = instance.viewName;
        const isCurrent = () => designer.symbolEngine === engine && designer.selectedShape === instance
            && instance.viewName === originalName && !designer.isReplacingView;
        try {
            const view = await designer.chooseSymbolView();
            if (!view || !isCurrent() || view.name === designer.viewName) return false;
            const definition = await engine.loadView(view.name, [designer.viewName]);
            if (!isCurrent()) return false;
            if (definition.missingSymbol) throw new Error(`Symbole introuvable : ${view.name}`);
            Object.assign(instance, engine.getReplacementInstance(instance, view.name));
            designer.saveState();
            designer.render();
            designer.updatePropertiesPanel();
            designer.updateExplorer();
            designer.updateStatus(`Symbole remplacé : ${originalName} → ${view.name}`);
            return true;
        } catch (error) {
            await modal.error(`Impossible de remplacer le symbole : ${error.message}`);
            return false;
        }
    }

    renderSymbolTextProperties(panel, instance) {
        const designer = this.designer;
        const fields = designer.getSymbolTextFields(instance.viewName, instance.tabId);
        if (fields.length === 0) return;
        const group = document.createElement('div');
        group.className = 'property-group symbol-text-overrides';
        const heading = document.createElement('h4');
        heading.textContent = 'Textes substituables';
        group.appendChild(heading);
        const description = document.createElement('p');
        description.className = 'symbol-text-overrides-description';
        description.textContent = 'Valeurs fixes pour cette instance ; elles remplacent toute acquisition du texte.';
        group.appendChild(description);
        const overrides = instance.textOverrides || {};
        fields.forEach((field, index) => {
            const row = document.createElement('div');
            row.className = 'property-row symbol-text-override-row';
            const label = document.createElement('label');
            const inputId = `symbol-text-override-${index}`;
            label.htmlFor = inputId;
            label.textContent = field.label;
            const input = document.createElement('input');
            input.type = 'text';
            input.id = inputId;
            input.value = Object.prototype.hasOwnProperty.call(overrides, field.id)
                ? String(overrides[field.id])
                : field.text;
            input.addEventListener('input', () => {
                instance.textOverrides ||= {};
                instance.textOverrides[field.id] = input.value;
                designer.render();
            });
            input.addEventListener('change', () => designer.saveState());
            const reset = document.createElement('button');
            reset.type = 'button';
            reset.className = 'symbol-text-override-reset';
            reset.title = 'Rétablir le texte de la vue source';
            reset.setAttribute('aria-label', `Rétablir ${field.label}`);
            reset.disabled = !Object.prototype.hasOwnProperty.call(overrides, field.id);
            const icon = document.createElement('img');
            icon.src = 'icons/undo.svg';
            icon.alt = '';
            reset.appendChild(icon);
            reset.addEventListener('click', () => {
                if (!instance.textOverrides) return;
                delete instance.textOverrides[field.id];
                if (Object.keys(instance.textOverrides).length === 0) delete instance.textOverrides;
                designer.saveState();
                designer.render();
                designer.updatePropertiesPanel();
            });
            row.append(label, input, reset);
            group.appendChild(row);
        });
        const sourceName = panel.querySelector('#symbol-source-name');
        const positionGroup = sourceName?.closest('.property-group');
        if (positionGroup) positionGroup.after(group);
        else panel.prepend(group);
    }

    updateBindingsTab(panel) {
        const designer = this.designer;
        const shape = designer.selectedShape;
        let html = this.rotationAnimationControls(shape, 'binding-');
        
        html += `<div class="property-group"><h4>Bindings de données</h4>`;
        html += `<p style="font-size: 11px; color: #7f8c8d; margin-bottom: 10px;">Lier les propriétés à des variables du contexte</p>`;
        
        // Liste des bindings existants
        const bindings = shape.bindings || {};
        const propertyLabel = prop => {
            if (prop === 'rotationRpm') return 'Vitesse de rotation (tr/min)';
            return prop === 'tabId' ? 'state' : prop;
        };
        const bindableProps = designer.getBindableProperties(shape);
        const faceplateEditor = designer.activeFaceplate ? designer.getFaceplateEditor() : null;
        const faceplateMode = Boolean(faceplateEditor?.definition);
        const mappedProperties = new Set((faceplateEditor?.definition?.mappings || [])
            .filter(mapping => mapping.shapeId === shape.id).map(mapping => mapping.property));
        if (faceplateMode) html += faceplateEditor.mappingEditor(shape, bindableProps);
        
        if (Object.keys(bindings).length > 0) {
            html += `<div style="margin-bottom: 12px;">`;
            Object.entries(bindings).forEach(([prop, binding]) => {
                html += `<div style="background: #f8f9fa; padding: 8px; margin-bottom: 6px; border-radius: 4px; display: flex; align-items: center; gap: 8px;">`;
                html += `<span style="flex: 1; font-size: 12px;"><strong>${propertyLabel(prop)}</strong> ← ${this.escapeBindingSource(String(binding.variable || binding.expression || ''))}${binding.type === 'colorSteps' ? ` (${(binding.steps?.length || 0) + 1} paliers)` : ''}</span>`;
                html += `<button class="btn-edit-binding" data-prop="${prop}"${mappedProperties.has(prop) ? ' disabled title="Mapping IS prioritaire"' : ''} style="background: #f39c12; color: white; border: none; padding: 4px 8px; border-radius: 3px; cursor: pointer; font-size: 11px;">✎ Modifier</button>`;
                html += `<button class="btn-remove-binding" data-prop="${prop}" style="background: #e74c3c; color: white; border: none; padding: 4px 8px; border-radius: 3px; cursor: pointer; font-size: 11px;">×</button>`;
                html += `</div>`;
            });
            html += `</div>`;
        } else {
            html += `<p style="font-size: 11px; color: #95a5a6; font-style: italic; margin-bottom: 10px;">Aucun binding défini</p>`;
        }
        
        html += `<div class="property-row">`;
        html += `<label>Propriété</label>`;
        html += `<select id="binding-property" class="flex-1">`;
        html += `<option value="">Sélectionner...</option>`;
        bindableProps.forEach(prop => {
            html += `<option value="${prop}"${mappedProperties.has(prop) ? ' disabled' : ''}>${propertyLabel(prop)}${mappedProperties.has(prop) ? ' (mapping IS)' : ''}</option>`;
        });
        html += `</select>`;
        html += `</div>`;
        
        html += `<div class="property-row">`;
        html += `<label>Expression ou Variable</label>`;
        html += `<button type="button" class="expression-help-command" data-help-guide="designer.expressions" aria-controls="contextHelpPanel" aria-expanded="false" title="${DesignerSymbolPanelApi.tr('expressionHelp', 'Aide sur les expressions')}" aria-label="${DesignerSymbolPanelApi.tr('expressionHelp', 'Aide sur les expressions')}">?</button>`;
        html += `<input type="text" id="binding-variable" autocomplete="off" placeholder="temp.value * 1.8 + 32 ou monitoring.temperature" class="flex-1">`;
        html += `</div>`;
        html += `<p style="font-size: 10px; color: #95a5a6; margin-top: 4px; margin-bottom: 8px;">💡 Opérateurs: + - * / % == != < > <= >= && || ! ( )</p>`;
        html += '<div id="color-binding-editor"></div>';
        
        html += `<button id="add-binding-btn" style="width: 100%; padding: 8px; background: #3498db; color: white; border: none; border-radius: 4px; cursor: pointer; margin-top: 8px;" data-editing="">Ajouter binding</button>`;
        html += `<button id="cancel-binding-btn" style="width: 100%; padding: 6px; background: #95a5a6; color: white; border: none; border-radius: 4px; cursor: pointer; margin-top: 4px; display: none;">Annuler</button>`;
        html += `</div>`;
        
        // Section Évènements/Actions
        html += `<div class="property-group"><h4>Évènements & Actions</h4>`;
        html += `<p style="font-size: 11px; color: #7f8c8d; margin-bottom: 10px;">Déclencher des actions en réponse aux interactions utilisateur</p>`;
        
        const events = shape.events || [];
        
        if (events.length > 0) {
            events.forEach((evt, idx) => {
                const eventLabels = {click: 'Clic', contextmenu: 'Clic droit', dblclick: 'Double-clic', mouseenter: 'Survol', mouseleave: 'Sortie'};
                const actionLabels = {set_variable: 'Affecter', toggle_variable: 'Inverser', open_view: 'Ouvrir vue', close_view: 'Fermer vue', show_dialog: 'Dialogue'};
                
                html += `<div style="background: #f8f9fa; padding: 8px; margin-bottom: 6px; border-radius: 4px;">`;
                html += `<div style="display: flex; justify-content: space-between; align-items: center; margin-bottom: 4px; gap: 6px;">`;
                html += `<span style="flex: 1; font-size: 12px; font-weight: 600;">${eventLabels[evt.event] || evt.event} → ${actionLabels[evt.action?.type] || evt.action?.type}</span>`;
                html += `<button class="btn-edit-event" data-index="${idx}" style="background: #f39c12; color: white; border: none; padding: 2px 6px; border-radius: 3px; cursor: pointer; font-size: 10px;">✎</button>`;
                html += `<button class="btn-remove-event" data-index="${idx}" style="background: #e74c3c; color: white; border: none; padding: 2px 6px; border-radius: 3px; cursor: pointer; font-size: 10px;">×</button>`;
                html += `</div>`;
                
                // Afficher les détails de l'action
                if (evt.action?.type === 'set_variable' || evt.action?.type === 'toggle_variable') {
                    html += `<div style="font-size: 11px; color: #7f8c8d;">Variable: ${evt.action.variable}</div>`;
                    if (evt.action.value !== undefined) {
                        html += `<div style="font-size: 11px; color: #7f8c8d;">Valeur: ${JSON.stringify(evt.action.value)}</div>`;
                    }
                } else if (evt.action?.type === 'open_view') {
                    html += `<div style="font-size: 11px; color: #7f8c8d;">Vue: ${evt.action.view}</div>`;
                } else if (evt.action?.type === 'show_dialog') {
                    html += `<div style="font-size: 11px; color: #7f8c8d;">Message: ${evt.action.message}</div>`;
                }
                
                html += `</div>`;
            });
        } else {
            html += `<p style="font-size: 11px; color: #95a5a6; font-style: italic; margin-bottom: 10px;">Aucun évènement/action défini</p>`;
        }
        
        html += `<div class="property-row">`;
        html += `<label>Évènement</label>`;
        html += `<select id="event-trigger" class="flex-1">`;
        html += `<option value="">Sélectionner...</option>`;
        html += `<option value="click">Clic</option>`;
        html += `<option value="contextmenu">Clic droit</option>`;
        html += `<option value="dblclick">Double-clic</option>`;
        html += `<option value="mouseenter">Survol (entrée)</option>`;
        html += `<option value="mouseleave">Survol (sortie)</option>`;
        html += `</select>`;
        html += `</div>`;
        
        html += `<div class="property-row">`;
        html += `<label>Action</label>`;
        html += `<select id="event-action-type" class="flex-1">`;
        html += `<option value="">Sélectionner...</option>`;
        html += `<option value="set_variable">Affecter une variable</option>`;
        html += `<option value="toggle_variable">Inverser un booléen</option>`;
        html += `<option value="open_view">Ouvrir une vue</option>`;
        html += `<option value="close_view">Fermer la vue</option>`;
        html += `<option value="show_dialog">Afficher un dialogue</option>`;
        html += `</select>`;
        html += `</div>`;
        
        html += `<div id="event-action-params" style="margin-top: 10px;"></div>`;
        
        html += `<button id="add-event-btn" style="width: 100%; padding: 8px; background: #9b59b6; color: white; border: none; border-radius: 4px; cursor: pointer; margin-top: 8px;" data-editing="">Ajouter évènement</button>`;
        html += `<button id="cancel-event-btn" style="width: 100%; padding: 6px; background: #95a5a6; color: white; border: none; border-radius: 4px; cursor: pointer; margin-top: 4px; display: none;">Annuler</button>`;
        html += `</div>`;
        
        panel.innerHTML = html;
        faceplateEditor?.setupMappingEditor(panel, shape, bindableProps);
        const bindingInput = panel.querySelector('#binding-variable');
        if (bindingInput) {
            const model = designer.getTabsController().model;
            bindingInput.parentElement.appendChild(DesignerBindingPickerApi.browseButton(bindingInput,
                () => this.symbolProperties.variables(), {
                    title: 'Parcourir les variables du binding',
                    isCurrent: () => designer.selectedShape === shape && designer.getTabsController().model === model && bindingInput.isConnected,
                    apply: expression => { bindingInput.value = expression; bindingInput.focus(); }
                }));
        }
        this.colorBindings.mount(panel, shape);
        
        // Configurer les écouteurs pour les bindings
        designer.setupBindingsListeners();
        this.setupRotationAnimationListeners(shape, 'binding-', panel);
    }

    rotationSpeedSource(shape) {
        const binding = shape.bindings?.rotationRpm;
        return String(binding?.expression ?? binding?.variable ?? shape.rotationRpm ?? 0);
    }

    escapeBindingSource(value) {
        return value.replaceAll('&', '&amp;').replaceAll('<', '&lt;')
            .replaceAll('>', '&gt;').replaceAll('"', '&quot;');
    }

    rotationPivotIsCentered(shape) {
        return shape.rotationPivotCentered ?? ((shape.rotationPivotX ?? 50) === 50
            && (shape.rotationPivotY ?? 50) === 50);
    }

    rotationAnimationControls(shape, prefix = '') {
        const centered = this.rotationPivotIsCentered(shape);
        const speed = this.escapeBindingSource(this.rotationSpeedSource(shape));
        return '<div class="property-group"><h4>Animation de rotation</h4>'
            + this.propertyRow('Vitesse (tr/min)', prefix + 'rotationRpm', speed, 'text')
            + this.propertyCheckboxRow('Pivot central', prefix + 'rotationPivotCentered', centered)
            + '<div id="prop-' + prefix + 'rotationCustomPivot"' + (centered ? ' hidden' : '') + '>'
            + this.propertyRow('Pivot horizontal (%)', prefix + 'rotationPivotX', shape.rotationPivotX ?? 50, 'number', 0, 100, 'any')
            + this.propertyRow('Pivot vertical (%)', prefix + 'rotationPivotY', shape.rotationPivotY ?? 50, 'number', 0, 100, 'any')
            + '</div></div>';
    }

    setupRotationAnimationListeners(shape, prefix = '', panel = null) {
        const designer = this.designer;
        const field = property => {
            const id = 'prop-' + prefix + property;
            return panel ? panel.querySelector('#' + id) : document.getElementById(id);
        };
        const other = property => document.getElementById('prop-' + (prefix ? '' : 'binding-') + property);
        const save = () => {
            designer.saveState();
            designer.render();
        };

        const speed = field('rotationRpm');
        const applySpeed = () => {
            if (designer.selectedShape !== shape) return;
            const source = speed.value.trim();
            const rpm = Number(source);
            if (Number.isFinite(rpm)) {
                shape.rotationRpm = rpm;
                if (shape.bindings) delete shape.bindings.rotationRpm;
            } else {
                // Une valeur non résolue laisse le rotor à l'arrêt jusqu'au premier relevé.
                shape.rotationRpm = 0;
                shape.bindings ??= {};
                shape.bindings.rotationRpm = { type: 'expression', expression: source };
            }
            speed.value = this.rotationSpeedSource(shape);
            const counterpart = other('rotationRpm');
            if (counterpart) counterpart.value = speed.value;
            save();
            designer.updatePropertiesPanel();
        };
        speed?.addEventListener('change', applySpeed);
        if (speed?.parentElement) {
            speed.parentElement.appendChild(this.symbolProperties.browseButton(
                speed, { name: 'la vitesse de rotation' }, applySpeed,
                () => designer.selectedShape === shape && speed.isConnected,
            ));
        }

        const centered = field('rotationPivotCentered');
        centered?.addEventListener('change', () => {
            if (designer.selectedShape !== shape) return;
            shape.rotationPivotCentered = centered.checked;
            const counterpart = other('rotationPivotCentered');
            if (counterpart) counterpart.checked = centered.checked;
            for (const section of [field('rotationCustomPivot'), other('rotationCustomPivot')]) {
                if (section) section.hidden = centered.checked;
            }
            save();
        });

        for (const property of ['rotationPivotX', 'rotationPivotY']) {
            const input = field(property);
            input?.addEventListener('change', () => {
                if (designer.selectedShape !== shape) return;
                const value = input.valueAsNumber;
                if (!Number.isFinite(value) || !input.validity.valid) {
                    input.value = shape[property] ?? 50;
                    return;
                }
                shape[property] = value;
                const counterpart = other(property);
                if (counterpart) counterpart.value = value;
                save();
            });
        }
    }

    getBindableProperties(shape) {
        const baseProps = ['x', 'y', 'opacity', 'visibility', 'fill', 'stroke', 'rotationRpm'];
        
        switch (shape.type) {
            case 'symbol':
                return [...baseProps, 'tabId'];
            case 'rectangle':
            case 'image':
            case 'button':
                return [...baseProps, 'width', 'height'];
            case 'ellipse':
                return [...baseProps, 'rx', 'ry'];
            case 'line':
                return [...baseProps, 'x1', 'y1', 'x2', 'y2'];
            case 'text':
                return [...baseProps, 'text', 'fontSize'];
            case 'checkbox':
                return [...baseProps, 'checked', 'label'];
            case 'arc':
                return [...baseProps, 'r', 'startAngle', 'endAngle'];
            case 'group':
                return ['opacity', 'visibility', 'rotationRpm'];
            default:
                return baseProps;
        }
    }

    setupBindingsListeners() {
        const designer = this.designer;
        // Bouton ajouter/modifier binding
        const addBindingBtn = document.getElementById('add-binding-btn');
        if (addBindingBtn) {
            addBindingBtn.addEventListener('click', () => {
                const property = document.getElementById('binding-property').value;
                const input = document.getElementById('binding-variable').value;
                const editingProp = addBindingBtn.dataset.editing;
                
                if (property && input) {
                    const mapping = designer.activeFaceplate && designer.getFaceplateEditor().definition?.mappings
                        ?.find(item => item.shapeId === designer.selectedShape.id && item.property === property);
                    if (mapping) {
                        designer.updateStatus(`Binding non modifié : ${property} possède un mapping IS prioritaire`);
                        return;
                    }
                    let binding;
                    try {
                        const isExpression = /[+\-*\/%<>=!&|()]/.test(input) || /^\s*["']/.test(input);
                        binding = this.colorBindings.read(input) || (isExpression
                            ? { expression: input, type: 'expression' } : { variable: input, type: 'direct' });
                    } catch (error) {
                        this.colorBindings.error(error.message);
                        return;
                    }
                    if (!designer.selectedShape.bindings) {
                        designer.selectedShape.bindings = {};
                    }
                    
                    // Si on est en mode édition, supprimer l'ancien binding si la propriété a changé
                    if (editingProp && editingProp !== property) {
                        delete designer.selectedShape.bindings[editingProp];
                    }
                    
                    designer.selectedShape.bindings[property] = binding;
                    
                    designer.updatePropertiesPanel();
                    designer.saveState();
                    designer.updateStatus(editingProp ? `Binding modifié: ${property} ← ${input}` : `Binding ajouté: ${property} ← ${input}`);
                } else {
                    alert('Veuillez remplir tous les champs');
                }
            });
        }
        
        // Bouton annuler édition binding
        const cancelBindingBtn = document.getElementById('cancel-binding-btn');
        if (cancelBindingBtn) {
            cancelBindingBtn.addEventListener('click', () => {
                // Réinitialiser les champs
                document.getElementById('binding-property').value = '';
                document.getElementById('binding-variable').value = '';
                this.colorBindings.reset();
                
                // Réinitialiser le bouton
                addBindingBtn.textContent = 'Ajouter binding';
                addBindingBtn.dataset.editing = '';
                addBindingBtn.style.background = '#3498db';
                cancelBindingBtn.style.display = 'none';
                
                designer.updateStatus('Édition annulée');
            });
        }
        
        // Boutons modifier binding
        const editBindingBtns = document.querySelectorAll('.btn-edit-binding');
        editBindingBtns.forEach(btn => {
            btn.addEventListener('click', () => {
                const prop = btn.dataset.prop;
                const binding = designer.selectedShape.bindings[prop];
                
                // Pré-remplir les champs
                document.getElementById('binding-property').value = prop;
                document.getElementById('binding-variable').value = binding.variable || binding.expression;
                this.colorBindings.load(binding);
                
                // Changer le bouton en mode édition
                addBindingBtn.textContent = 'Mettre à jour';
                addBindingBtn.dataset.editing = prop;
                addBindingBtn.style.background = '#f39c12';
                cancelBindingBtn.style.display = 'block';
                
                designer.updateStatus(`Édition du binding: ${prop}`);
            });
        });
        
        // Boutons supprimer binding
        const removeBindingBtns = document.querySelectorAll('.btn-remove-binding');
        removeBindingBtns.forEach(btn => {
            btn.addEventListener('click', () => {
                const prop = btn.dataset.prop;
                if (designer.selectedShape.bindings) {
                    delete designer.selectedShape.bindings[prop];
                    designer.updatePropertiesPanel();
                    designer.saveState();
                    designer.updateStatus(`Binding supprimé: ${prop}`);
                }
            });
        });
        
        // Gestionnaire de changement de type d'action
        const actionTypeSelect = document.getElementById('event-action-type');
        if (actionTypeSelect) {
            actionTypeSelect.addEventListener('change', () => {
                designer.updateEventActionParams(actionTypeSelect.value);
            });
        }
        
        // Bouton ajouter/modifier évènement
        const addEventBtn = document.getElementById('add-event-btn');
        if (addEventBtn) {
            addEventBtn.addEventListener('click', () => {
                const eventType = document.getElementById('event-trigger').value;
                const actionType = document.getElementById('event-action-type').value;
                const editingIndex = addEventBtn.dataset.editing;
                
                if (!eventType || !actionType) {
                    alert('Veuillez sélectionner un événement et une action');
                    return;
                }
                
                // Construire l'objet action selon le type
                const action = { type: actionType };
                
                if (actionType === 'set_variable') {
                    const variable = document.getElementById('action-variable')?.value;
                    const value = document.getElementById('action-value')?.value;
                    if (!variable) {
                        alert('Veuillez saisir le nom de la variable');
                        return;
                    }
                    action.variable = variable;
                    try {
                        action.value = JSON.parse(value);
                    } catch {
                        action.value = value; // Garder comme string si ce n'est pas du JSON
                    }
                } else if (actionType === 'toggle_variable') {
                    const variable = document.getElementById('action-variable')?.value;
                    if (!variable) {
                        alert('Veuillez saisir le nom de la variable booléenne');
                        return;
                    }
                    action.variable = variable;
                } else if (actionType === 'open_view') {
                    const view = document.getElementById('action-view')?.value;
                    if (!view) {
                        alert('Veuillez saisir le nom de la vue');
                        return;
                    }
                    action.view = view;
                } else if (actionType === 'show_dialog') {
                    const message = document.getElementById('action-message')?.value;
                    const title = document.getElementById('action-title')?.value;
                    if (!message) {
                        alert('Veuillez saisir le message');
                        return;
                    }
                    action.message = message;
                    action.title = title || 'Information';
                }
                
                if (!designer.selectedShape.events) {
                    designer.selectedShape.events = [];
                }
                
                const newEvent = {
                    event: eventType,
                    action: action
                };
                
                // Si on est en mode édition, remplacer l'événement existant
                if (editingIndex !== '') {
                    const idx = parseInt(editingIndex);
                    designer.selectedShape.events[idx] = newEvent;
                    designer.updateStatus(`Événement modifié: ${eventType} → ${actionType}`);
                } else {
                    // Sinon, ajouter un nouvel événement
                    designer.selectedShape.events.push(newEvent);
                    designer.updateStatus(`Événement ajouté: ${eventType} → ${actionType}`);
                }
                
                designer.updatePropertiesPanel();
                designer.saveState();
            });
        }
        
        // Bouton annuler édition événement
        const cancelEventBtn = document.getElementById('cancel-event-btn');
        if (cancelEventBtn) {
            cancelEventBtn.addEventListener('click', () => {
                // Réinitialiser les champs
                document.getElementById('event-trigger').value = '';
                document.getElementById('event-action-type').value = '';
                designer.updateEventActionParams('');
                
                // Réinitialiser le bouton
                addEventBtn.textContent = 'Ajouter évènement';
                addEventBtn.dataset.editing = '';
                addEventBtn.style.background = '#9b59b6';
                cancelEventBtn.style.display = 'none';
                
                designer.updateStatus('Édition annulée');
            });
        }
        
        // Boutons modifier événement
        const editEventBtns = document.querySelectorAll('.btn-edit-event');
        editEventBtns.forEach(btn => {
            btn.addEventListener('click', () => {
                const index = parseInt(btn.dataset.index);
                const evt = designer.selectedShape.events[index];
                
                // Pré-remplir les champs
                document.getElementById('event-trigger').value = evt.event;
                document.getElementById('event-action-type').value = evt.action.type;
                
                // Déclencher la mise à jour des paramètres
                designer.updateEventActionParams(evt.action.type);
                
                // Pré-remplir les paramètres spécifiques après un court délai pour que les champs soient créés
                setTimeout(() => {
                    if (evt.action.type === 'set_variable') {
                        if (document.getElementById('action-variable')) {
                            document.getElementById('action-variable').value = evt.action.variable || '';
                        }
                        if (document.getElementById('action-value')) {
                            document.getElementById('action-value').value = JSON.stringify(evt.action.value);
                        }
                    } else if (evt.action.type === 'toggle_variable') {
                        if (document.getElementById('action-variable')) {
                            document.getElementById('action-variable').value = evt.action.variable || '';
                        }
                    } else if (evt.action.type === 'open_view') {
                        if (document.getElementById('action-view')) {
                            document.getElementById('action-view').value = evt.action.view || '';
                        }
                    } else if (evt.action.type === 'show_dialog') {
                        if (document.getElementById('action-title')) {
                            document.getElementById('action-title').value = evt.action.title || '';
                        }
                        if (document.getElementById('action-message')) {
                            document.getElementById('action-message').value = evt.action.message || '';
                        }
                    }
                }, 10);
                
                // Changer le bouton en mode édition
                addEventBtn.textContent = 'Mettre à jour';
                addEventBtn.dataset.editing = index.toString();
                addEventBtn.style.background = '#f39c12';
                cancelEventBtn.style.display = 'block';
                
                designer.updateStatus(`Édition de l'événement #${index + 1}`);
            });
        });
        
        // Boutons supprimer évènement
        const removeEventBtns = document.querySelectorAll('.btn-remove-event');
        removeEventBtns.forEach(btn => {
            btn.addEventListener('click', () => {
                const index = parseInt(btn.dataset.index);
                if (designer.selectedShape.events) {
                    designer.selectedShape.events.splice(index, 1);
                    designer.updatePropertiesPanel();
                    designer.saveState();
                    designer.updateStatus('Évènement supprimé');
                }
            });
        });
    }

    updateEventActionParams(actionType) {
        const designer = this.designer;
        const container = document.getElementById('event-action-params');
        if (!container) return;
        
        // Nettoyer les anciens autocompletes
        designer.clearAutocompletes();
        
        let html = '';
        
        if (actionType === 'set_variable') {
            html += `<div class="property-row">`;
            html += `<label>Variable</label>`;
            html += `<div style="position: relative; flex: 1;">`;
            html += `<input type="text" id="action-variable" placeholder="ex: monitoring.temperature" class="flex-1" style="width: 100%;">`;
            html += `</div>`;
            html += `</div>`;
            html += `<div class="property-row">`;
            html += `<label>Valeur</label>`;
            html += `<input type="text" id="action-value" placeholder="42 ou \"texte\" ou true" class="flex-1">`;
            html += `</div>`;
            html += `<p style="font-size: 10px; color: #95a5a6; margin-top: 4px;">💡 Valeur JSON: nombre, string "...", booléen true/false</p>`;
        } else if (actionType === 'toggle_variable') {
            html += `<div class="property-row">`;
            html += `<label>Variable booléenne</label>`;
            html += `<div style="position: relative; flex: 1;">`;
            html += `<input type="text" id="action-variable" placeholder="ex: pump.enabled" class="flex-1" style="width: 100%;">`;
            html += `</div>`;
            html += `</div>`;
            html += `<p style="font-size: 10px; color: #95a5a6; margin-top: 4px;">💡 Inverse true ↔ false</p>`;
        } else if (actionType === 'open_view') {
            html += `<div class="property-row">`;
            html += `<label>Vue à ouvrir</label>`;
            html += `<select id="action-view" class="flex-1" style="padding: 6px; border: 1px solid #bdc3c7; border-radius: 3px;">`;
            html += `<option value="">-- Sélectionner une vue --</option>`;
            
            // Ajouter toutes les vues disponibles
            if (designer.availableViews && designer.availableViews.length > 0) {
                designer.availableViews.forEach(view => {
                    html += `<option value="${view.filename}">${view.title} (${view.filename})</option>`;
                });
            }
            
            html += `</select>`;
            html += `</div>`;
        } else if (actionType === 'show_dialog') {
            html += `<div class="property-row">`;
            html += `<label>Titre</label>`;
            html += `<input type="text" id="action-title" placeholder="Information" class="flex-1">`;
            html += `</div>`;
            html += `<div class="property-row">`;
            html += `<label>Message</label>`;
            html += `<input type="text" id="action-message" placeholder="Texte du message" class="flex-1">`;
            html += `</div>`;
        }
        // close_view n'a pas de paramètres
        
        container.innerHTML = html;
        
        if (actionType === 'set_variable' || actionType === 'toggle_variable') {
            const variableInput = document.getElementById('action-variable');
            if (variableInput) {
                const shape = designer.selectedShape;
                const model = designer.getTabsController().model;
                variableInput.autocomplete = 'off';
                variableInput.parentElement.style.display = 'flex';
                variableInput.parentElement.appendChild(DesignerBindingPickerApi.browseButton(variableInput,
                    () => this.symbolProperties.variables(false), {
                        title: 'Parcourir les variables de l’action',
                        allowExpressions: false,
                        isCurrent: () => designer.selectedShape === shape && designer.getTabsController().model === model && variableInput.isConnected,
                        apply: path => { variableInput.value = path; variableInput.focus(); }
                    }));
            }
        }
    }

    clearAutocompletes() {
        const designer = this.designer;
        // Nettoyer toutes les instances d'autocomplétion actives
        designer.activeAutocompletes.forEach(ac => ac.destroy());
        designer.activeAutocompletes = [];
    }

    updateCommonPropertiesPanel() {
        const designer = this.designer;
        const panel = document.getElementById('properties-tab-properties');
        
        // Récupérer toutes les formes à traiter
        let shapesToProcess = [];
        if (designer.selectedShape.type === 'group') {
            shapesToProcess = designer.getAllShapesInGroup(designer.selectedShape);
        } else {
            shapesToProcess = designer.selectedShapes;
        }
        
        const title = designer.selectedShape.type === 'group' 
            ? 'Groupe' 
            : `${shapesToProcess.length} éléments sélectionnés`;
        
        let html = '';
        
        // Si c'est un groupe unique, afficher son nom
        if (designer.selectedShape.type === 'group' && designer.selectedShapes.length === 1) {
            html += `<div class="property-group"><h4>Général</h4>`;
            html += designer.propertyRow('Nom', 'name', designer.selectedShape.name, 'text');
            html += `</div>`;
        }
        
        html += `<div class="property-group"><h4>${title}</h4>`;
        html += `<p style="font-size: 12px; color: #7f8c8d; margin-bottom: 10px;">Les modifications seront appliquées à tous les éléments</p>`;
        html += `</div>`;
        
        // Propriétés communes
        const commonProps = designer.getCommonProperties(shapesToProcess);
        const fillShape = shapesToProcess.find(shape => ['rectangle', 'ellipse', 'polygon'].includes(shape.type) && shape.componentType !== 'historianChart');
        if (fillShape) {
            commonProps.fillType = fillShape.fillType || 'solid';
            commonProps.gradientColor1 = fillShape.gradientColor1 || '#3498db';
            commonProps.gradientColor2 = fillShape.gradientColor2 || '#e74c3c';
            commonProps.gradientAngle = fillShape.gradientAngle || 0;
        }
        
        if (commonProps.fill !== undefined || commonProps.fillType !== undefined) {
            html += `<div class="property-group"><h4>Remplissage</h4>`;
            
            // Type de remplissage
            if (commonProps.fillType !== undefined) {
                html += designer.propertyStyleChoices('Type', 'fillType', commonProps.fillType.replace('-gradient', ''), designer.getFillStyleOptions());
            }
            
            if (commonProps.fillType === 'solid' || !commonProps.fillType) {
                if (commonProps.fill !== undefined) {
                    html += designer.propertyColorRow('Couleur', 'common-fill', commonProps.fill);
                }
            } else {
                html += designer.propertyGradientControls(commonProps, 'common-');
                // Gradient properties
                if (commonProps.gradientColor1 !== undefined) {
                    html += designer.propertyColorRow('Couleur 1', 'common-gradientColor1', commonProps.gradientColor1);
                }
                if (commonProps.gradientColor2 !== undefined) {
                    html += designer.propertyColorRow('Couleur 2', 'common-gradientColor2', commonProps.gradientColor2);
                }
            }
            
            if (commonProps.fillOpacity !== undefined) {
                html += designer.propertyRow('Opacité fond', 'common-fillOpacity', commonProps.fillOpacity, 'range', 0, 1, 0.05);
            }
            html += `</div>`;
        }
        
        if (commonProps.stroke !== undefined) {
            html += `<div class="property-group"><h4>Contour</h4>`;
            html += designer.propertyColorRow('Couleur', 'common-stroke', commonProps.stroke);
            if (commonProps.strokeWidth !== undefined) {
                html += designer.propertyRow('Épaisseur', 'common-strokeWidth', commonProps.strokeWidth, 'number', 0, 20, 0.5);
            }
            if (commonProps.strokeDasharray !== undefined) {
                html += designer.propertyStrokeStyleControls(commonProps.strokeDasharray, 'common-', commonProps.strokeWidth);
            }
            if (shapesToProcess.some(shape => ['rectangle', 'polygon'].includes(shape.type))) {
                html += designer.propertyStyleChoices('Jointures', 'strokeLinejoin', commonProps.strokeLinejoin || 'miter', designer.getStrokeStyleOptions('strokeLinejoin'));
            }
            if (shapesToProcess.some(shape => ['line', 'arc'].includes(shape.type))) {
                html += designer.propertyStyleChoices('Extrémités', 'strokeLinecap', commonProps.strokeLinecap || 'butt', designer.getStrokeStyleOptions('strokeLinecap'));
            }
            html += `</div>`;
        }
        
        if (commonProps.opacity !== undefined) {
            html += `<div class="property-group"><h4>Global</h4>`;
            html += designer.propertyRow('Opacité', 'common-opacity', commonProps.opacity, 'range', 0, 1, 0.05);
            html += `</div>`;
        }
        
        // Bouton de suppression
        html += `<button id="delete-shape-btn"><img src="icons/delete.svg" alt=""> Supprimer</button>`;
        
        panel.innerHTML = html;
        designer.setupPropertyListeners();
        
        document.getElementById('delete-shape-btn').addEventListener('click', () => {
            designer.deleteShape();
        });
        
        // Mettre à jour l'onglet bindings pour la sélection multiple
        const panelBindings = document.getElementById('properties-tab-bindings');
        if (panelBindings) {
            let bindingsHtml = `<div class="property-group">`;
            bindingsHtml += `<h4>${title}</h4>`;
            bindingsHtml += `<p style="font-size: 12px; color: #7f8c8d; margin-bottom: 10px;">Les bindings/évènements ne sont pas disponibles pour les sélections multiples. Veuillez sélectionner un seul élément.</p>`;
            bindingsHtml += `</div>`;
            panelBindings.innerHTML = bindingsHtml;
        }
    }

    propertyRow(label, prop, value, type = 'number', min = null, max = null, step = null) {
        let input = `<input type="${type}" id="prop-${prop}" value="${value}"`;
        if (min !== null) input += ` min="${min}"`;
        if (max !== null) input += ` max="${max}"`;
        if (step !== null) input += ` step="${step}"`;
        input += '>';
        
        if (type === 'range') {
            input += `<span class="range-value">${value}</span>`;
        }
        
        // Support pour le type texte
        if (type === 'text') {
            input = `<input type="text" id="prop-${prop}" value="${value}">`;
        }
        
        return `<div class="property-row">
            <label>${label}</label>
            ${input}
        </div>`;
    }

    propertyColorRow(label, prop, value) {
        return `<div class="property-row">
            <label>${label}</label>
            <div class="color-picker-wrapper">
                <input type="color" id="prop-${prop}" value="${value}">
                <input type="text" id="prop-${prop}-text" value="${value}">
            </div>
        </div>`;
    }

    propertySelectRow(label, prop, value, options, useObjects = false) {
        let select = `<select id="prop-${prop}">`;
        for (const opt of options) {
            if (useObjects) {
                const val = opt.value;
                const lab = opt.label;
                select += `<option value="${val}" ${val === value ? 'selected' : ''}>${lab}</option>`;
            } else {
                select += `<option value="${opt}" ${opt === value ? 'selected' : ''}>${opt}</option>`;
            }
        }
        select += `</select>`;
        
        return `<div class="property-row">
            <label for="prop-${prop}">${label}</label>
            ${select}
        </div>`;
    }

    refreshStylePreviews() {
        const designer = this.designer;
        const selected = designer.selectedShape;
        const selection = designer.selectedShapes?.length ? designer.selectedShapes : selected ? [selected] : [];
        const shapes = selection.flatMap(shape => shape.type === 'group' ? designer.getAllShapesInGroup(shape) : [shape]);
        const shape = shapes.find(shape => ['rectangle', 'ellipse', 'polygon'].includes(shape.type) && shape.componentType !== 'historianChart') || selected;
        const strokeShape = shapes[0] || selected;
        if (!shape) return;
        for (const preview of document.querySelectorAll?.('[data-style-preview]') || []) {
            preview.style.background = DesignerPanelStylesApi.getGradientPreview(shape);
        }
        for (const button of document.querySelectorAll?.('[data-style-prop="gradientAngle"]') || []) {
            const angle = DesignerPanelStylesApi.normalizeGradientAngle(shape.gradientAngle);
            button.setAttribute('aria-pressed', String(angle === Number(button.dataset.styleValue)));
        }
        for (const button of document.querySelectorAll?.('[data-style-prop="strokeDasharray"]') || []) {
            const selected = strokeShape.strokeWidth === 0 ? 'no-stroke' : strokeShape.strokeDasharray || 'none';
            button.setAttribute('aria-pressed', String(selected === button.dataset.styleValue));
        }
    }

    propertyCheckboxRow(label, prop, value) {
        return `<div class="property-row checkbox-property-row">
            <label>${label}</label>
            <input type="checkbox" id="prop-${prop}" ${value ? 'checked' : ''}>
        </div>`;
    }

    setupPropertyListeners() {
        const designer = this.designer;
        for (const button of document.querySelectorAll?.('[data-style-prop]') || []) {
            button.addEventListener('click', () => designer.applyStylePreset(button.dataset.styleProp, button.dataset.styleValue));
        }
        designer.refreshStylePreviews();
        // Gestion des propriétés du synoptique
        if (!designer.selectedShape) {
            for (const [prop, axis] of [['referenceX', 'x'], ['referenceY', 'y']]) {
                const input = document.getElementById(`prop-${prop}`);
                if (!input) continue;
                input.addEventListener('change', () => {
                    const previous = designer.normalizeReferencePoint(designer.referencePoint);
                    const value = input.valueAsNumber;
                    if (!Number.isFinite(value)) {
                        input.value = previous[axis];
                        return;
                    }
                    const point = { ...previous, [axis]: value };
                    designer.setReferencePoint(point.x, point.y);
                });
            }
            const viewProps = ['viewName', 'viewTitle', 'viewToolset', 'viewWidth', 'viewHeight', 'fitWidth', 'viewBackground', 'gridSize'];
            
            for (const prop of viewProps) {
                const input = document.getElementById(`prop-${prop}`);
                const textInput = document.getElementById(`prop-${prop}-text`);
                
                if (input) {
                    // Stocker la valeur originale pour restauration en cas d'échec de validation
                    if (prop === 'viewName' || prop === 'viewTitle') {
                        input.dataset.originalValue = designer[prop];
                    }
                    
                    input.addEventListener('input', (e) => {
                        let value = e.target.value;
                        
                        if (e.target.type === 'number') {
                            value = parseInt(value);
                        } else if (e.target.type === 'checkbox') {
                            value = e.target.checked;
                        }

                        if (prop === 'viewWidth' || prop === 'viewHeight') return;
                        
                        designer[prop] = value;
                        
                        // Mettre à jour l'entrée de texte pour la couleur
                        if (textInput) {
                            textInput.value = value;
                        }
                        
                        // Mettre à jour la taille du canevas
                        if (prop === 'viewWidth' || prop === 'viewHeight') {
                            designer.canvas.setAttribute('width', designer.viewWidth);
                            designer.canvas.setAttribute('height', designer.viewHeight);
                            designer.canvas.setAttribute('viewBox', `0 0 ${designer.viewWidth} ${designer.viewHeight}`);
                        }
                        
                        // Mettre à jour l'arrière-plan
                        if (prop === 'viewBackground') {
                            designer.canvas.style.backgroundColor = value;
                        }
                        
                        designer.render();
                        designer.refreshStylePreviews();
                    });
                    
                    input.addEventListener('change', (e) => {
                        if (prop === 'viewWidth' || prop === 'viewHeight') {
                            const value = parseInt(e.target.value, 10);
                            if (!Number.isFinite(value) || value < 100 || value > 5000) {
                                e.target.value = designer[prop];
                                return;
                            }

                            designer[prop] = value;
                            designer.canvas.setAttribute('width', designer.viewWidth);
                            designer.canvas.setAttribute('height', designer.viewHeight);
                            designer.canvas.setAttribute('viewBox', `0 0 ${designer.viewWidth} ${designer.viewHeight}`);
                            designer.render();
                            designer.saveState();
                            return;
                        }

                        // Valider viewName
                        if (prop === 'viewName') {
                            const validationResult = designer.validateIdentifierName(e.target.value.trim());
                            if (!validationResult.success) {
                                modal.error(validationResult.error); // No await needed, fire and forget
                                // Restore previous value
                                designer.viewName = input.dataset.originalValue;
                                e.target.value = designer.viewName;
                                return;
                            }
                            // Mettre à jour la valeur stockée après une validation réussie
                            input.dataset.originalValue = designer.viewName;
                        }
                        designer.saveState();
                    });
                }
                
                if (textInput) {
                    textInput.addEventListener('input', (e) => {
                        designer[prop] = e.target.value;
                        const colorInput = document.getElementById(`prop-${prop}`);
                        if (colorInput) colorInput.value = e.target.value;
                        
                        if (prop === 'viewBackground') {
                            designer.canvas.style.backgroundColor = e.target.value;
                        }
                        
                        designer.render();
                    });
                    
                    textInput.addEventListener('change', () => {
                        designer.saveState();
                    });
                }
            }
            
            // Grid checkboxes
            const gridCheckboxes = ['showGrid', 'snapToGrid'];
            for (const prop of gridCheckboxes) {
                const input = document.getElementById(`prop-${prop}`);
                if (input) {
                    input.addEventListener('change', (e) => {
                        designer[prop] = e.target.checked;
                        designer.render();
                        designer.saveState();
                    });
                }
            }
            
            return;
        }
        
        const shape = designer.selectedShape;
        this.setupRotationAnimationListeners(shape);
        const visibility = document.getElementById('prop-visibility');
        visibility?.addEventListener('change', () => {
            if (designer.selectedShape !== shape) return;
            shape.visibility = visibility.value;
            designer.render();
            designer.saveState();
        });

        // Gestion des propriétés communes (sélection multiple ou groupe)
        if (designer.selectedShapes.length > 1 || designer.selectedShape.type === 'group') {
            // Gérer le nom du groupe si un seul groupe est sélectionné
            if (designer.selectedShape.type === 'group' && designer.selectedShapes.length === 1) {
                const nameInput = document.getElementById('prop-name');
                if (nameInput) {
                    const shape = designer.selectedShape;
                    // Stocker la valeur originale pour restauration
                    nameInput.dataset.originalValue = shape.name;
                    
                    nameInput.addEventListener('input', (e) => {
                        shape.name = e.target.value;
                        designer.updateExplorer();
                    });
                    
                    nameInput.addEventListener('change', (e) => {
                        const result = designer.validateAndSetShapeName(shape, e.target.value);
                        if (!result.success) {
                            modal.error(result.error); // No await needed, fire and forget
                            // Restore previous value
                            shape.name = nameInput.dataset.originalValue;
                            e.target.value = shape.name;
                            designer.updateExplorer();
                            return;
                        }
                        nameInput.dataset.originalValue = shape.name;
                        designer.saveState();
                    });
                }

                const lockedInput = document.getElementById('prop-locked');
                if (lockedInput) {
                    lockedInput.addEventListener('change', (e) => {
                        designer.selectedShape.locked = e.target.checked;
                        designer.saveState();
                        designer.render();
                        designer.updatePropertiesPanel();
                    });
                }
            }
            
            const commonProps = ['common-fill', 'common-fillOpacity', 'common-fillType', 
                                 'common-gradientColor1', 'common-gradientColor2', 'common-gradientAngle',
                                 'common-stroke', 'common-strokeWidth', 'common-strokeDasharray', 'common-opacity'];
            
            for (const commonProp of commonProps) {
                const input = document.getElementById(`prop-${commonProp}`);
                const textInput = document.getElementById(`prop-${commonProp}-text`);
                
                if (input) {
                    input.addEventListener('input', (e) => {
                        let value = e.target.value;
                        const actualProp = commonProp.replace('common-', '');
                        
                        if (e.target.type === 'number' || e.target.type === 'range') {
                            value = parseFloat(value);
                        }
                        
                        // Appliquer à toutes les formes
                        designer.applyPropertyToSelection(actualProp, value);
                        
                        // Re-render properties panel if fillType changes
                        if (actualProp === 'fillType') {
                            designer.updatePropertiesPanel();
                            return;
                        }
                        
                        // Mettre à jour l'entrée de texte pour la couleur
                        if (textInput) {
                            textInput.value = value;
                        }
                        
                        // Mettre à jour l'affichage de la plage
                        if (e.target.type === 'range') {
                            const span = e.target.nextElementSibling;
                            if (span) span.textContent = value;
                        }
                        
                        designer.render();
                        designer.refreshStylePreviews();
                    });
                    
                    input.addEventListener('change', () => {
                        designer.saveState();
                    });
                }
                
                if (textInput) {
                    textInput.addEventListener('input', (e) => {
                        const actualProp = commonProp.replace('common-', '');
                        designer.applyPropertyToSelection(actualProp, e.target.value);
                        const colorInput = document.getElementById(`prop-${commonProp}`);
                        if (colorInput) colorInput.value = e.target.value;
                        designer.render();
                        designer.refreshStylePreviews();
                    });
                    
                    textInput.addEventListener('change', () => {
                        designer.saveState();
                    });
                }
            }
            return;
        }
        
        const props = [...new Set([...Object.keys(shape), 'locked', 'gradientColor1', 'gradientColor2', 'gradientAngle', 'strokeDasharray'])]
            .filter(k => k !== 'id' && k !== 'type' && k !== 'points' && k !== 'visibility'
                && !['rotationRpm', 'rotationPivotCentered', 'rotationPivotX', 'rotationPivotY'].includes(k));
        
        for (const prop of props) {
            const input = document.getElementById(`prop-${prop}`);
            const textInput = document.getElementById(`prop-${prop}-text`);
            
            if (input) {
                const inputType = input.tagName.toLowerCase();
                
                // Stocker la valeur originale pour restauration en cas d'échec de validation
                if (prop === 'name') {
                    input.dataset.originalValue = shape[prop];
                }
                
                input.addEventListener('input', (e) => {
                    let value = e.target.value;
                    
                    if (e.target.type === 'number' || e.target.type === 'range') {
                        value = parseFloat(value);
                    } else if (e.target.type === 'checkbox') {
                        value = e.target.checked;
                    } else if (inputType === 'textarea') {
                        value = e.target.value; // Keep as string
                    }
                    
                    // Traitement spécial pour la validation du nom
                    if (prop === 'name') {
                        // Mettre à jour la valeur temporairement, validation au changement
                        shape[prop] = value;
                        designer.render();
                        designer.updateExplorer();
                        return;
                    }
                    
                    if (prop === 'rangeMs') value = Number(value);
                    shape[prop] = value;

                    if (prop === 'locked') {
                        const deleteButton = document.getElementById('delete-shape-btn');
                        if (deleteButton) deleteButton.disabled = designer.isShapeLocked(shape);
                    }

                    if (prop === 'sourceType') {
                        designer.saveState();
                        designer.render();
                        designer.updatePropertiesPanel();
                        return;
                    }

                    if (prop === 'mode') {
                        designer.saveState();
                        designer.render();
                        designer.updatePropertiesPanel();
                        return;
                    }

                    // Re-render properties panel if fillType changes
                    if (prop === 'fillType') {
                        designer.render();
                        designer.updatePropertiesPanel();
                        return;
                    }
                    
                    // Mettre à jour l'entrée de texte pour la couleur
                    if (textInput) {
                        textInput.value = value;
                    }
                    
                    // Mettre à jour l'affichage de la plage
                    if (e.target.type === 'range') {
                        const span = e.target.nextElementSibling;
                        if (span) span.textContent = value;
                    }
                    
                    designer.render();
                    designer.refreshStylePreviews();
                });
                
                input.addEventListener('change', (e) => {
                    // Valider l'unicité du nom
                    if (prop === 'name') {
                        const result = designer.validateAndSetShapeName(shape, e.target.value);
                        if (!result.success) {
                            modal.error(result.error); // No await needed, fire and forget
                            // Restaurer la valeur précédente depuis les données stockées
                            shape.name = input.dataset.originalValue;
                            e.target.value = shape.name;
                            designer.updateExplorer();
                            return;
                        }
                        // Mettre à jour la valeur stockée après une validation réussie
                        input.dataset.originalValue = shape.name;
                        designer.updateExplorer();
                    }
                    designer.saveState();
                });
            }
            
            if (textInput) {
                textInput.addEventListener('input', (e) => {
                    shape[prop] = e.target.value;
                    const colorInput = document.getElementById(`prop-${prop}`);
                    if (colorInput) colorInput.value = e.target.value;
                    designer.render();
                    designer.refreshStylePreviews();
                });
                
                textInput.addEventListener('change', () => {
                    designer.saveState();
                });
            }
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerPropertiesPanel;
if (typeof window !== 'undefined') window.DesignerPropertiesPanel = DesignerPropertiesPanel;
