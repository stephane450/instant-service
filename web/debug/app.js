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
/* Contrôleur du module : sélection, requêtes en cours et cycle de rafraîchissement. */
(function () {
    'use strict';
    const get = id => document.getElementById(id);
    const tr = (name, params = {}) => window.InstantServiceI18n.tr(`debug.${name}`, params, name);
    const { key } = window.ContextDebugPaths;
    const api = window.ContextDebugApi.create(fetch, () => [...state.watches.rules].map(([path, checked]) => [JSON.parse(path), checked]));
    const tree = window.ContextDebugTree.create(document, tr);
    const state = {
        branches: new Map(), expanded: new Set(), selected: [], query: '',
        diagnostics: new Map(), diagnosticsFailed: false,
        watches: new window.ContextDebugSelection.RefreshSelection(),
    };
    const navigation = window.ContextDebugNavigation.create(() => window.localStorage);

    function saveNavigation() {
        navigation.save(state, get('searchInput').value, get('pathInput').value);
    }
    let canRead = false;
    let canDiagnose = false;
    let version = 0;
    let controller;
    let searchTimer;
    let pollTimer;
    let stopped = false;
    let busy = false;
    let revealTarget = false;
    let readErrorVisible = false;

    function showError(error) {
        const message = error.code === 'network'
            ? tr('networkError') : (error.message || tr('requestError'));
        window.InstantServiceErrorBanner.show(message);
        readErrorVisible = error.status === 503;
    }

    /** Une contention passée ne doit pas laisser une alerte après la reprise des lectures. */
    function clearReadError() {
        if (readErrorVisible) window.InstantServiceErrorBanner.hide?.();
        readErrorVisible = false;
    }

    function render() {
        tree.render(state, { toggle, more, watch });
        get('clearWatches').disabled = !state.watches.active;
        if (revealTarget) {
            const target = document.querySelector?.('tr.selected');
            if (target) {
                target.scrollIntoView({ block: 'nearest', behavior: 'smooth' });
                revealTarget = false;
            }
        }
    }

    /** Modifier la sélection invalide aussi une lecture automatique encore en vol. */
    function watch(path, checked) {
        state.watches.set(path, checked);
        cancelPending();
        render();
    }

    function cancelPending() {
        controller?.abort();
        version++;
        busy = false;
    }

    /** La navigation charge la structure ; seules les cases cochees autorisent une nouvelle valeur. */
    function selectedValues(branch) {
        const previous = new Map();
        for (const stored of state.branches.values()) {
            for (const node of stored.nodes) previous.set(key(node.path), node);
        }
        return { ...branch, nodes: branch.nodes.map(node => {
            if (state.watches.includes(node.path)) return node;
            const old = previous.get(key(node.path));
            return { ...node,
                value: old?.value ?? null,
                value_format: old?.value_format,
                error: old?.error ?? null,
                value_unread: old ? old.value_unread : true,
            };
        }) };
    }

    async function toggle(path, open) {
        if (open) {
            state.expanded.delete(key(path));
            saveNavigation();
            render();
            return;
        }
        // Déplier une branche ne relit pas les valeurs des autres branches, suivies ou non.
        controller?.abort();
        controller = new AbortController();
        const current = ++version;
        busy = true;
        try {
            const branch = await readExpandedBranch(path, controller.signal);
            if (current !== version) return;
            state.expanded.add(key(path));
            state.branches.set(key(path), branch);
            saveNavigation();
            render();
        } catch (error) {
            if (current === version && error.name !== 'AbortError') handleError(error);
        } finally {
            if (current === version) busy = false;
        }
    }

    /** Une réponse de pagination arrivée après un nouveau cycle doit être ignorée. */
    async function more(path, branch) {
        const current = version;
        try {
            const next = await api.loadBranch(path, state.query, branch.nodes.length, controller.signal);
            if (current !== version) return;
            state.branches.set(key(path), { ...next, nodes: [...branch.nodes, ...selectedValues(next).nodes] });
            render();
        } catch (error) {
            if (current === version && error.name !== 'AbortError') handleError(error);
        }
    }

    /** Conserve les pages déjà affichées et charge la page contenant un lien direct. */
    async function readExpandedBranch(path, signal) {
        const oldCount = state.branches.get(key(path))?.nodes.length || 100;
        const first = await api.loadBranch(path, state.query, 0, signal);
        const target = !state.query && path.every((segment, i) => state.selected[i] === segment)
            ? state.selected[path.length] : null;
        // Retrouver aussi les branches restaurees qui figuraient sur une page suivante.
        const targets = new Set(!state.query ? [...state.expanded].map(JSON.parse)
            .filter(child => child.length > path.length && path.every((part, i) => child[i] === part))
            .map(child => child[path.length]) : []);
        if (target) targets.add(target);
        for (let offset = 100; offset < first.total; offset += 100) {
            const missingTarget = [...targets].some(target => !first.nodes.some(node => node.path[path.length] === target));
            if (offset >= oldCount && !missingTarget) break;
            const page = await api.loadBranch(path, state.query, offset, signal);
            first.nodes.push(...page.nodes);
        }
        return selectedValues(first);
    }

    /** Efface les données après révocation, y compris lors d’une demande de pagination. */
    function handleError(error) {
        if (error.status === 401 || error.status === 403) {
            canRead = false;
            state.branches.clear();
            state.diagnostics.clear();
            get('nodes').innerHTML = '';
            get('readAt').textContent = '';
            get('autoRefresh').checked = false;
        }
        get('status').textContent = '';
        showError(error);
    }

    async function refresh() {
        if (!canRead || stopped) return;
        controller?.abort();
        controller = new AbortController();
        const current = ++version;
        busy = true;
        get('status').textContent = tr('loading');
        try {
            const paths = [[], ...(!state.query ? [...state.expanded].map(JSON.parse)
                .sort((a, b) => a.length - b.length) : [])];
            const branches = new Map();
            const missing = [];
            for (const path of paths) {
                if (missing.some(parent => parent.every((part, i) => path[i] === part))) continue;
                try {
                    branches.set(key(path), await readExpandedBranch(path, controller.signal));
                } catch (error) {
                    if (error.status !== 404) throw error;
                    missing.push(path);
                }
            }
            // Un défaut de diagnostic acquisition ne doit pas masquer le contexte lisible.
            let diagnostics = new Map();
            let diagnosticsFailed = false;
            if (canDiagnose) {
                try {
                    diagnostics = await api.loadDiagnostics(controller.signal, branches.get('[]').aliases, true);
                } catch (error) {
                    if (error.name === 'AbortError') throw error;
                    diagnosticsFailed = true;
                }
            }
            if (current !== version) return;
            // Ne corriger la navigation qu'apres validation du cycle de lecture courant.
            for (const path of missing) window.ContextDebugNavigation.forget(state, path);
            // Une selection scalaire supprimee n'a pas de branche propre a relire.
            if (!state.query && state.selected.length) {
                const parent = branches.get(key(state.selected.slice(0, -1)));
                if (parent && parent.nodes.length >= parent.total &&
                    !parent.nodes.some(node => key(node.path) === key(state.selected))) {
                    window.ContextDebugNavigation.forget(state, state.selected);
                }
            }
            saveNavigation();
            clearReadError();
            state.branches = branches;
            state.diagnostics = diagnostics;
            state.diagnosticsFailed = diagnosticsFailed;
            get('readAt').textContent = tr('updated', {
                time: new Date(branches.get('[]').read_at).toLocaleTimeString(),
            });
            render();
        } catch (error) {
            if (current === version && error.name !== 'AbortError') handleError(error);
        } finally {
            if (current === version) busy = false;
        }
    }

    /** Les lignes non cochées gardent leur dernière valeur, même si elles partagent un parent lu. */
    async function refreshWatched() {
        if (!canRead || stopped || !state.watches.active) return;
        const paths = state.watches.targets(state.branches);
        if (!paths.length) return;
        controller?.abort();
        controller = new AbortController();
        const current = ++version;
        busy = true;
        try {
            const result = await api.loadNodes(paths, controller.signal);
            let diagnostics;
            if (canDiagnose) {
                try {
                    diagnostics = await api.loadDiagnostics(controller.signal, state.branches.get('[]')?.aliases);
                } catch (error) {
                    if (error.name === 'AbortError') throw error;
                    diagnostics = null;
                }
            }
            if (current !== version) return;
            clearReadError();
            for (const [id, branch] of state.branches) {
                state.branches.set(id, { ...branch, nodes: branch.nodes.map(node =>
                    result.nodes.get(key(node.path)) || (result.missing.has(key(node.path))
                        ? { ...node, value: null, error: tr('pathGone') } : node)) });
            }
            if (canDiagnose) {
                for (const path of paths) {
                    const diagnosticPath = window.ContextDebugPaths.displayPath(path).replace(/\.data$/, '');
                    state.diagnostics.set(diagnosticPath, diagnostics === null
                        ? [tr('unavailable')] : diagnostics.get(diagnosticPath) || []);
                }
            }
            if (result.readAt) get('readAt').textContent = tr('watchedUpdated', {
                time: new Date(result.readAt).toLocaleTimeString(),
            });
            render();
        } catch (error) {
            if (current === version && error.name !== 'AbortError') handleError(error);
        } finally {
            if (current === version) busy = false;
        }
    }

    function selectSegments(segments) {
        state.selected = segments;
        state.expanded.clear();
        state.branches.clear();
        for (let i = 1; i < segments.length; i++) {
            state.expanded.add(key(segments.slice(0, i)));
        }
        revealTarget = true;
        saveNavigation();
    }

    /** Résout également les anciens chemins courts et affiche explicitement les chemins absents. */
    async function navigate(path) {
        clearTimeout(searchTimer);
        state.query = '';
        get('searchInput').value = '';
        controller?.abort();
        controller = new AbortController();
        const current = ++version;
        busy = true;
        try {
            const segments = path.trim().split('.').filter(Boolean);
            const result = await api.loadBranch(segments, '', 0, controller.signal);
            if (current !== version) return;
            selectSegments(result.path || segments);
            await refresh();
        } catch (error) {
            if (current === version && error.name !== 'AbortError') handleError(error);
        } finally {
            if (current === version) busy = false;
        }
    }

    /** Planification après chaque lecture pour ne pas superposer les rafraîchissements. */
    async function poll() {
        if (stopped) return;
        if (get('autoRefresh').checked && !document.hidden && !busy) await refreshWatched();
        if (!stopped) pollTimer = setTimeout(poll, 2000);
    }

    function bindEvents() {
        get('refresh').addEventListener('click', refresh);
        get('clearWatches').addEventListener('click', () => {
            state.watches.clear();
            cancelPending();
            render();
        });
        get('searchInput').addEventListener('input', () => {
            saveNavigation();
            clearTimeout(searchTimer);
            searchTimer = setTimeout(() => {
                state.query = get('searchInput').value.trim();
                state.branches.clear();
                refresh();
            }, 300);
        });
        get('pathInput').addEventListener('input', saveNavigation);
        get('pathForm').addEventListener('submit', async event => {
            event.preventDefault();
            await navigate(get('pathInput').value);
        });
        window.addEventListener('instantservice:languagechange', render);
        window.addEventListener('pagehide', () => {
            saveNavigation();
            stopped = true;
            cancelPending();
            clearTimeout(searchTimer);
            clearTimeout(pollTimer);
        });
        // Le cache d'historique restaure le DOM et les cases cochées sans relancer init().
        // Réactiver une seule horloge et relire immédiatement les valeurs suivies.
        window.addEventListener('pageshow', async event => {
            if (!event.persisted || !stopped) return;
            stopped = false;
            clearTimeout(pollTimer);
            await refresh();
            await poll();
        });
    }

    async function init() {
        await window.InstantServiceI18n.ready;
        try {
            const user = await api.loadUser();
            canRead = window.ContextDebugApi.hasContextAccess(user);
            if (!canRead) throw new Error(tr('denied'));
            window.ContextDebugAlarms?.init(window.InstantServiceAlarmFeed, tr);
            canDiagnose = (user.builtin_rights || []).includes('acquisition.view');
            const saved = navigation.load();
            if (saved) {
                get('searchInput').value = saved.search;
                get('pathInput').value = saved.pathInput;
                state.query = saved.search.trim();
                state.selected = saved.selected;
                state.expanded = new Set(saved.expanded.map(key));
                revealTarget = state.selected.length > 0;
            }
            const path = new URLSearchParams(window.location.search).get('path');
            if (path) {
                get('pathInput').value = path;
                await navigate(path);
            } else {
                await refresh();
            }
            if (!stopped) pollTimer = setTimeout(poll, 2000);
        } catch (error) {
            showError(error);
        }
    }
    bindEvents();
    init();
})();
