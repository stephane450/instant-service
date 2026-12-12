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

// Adapte le panneau partagé de l'assistant aux documents de vue du Designer.
(() => {
    const element = id => document.getElementById('editor-assistant-' + id);
    const t = key => window.InstantServiceI18n.tr('designer.assistant.' + key);
    for (const [label, key, attribute = 'i18n'] of [
        [element('title'), 'title'],
        [element('result-title'), 'result'],
        [element('account-note'), 'accountNote'],
        [element('instruction'), 'placeholder', 'i18nPlaceholder']
    ]) {
        label.dataset[attribute] = 'designer.assistant.' + key;
        window.InstantServiceI18n.translate(label);
    }
    element('inspect').closest('label').hidden = true;
    element('inspect-note').hidden = true;
    let review;
    let controls;
    const prepare = (code, context) => DesignerAssistantView.prepare(code, context, shape => designer.normalizeShape(shape));
    window.AssistantHost = {
        endpoint: '/api/ai/designer/proposal',
        changeEvent: 'designer-assistant-view-change',
        translationPrefix: 'designer.assistant.',
        showSource: false,
        async request(body, signal, timeout, sendRequest, context, showLocalizedStatus, previous) {
            const endpoint = this.endpoint;
            let proposalLimit;
            const loadProposalLimit = async () => {
                try {
                    const response = await fetch(endpoint, { signal, cache: 'no-store' });
                    if (response.ok) return (await response.json()).max_body_bytes;
                } catch {
                    signal.throwIfAborted();
                }
                // Sans la limite active, la proposition peut partir avec les références seules.
                return undefined;
            };
            // Les images intégrées partent en référence dans le JSON et, avec ChatGPT, en rendu joint.
            const post = async (path, payload, ...options) => {
                const compacted = DesignerAssistantView.compactRequest(payload);
                if (payload?.view && payload.provider === 'chatgpt') {
                    const renders = await DesignerAssistantView.renderViewImages(payload.view);
                    if (!renders.length) return sendRequest(path, compacted, ...options);
                    proposalLimit ??= loadProposalLimit();
                    const images = DesignerAssistantView.fitViewImages(compacted, renders, await proposalLimit);
                    if (images.length) compacted.view_images = images;
                }
                return sendRequest(path, compacted, ...options);
            };
            let reply = await DesignerAssistantLibrary.request(endpoint, body, signal, timeout, post, context, previous?.prepared.target);
            const target = reply.target;
            if (reply.combined) {
                const { beforeView, beforeFaceplate } = reply.combined;
                const prepared = await prepare(reply.code || JSON.stringify(beforeView), {
                    ...context, editing: true, before: beforeView, faceplateTemplate: beforeFaceplate.template
                });
                return { ...reply, prepared: {
                    ...prepared, target, combined: reply.combined, faceplateBefore: beforeFaceplate,
                    faceplate: reply.faceplate, changesDrawing: Boolean(reply.code),
                    warnings: [prepared.warnings, ...(reply.binding_warnings ?? [])].filter(Boolean).join('\n')
                } };
            }
            const editing = Boolean(target || reply.edits_active_target);
            const faceplateBefore = target ? target.definition : editing ? context.faceplateBefore : null;
            const viewContext = target ? {
                ...context, editing: true, before: target.before, faceplateTemplate: faceplateBefore?.template
            } : { ...context, editing, faceplateTemplate: faceplateBefore?.template };
            if (reply.faceplate && faceplateBefore) {
                if (reply.faceplate.id !== faceplateBefore.id) throw new Error(t('stale'));
                const prepared = await prepare(reply.code || JSON.stringify(viewContext.before), viewContext);
                return { ...reply, prepared: {
                    ...prepared, target, faceplateBefore, faceplate: reply.faceplate, changesDrawing: Boolean(reply.code),
                    warnings: [prepared.warnings, ...(reply.binding_warnings ?? [])].filter(Boolean).join('\n')
                } };
            }
            if (reply.faceplate) {
                const createsSource = Boolean(reply.code);
                let code = reply.code;
                if (!createsSource) {
                    const url = '/api/views/' + encodeURIComponent(reply.faceplate.symbolName + '.json');
                    const response = await fetch(url, { signal });
                    if (!response.ok) throw new Error(t('faceplateSourceUnavailable'));
                    code = JSON.stringify(await response.json());
                }
                const prepared = await prepare(code, { ...context, editing: false, faceplateTemplate: reply.faceplate.template });
                return { ...reply, prepared: { ...prepared, faceplate: reply.faceplate, createsSource,
                    warnings: [prepared.warnings, ...(reply.binding_warnings ?? [])].filter(Boolean).join('\n') } };
            }
            if (!reply.code || reply.diagnostic) return reply;

            const prepareView = async response => {
                const prepared = await prepare(response.code, viewContext);
                prepared.target = target;
                prepared.editing = editing;
                prepared.warnings = [prepared.warnings, ...(response.binding_warnings ?? [])].filter(Boolean).join('\n');
                return prepared;
            };
            let prepared = await prepareView(reply);
            showLocalizedStatus('visualReview');
            try {
                for (let pass = 0; pass < 2; pass++) {
                    signal.throwIfAborted();
                    const image = await DesignerAssistantReview.capture(prepared, signal);
                    const correction = await post(endpoint, {
                        ...body,
                        auto_action: false,
                        revision: undefined,
                        view: editing ? viewContext.before : null,
                        active_faceplate: faceplateBefore?.template,
                        visual_review: { candidate: reply.code, image }
                    }, signal, timeout);
                    signal.throwIfAborted();
                    if (!correction.code || JSON.parse(correction.code).name !== prepared.data.name) return { ...reply, prepared };

                    const next = await prepareView(correction);
                    signal.throwIfAborted();
                    prepared = next;
                    reply = { ...correction, inspections: reply.inspections };
                }
            } catch (error) {
                signal.throwIfAborted();
                return { ...reply, prepared, visualReviewIncomplete: true };
            }
            return { ...reply, prepared };
        },
        current: () => ({ kind: 'view', name: designer.viewName }),
        enableModule: () => t('enableModule'),
        context(mode = 'edit') {
            const editing = mode === 'edit';
            const snapshot = designer.getViewSnapshot();
            const { thumbnail, ...before } = JSON.parse(snapshot);
            return {
                editing, before, snapshot, engine: designer.symbolEngine,
                faceplateTemplate: editing ? designer.activeFaceplate?.template : null,
                faceplateBefore: editing ? designer.activeFaceplate : null,
                filename: designer.loadedViewFilename, name: designer.viewName,
                payload: editing ? { view: before, active_faceplate: designer.activeFaceplate?.template } : {}
            };
        },
        revision({ prepared }) {
            return {
                code: JSON.stringify(prepared.data),
                faceplate: prepared.faceplate,
                combined_id: prepared.combined?.id
            };
        },
        setReviewBusy(busy) { review?.setBusy(busy); },
        bindReview(value) { controls = value; },
        checkFreshness() { review?.validate(); },
        isReviewOpen: () => Boolean(review),
        clearReview() {
            review?.close();
            review = null;
        },
        async review({ prepared, visualReviewIncomplete, context, showStatus, showLocalizedStatus, isCurrent, post, signal }) {
            if (!isCurrent()) return;
            const { target, faceplateBefore, combined } = prepared;
            const editing = prepared.editing ?? Boolean(combined || faceplateBefore || target);
            const before = combined?.beforeView ?? target?.before ?? (editing ? context.before : null);
            // Utilise un moteur dédié pour préserver l'état et les avertissements du canevas ouvert.
            const beforeEngine = new ViewSymbolEngine();
            beforeEngine.views = new Map(context.engine.views);
            beforeEngine.faceplates = new Map(context.engine.faceplates);
            if (combined || (target && !target.usesCanvas)) {
                await beforeEngine.loadSymbols(window.ViewTabs.allShapes(before), [before.name]);
                if (!isCurrent()) return;
            }
            showStatus('');
            const next = DesignerAssistantReview.open({
                ...prepared,
                warnings: [prepared.warnings, visualReviewIncomplete && t('visualReviewIncomplete')].filter(Boolean).join('\n'),
                before,
                beforeEngine,
                changesDrawing: prepared.changesDrawing,
                editing,
                previousState: review?.getState(),
                isFresh: () => designer.matchesAssistantView(context),
                apply: async () => {
                    if (combined) {
                        const sameCanvas = designer.loadedViewFilename === faceplateBefore.symbolName + '.json';
                        if (sameCanvas && prepared.changesDrawing && designer.hasUnsavedChanges()) {
                            throw new Error(t('combinedUnsaved'));
                        }
                        const { id } = await post('/api/ai/designer/combined/apply', { id: combined.id }, signal, 120000);
                        controls.clearResult();
                        if (sameCanvas && designer.matchesAssistantView(context)) {
                            if (prepared.changesDrawing && await designer.applyAssistantView(
                                prepared.data, prepared.engine, this.context('edit')
                            )) {
                                designer.savedViewSnapshot = designer.getViewSnapshot();
                            }
                            designer.activeFaceplate = prepared.faceplate;
                            designer.getFaceplateEditor().definition = prepared.faceplate;
                            designer.updateFaceplateModeIndicator();
                            designer.updatePropertiesPanel();
                        }
                        await designer.updateViewsList();
                        if (!sameCanvas && designer.matchesAssistantView(context)) {
                            await designer.getFaceplateEditor().open(id);
                        }
                        showLocalizedStatus('combinedApplied');
                        return;
                    }
                    let destination = { ...context, editing };
                    if (target) {
                        const latest = await target.reload();
                        if (!designer.matchesAssistantView(context)
                            || JSON.stringify(latest) !== JSON.stringify(target.baseline)) throw new Error(t('stale'));
                        if (!target.usesCanvas) {
                            const loaded = await designer.loadViewFromServer(target.filename, target.definition);
                            if (!loaded) return;
                            destination = this.context('edit');
                            const opened = await target.reload();
                            if (JSON.stringify(opened) !== JSON.stringify(target.baseline)) throw new Error(t('stale'));
                        } else {
                            destination = this.context('edit');
                        }
                    }
                    if (prepared.faceplate && faceplateBefore) {
                        if (!designer.matchesAssistantView(destination)) throw new Error(t('stale'));
                        const view = prepared.changesDrawing ? prepared.data : null;
                        await designer.getFaceplateClient().save(prepared.faceplate, faceplateBefore, view, target?.baseline.view);
                        if (!designer.matchesAssistantView(destination)) throw new Error(t('stale'));
                        designer.activeFaceplate = prepared.faceplate;
                        designer.getFaceplateEditor().definition = prepared.faceplate;
                        designer.updateFaceplateModeIndicator();
                        designer.updatePropertiesPanel();
                        if (prepared.changesDrawing && !await designer.applyAssistantView(prepared.data, prepared.engine, destination)) {
                            throw new Error(t('stale'));
                        }
                        if (view) designer.savedViewSnapshot = designer.getViewSnapshot();
                        controls.clearResult();
                        showLocalizedStatus('applied');
                        return;
                    }
                    if (prepared.faceplate) {
                        const { id } = await post('/api/ai/designer/faceplate', {
                            definition: prepared.faceplate,
                            view: prepared.createsSource ? prepared.data : null
                        }, signal, 30000);
                        controls.clearResult();
                        await designer.updateViewsList();
                        await designer.getFaceplateEditor().open(id);
                        showLocalizedStatus('faceplateCreated');
                        return;
                    }
                    if (!await designer.applyAssistantView(prepared.data, prepared.engine, destination)) return;
                    controls.clearResult();
                    showLocalizedStatus('applied');
                },
                reject: () => {
                    controls.clearResult();
                    showLocalizedStatus('rejected');
                    element('instruction').focus();
                }
            });
            review?.close();
            review = next;
            return true;
        }
    };
})();
