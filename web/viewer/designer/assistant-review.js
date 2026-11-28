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

// Affiche la proposition dans le panneau et agrandit l’aperçu sur demande.
(() => {
    const t = (key, params) => window.InstantServiceI18n.tr('designer.assistant.' + key, params);
    const svgNS = 'http://www.w3.org/2000/svg';

    function preview(document, engine, state, width = document.width, height = document.height) {
        const svg = window.document.createElementNS(svgNS, 'svg');
        svg.setAttribute('xmlns', svgNS);
        svg.setAttribute('viewBox', '0 0 ' + document.width + ' ' + document.height);
        svg.setAttribute('width', width);
        svg.setAttribute('height', height);
        const defs = window.document.createElementNS(svgNS, 'defs');
        const background = window.document.createElementNS(svgNS, 'rect');
        background.setAttribute('width', document.width);
        background.setAttribute('height', document.height);
        background.setAttribute('fill', document.background || '#ffffff');
        svg.append(defs, background);
        const renderer = new ShapeRenderer();
        renderer.thumbnailMode = true;
        for (const shape of engine.expandShapes(state.shapes, { preserveWarnings: true })) {
            const element = renderer.createShapeElement(shape, defs);
            if (element) svg.append(element);
        }
        return URL.createObjectURL(new Blob([new XMLSerializer().serializeToString(svg)], { type: 'image/svg+xml;charset=utf-8' }));
    }

    async function capture({ data, engine }, signal) {
        const scale = Math.min(1, 1440 / Math.max(data.width, data.height));
        const width = Math.max(1, Math.round(data.width * scale));
        const height = Math.max(1, Math.round(data.height * scale));
        const state = new ViewTabs(data).resolve();
        const url = preview(data, engine, state, width, height);
        try {
            const image = new Image();
            image.src = url;
            await image.decode();
            signal.throwIfAborted();
            const canvas = window.document.createElement('canvas');
            canvas.width = width;
            canvas.height = height;
            const context = canvas.getContext('2d');
            context.fillStyle = '#ffffff';
            context.fillRect(0, 0, width, height);
            context.drawImage(image, 0, 0, width, height);
            return canvas.toDataURL('image/jpeg', 0.9);
        } finally {
            URL.revokeObjectURL(url);
        }
    }

    function comparable(value) {
        if (Array.isArray(value)) return value.map(comparable);
        if (value && typeof value === 'object') {
            return Object.fromEntries(Object.keys(value).sort().map(key => [key, comparable(value[key])]));
        }
        return value;
    }

    function equal(left, right) {
        return JSON.stringify(comparable(left)) === JSON.stringify(comparable(right));
    }

    function changes(before, after) {
        const index = view => {
            const out = new Map();
            for (const tab of new ViewTabs(view).tabs) {
                const visit = (shapes, parent) => shapes.forEach((shape, idx) => {
                    const { shapes: children, ...fields } = shape;
                    out.set(JSON.stringify([tab.id, shape.id]), { fields, parent, idx, tab: tab.name });
                    if (children) visit(children, shape.id);
                });
                visit(tab.shapes, null);
            }
            return out;
        };
        const previous = index(before);
        const next = index(after);
        const rows = [];
        if (['title', 'width', 'height', 'background', 'referencePoint', 'fitWidth', 'grid', 'defaultTabId', 'propertyDefinitions']
            .some(key => !equal(before[key], after[key]))) rows.push(t('viewSettingsChanged'));
        for (const [id, old] of previous) {
            const current = next.get(id);
            const name = old.tab + ' · ' + (old.fields.name || old.fields.id);
            if (!current) rows.push(t('removedShape', { name }));
            else if (!equal(old.fields, current.fields) || old.parent !== current.parent || old.idx !== current.idx) {
                const bindings = ['bindings', 'propertyExpressions'].some(key => !equal(old.fields[key], current.fields[key]));
                const events = !equal(old.fields.events, current.fields.events);
                const details = [bindings && 'bindingsChanged', events && 'eventsChanged'].filter(Boolean).map(key => t(key));
                rows.push(t('changedShape', { name }) + (details.length ? ' · ' + details.join(', ') : ''));
            }
        }
        for (const [id, shape] of next) {
            if (!previous.has(id)) rows.push(t('addedShape', { name: shape.tab + ' · ' + (shape.fields.name || shape.fields.id) }));
        }
        return rows;
    }

    let monacoPromise;

    function loadMonaco() {
        if (!monacoPromise) {
            monacoPromise = new Promise((resolve, reject) => {
                window.require.config({ paths: { vs: '/monaco/vs' } });
                window.require(['vs/editor/editor.main'], () => resolve(window.monaco), reject);
            }).catch(error => {
                monacoPromise = null;
                throw error;
            });
        }
        return monacoPromise;
    }

    function codeReview(label, before, after, language) {
        const details = document.createElement('details');
        const summary = document.createElement('summary');
        summary.textContent = label;
        const container = document.createElement('div');
        container.className = 'designer-assistant-code-diff';
        details.append(summary, container);
        let viewer;
        let models = [];
        let disposed = false;
        let loading = false;

        details.addEventListener('toggle', async () => {
            if (!details.open || disposed || loading || viewer) return;
            loading = true;
            container.textContent = '';
            try {
                const { editor } = await loadMonaco();
                if (disposed || !details.open) return;
                viewer = editor.createDiffEditor(container, {
                    theme: 'vs-dark',
                    automaticLayout: true,
                    readOnly: true,
                    originalEditable: false,
                    renderSideBySide: false,
                    minimap: { enabled: false },
                    scrollBeyondLastLine: false,
                    diffWordWrap: 'on',
                    ariaLabel: label
                });
                models = [before, after].map(code => editor.createModel(code, language));
                viewer.setModel({ original: models[0], modified: models[1] });
            } catch {
                disposeViewer();
                container.textContent = t('diffUnavailable');
            } finally {
                loading = false;
            }
        });

        function disposeViewer() {
            viewer?.dispose();
            viewer = null;
            models.forEach(model => model.dispose());
            models = [];
        }

        return {
            details,
            dispose() {
                disposed = true;
                disposeViewer();
            }
        };
    }

    function open({ before, beforeEngine, data, engine, warnings, faceplate, faceplateBefore, combined,
        changesDrawing, editing, previousState, apply, reject, isFresh }) {
        const mount = document.getElementById('editor-assistant-proposal');
        const card = document.createElement('section');
        card.className = 'designer-assistant-review';
        const title = document.createElement('h3');
        title.textContent = t('review');

        const toolbar = document.createElement('div');
        toolbar.className = 'designer-assistant-review-toolbar';
        const stage = document.createElement('select');
        stage.setAttribute('aria-label', t('comparison'));
        if (before) stage.add(new Option(t('before'), 'before'));
        stage.add(new Option(t('after'), 'after'));
        stage.value = before && previousState?.stage === 'before' ? 'before' : 'after';
        stage.hidden = !before;
        const state = document.createElement('select');
        state.setAttribute('aria-label', t('state'));
        toolbar.append(stage, state);

        const thumbnail = document.createElement('button');
        thumbnail.type = 'button';
        thumbnail.className = 'designer-assistant-thumbnail';
        thumbnail.setAttribute('aria-label', t('expandPreview'));
        thumbnail.title = t('expandPreview');
        const image = document.createElement('img');
        thumbnail.append(image);

        const dialog = document.createElement('dialog');
        dialog.className = 'designer-assistant-preview-dialog';
        dialog.setAttribute('aria-label', t('review'));
        const enlarged = document.createElement('img');
        const closePreview = document.createElement('button');
        closePreview.type = 'button';
        closePreview.textContent = t('closePreview');
        closePreview.addEventListener('click', () => dialog.close());
        dialog.append(enlarged, closePreview);
        thumbnail.addEventListener('click', () => {
            enlarged.src = image.src;
            enlarged.alt = image.alt;
            dialog.showModal();
        });

        let url;
        const showState = () => {
            const original = stage.value === 'before';
            const view = original ? before : data;
            const nextUrl = preview(view, original ? beforeEngine : engine, new ViewTabs(view).resolve(state.value));
            if (url) URL.revokeObjectURL(url);
            url = nextUrl;
            image.src = url;
            image.alt = t(original ? 'before' : 'after') + ' · ' + (view.title || view.name);
        };
        const showStage = () => {
            const model = new ViewTabs(stage.value === 'before' ? before : data);
            const previous = state.value || previousState?.tab;
            state.replaceChildren(...model.tabs.map(tab => new Option(tab.name, tab.id)));
            state.value = model.tabs.some(tab => tab.id === previous) ? previous : model.defaultTabId;
            state.hidden = model.tabs.length < 2;
            toolbar.hidden = stage.hidden && state.hidden;
            showState();
        };
        stage.addEventListener('change', showStage);
        state.addEventListener('change', showState);

        const status = document.createElement('p');
        status.setAttribute('role', 'status');
        const cancel = document.createElement('button');
        cancel.type = 'button';
        cancel.textContent = t('reject');
        const approve = document.createElement('button');
        approve.type = 'button';
        approve.textContent = t(faceplate && !faceplateBefore ? 'createFaceplate' : editing ? 'approveChange' : 'approveCreation');
        approve.className = 'editor-assistant-primary';
        const actions = document.createElement('footer');
        actions.append(cancel, approve);
        const previewNote = document.createElement('p');
        previewNote.className = 'editor-assistant-inspections';
        previewNote.textContent = t('staticPreview');
        card.append(title, toolbar, thumbnail, previewNote);

        if (faceplate) {
            const summary = document.createElement('p');
            summary.textContent = faceplate.name + ' · ' + t('faceplateTemplate') + ' ' + faceplate.template;
            card.append(summary);
        }
        if (combined) {
            const dependency = document.createElement('p');
            dependency.textContent = t('combinedOrder');
            card.append(dependency);
        }
        if (before && changesDrawing !== false) {
            const list = document.createElement('ul');
            list.className = 'designer-assistant-review-changes';
            for (const row of changes(before, data)) {
                const item = document.createElement('li');
                item.textContent = row;
                list.append(item);
            }
            if (list.childElementCount) card.append(list);
        }

        const reviews = [];
        const json = value => value ? JSON.stringify(comparable(value), null, 2) : '';
        const addDiff = (...args) => {
            const review = codeReview(...args);
            review.details.open = previousState?.diffs.has(args[0]) ?? false;
            reviews.push(review);
            card.append(review.details);
        };
        const reviewLabel = t('reviewCode') + ' · ';
        if (changesDrawing !== false) addDiff(reviewLabel + t('reviewDrawing'), json(before), json(data), 'json');
        if (combined) addDiff(reviewLabel + combined.template, combined.beforeCode ?? '', combined.code ?? '', 'plaintext');
        if (faceplate) addDiff(reviewLabel + t('reviewDefinition'), json(faceplateBefore), json(faceplate), 'json');

        if (warnings?.trim()) {
            const warning = document.createElement('p');
            warning.textContent = warnings.trim();
            card.append(warning);
        }
        card.append(status, actions, dialog);
        showStage();

        let applying = false;
        let busy = false;
        const validate = () => {
            const fresh = isFresh();
            approve.disabled = applying || busy || !fresh;
            cancel.disabled = applying || busy;
            if (!fresh) status.textContent = t('stale');
            return fresh;
        };
        cancel.addEventListener('click', () => { if (!applying && !busy) reject(); });
        const composer = document.getElementById('editor-assistant-form');
        approve.addEventListener('click', async () => {
            if (applying || busy || !validate()) return;
            applying = true;
            const wasInert = composer.inert;
            composer.inert = true;
            approve.disabled = cancel.disabled = true;
            status.textContent = '';
            try {
                await apply();
            } catch (error) {
                status.textContent = error.message;
            } finally {
                applying = false;
                composer.inert = wasInert;
                cancel.disabled = false;
                if (card.isConnected && validate()) approve.focus();
                else if (card.isConnected) cancel.focus();
                else if (!composer.closest('[hidden]')) document.getElementById('editor-assistant-instruction').focus();
            }
        });
        mount.append(card);
        mount.parentElement.scrollTop = mount.parentElement.scrollHeight;
        validate();
        return {
            close() {
                if (dialog.open) dialog.close();
                if (url) URL.revokeObjectURL(url);
                reviews.forEach(review => review.dispose());
                card.remove();
            },
            validate,
            getState: () => ({
                stage: stage.value,
                tab: state.value,
                diffs: new Set(reviews.filter(item => item.details.open).map(item => item.details.firstElementChild.textContent))
            }),
            setBusy(value) { busy = value; validate(); }
        };
    }

    window.DesignerAssistantReview = { open, capture };
})();
