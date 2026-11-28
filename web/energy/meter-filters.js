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
(function (global) {
    'use strict';

    /** Retourne le compteur et tous ses descendants, sans récursion ni boucle en cas de cycle. */
    function subtreeIds(meters, rootId) {
        const children = new Map();
        for (const meter of meters) {
            if (!children.has(meter.parent_meter_id)) children.set(meter.parent_meter_id, []);
            children.get(meter.parent_meter_id).push(meter.id);
        }
        const ids = new Set();
        const pending = [rootId];
        while (pending.length) {
            const id = pending.pop();
            if (ids.has(id)) continue;
            ids.add(id);
            for (const child of children.get(id) || []) pending.push(child);
        }
        return ids;
    }

    function filterMeters(meters, locations, filters = {}) {
        const normalize = value => String(value || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLocaleLowerCase('fr');
        const words = normalize(filters.search).trim().split(/\s+/).filter(Boolean);
        const branch = filters.branch ? subtreeIds(meters, filters.branch) : null;
        const scope = new Set(filters.location ? [filters.location] : []);
        if (filters.location) {
            let changed = true;
            while (changed) {
                changed = false;
                for (const location of locations) {
                    if (scope.has(location.parent_id) && !scope.has(location.id)) {
                        scope.add(location.id);
                        changed = true;
                    }
                }
            }
        }
        return meters.filter(meter => {
            const source = meter.kind.PeriodConsumption?.context_path || meter.kind.Cumulative?.context_path || meter.kind.Power?.context_path || meter.kind.Estimated?.formula || '';
            const searchable = normalize(`${meter.name} ${source}`);
            return (!branch || branch.has(meter.id)) && words.every(word => searchable.includes(word))
                && (!filters.location || scope.has(meter.location_id))
                && (!filters.usage || (meter.usage_ids || [meter.usage_id]).includes(filters.usage))
                && (!filters.status || (filters.status === 'enabled' ? meter.enabled !== false : meter.enabled === false))
                && (!filters.role || (filters.role === 'general' ? !meter.parent_meter_id : !!meter.parent_meter_id));
        });
    }

    function create({ element, text, locationPath, onChange }) {
        const fields = {
            search: element('meterFilterSearch'), location: element('meterFilterLocation'),
            usage: element('meterFilterUsage'), branch: element('meterFilterBranch'), status: element('meterFilterStatus'), role: element('meterFilterRole'),
        };
        const reset = element('meterFiltersReset');
        const locationPicker = element('meterFilterLocationPicker');
        const usagePicker = element('meterFilterUsagePicker');
        const pickers = [locationPicker, usagePicker];
        for (const [name, control] of Object.entries(fields)) control.addEventListener(name === 'search' ? 'input' : 'change', onChange);
        document.addEventListener('click', event => {
            pickers.forEach(picker => { if (!picker.contains(event.target)) picker.open = false; });
        });
        pickers.forEach(picker => picker.addEventListener('keydown', event => {
            if (event.key === 'Escape' && picker.open) {
                event.preventDefault();
                picker.open = false;
                picker.querySelector('summary').focus();
            }
        }));
        element('meterBranchClear').addEventListener('click', () => {
            Object.values(fields).forEach(control => { control.value = ''; });
            onChange();
            element('meterViewTree').focus();
        });
        reset.addEventListener('click', () => {
            Object.values(fields).forEach(control => { control.value = ''; });
            onChange();
            fields.search.focus();
        });

        function choice(field, picker, item, color) {
            const label = document.createElement('label');
            label.className = 'meter-filter-choice';
            const radio = document.createElement('input');
            radio.type = 'radio';
            radio.name = `meter-filter-${field}`;
            radio.value = item.id;
            radio.checked = fields[field].value === item.id;
            radio.addEventListener('change', () => {
                fields[field].value = item.id;
                picker.open = false;
                onChange();
                picker.querySelector('summary').focus();
            });
            label.appendChild(radio);
            if (color !== undefined) {
                const swatch = document.createElement('span');
                swatch.className = 'meter-filter-swatch';
                swatch.setAttribute('aria-hidden', 'true');
                swatch.style.backgroundColor = color || '';
                label.appendChild(swatch);
            }
            const name = document.createElement('span');
            name.textContent = item.name;
            label.appendChild(name);
            return label;
        }

        function locationOptions(locations) {
            if (!locations.some(location => location.id === fields.location.value)) fields.location.value = '';
            const all = text('energy.meterFilters.allLocations', 'Toutes les localisations');
            element('meterFilterLocationLabel').textContent = fields.location.value ? locationPath(fields.location.value) : all;
            const tree = element('meterFilterLocationOptions');
            const expanded = new Set([...tree.querySelectorAll('[data-location-expand][aria-expanded="true"]')].map(button => button.dataset.locationExpand));
            const byId = new Map(locations.map(location => [location.id, location]));
            let current = byId.get(fields.location.value);
            const ancestors = new Set();
            while (current?.parent_id && !ancestors.has(current.parent_id)) {
                ancestors.add(current.parent_id);
                expanded.add(current.parent_id);
                current = byId.get(current.parent_id);
            }
            const byParent = new Map();
            for (const location of locations) {
                const parent = byId.has(location.parent_id) ? location.parent_id : '';
                if (!byParent.has(parent)) byParent.set(parent, []);
                byParent.get(parent).push(location);
            }
            tree.replaceChildren(choice('location', locationPicker, { id: '', name: all }));
            const visited = new Set();
            function append(parent, container) {
                for (const location of byParent.get(parent) || []) {
                    if (visited.has(location.id)) continue;
                    visited.add(location.id);
                    const item = document.createElement('li');
                    const row = document.createElement('div');
                    row.className = 'location-tree-row';
                    if (byParent.has(location.id)) {
                        const children = document.createElement('ul');
                        children.className = 'location-tree-children';
                        children.hidden = !expanded.has(location.id);
                        const expand = document.createElement('button');
                        expand.type = 'button';
                        expand.className = 'location-tree-expand';
                        expand.dataset.locationExpand = location.id;
                        expand.setAttribute('aria-expanded', String(!children.hidden));
                        const title = text('energy.location.expand', 'Déplier {name}', { name: location.name });
                        expand.setAttribute('aria-label', title);
                        expand.title = title;
                        expand.innerHTML = '<i data-lucide="chevron-right" aria-hidden="true"></i>';
                        expand.addEventListener('click', () => {
                            children.hidden = !children.hidden;
                            expand.setAttribute('aria-expanded', String(!children.hidden));
                        });
                        row.append(expand, choice('location', locationPicker, location));
                        append(location.id, children);
                        item.append(row, children);
                    } else {
                        const spacer = document.createElement('span');
                        spacer.className = 'location-tree-spacer';
                        row.append(spacer, choice('location', locationPicker, location));
                        item.appendChild(row);
                    }
                    container.appendChild(item);
                }
            }
            const list = document.createElement('ul');
            list.className = 'location-tree-list';
            append('', list);
            tree.appendChild(list);
        }

        function usageOptions(usages) {
            const selected = usages.find(usage => usage.id === fields.usage.value);
            if (!selected) fields.usage.value = '';
            const all = text('energy.meterFilters.allUsages', 'Tous les usages');
            element('meterFilterUsageLabel').textContent = selected?.name || all;
            element('meterFilterUsageColor').style.backgroundColor = selected?.color || '';
            element('meterFilterUsageOptions').replaceChildren(
                choice('usage', usagePicker, { id: '', name: all }, ''),
                ...usages.map(usage => choice('usage', usagePicker, usage, usage.color || '')),
            );
        }

        function update(meters, locations, usages) {
            locationOptions(locations);
            usageOptions(usages);
            const isolated = meters.find(meter => meter.id === fields.branch.value);
            if (!isolated) fields.branch.value = '';
            element('meterBranchScope').hidden = !isolated;
            element('meterBranchLabel').textContent = isolated ? text('energy.tree.isolated', 'Branche isolée : {name}', { name: isolated.name }) : '';
            const filters = Object.fromEntries(Object.entries(fields).map(([name, control]) => [name, control.value]));
            const visible = filterMeters(meters, locations, filters);
            const locale = window.InstantServiceI18n?.language || 'fr';
            element('meterFilterCount').textContent = text('energy.meterFilters.count', '{visible} / {total} compteurs', {
                visible: visible.length.toLocaleString(locale), total: meters.length.toLocaleString(locale),
            });
            reset.disabled = !Object.values(filters).some(Boolean);
            return visible;
        }

        return {
            update,
            branch: () => fields.branch.value,
            isolate(id) {
                // Retirer les filtres qui masquaient certains enfants avant de changer de périmètre.
                Object.values(fields).forEach(control => { control.value = ''; });
                fields.branch.value = id;
                pickers.forEach(picker => { picker.open = false; });
                onChange();
                element('meterBranchClear').focus();
            },
        };
    }

    if (typeof module !== 'undefined' && module.exports) module.exports = { filterMeters, subtreeIds };
    if (global) global.InstantServiceMeterFilters = { filterMeters, create };
})(typeof window === 'undefined' ? null : window);