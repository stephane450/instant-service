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
/* Modèle pur de l’arborescence : aucun accès au DOM ni écriture de configuration.
 * Les filtres sélectionnent les compteurs ; leurs ancêtres restent dans la projection. */
(function (root) {
    'use strict';
    function build(meters, matches, rootId = null) {
        const byId = new Map(meters.map(meter => [meter.id, meter]));
        const parents = new Map();
        const issues = new Map();
        for (const meter of meters) {
            // Une branche isolée devient une racine d’affichage, sans modifier son parent réel.
            const parent = meter.id === rootId ? null : meter.parent_meter_id;
            if (parent && !byId.has(parent)) issues.set(meter.id, 'orphan');
            parents.set(meter.id, parent && byId.has(parent) ? parent : null);
        }
        // Une configuration historique invalide doit rester navigable sans boucle.
        // La rupture est uniquement visuelle : aucune filiation n’est enregistrée.
        const done = new Set();
        for (const meter of meters) {
            let id = meter.id;
            const path = new Set();
            while (id && !done.has(id)) {
                if (path.has(id)) { parents.set(id, null); issues.set(id, 'cycle'); break; }
                path.add(id); id = parents.get(id);
            }
            path.forEach(id => done.add(id));
        }
        const children = new Map();
        for (const meter of meters) {
            const parent = parents.get(meter.id);
            if (!children.has(parent)) children.set(parent, []);
            children.get(parent).push(meter.id);
        }
        const compare = (a, b) => byId.get(a).name.localeCompare(byId.get(b).name, 'fr', { numeric: true }) || a.localeCompare(b);
        children.forEach(ids => ids.sort(compare));
        const matched = new Set(matches.map(meter => meter.id).filter(id => byId.has(id)));
        const included = new Set();
        for (const match of matched) {
            let id = match;
            while (id && !included.has(id)) { included.add(id); id = parents.get(id); }
        }
        // Les comptes de descendants sont calculés une fois, sans récursion.
        const ordered = [];
        const stack = [...(children.get(null) || [])];
        while (stack.length) {
            const id = stack.pop(); ordered.push(id);
            for (const child of children.get(id) || []) stack.push(child);
        }
        const descendants = new Map();
        const includedDescendants = new Map();
        for (const id of ordered.reverse()) {
            let total = 0, displayed = 0;
            for (const child of children.get(id) || []) {
                total += 1 + descendants.get(child);
                displayed += (included.has(child) ? 1 : 0) + includedDescendants.get(child);
            }
            descendants.set(id, total); includedDescendants.set(id, displayed);
        }
        return { byId, parents, children, issues, matched, included, descendants, includedDescendants };
    }
    function flatten(model, expanded) {
        const rows = [];
        const roots = (model.children.get(null) || []).filter(id => model.included.has(id));
        const stack = roots.map((id, index) => ({ id, depth: 0, ancestors: [], last: index === roots.length - 1 })).reverse();
        while (stack.length) {
            const row = stack.pop();
            const children = (model.children.get(row.id) || []).filter(id => model.included.has(id));
            rows.push({ ...row, meter: model.byId.get(row.id), context: !model.matched.has(row.id),
                branch: children.length > 0, descendants: model.descendants.get(row.id),
                hidden: model.descendants.get(row.id) - model.includedDescendants.get(row.id), issue: model.issues.get(row.id) });
            if (expanded.has(row.id)) {
                // Seuls les niveaux représentés graphiquement sont mémorisés : un arbre
                // très profond ne doit pas créer des tableaux de taille quadratique.
                const ancestors = row.depth === 0 ? [] : [...row.ancestors, !row.last].slice(0, 11);
                for (let index = children.length - 1; index >= 0; index--) {
                    stack.push({ id: children[index], depth: row.depth + 1, ancestors, last: index === children.length - 1 });
                }
            }
        }
        return rows;
    }
    const api = { build, flatten };
    if (typeof module !== 'undefined') module.exports = api;
    else root.InstantServiceMeterTreeModel = api;
})(typeof window === 'undefined' ? globalThis : window);
