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
/* Adaptateur HTTP : aucune manipulation du DOM ni décision de navigation ici. */
(function (root) {
    'use strict';

    /** Le droit du module complète le droit de lecture existant ; il ne le remplace pas. */
    function hasContextAccess(user) {
        return Boolean(user && !user.must_change_password &&
            ['debug.view_context', 'context.read_variables'].every(right =>
                (user.builtin_rights || []).includes(right)));
    }

    /** Le transport injecté permet de tester les erreurs et annulations sans serveur. */
    function create(fetchImpl, valueSelection) {
        let mappingsCache = null;
        let mappingsReadAt = 0;
        async function request(url, signal) {
            let response;
            try {
                response = await fetchImpl(url, {
                    credentials: 'include', cache: 'no-store', signal,
                });
            } catch (cause) {
                // Une annulation volontaire reste silencieuse ; une panne réseau est traduite par l’interface.
                if (cause.name === 'AbortError') throw cause;
                const error = new Error('Connexion au serveur impossible');
                error.code = 'network';
                throw error;
            }
            if (!response.ok) {
                const error = new Error(await response.text());
                error.status = response.status;
                throw error;
            }
            return response.json();
        }

        function loadBranch(path, query, offset, signal) {
            const params = new URLSearchParams({
                path: JSON.stringify(path), q: query, offset: String(offset),
            });
            if (valueSelection) params.set('value_selection', JSON.stringify(valueSelection()));
            return request(`/api/debug/context?${params}`, signal);
        }

        /** Relit les parents nécessaires, mais ne retourne que les nœuds explicitement suivis. */
        async function loadNodes(paths, signal) {
            const groups = new Map();
            for (const path of paths) {
                const parent = JSON.stringify(path.slice(0, -1));
                if (!groups.has(parent)) groups.set(parent, new Set());
                groups.get(parent).add(JSON.stringify(path));
            }
            const nodes = new Map();
            const missing = new Set();
            let readAt;
            for (const [parent, wanted] of groups) {
                try {
                    for (let offset = 0; ; offset += 100) {
                        const page = await loadBranch(JSON.parse(parent), '', offset, signal);
                        readAt = page.read_at;
                        for (const node of page.nodes) {
                            const id = JSON.stringify(node.path);
                            if (wanted.delete(id)) nodes.set(id, node);
                        }
                        if (!wanted.size || offset + 100 >= page.total) break;
                    }
                } catch (error) {
                    if (error.status !== 404) throw error;
                }
                for (const id of wanted) missing.add(id);
            }
            return { nodes, missing, readAt };
        }

        /** Diagnostics des mappings appliqués, indépendants du brouillon d’acquisition. */
        async function loadDiagnostics(signal, aliases = {}, reloadMappings = false) {
            async function loadMappings() {
                if (reloadMappings || !mappingsCache || Date.now() - mappingsReadAt >= 60000) {
                    const mappings = await request('/api/acquisition/mappings', signal);
                    if (signal?.aborted) throw new DOMException('Aborted', 'AbortError');
                    mappingsCache = mappings;
                    mappingsReadAt = Date.now();
                }
                return mappingsCache;
            }
            const [mappings, statuses] = await Promise.all(
                [loadMappings(), request('/api/acquisition/status', signal)]
            );
            const byId = new Map(statuses.map(status =>
                [status.id, Object.values(status.errors || {})]));
            const diagnostics = new Map();
            for (const mapping of mappings) {
                const segments = mapping.context_path.split('.');
                const prefix = aliases[segments[0]];
                const canonical = prefix ? [...prefix, ...segments.slice(1)].join('.') : mapping.context_path;
                const path = canonical.replace(/\.data$/, '');
                diagnostics.set(path, [
                    ...(diagnostics.get(path) || []), ...(byId.get(mapping.id) || []),
                ]);
            }
            return diagnostics;
        }

        return {
            loadUser: () => request('/api/auth/me'),
            loadBranch, loadNodes, loadDiagnostics,
        };
    }

    root.ContextDebugApi = { create, hasContextAccess };
    if (typeof module !== 'undefined') module.exports = root.ContextDebugApi;
})(typeof window !== 'undefined' ? window : globalThis);
