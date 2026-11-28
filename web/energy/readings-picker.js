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
/* Sélecteur dédié : recherche et hiérarchie réutilisent le modèle des compteurs.
 * La sélection reste dans un dialogue pour laisser toute la largeur aux relevés. */
(function (root) {
    'use strict';
    function create(onSelect) {
        const get = id => document.getElementById(id);
        const dialog = get('readingsMeterDialog');
        const modelApi = root.InstantServiceMeterTreeModel;
        let meters = [], selected = '', expanded = new Set();
        const measured = meter => !meter.kind.Estimated;
        const unit = meter => meter.kind.Power?.input_unit || meter.unit;
        function draw() {
            const query = get('readingsMeterSearch').value.trim().toLocaleLowerCase();
            const matches = meters.filter(meter => [meter.name, meter.id, meter.kind.PeriodConsumption?.context_path || meter.kind.Cumulative?.context_path,
                meter.kind.Power?.context_path].join(' ').toLocaleLowerCase().includes(query));
            const model = modelApi.build(meters, matches);
            const open = query ? new Set(meters.map(meter => meter.id)) : expanded;
            const rows = modelApi.flatten(model, open);
            const list = get('readingsMeterChoices');
            list.replaceChildren();
            for (const row of rows) {
                const meter = model.byId.get(row.id);
                const item = document.createElement('div');
                item.className = 'readings-meter-choice';
                // Réutiliser exactement les raccords, prolongements et coudes de la
                // vue d'édition, y compris les ancêtres conservés lors d'une recherche.
                const indent = root.InstantServiceMeterTreeGuides.draw(item, row, open.has(meter.id));
                item.style.paddingLeft = `${12 + indent}px`;
                const children = model.children.get(meter.id) || [];
                const expand = document.createElement('button');
                expand.type = 'button';
                expand.className = 'readings-meter-expand';
                expand.textContent = children.length ? (open.has(meter.id) ? '−' : '+') : '';
                expand.disabled = !children.length || Boolean(query);
                expand.setAttribute('aria-label', `Déplier ou replier ${meter.name}`);
                expand.setAttribute('aria-expanded', String(open.has(meter.id)));
                expand.addEventListener('click', () => { expanded.has(meter.id) ? expanded.delete(meter.id) : expanded.add(meter.id); draw(); });
                const button = document.createElement('button');
                button.type = 'button'; button.className = 'readings-meter-select';
                button.disabled = !measured(meter);
                button.setAttribute('aria-pressed', String(meter.id === selected));
                const name = document.createElement('span'); name.textContent = `${meter.name} (${unit(meter)})`;
                const path = document.createElement('small'); path.textContent = meter.kind.PeriodConsumption?.context_path || meter.kind.Cumulative?.context_path || meter.kind.Power?.context_path || 'Compteur estimé';
                button.append(name, path);
                button.addEventListener('click', () => {
                    selected = meter.id;
                    get('readingsChooseMeter').textContent = `${meter.name} (${unit(meter)})`;
                    dialog.close();
                    onSelect(meter);
                });
                item.append(expand, button); list.append(item);
            }
            get('readingsMeterCount').textContent = `${matches.filter(measured).length} compteur(s) mesuré(s) correspondant(s)`;
        }
        get('readingsChooseMeter').addEventListener('click', () => { draw(); dialog.showModal(); get('readingsMeterSearch').focus(); });
        get('readingsMeterSearch').addEventListener('input', draw);
        get('readingsMeterClose').addEventListener('click', () => dialog.close());
        return {
            setMeters(items, current) {
                meters = items; selected = current;
                expanded = new Set(meters.filter(meter => !meter.parent_meter_id).map(meter => meter.id));
                const meter = meters.find(meter => meter.id === current && measured(meter));
                get('readingsChooseMeter').textContent = meter ? `${meter.name} (${unit(meter)})` : 'Choisir un compteur…';
                draw();
                return meter || null;
            },
        };
    }
    root.EnergyReadingsPicker = { create };
}(window));
