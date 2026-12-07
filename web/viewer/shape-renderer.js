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
 * Shape Renderer - Module partagé pour le rendu des formes SVG
 * Utilisé par le Designer (mode édition) et le Runtime Viewer (mode visualisation)
 */

const SVG_NS = 'http://www.w3.org/2000/svg';

class ShapeRenderer {
    constructor() {
        this.gradientCounter = 0;
        this.gradients = new Map();
        this.runtimeMode = false;
        this.thumbnailMode = false;
        this.previewAnimations = false;
    }

    isShapeLocked(shape) {
        return Boolean(shape?.locked || (shape?.type === 'group'
            && shape.shapes?.some(child => this.isShapeLocked(child))));
    }

    /**
     * Crée un élément SVG pour une forme
     * @param {Object} shape - La forme à rendre
     * @param {SVGElement} defs - Élément defs pour les gradients (optionnel)
     * @returns {SVGElement} L'élément SVG créé
     */
    createShapeElement(shape, defs = null) {
        let element;
        
        // Gérer les groupes
        if (shape.type === 'group') {
            const g = document.createElementNS(SVG_NS, 'g');
            if (shape.instanceTransform) g.setAttribute('transform', shape.instanceTransform);
            if (shape.symbolHitArea) {
                const hitArea = document.createElementNS(SVG_NS, 'rect');
                hitArea.setAttribute('x', shape.symbolSourceBounds?.left ?? 0);
                hitArea.setAttribute('y', shape.symbolSourceBounds?.top ?? 0);
                hitArea.setAttribute('width', shape.symbolSourceBounds?.width ?? shape.symbolSourceWidth);
                hitArea.setAttribute('height', shape.symbolSourceBounds?.height ?? shape.symbolSourceHeight);
                hitArea.setAttribute('fill', 'transparent');
                hitArea.setAttribute('pointer-events', 'all');
                g.appendChild(hitArea);
            }
            for (const childShape of shape.shapes || []) {
                const childElement = this.createShapeElement(childShape, defs);
                if (childElement) {
                    g.appendChild(childElement);
                }
            }
            element = g;
        } else {
            // Gérer les remplissages en dégradé
            const fillValue = this.getFillValue(shape, defs);
            
            if (shape.componentType === 'alarmBanner') {
                element = this.thumbnailMode ? this.createAlarmBannerThumbnail(shape) : this.createAlarmBanner(shape);
            } else if (shape.componentType === 'historianChart') {
                element = this.runtimeMode ? this.createHistorianChartWidget(shape) : this.createHistorianChartPreview(shape);
            } else if (shape.componentType === 'drilldown') {
                element = this.runtimeMode ? this.createDrilldownWidget(shape) : this.createDrilldownPreview(shape);
            } else switch(shape.type) {
                case 'rectangle':
                    element = this.createRectangle(shape, fillValue);
                    break;
                    
                case 'ellipse':
                    element = this.createEllipse(shape, fillValue);
                    break;
                    
                case 'line':
                    element = this.createLine(shape);
                    break;
                    
                case 'polygon':
                    element = this.createPolygon(shape, fillValue);
                    break;
                    
                case 'text':
                    element = this.createText(shape);
                    break;
                    
                case 'image':
                    element = this.createImage(shape);
                    break;
                    
                case 'arc':
                    element = this.createArc(shape);
                    break;
                    
                case 'button':
                    element = this.createButton(shape);
                    break;
                    
                case 'checkbox':
                    element = this.createCheckbox(shape);
                    break;
            }
        }
        
        if (element) {
            // Permet au runtime de retrouver la forme d'un élément imbriqué dans un groupe
            element.__shape = shape;
            element.setAttribute('opacity', shape.opacity || 1);
            this.appendRotationAnimation(element, shape);
            if (!this.runtimeMode && this.isShapeLocked(shape)) element.setAttribute('pointer-events', 'none');
            
            // Gérer la visibilité
            if (shape.visibility !== undefined) {
                element.setAttribute('visibility', shape.visibility);
                // SVG visibility can be overridden by descendants.
                if (shape.visibility === 'hidden' || shape.visibility === 'collapse') {
                    element.setAttribute('display', 'none');
                }
            }
        }
        
        return element;
    }

    appendRotationAnimation(element, shape) {
        if (this.thumbnailMode || !(this.runtimeMode || this.previewAnimations)) return;
        const rotationRpm = this.rotationSpeed(shape);
        if (!Number.isFinite(rotationRpm) || rotationRpm === 0) return;
        const { rotationPivotCentered, rotationPivotX = 50, rotationPivotY = 50 } = shape;

        // Attendre l'insertion dans le SVG pour mesurer le groupe dans son repère local.
        requestAnimationFrame(() => {
            if (!element.isConnected) return;
            const bounds = element.getBBox();
            const x = bounds.x + bounds.width * (rotationPivotCentered ? 50 : rotationPivotX) / 100;
            const y = bounds.y + bounds.height * (rotationPivotCentered ? 50 : rotationPivotY) / 100;
            const duration = 60 / Math.abs(rotationRpm);
            if (![x, y, duration].every(Number.isFinite)) return;

            const animation = document.createElementNS(SVG_NS, 'animateTransform');
            animation.setAttribute('attributeName', 'transform');
            animation.setAttribute('type', 'rotate');
            // Additionner la rotation au placement existant d'une instance de symbole.
            animation.setAttribute('additive', 'sum');
            animation.setAttribute('from', ['0', x, y].join(' '));
            animation.setAttribute('to', [Math.sign(rotationRpm) * 360, x, y].join(' '));
            animation.setAttribute('dur', duration + 's');
            animation.setAttribute('repeatCount', 'indefinite');
            animation.setAttribute('begin', 'indefinite');
            element.appendChild(animation);
            animation.beginElement();
        });
    }

    rotationSpeed(shape) {
        const expression = shape.bindings?.rotationRpm?.expression;
        if (this.runtimeMode || !expression || !globalThis.ExpressionEvaluator) return shape.rotationRpm;

        // L'aperçu évalue les constantes et les propriétés d'instance déjà résolues.
        const evaluator = new globalThis.ExpressionEvaluator();
        return evaluator.extractVariables(expression).length === 0
            ? evaluator.evaluate(expression, new Map()) : shape.rotationRpm;
    }

    createAlarmBannerThumbnail(shape) {
        // Le SVG autonome de la vignette doit rester exportable vers un canvas.
        const element = document.createElementNS(SVG_NS, 'svg');
        for (const key of ['x', 'y', 'width', 'height']) element.setAttribute(key, shape[key]);
        element.setAttribute('overflow', 'hidden');

        const background = document.createElementNS(SVG_NS, 'rect');
        background.setAttribute('width', '100%');
        background.setAttribute('height', '100%');
        background.setAttribute('fill', '#181c24');
        element.appendChild(background);

        const heading = document.createElementNS(SVG_NS, 'rect');
        heading.setAttribute('width', '100%');
        heading.setAttribute('height', '26');
        heading.setAttribute('fill', '#262e3c');
        element.appendChild(heading);

        const settings = window.AlarmBannerColumns;
        const columns = settings.normalize(shape.alarmColumns).filter(column => column.visible)
            .map(column => column.title || settings.definitions.get(column.id).label);
        for (const [label, y, size] of [['Alarmes', 18, 13], [columns.join(' · '), 43, 11]]) {
            const text = document.createElementNS(SVG_NS, 'text');
            text.setAttribute('x', 8);
            text.setAttribute('y', y);
            text.setAttribute('fill', '#e6edf5');
            text.setAttribute('font-family', 'sans-serif');
            text.setAttribute('font-size', size);
            text.textContent = label;
            element.appendChild(text);
        }
        return element;
    }

    createAlarmBanner(shape) {
        const element = document.createElementNS(SVG_NS, 'foreignObject');
        for (const key of ['x', 'y', 'width', 'height']) element.setAttribute(key, shape[key]);
        const root = document.createElementNS('http://www.w3.org/1999/xhtml', 'div');
        root.setAttribute('class', this.runtimeMode ? 'alarm-banner' : 'alarm-banner alarm-banner-preview');
        element.appendChild(root);
        if (this.runtimeMode) {
            root.setAttribute('data-alarm-banner-root', '');
        } else {
            element.setAttribute('pointer-events', 'all');
            window.AlarmBanner.render(root, shape, 'preview', []);
        }
        return element;
    }

    createHistorianChartPreview(shape) {
        const group = document.createElementNS(SVG_NS, 'g');
        const rect = document.createElementNS(SVG_NS, 'rect');
        rect.setAttribute('x', shape.x);
        rect.setAttribute('y', shape.y);
        rect.setAttribute('width', shape.width);
        rect.setAttribute('height', shape.height);
        rect.setAttribute('rx', 4);
        rect.setAttribute('fill', shape.fill || '#181c24');
        rect.setAttribute('stroke', shape.stroke || '#667eea');
        rect.setAttribute('stroke-width', shape.strokeWidth ?? 1);
        group.appendChild(rect);

        const title = document.createElementNS(SVG_NS, 'text');
        title.setAttribute('x', shape.x + 10);
        title.setAttribute('y', shape.y + 20);
        title.setAttribute('fill', '#e0e0e0');
        title.setAttribute('font-size', 12);
        title.setAttribute('font-weight', '600');
        title.textContent = 'Courbe Historian';
        group.appendChild(title);

        const detail = document.createElementNS(SVG_NS, 'text');
        detail.setAttribute('x', shape.x + 10);
        detail.setAttribute('y', shape.y + 38);
        detail.setAttribute('fill', '#9ca3af');
        detail.setAttribute('font-size', 10);
        detail.textContent = shape.sourceType === 'meter'
            ? `EnergyMeter · ${shape.meterId || 'à configurer'}`
            : shape.sourcePath || 'Chemin Historian à configurer';
        group.appendChild(detail);

        const plotTop = shape.y + 48;
        const plotBottom = shape.y + shape.height - 12;
        const plotLeft = shape.x + 34;
        const plotRight = shape.x + shape.width - 10;
        for (let index = 0; index < 4; index++) {
            const y = plotTop + (plotBottom - plotTop) * index / 3;
            const gridLine = document.createElementNS(SVG_NS, 'line');
            gridLine.setAttribute('x1', plotLeft);
            gridLine.setAttribute('x2', plotRight);
            gridLine.setAttribute('y1', y);
            gridLine.setAttribute('y2', y);
            gridLine.setAttribute('stroke', '#3a3f4b');
            gridLine.setAttribute('stroke-width', 1);
            group.appendChild(gridLine);
        }

        const previewLine = document.createElementNS(SVG_NS, 'polyline');
        previewLine.setAttribute('points', [
            [plotLeft, plotBottom - 4],
            [plotLeft + (plotRight - plotLeft) * 0.3, plotTop + (plotBottom - plotTop) * 0.65],
            [plotLeft + (plotRight - plotLeft) * 0.62, plotTop + (plotBottom - plotTop) * 0.76],
            [plotRight, plotTop + (plotBottom - plotTop) * 0.18]
        ].map(point => point.join(',')).join(' '));
        previewLine.setAttribute('fill', 'none');
        previewLine.setAttribute('stroke', '#65b5ff');
        previewLine.setAttribute('stroke-width', 2);
        group.appendChild(previewLine);
        return group;
    }

    createHistorianChartWidget(shape) {
        const foreignObject = document.createElementNS(SVG_NS, 'foreignObject');
        foreignObject.setAttribute('x', shape.x);
        foreignObject.setAttribute('y', shape.y);
        foreignObject.setAttribute('width', shape.width);
        foreignObject.setAttribute('height', shape.height);
        const root = document.createElementNS('http://www.w3.org/1999/xhtml', 'div');
        root.setAttribute('class', 'historian-chart-widget');
        root.setAttribute('data-historian-chart-root', '');
        foreignObject.appendChild(root);
        return foreignObject;
    }

    createDrilldownPreview(shape) {
        const group = document.createElementNS(SVG_NS, 'g');
        const rect = document.createElementNS(SVG_NS, 'rect');
        rect.setAttribute('x', shape.x);
        rect.setAttribute('y', shape.y);
        rect.setAttribute('width', shape.width);
        rect.setAttribute('height', shape.height);
        rect.setAttribute('rx', 4);
        rect.setAttribute('fill', shape.fill || '#181c24');
        rect.setAttribute('stroke', shape.stroke || '#667eea');
        rect.setAttribute('stroke-width', shape.strokeWidth ?? 1);
        group.appendChild(rect);

        const title = document.createElementNS(SVG_NS, 'text');
        title.setAttribute('x', shape.x + 12);
        title.setAttribute('y', shape.y + 23);
        title.setAttribute('fill', '#e0e0e0');
        title.setAttribute('font-size', 14);
        title.setAttribute('font-weight', '600');
        title.textContent = shape.title || 'Navigation';
        group.appendChild(title);

        const subtitle = document.createElementNS(SVG_NS, 'text');
        subtitle.setAttribute('x', shape.x + 12);
        subtitle.setAttribute('y', shape.y + 41);
        subtitle.setAttribute('fill', '#9ca3af');
        subtitle.setAttribute('font-size', 10);
        subtitle.textContent = shape.sourcePath || 'Collection publiée à configurer';
        group.appendChild(subtitle);

        ['Sites', '  Atelier', '  Bureaux'].forEach((label, index) => {
            const row = document.createElementNS(SVG_NS, 'text');
            row.setAttribute('x', shape.x + 14);
            row.setAttribute('y', shape.y + 68 + index * 24);
            row.setAttribute('fill', index ? '#b8c0cc' : '#e0e0e0');
            row.setAttribute('font-size', 12);
            row.textContent = `${index ? '•' : '›'} ${label.trim()}`;
            group.appendChild(row);
        });
        return group;
    }

    createDrilldownWidget(shape) {
        const foreignObject = document.createElementNS(SVG_NS, 'foreignObject');
        foreignObject.setAttribute('x', shape.x);
        foreignObject.setAttribute('y', shape.y);
        foreignObject.setAttribute('width', shape.width);
        foreignObject.setAttribute('height', shape.height);
        const root = document.createElementNS('http://www.w3.org/1999/xhtml', 'div');
        root.setAttribute('class', 'drilldown-widget');
        root.setAttribute('data-drilldown-root', '');
        foreignObject.appendChild(root);
        return foreignObject;
    }

    createRectangle(shape, fillValue) {
        const element = document.createElementNS(SVG_NS, 'rect');
        element.setAttribute('x', shape.x);
        element.setAttribute('y', shape.y);
        element.setAttribute('width', shape.width);
        element.setAttribute('height', shape.height);
        element.setAttribute('fill', fillValue);
        if (shape.fillOpacity !== undefined) element.setAttribute('fill-opacity', shape.fillOpacity);
        element.setAttribute('stroke', shape.stroke);
        element.setAttribute('stroke-width', shape.strokeWidth);
        if (shape.strokeDasharray && shape.strokeDasharray !== 'none') {
            element.setAttribute('stroke-dasharray', shape.strokeDasharray);
        }
        if (shape.strokeLinecap) element.setAttribute('stroke-linecap', shape.strokeLinecap);
        if (shape.strokeLinejoin) element.setAttribute('stroke-linejoin', shape.strokeLinejoin);
        return element;
    }

    createEllipse(shape, fillValue) {
        const element = document.createElementNS(SVG_NS, 'ellipse');
        element.setAttribute('cx', shape.cx);
        element.setAttribute('cy', shape.cy);
        element.setAttribute('rx', shape.rx);
        element.setAttribute('ry', shape.ry);
        element.setAttribute('fill', fillValue);
        if (shape.fillOpacity !== undefined) element.setAttribute('fill-opacity', shape.fillOpacity);
        element.setAttribute('stroke', shape.stroke);
        element.setAttribute('stroke-width', shape.strokeWidth);
        if (shape.strokeDasharray && shape.strokeDasharray !== 'none') {
            element.setAttribute('stroke-dasharray', shape.strokeDasharray);
        }
        if (shape.strokeLinecap) element.setAttribute('stroke-linecap', shape.strokeLinecap);
        if (shape.strokeLinejoin) element.setAttribute('stroke-linejoin', shape.strokeLinejoin);
        return element;
    }

    createLine(shape) {
        const element = document.createElementNS(SVG_NS, 'line');
        element.setAttribute('x1', shape.x1);
        element.setAttribute('y1', shape.y1);
        element.setAttribute('x2', shape.x2);
        element.setAttribute('y2', shape.y2);
        element.setAttribute('stroke', shape.stroke);
        element.setAttribute('stroke-width', shape.strokeWidth);
        if (shape.strokeDasharray && shape.strokeDasharray !== 'none') {
            element.setAttribute('stroke-dasharray', shape.strokeDasharray);
        }
        if (shape.strokeLinecap) element.setAttribute('stroke-linecap', shape.strokeLinecap);
        return element;
    }

    createPolygon(shape, fillValue) {
        const element = document.createElementNS(SVG_NS, 'polygon');
        const points = shape.points.map(p => `${p.x},${p.y}`).join(' ');
        element.setAttribute('points', points);
        element.setAttribute('fill', fillValue);
        if (shape.fillOpacity !== undefined) element.setAttribute('fill-opacity', shape.fillOpacity);
        element.setAttribute('stroke', shape.stroke);
        element.setAttribute('stroke-width', shape.strokeWidth);
        if (shape.strokeDasharray && shape.strokeDasharray !== 'none') {
            element.setAttribute('stroke-dasharray', shape.strokeDasharray);
        }
        if (shape.strokeLinecap) element.setAttribute('stroke-linecap', shape.strokeLinecap);
        if (shape.strokeLinejoin) element.setAttribute('stroke-linejoin', shape.strokeLinejoin);
        return element;
    }

    createText(shape) {
        const element = document.createElementNS(SVG_NS, 'text');
        element.setAttribute('x', shape.x);
        element.setAttribute('y', shape.y);
        element.setAttribute('font-size', shape.fontSize);
        element.setAttribute('font-family', shape.fontFamily);
        if (shape.fontWeight) element.setAttribute('font-weight', shape.fontWeight);
        if (shape.fontStyle) element.setAttribute('font-style', shape.fontStyle);
        if (shape.textAnchor) element.setAttribute('text-anchor', shape.textAnchor);
        element.setAttribute('fill', shape.fill);
        element.textContent = shape.text;
        return element;
    }

    createImage(shape) {
        const element = document.createElementNS(SVG_NS, 'image');
        element.setAttribute('x', shape.x);
        element.setAttribute('y', shape.y);
        element.setAttribute('width', shape.width);
        element.setAttribute('height', shape.height);
        element.setAttributeNS('http://www.w3.org/1999/xlink', 'href', shape.imageData);
        if (shape.preserveAspectRatio) {
            element.setAttribute('preserveAspectRatio', shape.preserveAspectRatio);
        }
        return element;
    }

    createArc(shape) {
        const element = document.createElementNS(SVG_NS, 'path');
        const pathData = this.createArcPath(shape);
        element.setAttribute('d', pathData);
        element.setAttribute('fill', shape.fill || 'none');
        if (shape.fillOpacity !== undefined) element.setAttribute('fill-opacity', shape.fillOpacity);
        element.setAttribute('stroke', shape.stroke);
        element.setAttribute('stroke-width', shape.strokeWidth);
        if (shape.strokeDasharray && shape.strokeDasharray !== 'none') {
            element.setAttribute('stroke-dasharray', shape.strokeDasharray);
        }
        if (shape.strokeLinecap) element.setAttribute('stroke-linecap', shape.strokeLinecap);
        return element;
    }

    createButton(shape) {
        const element = document.createElementNS(SVG_NS, 'g');
        
        // Rectangle de fond avec coins arrondis
        const btnRect = document.createElementNS(SVG_NS, 'rect');
        btnRect.setAttribute('x', shape.x);
        btnRect.setAttribute('y', shape.y);
        btnRect.setAttribute('width', shape.width);
        btnRect.setAttribute('height', shape.height);
        btnRect.setAttribute('rx', shape.cornerRadius || 4);
        btnRect.setAttribute('ry', shape.cornerRadius || 4);
        btnRect.setAttribute('fill', shape.fill);
        if (shape.fillOpacity !== undefined) btnRect.setAttribute('fill-opacity', shape.fillOpacity);
        btnRect.setAttribute('stroke', shape.stroke);
        btnRect.setAttribute('stroke-width', shape.strokeWidth);
        element.appendChild(btnRect);
        
        // Texte centré
        const btnText = document.createElementNS(SVG_NS, 'text');
        btnText.setAttribute('x', shape.x + shape.width / 2);
        btnText.setAttribute('y', shape.y + shape.height / 2);
        btnText.setAttribute('text-anchor', 'middle');
        btnText.setAttribute('dominant-baseline', 'middle');
        btnText.setAttribute('font-size', shape.fontSize);
        btnText.setAttribute('font-family', shape.fontFamily);
        if (shape.fontWeight) btnText.setAttribute('font-weight', shape.fontWeight);
        btnText.setAttribute('fill', shape.textColor);
        btnText.setAttribute('pointer-events', 'none');
        btnText.textContent = shape.text;
        element.appendChild(btnText);
        
        return element;
    }

    createCheckbox(shape) {
        const element = document.createElementNS(SVG_NS, 'g');
        
        // Rectangle de la case
        const checkboxRect = document.createElementNS(SVG_NS, 'rect');
        checkboxRect.setAttribute('x', shape.x);
        checkboxRect.setAttribute('y', shape.y);
        checkboxRect.setAttribute('width', shape.width);
        checkboxRect.setAttribute('height', shape.height);
        checkboxRect.setAttribute('rx', 2);
        checkboxRect.setAttribute('ry', 2);
        checkboxRect.setAttribute('fill', shape.fill);
        checkboxRect.setAttribute('stroke', shape.stroke);
        checkboxRect.setAttribute('stroke-width', shape.strokeWidth);
        element.appendChild(checkboxRect);
        
        // Coche si cochée
        if (shape.checked) {
            const checkPath = document.createElementNS(SVG_NS, 'path');
            const cx = shape.x + shape.width / 2;
            const cy = shape.y + shape.height / 2;
            const size = shape.width * 0.6;
            checkPath.setAttribute('d', `M ${cx - size/3} ${cy} L ${cx - size/6} ${cy + size/3} L ${cx + size/2} ${cy - size/3}`);
            checkPath.setAttribute('fill', 'none');
            checkPath.setAttribute('stroke', shape.checkColor);
            checkPath.setAttribute('stroke-width', shape.strokeWidth);
            checkPath.setAttribute('stroke-linecap', 'round');
            checkPath.setAttribute('stroke-linejoin', 'round');
            element.appendChild(checkPath);
        }
        
        // Libellé à droite de la case
        const labelText = document.createElementNS(SVG_NS, 'text');
        labelText.setAttribute('x', shape.x + shape.width + (shape.labelOffset || 8));
        labelText.setAttribute('y', shape.y + shape.height / 2);
        labelText.setAttribute('text-anchor', 'start');
        labelText.setAttribute('dominant-baseline', 'middle');
        labelText.setAttribute('font-size', shape.fontSize);
        labelText.setAttribute('font-family', shape.fontFamily);
        if (shape.fontWeight) labelText.setAttribute('font-weight', shape.fontWeight);
        labelText.setAttribute('fill', shape.textColor);
        labelText.setAttribute('pointer-events', 'none');
        labelText.textContent = shape.label;
        element.appendChild(labelText);
        
        return element;
    }

    createArcPath(shape) {
        const cx = shape.cx;
        const cy = shape.cy;
        const r = shape.r;
        const startAngle = (shape.startAngle || 0) * Math.PI / 180;
        const endAngle = (shape.endAngle || 90) * Math.PI / 180;
        
        const x1 = cx + r * Math.cos(startAngle);
        const y1 = cy + r * Math.sin(startAngle);
        const x2 = cx + r * Math.cos(endAngle);
        const y2 = cy + r * Math.sin(endAngle);
        
        let angleDiff = endAngle - startAngle;
        if (angleDiff < 0) angleDiff += 2 * Math.PI;
        const largeArc = angleDiff > Math.PI ? 1 : 0;
        
        return `M ${x1} ${y1} A ${r} ${r} 0 ${largeArc} 1 ${x2} ${y2}`;
    }

    /**
     * Gère les remplissages (couleur unie ou gradient)
     */
    getFillValue(shape, defs) {
        if (!shape.fillType || shape.fillType === 'solid') {
            return shape.fill;
        }
        
        if (['linear', 'linear-gradient', 'radial', 'radial-gradient'].includes(shape.fillType) && defs) {
            const gradientId = `gradient-${this.gradientCounter++}`;
            const radial = ['radial', 'radial-gradient'].includes(shape.fillType);
            const gradient = document.createElementNS(SVG_NS, radial ? 'radialGradient' : 'linearGradient');
            gradient.setAttribute('id', gradientId);

            if (radial) {
                gradient.setAttribute('cx', '50%');
                gradient.setAttribute('cy', '50%');
                gradient.setAttribute('r', '50%');
            } else {
                const angle = shape.gradientAngle || 0;
                const rad = (angle - 90) * Math.PI / 180;
                const x2 = 0.5 + Math.cos(rad) * 0.5;
                const y2 = 0.5 + Math.sin(rad) * 0.5;
                const x1 = 1 - x2;
                const y1 = 1 - y2;

                gradient.setAttribute('x1', `${x1 * 100}%`);
                gradient.setAttribute('y1', `${y1 * 100}%`);
                gradient.setAttribute('x2', `${x2 * 100}%`);
                gradient.setAttribute('y2', `${y2 * 100}%`);
            }
            
            const stop1 = document.createElementNS(SVG_NS, 'stop');
            stop1.setAttribute('offset', '0%');
            stop1.setAttribute('stop-color', shape.gradientColor1 || '#3498db');
            gradient.appendChild(stop1);
            
            const stop2 = document.createElementNS(SVG_NS, 'stop');
            stop2.setAttribute('offset', '100%');
            stop2.setAttribute('stop-color', shape.gradientColor2 || '#e74c3c');
            gradient.appendChild(stop2);
            
            defs.appendChild(gradient);
            return `url(#${gradientId})`;
        }
        
        return shape.fill;
    }

    /**
     * Rendu de la grille
     */
    renderGrid(canvas, gridSize, viewWidth, viewHeight) {
        // Créer le groupe de grille
        const gridGroup = document.createElementNS(SVG_NS, 'g');
        gridGroup.setAttribute('id', 'grid-pattern');
        gridGroup.style.pointerEvents = 'none';
        
        for (let x = 0; x <= viewWidth; x += gridSize) {
            const line = document.createElementNS(SVG_NS, 'line');
            line.setAttribute('x1', x);
            line.setAttribute('y1', 0);
            line.setAttribute('x2', x);
            line.setAttribute('y2', viewHeight);
            line.setAttribute('stroke', '#ddd');
            line.setAttribute('stroke-width', '1');
            gridGroup.appendChild(line);
        }
        
        for (let y = 0; y <= viewHeight; y += gridSize) {
            const line = document.createElementNS(SVG_NS, 'line');
            line.setAttribute('x1', 0);
            line.setAttribute('y1', y);
            line.setAttribute('x2', viewWidth);
            line.setAttribute('y2', y);
            line.setAttribute('stroke', '#ddd');
            line.setAttribute('stroke-width', '1');
            gridGroup.appendChild(line);
        }
        
        // Insérer après defs (ou comme second enfant)
        if (canvas.children.length > 1) {
            canvas.insertBefore(gridGroup, canvas.children[1]);
        } else {
            canvas.appendChild(gridGroup);
        }
    }
}

// Export pour utilisation
window.ShapeRenderer = ShapeRenderer;
