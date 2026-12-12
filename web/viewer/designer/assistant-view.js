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
    // Les images intégrées (fond de plan DXF notamment) pèsent plusieurs Mo de base64 : le
    // modèle n'en a pas l'usage et elles saturent son contexte. Elles partent sous forme de
    // référence et sont restaurées depuis la vue d'origine à la réception de la proposition.
    const imageReference = 'asset:image/';
    const inlineImageLimit = 16 * 1024;

    /** Recense les grandes images, avec une référence distincte pour chaque occurrence. */
    function viewImages(view) {
        const found = [];
        const visit = (node, tab) => {
            if (Array.isArray(node)) {
                for (const item of node) visit(item, tab);
                return;
            }
            if (!node || typeof node !== 'object') return;
            if (node.type === 'image' && typeof node.imageData === 'string'
                && node.imageData.length > inlineImageLimit && /^data:image\//.test(node.imageData)) {
                found.push({
                    shape: node,
                    tab: tab?.name || tab?.id,
                    tabId: tab?.id,
                    reference: imageReference + (found.length + 1)
                });
            }
            for (const [key, value] of Object.entries(node)) {
                if (key === 'imageData' || !value || typeof value !== 'object') continue;
                if (key === 'tabs' && Array.isArray(value)) {
                    for (const item of value) visit(item, item);
                } else {
                    visit(value, tab);
                }
            }
        };
        visit(view);
        return found;
    }

    function compactCode(code, sourceImages) {
        if (typeof code !== 'string' || code.length <= inlineImageLimit || !sourceImages.size) return code;
        let view;
        try { view = JSON.parse(code); }
        catch { return code; }
        for (const { shape, tabId } of viewImages(view)) {
            const matches = sourceImages.get(shape.imageData);
            // Les révisions peuvent réordonner les onglets, déplacer ou dupliquer une image.
            const original = matches?.find(entry => entry.tabId === tabId && entry.shape.id === shape.id)
                ?? matches?.[0];
            if (original) shape.imageData = original.reference;
        }
        return JSON.stringify(view);
    }

    /** Allège une requête de proposition sans toucher à l'objet d'origine. */
    function compactRequest(body) {
        if (!body || typeof body !== 'object') return body;
        const compacted = { ...body };
        const sourceImages = new Map();
        if (body.view) {
            compacted.view = JSON.parse(JSON.stringify(body.view));
            for (const entry of viewImages(compacted.view)) {
                const { shape, reference } = entry;
                const data = shape.imageData;
                if (!sourceImages.has(data)) sourceImages.set(data, []);
                sourceImages.get(data).push(entry);
                shape.imageData = reference;
            }
        }
        if (body.revision?.code) {
            compacted.revision = { ...body.revision, code: compactCode(body.revision.code, sourceImages) };
        }
        if (body.visual_review?.candidate) {
            compacted.visual_review = {
                ...body.visual_review, candidate: compactCode(body.visual_review.candidate, sourceImages)
            };
        }
        return compacted;
    }

    // Même plafond d’images décodées que la validation Rust.
    const maxImageBytes = 14 * 1024 * 1024;
    const maxViewImages = 8;
    const jpegThreshold = 3 * 1024 * 1024;
    const renders = new Map();

    function fitViewImages(body, images, maxRequestBytes) {
        if (!images.length || !Number.isSafeInteger(maxRequestBytes) || maxRequestBytes <= 0) return [];
        const encoder = new TextEncoder();
        let requestBytes = encoder.encode(JSON.stringify({ ...body, view_images: [] })).length;
        let imageBytes = 0;
        const selected = [];
        for (const image of images) {
            const padding = image.data.endsWith('==') ? 2 : image.data.endsWith('=') ? 1 : 0;
            const decodedBytes = image.data.length * 3 / 4 - padding;
            const extraBytes = encoder.encode(JSON.stringify(image)).length + Number(selected.length > 0);
            if (requestBytes + extraBytes > maxRequestBytes || imageBytes + decodedBytes > maxImageBytes) continue;
            selected.push(image);
            requestBytes += extraBytes;
            imageBytes += decodedBytes;
        }
        return selected;
    }

    function toBlob(canvas, type, quality) {
        return new Promise(resolve => canvas.toBlob(resolve, type, quality));
    }

    function blobBase64(blob) {
        return new Promise((resolve, reject) => {
            const reader = new FileReader();
            reader.addEventListener('load', () => resolve(String(reader.result).split(',', 2)[1]));
            reader.addEventListener('error', () => reject(reader.error));
            reader.readAsDataURL(blob);
        });
    }

    /** Rend l'image au ratio de son cadre dans la vue, sur fond blanc, en PNG (JPEG si trop lourd). */
    async function rasterize(source, preserveAspectRatio, pixelWidth, pixelHeight) {
        const image = new Image();
        image.src = source;
        await image.decode();
        const canvas = document.createElement('canvas');
        canvas.width = pixelWidth;
        canvas.height = pixelHeight;
        const context = canvas.getContext('2d');
        context.fillStyle = '#ffffff';
        context.fillRect(0, 0, pixelWidth, pixelHeight);
        let [dx, dy, dw, dh] = [0, 0, pixelWidth, pixelHeight];
        const natural = [image.naturalWidth, image.naturalHeight];
        if (preserveAspectRatio !== 'none' && natural.every(size => size > 0)) {
            const fit = preserveAspectRatio === 'slice' ? Math.max : Math.min;
            const scale = fit(pixelWidth / natural[0], pixelHeight / natural[1]);
            [dw, dh] = [natural[0] * scale, natural[1] * scale];
            [dx, dy] = [(pixelWidth - dw) / 2, (pixelHeight - dh) / 2];
        }
        context.drawImage(image, dx, dy, dw, dh);
        let blob = await toBlob(canvas, 'image/png');
        if (!blob || blob.size > jpegThreshold) blob = await toBlob(canvas, 'image/jpeg', 0.85);
        if (!blob) throw new Error('Image rendering failed');
        return blobBase64(blob);
    }

    /**
     * Rend les images intégrées de la vue pour le modèle. Une image illisible est ignorée : sa
     * référence reste dans la vue, seule sa représentation visuelle manque.
     */
    async function renderViewImages(view) {
        const images = viewImages(view)
            .filter(({ shape }) => [shape.x, shape.y, shape.width, shape.height].every(Number.isFinite)
                && shape.width > 0 && shape.height > 0)
            .sort((a, b) => b.shape.width * b.shape.height - a.shape.width * a.shape.height)
            .slice(0, maxViewImages);
        const side = images.length <= 2 ? 2048 : images.length <= 4 ? 1536 : 1024;
        if (renders.size > 4 * maxViewImages) renders.clear();
        const results = await Promise.all(images.map(async ({ shape, tab, reference }) => {
            const scale = side / Math.max(shape.width, shape.height);
            const pixelWidth = Math.min(4096, Math.max(1, Math.round(shape.width * scale)));
            const pixelHeight = Math.min(4096, Math.max(1, Math.round(shape.height * scale)));
            const aspect = shape.preserveAspectRatio;
            const fit = aspect === 'none' ? 'none' : aspect === 'xMidYMid slice' ? 'slice' : 'meet';
            let bySize = renders.get(shape.imageData);
            if (!bySize) renders.set(shape.imageData, bySize = new Map());
            const key = `${pixelWidth}x${pixelHeight}:${fit}`;
            if (!bySize.has(key)) {
                const pending = rasterize(shape.imageData, fit, pixelWidth, pixelHeight);
                pending.catch(() => bySize.delete(key));
                bySize.set(key, pending);
            }
            try {
                const data = await bySize.get(key);
                return {
                    reference,
                    ...(typeof tab === 'string' && { tab }),
                    x: shape.x, y: shape.y, width: shape.width, height: shape.height,
                    pixel_width: pixelWidth, pixel_height: pixelHeight, data
                };
            } catch {
                return null;
            }
        }));
        return results.filter(Boolean);
    }

    function parseWithImages(code, source) {
        const images = new Map(viewImages(source).map(({ reference, shape }) => [reference, shape.imageData]));
        return JSON.parse(code, (key, item) => {
            if (key !== 'imageData' || typeof item !== 'string' || !item.startsWith(imageReference)) return item;
            const image = images.get(item);
            if (image === undefined) throw new Error(t('invalidShape'));
            return image;
        });
    }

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
        const view = parseWithImages(code, context.before);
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

    window.DesignerAssistantView = { prepare, compactRequest, viewImages, renderViewImages, fitViewImages };
})();
