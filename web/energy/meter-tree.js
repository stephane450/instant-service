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
/* Vue arborescente des compteurs. Le modèle, le rendu et la sélection sont
 * séparés de la grille et des opérations de persistance de la configuration. */
(function (root) {
    'use strict';
    function create({ text, getSelected, setSelected, selectVisible, locationPath, edit, isolate, editor = null }) {
        const get = id => document.getElementById(id);
        const body = get('meterTreeBody');
        const expanded = new Set();
        const pageSize = 200;
        let page = 0, snapshot = null, filterKey = null, initialized = false;
        let model = null;
        function button(label, callback, className = '') {
            const element = document.createElement('button');
            element.type = 'button'; element.className = className; element.textContent = label;
            element.addEventListener('click', callback); return element;
        }
        function cell(row, content) {
            const td = document.createElement('td');
            if (typeof content === 'string') td.textContent = content; else td.appendChild(content);
            row.appendChild(td); return td;
        }
        function render() {
            if (!snapshot) return;
            const { usages, selected } = snapshot;
            const rows = root.InstantServiceMeterTreeModel.flatten(model, expanded);
            page = Math.max(0, Math.min(page, Math.ceil(rows.length / pageSize) - 1));
            body.replaceChildren();
            const usageIndex = new Map(usages.map(usage => [usage.id, usage]));
            for (const item of rows.slice(page * pageSize, (page + 1) * pageSize)) {
                const meter = item.meter;
                const row = document.createElement('tr');
                row.classList.toggle('meter-tree-context', item.context);
                row.classList.toggle('meter-tree-root', item.depth === 0);
                const checkbox = document.createElement('input');
                checkbox.type = 'checkbox'; checkbox.checked = selected.has(meter.id); checkbox.disabled = item.context;
                checkbox.setAttribute('aria-label', text('energy.csv.selectMeter', 'Sélectionner {name}', { name: meter.name }));
                checkbox.addEventListener('change', () => setSelected(meter.id, checkbox.checked));
                cell(row, checkbox);
                const name = document.createElement('div'); name.className = 'meter-tree-name';
                // Le tracé partage le pas d’indentation du navigateur de contexte.
                const indentation = Math.min(item.depth, 12) * 28;
                name.style.paddingInlineStart = `${indentation}px`;
                if (item.branch) {
                    const toggle = button(expanded.has(meter.id) ? '▾' : '▸', () => {
                        if (expanded.has(meter.id)) expanded.delete(meter.id); else expanded.add(meter.id);
                        render();
                        // Restaurer le focus après reconstruction des lignes du tableau.
                        body.querySelectorAll('[data-meter-toggle]').forEach(node => { if (node.dataset.meterToggle === meter.id) node.focus(); });
                    }, 'meter-tree-toggle');
                    toggle.dataset.meterToggle = meter.id;
                    toggle.setAttribute('aria-expanded', String(expanded.has(meter.id)));
                    toggle.setAttribute('aria-label', text(expanded.has(meter.id) ? 'energy.tree.collapseMeter' : 'energy.tree.expandMeter', expanded.has(meter.id) ? 'Replier {name}' : 'Déplier {name}', { name: meter.name }));
                    name.appendChild(toggle);
                } else {
                    const spacer = document.createElement('span'); spacer.className = 'meter-tree-spacer'; spacer.textContent = '•'; spacer.setAttribute('aria-hidden', 'true'); name.appendChild(spacer);
                }
                const label = document.createElement('span'); label.className = 'meter-tree-label'; label.textContent = meter.name; name.appendChild(label);
                const nameCell = cell(row, name);
                root.InstantServiceMeterTreeGuides.draw(nameCell, item, expanded.has(meter.id));
                if (meter.description) {
                    const description = document.createElement('div');
                    description.className = 'meter-description';
                    description.style.paddingInlineStart = `${indentation + 32}px`;
                    description.textContent = meter.description;
                    nameCell.appendChild(description);
                }
                const notices = [];
                if (item.context) notices.push(text('energy.tree.context', 'Ancêtre hors filtre'));
                if (item.issue) notices.push(text(`energy.tree.${item.issue}`, item.issue === 'orphan' ? 'Parent introuvable' : 'Cycle détecté : branche isolée pour affichage'));
                if (notices.length) {
                    const info = document.createElement('div'); info.className = 'meter-tree-meta';
                    info.style.paddingInlineStart = `${indentation + 32}px`;
                    info.textContent = notices.join(' · ');
                    nameCell.appendChild(info);
                }
                const badges = document.createElement('div'); badges.className = 'meter-tree-usages';
                for (const id of meter.usage_ids || [meter.usage_id].filter(Boolean)) {
                    const badge = document.createElement('span'); badge.className = 'meter-tree-usage';
                    badge.textContent = usageIndex.get(id)?.name || id;
                    // Les couleurs sont affectées comme propriété CSS, jamais comme balisage.
                    if (usageIndex.get(id)?.color) badge.style.borderLeftColor = usageIndex.get(id).color;
                    badges.appendChild(badge);
                }
                const usageCell = cell(row, badges);
                const locationCell = cell(row, meter.location_id ? locationPath(meter.location_id) : '—');
                const stateCell = cell(row, `${meter.unit} · ${text(meter.enabled !== false ? 'energy.tree.enabled' : 'energy.tree.disabled', meter.enabled !== false ? 'Activé' : 'Désactivé')}`);
                const count = cell(row, text('energy.tree.descendants', '{count} descendants', { count: item.descendants }));
                if (item.hidden) {
                    const hidden = document.createElement('div'); hidden.className = 'meter-tree-meta';
                    hidden.textContent = text('energy.tree.hidden', '{count} hors filtre', { count: item.hidden }); count.appendChild(hidden);
                }
                const actions = cell(row, button(text('energy.action.edit', 'Modifier'), () => edit(meter), 'btn btn-secondary'));
                // Proposer l’isolation même si le filtre a masqué tous les enfants.
                if (item.descendants > 0) {
                    const focus = button(text('energy.tree.isolate', 'Isoler la branche'), () => isolate(meter.id), 'btn btn-secondary');
                    focus.setAttribute('aria-label', text('energy.tree.isolateMeter', 'Afficher {name} et tous ses descendants', { name: meter.name }));
                    actions.appendChild(focus);
                }
                editor?.mountRow({ row, item, name, usageCell, locationCell, stateCell });
                body.appendChild(row);
            }
            if (!rows.length) {
                const row = document.createElement('tr'); const empty = cell(row, text('energy.meterFilters.empty', 'Aucun compteur ne correspond aux filtres'));
                empty.colSpan = 7; body.appendChild(row);
            }
            get('meterTreePrevious').disabled = page === 0;
            get('meterTreeNext').disabled = (page + 1) * pageSize >= rows.length;
            get('meterTreePage').textContent = text('energy.tree.page', 'Page {page}/{pages} · {count} lignes dépliées', { page: page + 1, pages: Math.max(1, Math.ceil(rows.length / pageSize)), count: rows.length });
            get('meterTreeSummary').textContent = text('energy.tree.summary', '{matches} compteurs correspondants · {ancestors} ancêtres de contexte', { matches: model.matched.size, ancestors: model.included.size - model.matched.size });
        }
        get('meterTreeExpandAll').addEventListener('click', () => { model?.included.forEach(id => expanded.add(id)); page = 0; render(); });
        get('meterTreeCollapseAll').addEventListener('click', () => { expanded.clear(); page = 0; render(); });
        get('meterTreeSelectVisible').addEventListener('click', () => selectVisible());
        get('meterTreePrevious').addEventListener('click', () => { page--; render(); });
        get('meterTreeNext').addEventListener('click', () => { page++; render(); });
        return {
            reveal(id) {
                const visited = new Set();
                while (id && !visited.has(id)) { visited.add(id); expanded.add(id); id = model?.parents.get(id); }
            },
            update(meters, matches, usages, rootId = null) {
                snapshot = { usages, selected: getSelected() };
                model = root.InstantServiceMeterTreeModel.build(meters, matches, rootId);
                const nextKey = JSON.stringify([rootId, matches.map(meter => meter.id)]);
                if (!initialized) { (model.children.get(null) || []).forEach(id => expanded.add(id)); initialized = meters.length > 0; }
                if (filterKey !== nextKey) {
                    page = 0;
                    if (rootId) model.included.forEach(id => expanded.add(id));
                    if (model.matched.size !== meters.length) {
                        model.included.forEach(id => { if (!model.matched.has(id)) expanded.add(id); });
                        // Déplier également les ancêtres qui correspondent eux-mêmes au filtre.
                        for (const id of model.included) { const parent = model.parents.get(id); if (parent) expanded.add(parent); }
                    }
                    filterKey = nextKey;
                }
                for (const id of expanded) if (!model.byId.has(id)) expanded.delete(id);
                render();
            },
        };
    }
    root.InstantServiceMeterTree = { create };
})(window);
