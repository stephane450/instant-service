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

// Prépare le document proposé avec les mêmes modèles de données que le Designer.
(() => {
    const geometry = {
        rectangle: 'x y width height', ellipse: 'cx cy rx ry', line: 'x1 y1 x2 y2',
        polygon: '', text: 'x y', image: 'x y width height', arc: 'cx cy r startAngle endAngle',
        button: 'x y width height', checkbox: 'x y width height', group: '',
        symbol: 'x y width height'
    };
    const t = key => window.InstantServiceI18n.tr('designer.assistant.' + key);

    function checkValues(value, mode, allowRelative) {
        if (typeof value === 'string') {
            if (/<[!/?a-z][^>]*>/i.test(value) || /["'](?:\s+[\w-]+)*\s+[\w-]+\s*=/i.test(value)
                || /^\s*(?:javascript|vbscript):/i.test(value)
                || /^data:(?!image\/(?:png|jpeg|gif|webp|bmp|svg\+xml);base64,)/i.test(value)) {
                throw new Error(t('invalidShape'));
            }
            if (mode === 'expression') {
                checkExpression(value);
                if (!allowRelative && SymbolProperties.tokens(value).some(token => token.startsWith('this.'))) {
                    throw new Error(t('faceplateRelativeContext'));
                }
            } else if (mode === 'variable' && !allowRelative && value.trim().startsWith('this.')) {
                throw new Error(t('faceplateRelativeContext'));
            }
        } else if (value && typeof value === 'object') {
            for (const [key, item] of Object.entries(value)) {
                if (['__proto__', 'constructor', 'prototype'].includes(key) || /[<>"']/.test(key)) {
                    throw new Error(t('invalidShape'));
                }
                const expression = ['expression', 'defaultExpression'].includes(key) || mode === 'propertyExpressions';
                checkValues(item, expression ? 'expression' : key, allowRelative);
            }
        }
    }

    function checkExpression(expression) {
        const validToken = /^(?:\s|[()+*/%<>=!&|?:.,-]|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|\$(?:faceplate|instance|state)|[a-zA-Z_][a-zA-Z0-9_]*(?:\.[a-zA-Z_][a-zA-Z0-9_]*)*)$/;
        const tokens = SymbolProperties.tokens(expression);
        if (tokens.some(token => token === '.' || !validToken.test(token))
            || /=>|\+\+|--|(?<![=!<>])=(?!=)/.test(tokens.map(token => /^["']/.test(token) ? ' ' : token).join(''))) {
            throw new Error(t('invalidExpression'));
        }
    }

    function checkShapes(shapes, ids = new Set()) {
        for (const shape of shapes) {
            if (!shape || typeof shape.id !== 'string' || !shape.id.trim() || ids.has(shape.id)
                || !Object.hasOwn(geometry, shape.type)
                || (geometry[shape.type] && geometry[shape.type].split(' ').some(key => !Number.isFinite(shape[key])))) {
                throw new Error(t('invalidShape'));
            }
            ids.add(shape.id);
            if (shape.type === 'group') {
                if (!Array.isArray(shape.shapes)) throw new Error(t('invalidShape'));
                checkShapes(shape.shapes, ids);
            }
            if (shape.type === 'polygon' && (!Array.isArray(shape.points) || shape.points.length < 3
                || shape.points.some(point => !Number.isFinite(point?.x) || !Number.isFinite(point?.y)))) {
                throw new Error(t('invalidShape'));
            }
            if (shape.type === 'symbol' && typeof shape.viewName !== 'string') throw new Error(t('invalidShape'));
        }
    }

    async function prepare(code, context, normalizeShape) {
        const view = JSON.parse(code);
        if (context.editing) {
            const before = context.before;
            for (const key of ['title', 'background', 'referencePoint', 'fitWidth']) view[key] ??= before[key];
            view.grid = { ...before.grid, ...view.grid };
            view.name = before.name;
            view.toolset = before.toolset;
            view.library = before.library;
        }
        checkValues(view, undefined, Boolean(context.faceplateTemplate));
        SymbolProperties.definitions(view.propertyDefinitions);
        const tabs = new ViewTabs(view);
        for (const tab of tabs.tabs) {
            checkShapes(tab.shapes);
            tab.shapes = tab.shapes.map(shape => {
                // Normalise les formes indépendamment des compteurs du document ouvert.
                function nameTree(item) {
                    item.name ||= item.id;
                    if (item.type === 'group') item.shapes.forEach(nameTree);
                }
                nameTree(shape);
                return normalizeShape(shape);
            });
        }
        const data = { ...view, ...tabs.serialize() };
        delete data.thumbnail;
        const engine = new ViewSymbolEngine();
        await engine.loadSymbols(ViewTabs.allShapes(data), [data.name]);
        for (const tab of tabs.tabs) engine.expandShapes(tab.shapes, { preserveWarnings: true });
        return { data, engine, warnings: engine.getLoadStatus('').replace(/^\s*;\s*/, '') };
    }

    window.DesignerAssistantView = { prepare };
})();
