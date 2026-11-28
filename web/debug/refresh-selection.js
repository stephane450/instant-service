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
/* Sélection du suivi automatique : les descendants héritent du choix de leur parent. */
(function (root) {
    'use strict';
    const key = path => JSON.stringify(path);
    const isWithin = (path, parent) => parent.length <= path.length && parent.every((part, index) => path[index] === part);

    class RefreshSelection {
        constructor() { this.rules = new Map(); }

        /** La règle la plus proche prime : décocher un enfant exclut seulement son sous-arbre. */
        includes(path) {
            let checked = false;
            for (let length = 1; length <= path.length; length++) {
                const rule = this.rules.get(key(path.slice(0, length)));
                if (rule !== undefined) checked = rule;
            }
            return checked;
        }

        set(path, checked) {
            for (const stored of this.rules.keys()) {
                if (isWithin(JSON.parse(stored), path)) this.rules.delete(stored);
            }
            if (checked !== this.includes(path)) this.rules.set(key(path), checked);
        }

        status(path) {
            const checked = this.includes(path);
            const indeterminate = [...this.rules].some(([stored, value]) =>
                value !== checked && isWithin(JSON.parse(stored), path));
            return { checked, indeterminate };
        }

        get active() { return [...this.rules.values()].some(Boolean); }
        clear() { this.rules.clear(); }

        /** Limite les lectures aux nœuds déjà chargés : cocher ne déplie pas un sous-arbre entier. */
        targets(branches) {
            const paths = new Map();
            for (const branch of branches.values()) {
                for (const node of branch.nodes) {
                    if (this.includes(node.path)) paths.set(key(node.path), node.path);
                }
            }
            return [...paths.values()];
        }
    }
    root.ContextDebugSelection = { RefreshSelection };
    if (typeof module !== 'undefined') module.exports = root.ContextDebugSelection;
})(typeof window !== 'undefined' ? window : globalThis);
