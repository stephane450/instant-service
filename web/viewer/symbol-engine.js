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

const SymbolTabsModel = typeof module !== 'undefined' && module.exports ? require('./view-tabs.js') : window.ViewTabs;
const SymbolPropertiesApi = typeof module !== 'undefined' && module.exports ? require('./symbol-properties.js') : window.SymbolProperties;
const SymbolFaceplatesApi = typeof module !== 'undefined' && module.exports
    ? require('./faceplates.js') : window.Faceplates;
const SymbolGeometryApi = typeof module !== 'undefined' && module.exports
    ? require('./shape-geometry.js') : window.ShapeGeometry;

class ViewSymbolEngine {
    constructor(fetcher = (...args) => fetch(...args), maximumDepth = 16) {
        this.fetcher = fetcher;
        this.maximumDepth = maximumDepth;
        this.views = new Map();
        this.instances = new WeakMap();
        this.missingTabs = new Set();
        this.propertyWarnings = new Set();
        this.faceplates = new Map();
        this.faceplatesLoaded = false;
    }

    clear() {
        this.views.clear();
        this.instances = new WeakMap();
        this.missingTabs.clear();
        this.propertyWarnings.clear();
        this.faceplates.clear();
        this.faceplatesLoaded = false;
    }

    async loadFaceplates() {
        if (this.faceplatesLoaded) return;
        const response = await this.fetcher('/api/faceplates');
        const definitions = await response.json();
        if (!response.ok || !Array.isArray(definitions)) {
            throw new Error(definitions.error || 'Catalogue de faceplates indisponible');
        }
        this.faceplates = new Map(definitions.map(definition => [definition.id, definition]));
        this.faceplatesLoaded = true;
    }

    getMissingSymbols() {
        return [...new Set([...this.views.values()].filter(view => view?.missingSymbol).map(view => view.name))];
    }

    getLoadStatus(message) {
        const missing = this.getMissingSymbols();
        const warnings = [];
        if (missing.length) warnings.push(`Symboles introuvables : ${missing.join(', ')}`);
        if (this.missingTabs.size) warnings.push(`États introuvables (affichage par défaut) : ${[...this.missingTabs].join(', ')}`);
        if (this.propertyWarnings.size) warnings.push(`Propriétés de symboles : ${[...this.propertyWarnings].join(', ')}`);
        return [message, ...warnings].join(' ; ');
    }

    resolveTab(view, tabId) {
        const resolved = SymbolTabsModel.resolveDocument(view, tabId);
        if (resolved.missing && !view.missingSymbol) this.missingTabs.add(`${view.name} / ${tabId}`);
        return resolved.tab;
    }

    createMissingView(name) {
        return {
            name, width: 120, height: 80, missingSymbol: true,
            shapes: [
                { id: 'missing-frame', type: 'rectangle', x: 0, y: 0, width: 120, height: 80, fill: '#ffffff', stroke: '#d32f2f', strokeWidth: 2 },
                { id: 'missing-cross-1', type: 'line', x1: 6, y1: 6, x2: 114, y2: 74, stroke: '#d32f2f', strokeWidth: 2 },
                { id: 'missing-cross-2', type: 'line', x1: 114, y1: 6, x2: 6, y2: 74, stroke: '#d32f2f', strokeWidth: 2 },
                { id: 'missing-label-background', type: 'rectangle', x: 3, y: 30, width: 114, height: 20, fill: '#ffffff', stroke: 'none', strokeWidth: 0 },
                { id: 'missing-label', type: 'text', x: 60, y: 45, text: name, textAnchor: 'middle',
                    fontSize: Math.min(14, 100 / (name.length * 0.7)), fontFamily: 'sans-serif', fill: '#b71c1c' }
            ]
        };
    }

    async loadView(name, ancestry = []) {
        if (typeof name !== 'string' || !name.trim() || name.includes('/') || name.includes('\\') || name.includes('..')) {
            throw new Error(`Référence de symbole invalide: ${name}`);
        }
        if (ancestry.length >= this.maximumDepth) throw new Error('Profondeur maximale de symboles imbriqués dépassée');
        if (ancestry.includes(name)) throw new Error(`Référence circulaire de symbole: ${[...ancestry, name].join(' -> ')}`);
        if (this.views.has(name)) return this.views.get(name);

        const filename = name.endsWith('.json') ? name : `${name}.json`;
        const pending = (async () => {
            const response = await this.fetcher(`/api/views/${encodeURIComponent(filename)}`);
            if (response.status === 404) {
                const missing = this.createMissingView(name);
                this.views.set(name, missing);
                return missing;
            }
            const data = await response.json();
            if (!response.ok) throw new Error(data.error || `Impossible de charger le symbole ${name}`);
            if (!data || typeof data !== 'object' || (!Array.isArray(data.shapes) && !Array.isArray(data.tabs))) {
                throw new Error(`Définition de symbole invalide: ${name}`);
            }
            new SymbolTabsModel(data);
            SymbolPropertiesApi.definitions(data.propertyDefinitions);
            this.views.set(name, data);
            await this.loadSymbols(SymbolTabsModel.allShapes(data), [...ancestry, name]);
            return data;
        })();
        this.views.set(name, pending);
        try {
            return await pending;
        } catch (error) {
            this.views.delete(name);
            throw error;
        }
    }

    async loadSymbols(shapes, ancestry = []) {
        for (const shape of shapes || []) {
            if (shape.type === 'symbol') {
                if (shape.faceplateId) await this.loadFaceplates();
                const view = await this.loadView(shape.viewName, ancestry);
                if (shape.faceplateId && !this.faceplates.has(shape.faceplateId)) {
                    this.propertyWarnings.add(`${shape.id} : faceplate introuvable (${shape.faceplateId})`);
                }
                this.resolveTab(view, shape.tabId);
                if (view.name && view.name !== shape.viewName) {
                    this.views.set(view.name, view);
                }
            } else if (shape.type === 'group') {
                await this.loadSymbols(shape.shapes, ancestry);
            }
        }
    }

    getInstanceTransform(shape, view) {
        const reference = view.referencePoint || { x: 0, y: 0 };
        const sourceWidth = Number(view.width) > 0 ? Number(view.width) : 1200;
        const sourceHeight = Number(view.height) > 0 ? Number(view.height) : 800;
        const width = Number(shape.width) > 0 ? Number(shape.width) : sourceWidth;
        const height = Number(shape.height) > 0 ? Number(shape.height) : sourceHeight;
        const scaleX = width / sourceWidth;
        const scaleY = height / sourceHeight;
        const anchorX = Number.isFinite(shape.x) ? shape.x : 0;
        const anchorY = Number.isFinite(shape.y) ? shape.y : 0;
        const referenceX = Number.isFinite(reference.x) ? reference.x : 0;
        const referenceY = Number.isFinite(reference.y) ? reference.y : 0;
        const rotation = Number.isFinite(shape.rotation) ? shape.rotation : 0;
        return {
            sourceWidth, sourceHeight, width, height,
            referenceX, referenceY,
            x: anchorX, y: anchorY, scaleX, scaleY, rotation,
            transform: `translate(${anchorX} ${anchorY}) rotate(${rotation}) scale(${scaleX} ${scaleY}) translate(${-referenceX} ${-referenceY})`
        };
    }

    getSourceBounds(shape, view) {
        const reference = view.referencePoint || { x: 0, y: 0 };
        let left = Number.isFinite(reference.x) ? reference.x : 0;
        let top = Number.isFinite(reference.y) ? reference.y : 0;
        let right = left;
        let bottom = top;
        let hasBounds = false;
        const visit = component => {
            if (component.type === 'group') {
                (component.shapes || []).forEach(visit);
                return;
            }
            const sourceId = String(component.id || component.name || '');
            const measured = component.type === 'text' && Object.prototype.hasOwnProperty.call(shape.textOverrides || {}, sourceId)
                ? { ...component, text: String(shape.textOverrides[sourceId] ?? '') } : component;
            const bounds = SymbolGeometryApi.getShapeBounds(measured, nested => this.getInstanceBounds(nested));
            if (![bounds.left, bounds.top, bounds.right, bounds.bottom].every(Number.isFinite)) return;
            hasBounds = true;
            left = Math.min(left, bounds.left);
            top = Math.min(top, bounds.top);
            right = Math.max(right, bounds.right);
            bottom = Math.max(bottom, bounds.bottom);
        };
        this.resolveTab(view, shape.tabId).shapes.forEach(visit);
        if (!hasBounds) {
            left = Math.min(left, 0);
            top = Math.min(top, 0);
            right = Math.max(right, Number(view.width) > 0 ? Number(view.width) : 1200);
            bottom = Math.max(bottom, Number(view.height) > 0 ? Number(view.height) : 800);
        }
        return { left, top, right, bottom, width: right - left, height: bottom - top };
    }

    getInstanceBounds(shape) {
        const view = this.views.get(shape.viewName);
        if (!view || typeof view.then === 'function') return null;
        const transform = this.getInstanceTransform(shape, view);
        const source = this.getSourceBounds(shape, view);
        const corners = [
            [source.left, source.top], [source.right, source.top],
            [source.left, source.bottom], [source.right, source.bottom]
        ].map(([x, y]) => [
            (x - transform.referenceX) * transform.scaleX,
            (y - transform.referenceY) * transform.scaleY
        ]);
        const angle = transform.rotation * Math.PI / 180;
        const points = corners.map(([x, y]) => ({
            x: transform.x + x * Math.cos(angle) - y * Math.sin(angle),
            y: transform.y + x * Math.sin(angle) + y * Math.cos(angle)
        }));
        const left = Math.min(...points.map(point => point.x));
        const top = Math.min(...points.map(point => point.y));
        const right = Math.max(...points.map(point => point.x));
        const bottom = Math.max(...points.map(point => point.y));
        const width = right - left;
        const height = bottom - top;
        return {
            x: left, y: top, left, top, right, bottom,
            width, height, centerX: left + width / 2, centerY: top + height / 2
        };
    }

    getReplacementInstance(shape, viewName) {
        const source = this.views.get(shape.viewName);
        const target = this.views.get(viewName);
        if (!source || !target || typeof source.then === 'function' || typeof target.then === 'function') {
            throw new Error('Les sources du remplacement doivent être chargées');
        }
        const original = this.getInstanceTransform(shape, source);
        const bounds = this.getInstanceBounds(shape);
        const replacement = { ...shape, viewName, width: original.width, height: original.height };
        const sourceBounds = this.getSourceBounds(shape, source);
        const targetBounds = this.getSourceBounds(replacement, target);
        const targetTransform = this.getInstanceTransform(replacement, target);
        replacement.width = Math.max(1, sourceBounds.width * original.scaleX) * targetTransform.sourceWidth / Math.max(1, targetBounds.width);
        replacement.height = Math.max(1, sourceBounds.height * original.scaleY) * targetTransform.sourceHeight / Math.max(1, targetBounds.height);
        const replacementBounds = this.getInstanceBounds(replacement);
        replacement.x = original.x + bounds.left - replacementBounds.left;
        replacement.y = original.y + bounds.top - replacementBounds.top;
        return replacement;
    }

    resizeInstanceToBounds(shape, bounds) {
        const view = this.views.get(shape.viewName);
        if (!view || typeof view.then === 'function') return shape;
        const angle = (Number.isFinite(shape.rotation) ? shape.rotation : 0) * Math.PI / 180;
        const cosine = Math.abs(Math.cos(angle));
        const sine = Math.abs(Math.sin(angle));
        const determinant = cosine * cosine - sine * sine;
        let width;
        let height;
        if (Math.abs(determinant) > 1e-6) {
            width = (cosine * bounds.width - sine * bounds.height) / determinant;
            height = (-sine * bounds.width + cosine * bounds.height) / determinant;
        } else {
            const current = this.getInstanceBounds(shape);
            const ratio = Math.max(bounds.width / current.width, bounds.height / current.height);
            width = shape.width * ratio;
            height = shape.height * ratio;
        }
        width = Math.max(1, width);
        height = Math.max(1, height);
        const source = this.getSourceBounds(shape, view);
        const transform = this.getInstanceTransform(shape, view);
        if (Math.abs(determinant) > 1e-6) {
            shape.width = width * transform.sourceWidth / Math.max(1, source.width);
            shape.height = height * transform.sourceHeight / Math.max(1, source.height);
        } else {
            shape.width = width;
            shape.height = height;
        }
        const resized = this.getInstanceBounds(shape);
        shape.x = transform.x + bounds.x - resized.left;
        shape.y = transform.y + bounds.y - resized.top;
        return shape;
    }

    setInstanceState(instance, value) {
        if (typeof value !== 'string' || instance.instanceType !== 'symbol') return false;
        const context = this.instances.get(instance);
        const view = this.views.get(instance.sourceViewName);
        if (!context || !view || typeof view.then === 'function') return false;
        const tabs = view.tabs || [{ id: 'main', name: 'Standard', shapes: view.shapes || [] }];
        const selected = tabs.find(tab => tab.id === value) || tabs.find(tab => tab.name === value);
        const tab = this.resolveTab(view, selected?.id || value);
        if (instance.sourceTabId === tab.id) return false;
        const [replacement] = this.expandShapes([{ ...context.source, id: instance.id, tabId: tab.id }], {
            interactive: context.interactive, propertyScope: context.propertyScope, preserveWarnings: true
        });
        instance.tabId = tab.id;
        instance.sourceTabId = tab.id;
        instance.symbolSourceBounds = replacement.symbolSourceBounds;
        instance.shapes = replacement.shapes;
        return true;
    }

    expandShapes(shapes, { namespace = '', interactive = false, textOverrides = {}, propertyScope, preserveWarnings = false } = {}) {
        if (!namespace && !preserveWarnings) this.propertyWarnings.clear();
        const report = (id, message) => this.propertyWarnings.add(`${id} : ${message}`);
        const expand = (shape, path, index, overrides) => {
            const baseId = shape.id || `shape_${index}`;
            const id = path ? `${path}__${baseId}` : baseId;
            if (shape.type === 'symbol') {
                const view = this.views.get(shape.viewName);
                if (!view || typeof view.then === 'function') throw new Error(`Symbole non chargé: ${shape.viewName}`);
                const tab = this.resolveTab(view, shape.tabId);
                const transform = this.getInstanceTransform(shape, view);
                const symbolPath = id.replace(/[^a-zA-Z0-9_-]/g, '_');
                const faceplate = shape.faceplateId ? this.faceplates.get(shape.faceplateId) : null;
                const sourceShapes = faceplate
                    ? SymbolFaceplatesApi.applyMappings(tab.shapes, faceplate.mappings, shape.faceplateInstancePath)
                    : tab.shapes;
                const stateBinding = SymbolFaceplatesApi.effectiveStateBinding(faceplate, shape);
                const instanceBindings = { ...shape.bindings };
                if (stateBinding) instanceBindings.tabId = stateBinding;
                const instance = {
                    ...shape,
                    id,
                    type: 'group',
                    bindings: SymbolPropertiesApi.bindings(instanceBindings, propertyScope, message => report(id, message)),
                    instanceType: 'symbol',
                    expressionContext: { $faceplate: faceplate?.name || '', $instance: shape.faceplateInstancePath || shape.name || shape.id || '' },
                    sourceViewName: shape.viewName,
                    sourceTabId: tab.id,
                    instanceTransform: transform.transform,
                    instanceWidth: transform.width,
                    instanceHeight: transform.height,
                    symbolSourceWidth: transform.sourceWidth,
                    symbolSourceHeight: transform.sourceHeight,
                    symbolSourceBounds: this.getSourceBounds(shape, view),
                    instanceReferenceX: transform.referenceX,
                    instanceReferenceY: transform.referenceY,
                    symbolHitArea: interactive || Boolean(shape.events?.length),
                    shapes: this.expandShapes(sourceShapes, {
                        namespace: symbolPath,
                        interactive,
                        textOverrides: shape.textOverrides || {},
                        propertyScope: SymbolPropertiesApi.scope(faceplate
                            ? (view.propertyDefinitions || []).map(definition => ({ ...definition,
                                ...(definition.defaultExpression !== undefined ? { defaultExpression:
                                    SymbolFaceplatesApi.resolveExpression(definition.defaultExpression, shape.faceplateInstancePath) } : {}) }))
                            : view.propertyDefinitions, shape.propertyExpressions, propertyScope,
                            message => report(id, message))
                    })
                };
                this.instances.set(instance, { source: shape, interactive, propertyScope });
                return instance;
            }
            if (shape.type === 'group') {
                return {
                    ...shape,
                    id,
                    bindings: SymbolPropertiesApi.bindings(shape.bindings, propertyScope, message => report(id, message)),
                    shapes: (shape.shapes || []).map((child, childIndex) => expand(child, path ? id : '', childIndex, overrides))
                };
            }
            const expanded = { ...shape, id };
            const sourceId = String(shape.id || shape.name || `shape_${index}`);
            if (shape.type === 'text' && Object.prototype.hasOwnProperty.call(overrides || {}, sourceId)) {
                expanded.text = String(overrides[sourceId] ?? '');
                if (shape.bindings?.text) {
                    expanded.bindings = { ...shape.bindings };
                    delete expanded.bindings.text;
                }
            }
            if (expanded.bindings) expanded.bindings = SymbolPropertiesApi.bindings(expanded.bindings, propertyScope, message => report(id, message));
            return expanded;
        };
        return (shapes || []).map((shape, index) => expand(shape, namespace, index, textOverrides));
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = ViewSymbolEngine;
if (typeof window !== 'undefined') window.ViewSymbolEngine = ViewSymbolEngine;
