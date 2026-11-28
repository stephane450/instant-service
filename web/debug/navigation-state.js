/* Persistance de la navigation uniquement : aucune valeur runtime ni droit en cache. */
(function (root) {
    'use strict';
    const storageKey = 'instant-service.debug.navigation.v1';
    const validPath = path => Array.isArray(path) && path.length <= 32 &&
        path.every(part => typeof part === 'string' && part.length <= 2048);
    const within = (path, parent) => parent.every((part, i) => path[i] === part);

    /** Le stockage peut etre indisponible, plein ou contenir un ancien format. */
    function create(getStorage) {
        return {
            load() {
                try {
                    const saved = JSON.parse(getStorage().getItem(storageKey));
                    if (!saved || saved.version !== 1) return null;
                    return {
                        search: typeof saved.search === 'string' ? saved.search : '',
                        pathInput: typeof saved.pathInput === 'string' ? saved.pathInput : '',
                        selected: validPath(saved.selected) ? saved.selected : [],
                        expanded: Array.isArray(saved.expanded) ? saved.expanded.filter(validPath).slice(0, 300) : [],
                    };
                } catch (_) { return null; }
            },
            save(state, search, pathInput) {
                try {
                    getStorage().setItem(storageKey, JSON.stringify({
                        version: 1, search, pathInput, selected: state.selected,
                        expanded: [...state.expanded].map(JSON.parse).slice(0, 300),
                    }));
                } catch (_) { /* La navigation reste utilisable sans stockage. */ }
            },
        };
    }

    /** Un 404 confirme la disparition : retirer aussi les descendants et viser le parent. */
    function forget(state, path) {
        for (const stored of state.expanded) {
            if (within(JSON.parse(stored), path)) state.expanded.delete(stored);
        }
        if (within(state.selected, path)) state.selected = path.slice(0, -1);
    }

    root.ContextDebugNavigation = { create, forget };
    if (typeof module !== 'undefined') module.exports = root.ContextDebugNavigation;
})(typeof window !== 'undefined' ? window : globalThis);
