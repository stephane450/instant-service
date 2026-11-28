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
/* Contrôles d’édition de l’arbre : champs en ligne, sélection et glisser-déposer.
 * Les transactions et la validation sont déléguées au module d’opérations. */
(function (root) {
    'use strict';
    function create({ text, getMeters, getUsages, getLocations, getSelected, selectOnly, locationPath, reload, reveal }) {
        const get = id => document.getElementById(id);
        const panel = get('meterTreeWritePanel');
        const status = get('meterTreeWriteStatus');
        let dragged = null, signature = null;
        const tr = (key, fallback, params) => text(`energy.tree.${key}`, fallback, params);
        function button(label, callback) {
            const button = document.createElement('button'); button.type = 'button';
            button.className = 'btn btn-secondary'; button.textContent = label;
            button.dataset.treeWrite = ''; button.addEventListener('click', callback); return button;
        }
        const messages = {
            saving: ['saving', 'Enregistrement…'], saved: ['saved', 'Modification enregistrée.'],
            unchanged: ['unchangedEdit', 'Aucune modification.'], undone: ['undone', 'Dernière modification annulée.'],
            savedReloadFailed: ['savedReloadFailed', 'Modification enregistrée ; actualisation impossible. Rechargez la page.'],
        };
        const operations = root.InstantServiceMeterTreeOperations.create({
            getMeters, stringify: root.InstantServiceMeterCsv.stringify, reload,
            async request(action, payload) {
                const response = await fetch(`/api/energy/meters/csv/${action}`, {
                    method: 'POST', credentials: 'include', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
                });
                if (!response.ok) throw new Error(await response.text());
                return response.json();
            },
            notify(state, message, detail) {
                panel.disabled = state.busy;
                get('meterTreeBody').querySelectorAll('[data-tree-write]').forEach(control => {
                    control.disabled = state.busy || control.dataset.treeReadonly === 'true';
                    if (control.dataset.treeDrag) control.draggable = !control.disabled;
                });
                get('meterTreeUndo').disabled = state.busy || !state.canUndo;
                if (messages[message]) status.textContent = tr(...messages[message]);
                if (message === 'error') {
                    const codes = { PARENT_CYCLE: ['cycleMove', 'Déplacement refusé : le parent choisi appartient à la branche déplacée.'], EMPTY_SELECTION: ['emptySelection', 'Sélectionnez au moins un compteur.'], PREVIEW_STALE: ['staleEdit', 'La configuration a changé. Vérifiez les valeurs actualisées avant de recommencer.'] };
                    status.textContent = codes[detail] ? tr(...codes[detail]) : detail;
                }
                if (message) status.classList.toggle('is-error', message === 'error');
            },
        });
        function apply(ids, values) {
            if (!ids.length) { status.textContent = tr('emptySelection', 'Sélectionnez au moins un compteur.'); return; }
            return operations.execute(ids.map(id => ({ id, values })));
        }
        function select(options, current, label) {
            const control = document.createElement('select'); control.dataset.treeWrite = '';
            control.setAttribute('aria-label', label);
            for (const [id, name] of options) {
                const option = document.createElement('option'); option.value = id; option.textContent = name;
                control.appendChild(option);
            }
            control.value = current || ''; return control;
        }
        function usagePicker(container, current, commit, readonly = false, label = null) {
            const details = document.createElement('details'); details.className = 'meter-tree-usage-editor';
            const summary = document.createElement('summary'); summary.textContent = label || tr('editUsages', 'Modifier les usages');
            details.appendChild(summary); container.appendChild(details);
            if (readonly) { details.remove(); return; }
            details.addEventListener('toggle', () => {
                if (!details.open) return;
                details.replaceChildren(summary);
                const choices = document.createElement('div'); choices.className = 'meter-tree-usage-choices';
                const checkboxes = [];
                for (const usage of getUsages()) {
                    const label = document.createElement('label');
                    const checkbox = document.createElement('input'); checkbox.type = 'checkbox'; checkbox.value = usage.id;
                    checkbox.checked = current.includes(usage.id); checkbox.dataset.treeWrite = '';
                    checkboxes.push(checkbox); label.appendChild(checkbox);
                    const name = document.createElement('span'); name.textContent = usage.name; label.appendChild(name); choices.appendChild(label);
                }
                const save = button(tr('applyUsages', 'Appliquer les usages'), () => {
                    if (operations.state().busy) return;
                    const ids = checkboxes.filter(c => c.checked).map(c => c.value);
                    if (!ids.length) { status.textContent = tr('usageRequired', 'Choisissez au moins un usage.'); return; }
                    details.open = false; return commit(ids);
                });
                choices.appendChild(save); details.appendChild(choices);
            });
        }
        function move(ids, parent) {
            if (parent) reveal(parent);
            return operations.move(ids, parent || null);
        }
        function dropTarget(element, parent) {
            element.addEventListener('dragover', event => {
                if (!dragged || operations.state().busy) return;
                try { root.InstantServiceMeterTreeOperations.moveRoots(getMeters(), [dragged], parent); }
                catch (_) { if (event.dataTransfer) event.dataTransfer.dropEffect = 'none'; return; }
                event.preventDefault(); if (event.dataTransfer) event.dataTransfer.dropEffect = 'move';
                element.classList.add('meter-tree-drop-target');
            });
            element.addEventListener('dragleave', () => element.classList.remove('meter-tree-drop-target'));
            element.addEventListener('drop', event => {
                if (!dragged) return;
                event.preventDefault(); element.classList.remove('meter-tree-drop-target');
                const id = dragged; dragged = null; return move([id], parent);
            });
        }
        dropTarget(get('meterTreeRootDrop'), null);
        get('meterTreeRootDrop').addEventListener('click', () => move([...getSelected()], null));
        get('meterTreeMove').addEventListener('click', () => move([...getSelected()], get('meterTreeParentTarget').value));
        get('meterTreeSetLocation').addEventListener('click', () => apply([...getSelected()], { location_id: get('meterTreeLocationTarget').value || null }));
        get('meterTreeEnable').addEventListener('click', () => apply([...getSelected()], { enabled: true }));
        get('meterTreeDisable').addEventListener('click', () => apply([...getSelected()], { enabled: false }));
        get('meterTreeUndo').addEventListener('click', () => operations.undo());
        usagePicker(get('meterTreeBulkUsages'), [], ids => apply([...getSelected()], { usage_ids: ids }), false, tr('replaceSelectionUsages', 'Remplacer les usages de la sélection'));
        return {
            busy: () => operations.state().busy,
            editing: () => operations.state().busy || dragged !== null || !!get('meterTreePanel').querySelector('details[open], select:focus'),
            refresh() {
                const meters = getMeters(), locations = getLocations();
                const next = JSON.stringify([meters.map(m => [m.id, m.name]), locations.map(l => [l.id, l.name, l.parent_id])]);
                if (next !== signature) {
                    for (const [id, options, empty] of [
                        ['meterTreeParentTarget', meters.map(m => [m.id, `${m.name} (${m.id})`]), tr('root', 'À la racine')],
                        ['meterTreeLocationTarget', locations.map(l => [l.id, locationPath(l.id)]), tr('noLocation', 'Sans localisation')],
                    ]) {
                        const target = get(id), value = target.value;
                        target.replaceChildren();
                        for (const [key, name] of [['', empty], ...options]) {
                            const option = document.createElement('option'); option.value = key; option.textContent = name; target.appendChild(option);
                        }
                        target.value = value || '';
                    }
                    signature = next;
                }
            },
            mountRow({ row, item, name, usageCell, locationCell, stateCell }) {
                const meter = item.meter, readonly = item.context || operations.state().busy;
                dropTarget(row, meter.id);
                const handle = button('⋮⋮', () => { selectOnly(meter.id); get('meterTreeParentTarget').focus(); });
                handle.className = 'meter-tree-drag'; handle.dataset.treeDrag = meter.id;
                handle.dataset.treeReadonly = String(item.context); handle.disabled = readonly; handle.draggable = !readonly;
                handle.title = tr('drag', 'Glisser la branche vers son parent, ou cliquer pour préparer un déplacement au clavier');
                handle.setAttribute('aria-label', tr('moveMeter', 'Déplacer {name}', { name: meter.name }));
                handle.addEventListener('dragstart', event => {
                    if (item.context || operations.state().busy) { event.preventDefault(); return; }
                    dragged = meter.id;
                    if (event.dataTransfer) { event.dataTransfer.effectAllowed = 'move'; event.dataTransfer.setData('text/plain', meter.id); }
                });
                handle.addEventListener('dragend', () => {
                    dragged = null; get('meterTreePanel').querySelectorAll('.meter-tree-drop-target').forEach(node => node.classList.remove('meter-tree-drop-target'));
                });
                name.appendChild(handle);
                usagePicker(usageCell, meter.usage_ids || [], ids => apply([meter.id], { usage_ids: ids }), item.context);
                if (!item.context) {
                    locationCell.replaceChildren(button(meter.location_id ? locationPath(meter.location_id) : tr('noLocation', 'Sans localisation'), () => {
                        if (operations.state().busy) return;
                        const control = select([['', tr('noLocation', 'Sans localisation')], ...getLocations().map(l => [l.id, locationPath(l.id)])], meter.location_id, tr('locationEdit', 'Modifier la localisation'));
                        locationCell.replaceChildren(control); control.focus();
                        control.addEventListener('change', () => apply([meter.id], { location_id: control.value || null }));
                        control.addEventListener('keydown', event => { if (event.key === 'Escape') reload(); });
                    }));
                    const enabled = document.createElement('input'); enabled.type = 'checkbox'; enabled.checked = meter.enabled !== false;
                    enabled.dataset.treeWrite = ''; enabled.disabled = readonly;
                    enabled.setAttribute('aria-label', tr('enableMeter', 'Activer {name}', { name: meter.name }));
                    enabled.addEventListener('change', () => apply([meter.id], { enabled: enabled.checked }));
                    stateCell.replaceChildren(); stateCell.appendChild(enabled);
                    const unit = document.createElement('span'); unit.textContent = ` ${meter.unit}`; stateCell.appendChild(unit);
                }
                row.querySelectorAll('[data-tree-write]').forEach(control => { control.disabled = readonly; });
            },
        };
    }
    root.InstantServiceMeterTreeEditors = { create };
})(window);
