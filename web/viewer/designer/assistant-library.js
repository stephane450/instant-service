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

// Lit les éléments exposés par les API autorisées de la bibliothèque du Designer.
(() => {
    async function request(endpoint, body, signal, timeout, post, context, initialTarget) {
        const read = async path => {
            const response = await fetch(path, { signal });
            if (!response.ok) throw new Error('HTTP ' + response.status);
            return response.json();
        };
        const [views, faceplates] = await Promise.all([
            read('/api/views').catch(() => []),
            read('/api/faceplates').catch(() => [])
        ]);
        const catalog = new Map();
        for (const { name, title, filename, library, toolset } of (Array.isArray(views) ? views : []).slice(0, 1000)) {
            if (typeof name !== 'string' || typeof filename !== 'string') continue;
            catalog.set('view:' + name, {
                entry: { ref: 'view:' + name, title, library, toolset },
                filename,
                path: '/api/views/' + encodeURIComponent(filename)
            });
        }
        for (const { id, name, template, symbolName, symbolLibrary } of (Array.isArray(faceplates) ? faceplates : []).slice(0, 1000)) {
            if (typeof id !== 'string') continue;
            catalog.set('faceplate:' + id, {
                entry: { ref: 'faceplate:' + id, title: name, template, view: 'view:' + symbolName, library: symbolLibrary },
                path: '/api/faceplates/' + encodeURIComponent(id)
            });
        }
        signal.throwIfAborted();
        const entries = [...catalog.values()].map(item => item.entry);
        const details = new Map();
        let target = initialTarget;
        let revision = body.revision;
        const send = () => {
            const activeFaceplate = target ? target.definition : context?.faceplateBefore;
            const library = { entries, activeFaceplate };
            if (details.size) library.details = [...details.values()];
            if (target) library.opened = target.ref;
            const payload = target
                ? { ...body, view: target.before, active_faceplate: activeFaceplate?.template }
                : body;
            return post(endpoint, { ...payload, revision, library }, signal, timeout);
        };
        let reply = await send();
        while (reply.open || reply.browse?.length) {
            signal.throwIfAborted();
            if (reply.open) {
                const opensFaceplate = reply.open.startsWith('faceplate:');
                const switchesFromView = target?.ref.startsWith('view:') && !target.definition && opensFaceplate;
                if ((target && !switchesFromView) || !catalog.has(reply.open)) {
                    throw new Error('Invalid Designer library target');
                }
                if (opensFaceplate && !revision?.faceplate) revision = undefined;
                const ref = reply.open;
                const selection = catalog.get(ref);
                const reload = async () => {
                    const faceplate = ref.startsWith('faceplate:') ? selection
                        : [...catalog.values()].find(item => item.entry.view === ref
                            && item.entry.library === selection.entry.library);
                    const definition = faceplate ? await read(faceplate.path) : null;
                    const source = definition ? catalog.get('view:' + definition.symbolName) : selection;
                    if (!source || (definition && source.entry.library !== definition.symbolLibrary)) {
                        throw new Error(window.InstantServiceI18n.tr('designer.assistant.faceplateSourceUnavailable'));
                    }
                    const view = await read(source.path);
                    return { definition, view, filename: source.filename };
                };
                const baseline = await reload();
                const usesCanvas = baseline.filename === context?.filename;
                const before = usesCanvas ? context.before : baseline.view;
                target = { ...baseline, ref, before, usesCanvas, reload, baseline };
            } else {
                const refs = [...new Set(reply.browse)].filter(ref => catalog.has(ref) && !details.has(ref));
                if (!refs.length) throw new Error('No new Designer library references to inspect');
                const batch = await Promise.all(refs.map(readDetails));
                for (const item of batch) details.set(item.ref, item);
            }
            signal.throwIfAborted();
            reply = await send();
        }
        if (!details.size && !target) return reply;
        const inspections = [...details.values()].filter(item => !item.unavailable).map(item => item.ref);
        if (target && !inspections.includes(target.ref)) inspections.push(target.ref);
        return { ...reply, target, inspections };

        async function readDetails(ref) {
            const item = catalog.get(ref);
            try {
                const value = await read(item.path);
                if (ref.startsWith('faceplate:')) {
                    const { id, name, template, symbolName, symbolLibrary, mappings, stateBinding } = value;
                    return { ref, id, name, template, symbolName, symbolLibrary, mappings, stateBinding };
                }
                const { name, title, width, height, referencePoint, propertyDefinitions, defaultTabId } = value;
                const states = (value.tabs ?? []).map(({ id, name }) => ({ id, name }));
                return { ref, name, title, width, height, referencePoint, propertyDefinitions, defaultTabId, states };
            } catch {
                return { ref, unavailable: true };
            }
        }
    }

    window.DesignerAssistantLibrary = { request };
})();
