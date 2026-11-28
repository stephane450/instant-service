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
/* Rendu de l’arborescence : l’état et les actions sont fournis par le contrôleur. */
(function (root) {
    'use strict';
    const { key, displayPath } = root.ContextDebugPaths;

    function create(document, tr) {
        const get = id => document.getElementById(id);

        function textCell(value, className = '') {
            const cell = document.createElement('td');
            cell.textContent = value;
            cell.className = className;
            return cell;
        }

        /** Prolonge les guides des ancêtres et termine chaque fratrie par un coude. */
        function drawGuides(cell, depth, ancestors, last, expanded) {
            cell.className = 'tree-cell';
            const guides = document.createElement('span');
            guides.className = 'tree-guides';
            guides.setAttribute('aria-hidden', 'true');
            for (let level = 0; level < depth; level++) {
                const guide = document.createElement('span');
                guide.style.left = `${level * 28 + 12}px`;
                guide.className = level === depth - 1
                    ? `tree-branch${last ? ' tree-last' : ''}`
                    : (ancestors[level] ? 'tree-continuation' : '');
                guides.appendChild(guide);
            }
            if (expanded) {
                const stem = document.createElement('span');
                stem.className = 'tree-stem';
                stem.style.left = `${depth * 28 + 12}px`;
                guides.appendChild(stem);
            }
            cell.appendChild(guides);
        }

        /** Utilise textContent : les valeurs du contexte ne sont jamais traitées comme HTML. */
        function render(state, actions) {
            const { branches, expanded, selected, query, diagnostics, diagnosticsFailed, watches } = state;
            get('nodes').innerHTML = '';
            let count = 0;

            function append(path, depth, ancestors = []) {
                const branch = branches.get(key(path));
                if (!branch) return;

                const hasMore = branch.nodes.length < branch.total;
                for (const [index, node] of branch.nodes.entries()) {
                    const last = index === branch.nodes.length - 1 && !hasMore;
                    count++;
                    const row = document.createElement('tr');
                    if (key(node.path) === key(selected)) row.className = 'selected';
                    row.setAttribute('data-depth', String(depth));
                    row.setAttribute('data-kind', node.field_type === 'Section' ? 'section' : node.expandable ? 'object' : 'field');
                    const nameCell = document.createElement('td');
                    const label = document.createElement('div');
                    label.className = 'object-name';
                    label.style.paddingLeft = `${depth * 28}px`;
                    const open = expanded.has(key(node.path));
                    const canExpand = node.expandable && !query;
                    const toggle = document.createElement(canExpand ? 'button' : 'span');
                    toggle.className = canExpand ? 'toggle' : 'leaf';
                    toggle.textContent = canExpand ? (open ? '▾' : '▸') : '•';
                    if (canExpand) {
                        toggle.setAttribute('aria-expanded', String(open));
                        toggle.setAttribute('aria-label', tr(open ? 'collapse' : 'expand', { name: node.name }));
                        toggle.addEventListener('click', () => actions.toggle(node.path, open));
                    }
                    label.appendChild(toggle);
                    const watch = document.createElement('input');
                    watch.type = 'checkbox';
                    watch.className = 'refresh-choice';
                    const choice = watches.status(node.path);
                    watch.checked = choice.checked;
                    watch.indeterminate = choice.indeterminate;
                    watch.setAttribute('aria-label', tr('watch', { name: displayPath(node.path) }));
                    watch.setAttribute('title', tr('watch', { name: displayPath(node.path) }));
                    watch.addEventListener('change', () => actions.watch(node.path, watch.checked));
                    label.appendChild(watch);
                    const name = document.createElement('span');
                    name.textContent = node.name;
                    label.appendChild(name);
                    nameCell.appendChild(label);
                    const pathText = document.createElement('span');
                    pathText.className = 'path';
                    pathText.textContent = displayPath(node.path);
                    pathText.style.paddingLeft = `${depth * 28 + 62}px`;
                    nameCell.appendChild(pathText);
                    drawGuides(nameCell, depth, ancestors, last, open && canExpand);
                    row.appendChild(nameCell);
                    row.appendChild(textCell(node.field_type));

                    const formatted = root.ContextDebugValues.formatValue(node, tr, root.InstantServiceI18n.language);
                    const valueCell = textCell(formatted.text, node.error ? 'value error' : 'value');
                    if (formatted.raw) {
                        const raw = document.createElement('small');
                        raw.className = 'path';
                        raw.textContent = formatted.raw;
                        valueCell.appendChild(raw);
                    }
                    row.appendChild(valueCell);
                    const diagnosticPath = displayPath(node.path).replace(/\.data$/, '');
                    const errors = diagnostics.get(diagnosticPath) || [];
                    const unavailable = diagnosticsFailed && !diagnostics.has(diagnosticPath);
                    row.appendChild(textCell(
                        errors.join(' · ') || (unavailable ? tr('unavailable') : '—'),
                        errors.length || unavailable ? 'error' : ''
                    ));
                    get('nodes').appendChild(row);
                    if (open && node.expandable && !query) {
                        append(node.path, depth + 1, depth === 0 ? [] : [...ancestors, !last]);
                    }
                }

                if (branch.nodes.length < branch.total) {
                    const row = document.createElement('tr');
                    const cell = document.createElement('td');
                    const more = document.createElement('button');
                    cell.colSpan = 4;
                    const label = document.createElement('div');
                    label.className = 'object-name';
                    label.style.paddingLeft = `${depth * 28 + 62}px`;
                    more.textContent = tr('more');
                    more.addEventListener('click', async () => {
                        more.disabled = true;
                        try { await actions.more(path, branch); }
                        finally { more.disabled = false; }
                    });
                    label.appendChild(more);
                    cell.appendChild(label);
                    drawGuides(cell, depth, ancestors, true, false);
                    row.appendChild(cell);
                    get('nodes').appendChild(row);
                }
            }

            append([], 0);
            get('status').textContent = count ? tr('count', { count }) : tr('empty');
            get('limited').hidden = ![...branches.values()].some(branch => branch.limited);
        }
        return { render };
    }
    root.ContextDebugTree = { create };
})(window);
