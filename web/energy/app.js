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
/*
 * Page Energy Manager : CRUD localisations (hiérarchie configurable), usages
 * énergétiques et compteurs. Pas encore de calcul de consommation (brique suivante).
 */
(function () {
    'use strict';

    function energyText(key, fallback, params = {}) {
        return window.InstantServiceI18n
            ? window.InstantServiceI18n.tr(key, params, fallback)
            : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
                Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    }

    function energyLocale() {
        return window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
    }

    // ─── Onglets ────────────────────────────────────────────────────────────────
    document.querySelectorAll('.tab-btn').forEach((btn) => {
        btn.addEventListener('click', () => {
            document.querySelectorAll('.tab-btn').forEach((b) => b.classList.remove('active'));
            document.querySelectorAll('.tab-panel').forEach((p) => p.classList.remove('active'));
            btn.classList.add('active');
            document.getElementById(`tab-${btn.dataset.tab}`).classList.add('active');
        });
    });

    document.querySelectorAll('[data-close]').forEach((btn) => {
        btn.addEventListener('click', () => {
            document.getElementById(btn.dataset.close).classList.remove('show');
        });
    });

    let activeAlertDetails = null;
    window.addEventListener('instantservice:languagechange', () => {
        renderLocations();
        renderUsages();
        renderMeters();
        populateMeterLocationSelect();
        if (locationDialog?.classList.contains('show')) {
            const location = locations.find((item) => item.id === editingLocationId);
            locationDialogTitle.textContent = location
                ? energyText('energy.location.edit', "Modifier '{name}'", { name: location.name })
                : energyText('energy.location.new', 'Nouvelle localisation');
        }
        if (usageDialog?.classList.contains('show')) {
            const usage = usages.find((item) => item.id === editingUsageId);
            usageDialogTitle.textContent = usage
                ? energyText('energy.usage.edit', "Modifier '{name}'", { name: usage.name })
                : energyText('energy.usage.new', 'Nouvel usage');
        }
        if (meterDialog?.classList.contains('show')) {
            updateMeterKindFields();
            const meter = meters.find((item) => item.id === editingMeterId);
            meterDialogTitle.textContent = meter
                ? energyText('energy.meter.edit', "Modifier '{name}'", { name: meter.name })
                : energyText('energy.meter.new', 'Nouveau compteur');
            renderMeterAlertRules(serializeMeterAlertRules());
        }
        if (activeAlertDetails) openAlertDetails(activeAlertDetails.meter, activeAlertDetails.alerts);
    });

    async function checkResponse(response) {
        if (!response.ok) {
            await window.InstantServiceErrorBanner.handleApiError(response);
            throw new Error('Requête échouée');
        }
        return response;
    }

    async function apiGet(url) {
        const response = await fetch(url, { credentials: 'include' });
        await checkResponse(response);
        return response.json();
    }

    async function apiSend(url, method, payload) {
        const response = await fetch(url, {
            method,
            credentials: 'include',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload),
        });
        await checkResponse(response);
        return response.json();
    }

    async function apiDelete(url) {
        const response = await fetch(url, { method: 'DELETE', credentials: 'include' });
        await checkResponse(response);
    }

    // ─── Localisations ──────────────────────────────────────────────────────────
    let locations = [];
    const locationsBody = document.getElementById('locationsBody');
    const locationDialog = document.getElementById('locationDialog');
    const locationForm = document.getElementById('locationForm');
    const locationDialogTitle = document.getElementById('locationDialogTitle');
    const locationNameInput = document.getElementById('locationNameInput');
    const locationTypeInput = document.getElementById('locationTypeInput');
    const locationParentSelect = document.getElementById('locationParentSelect');
    let editingLocationId = null;

    function descendantIds(id) {
        const ids = new Set();
        let changed = true;
        while (changed) {
            changed = false;
            locations.forEach((loc) => {
                if (loc.parent_id && (loc.parent_id === id || ids.has(loc.parent_id)) && !ids.has(loc.id)) {
                    ids.add(loc.id);
                    changed = true;
                }
            });
        }
        return ids;
    }

    function populateLocationParentSelect(excludeId) {
        const excluded = excludeId ? descendantIds(excludeId) : new Set();
        if (excludeId) excluded.add(excludeId);
        locationParentSelect.replaceChildren(new Option(energyText('energy.location.root', '(racine)'), ''));
        for (const l of locations) {
            if (!excluded.has(l.id)) locationParentSelect.add(new Option(locationPath(l.id), l.id));
        }
    }

    function locationPath(locationId) {
        const path = [];
        let current = locations.find((location) => location.id === locationId);
        while (current) {
            path.unshift(current.name);
            current = locations.find((location) => location.id === current.parent_id);
        }
        return path.join(' / ');
    }

    function populateMeterLocationSelect() {
        const tree = document.getElementById('meterLocationTree');
        const toggle = document.getElementById('meterLocationToggle');
        const byParent = new Map();
        locations.forEach((location) => {
            const parentId = location.parent_id || '';
            if (!byParent.has(parentId)) byParent.set(parentId, []);
            byParent.get(parentId).push(location);
        });
        const expandedIds = new Set();
        let selectedAncestor = locations.find((location) => location.id === meterLocationSelect.value);
        while (selectedAncestor && selectedAncestor.parent_id) {
            expandedIds.add(selectedAncestor.parent_id);
            selectedAncestor = locations.find((location) => location.id === selectedAncestor.parent_id);
        }

        function appendChildren(parentId, depth, list) {
            (byParent.get(parentId) || []).forEach((location) => {
                const item = document.createElement('li');
                item.className = 'location-tree-item';
                const row = document.createElement('div');
                row.className = 'location-tree-row';
                const children = byParent.get(location.id) || [];
                if (children.length) {
                    const expand = document.createElement('button');
                    expand.type = 'button';
                    expand.className = 'location-tree-expand';
                    expand.textContent = '+';
                    expand.setAttribute('aria-label', energyText('energy.location.expand', 'Expand {name}', { name: location.name }));
                    expand.setAttribute('aria-expanded', 'false');
                    row.appendChild(expand);
                } else {
                    const spacer = document.createElement('span');
                    spacer.className = 'location-tree-spacer';
                    row.appendChild(spacer);
                }

                const choice = document.createElement('input');
                choice.type = 'radio';
                choice.name = 'meter-location-choice';
                choice.value = location.id;
                choice.checked = meterLocationSelect.value === location.id;
                choice.addEventListener('change', () => {
                    meterLocationSelect.value = location.id;
                    toggle.textContent = locationPath(location.id);
                    tree.hidden = true;
                    toggle.setAttribute('aria-expanded', 'false');
                });

                const label = document.createElement('label');
                label.className = 'location-tree-choice';
                label.appendChild(choice);
                const name = document.createElement('span');
                name.textContent = location.name;
                label.appendChild(name);
                row.appendChild(label);
                item.appendChild(row);

                if (children.length) {
                    const childList = document.createElement('ul');
                    childList.className = 'location-tree-children';
                    childList.hidden = !expandedIds.has(location.id);
                    appendChildren(location.id, depth + 1, childList);
                    const expand = row.querySelector('.location-tree-expand');
                    expand.textContent = childList.hidden ? '+' : '−';
                    expand.setAttribute('aria-expanded', String(!childList.hidden));
                    expand.addEventListener('click', () => {
                        childList.hidden = !childList.hidden;
                        expand.textContent = childList.hidden ? '+' : '−';
                        expand.setAttribute('aria-expanded', String(!childList.hidden));
                    });
                    item.appendChild(childList);
                }
                list.appendChild(item);
            });
        }

        const root = document.createElement('div');
        root.className = 'location-tree-root';
        const none = document.createElement('label');
        none.className = 'location-tree-choice location-tree-none';
        const noneChoice = document.createElement('input');
        noneChoice.type = 'radio';
        noneChoice.name = 'meter-location-choice';
        noneChoice.value = '';
        noneChoice.checked = !meterLocationSelect.value;
        noneChoice.addEventListener('change', () => {
            meterLocationSelect.value = '';
            toggle.textContent = energyText('energy.meter.noneLocation', 'Aucune localisation');
            tree.hidden = true;
            toggle.setAttribute('aria-expanded', 'false');
        });
        none.append(noneChoice, document.createTextNode(energyText('energy.meter.noneLocation', 'Aucune localisation')));
        root.appendChild(none);

        const list = document.createElement('ul');
        list.className = 'location-tree-list';
        appendChildren('', 0, list);
        root.appendChild(list);
        tree.replaceChildren(root);

        const selectedLocation = locations.find((location) => location.id === meterLocationSelect.value);
        toggle.textContent = selectedLocation ? locationPath(selectedLocation.id) : energyText('energy.meter.noneLocation', 'Aucune localisation');
    }

    function renderLocations() {
        locationsBody.innerHTML = '';
        const byParent = new Map();
        locations.forEach((loc) => {
            const key = loc.parent_id || '';
            if (!byParent.has(key)) byParent.set(key, []);
            byParent.get(key).push(loc);
        });

        function appendChildren(parentKey, depth) {
            (byParent.get(parentKey) || []).forEach((loc) => {
                const row = document.createElement('tr');
                const nameCell = document.createElement('td');
                const indent = document.createElement('span');
                indent.className = 'location-indent';
                indent.textContent = '    '.repeat(depth);
                nameCell.append(indent, loc.name);
                const typeCell = document.createElement('td');
                typeCell.textContent = loc.node_type;
                const parentCell = document.createElement('td');
                const parent = locations.find((l) => l.id === loc.parent_id);
                parentCell.textContent = parent ? parent.name : '—';
                const actionsCell = document.createElement('td');
                const editBtn = document.createElement('button');
                editBtn.className = 'btn btn-primary';
                editBtn.textContent = energyText('energy.action.edit', 'Modifier');
                editBtn.addEventListener('click', () => openLocationDialog(loc));
                const deleteBtn = document.createElement('button');
                deleteBtn.className = 'btn btn-danger';
                deleteBtn.textContent = energyText('energy.action.delete', 'Supprimer');
                deleteBtn.addEventListener('click', () => deleteLocation(loc.id));
                actionsCell.appendChild(editBtn);
                actionsCell.appendChild(deleteBtn);
                row.appendChild(nameCell);
                row.appendChild(typeCell);
                row.appendChild(parentCell);
                row.appendChild(actionsCell);
                locationsBody.appendChild(row);
                appendChildren(loc.id, depth + 1);
            });
        }
        appendChildren('', 0);
    }

    async function loadLocations() {
        locations = await apiGet('/api/energy/locations');
        renderLocations();
        populateMeterLocationSelect();
    }

    function openLocationDialog(location) {
        editingLocationId = location ? location.id : null;
        locationDialogTitle.textContent = location
            ? energyText('energy.location.edit', "Modifier '{name}'", { name: location.name })
            : energyText('energy.location.new', 'Nouvelle localisation');
        locationNameInput.value = location ? location.name : '';
        locationTypeInput.value = location ? location.node_type : '';
        populateLocationParentSelect(editingLocationId);
        locationParentSelect.value = location && location.parent_id ? location.parent_id : '';
        locationDialog.classList.add('show');
    }

    document.getElementById('newLocationBtn').addEventListener('click', () => openLocationDialog(null));

    locationForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        const payload = {
            id: editingLocationId || '',
            name: locationNameInput.value.trim(),
            node_type: locationTypeInput.value.trim(),
            parent_id: locationParentSelect.value || null,
        };
        const isEdit = !!editingLocationId;
        const url = isEdit ? `/api/energy/locations/${encodeURIComponent(editingLocationId)}` : '/api/energy/locations';
        try {
            await apiSend(url, isEdit ? 'PUT' : 'POST', payload);
        } catch (e) { return; }
        locationDialog.classList.remove('show');
        await loadLocations();
    });

    async function deleteLocation(id) {
        if (!confirm(energyText('energy.location.deleteConfirm', 'Supprimer cette localisation ?'))) return;
        try {
            await apiDelete(`/api/energy/locations/${encodeURIComponent(id)}`);
        } catch (e) { return; }
        await loadLocations();
    }

    // ─── Usages ─────────────────────────────────────────────────────────────────
    let usages = [];
    const meterUsageOptions = document.getElementById('meterUsageOptions');
    const usagesBody = document.getElementById('usagesBody');
    const usageDialog = document.getElementById('usageDialog');
    const usageForm = document.getElementById('usageForm');
    const usageDialogTitle = document.getElementById('usageDialogTitle');
    const usageNameInput = document.getElementById('usageNameInput');
    const usageColorInput = document.getElementById('usageColorInput');
    let editingUsageId = null;

    function populateMeterUsageSelect() {
        const options = usages.map((usage) => {
            const label = document.createElement('label');
            label.className = 'meter-usage-option';
            const checkbox = document.createElement('input');
            checkbox.type = 'checkbox';
            checkbox.value = usage.id;
            checkbox.addEventListener('change', () => {
                meterUsageOptions.querySelectorAll('input[type="checkbox"]').forEach((input) => input.setCustomValidity(''));
            });
            const name = document.createElement('span');
            name.textContent = usage.name;
            label.append(checkbox, name);
            return label;
        });
        meterUsageOptions.replaceChildren(...options);
    }

    function renderUsages() {
        usagesBody.innerHTML = '';
        usages.forEach((usage) => {
            const row = document.createElement('tr');
            const nameCell = document.createElement('td');
            nameCell.textContent = usage.name;
            const colorCell = document.createElement('td');
            if (usage.color) {
                const swatch = document.createElement('span');
                swatch.className = 'color-swatch';
                swatch.style.backgroundColor = usage.color;
                colorCell.append(swatch, usage.color);
            } else {
                colorCell.textContent = '—';
            }
            const actionsCell = document.createElement('td');
            const editBtn = document.createElement('button');
            editBtn.className = 'btn btn-primary';
                editBtn.textContent = energyText('energy.action.edit', 'Modifier');
            editBtn.addEventListener('click', () => openUsageDialog(usage));
            const deleteBtn = document.createElement('button');
            deleteBtn.className = 'btn btn-danger';
                deleteBtn.textContent = energyText('energy.action.delete', 'Supprimer');
            deleteBtn.addEventListener('click', () => deleteUsage(usage.id));
            actionsCell.appendChild(editBtn);
            actionsCell.appendChild(deleteBtn);
            row.appendChild(nameCell);
            row.appendChild(colorCell);
            row.appendChild(actionsCell);
            usagesBody.appendChild(row);
        });
    }

    async function loadUsages() {
        usages = await apiGet('/api/energy/usages');
        renderUsages();
        populateMeterUsageSelect();
    }

    function openUsageDialog(usage) {
        editingUsageId = usage ? usage.id : null;
        usageDialogTitle.textContent = usage
            ? energyText('energy.usage.edit', "Modifier '{name}'", { name: usage.name })
            : energyText('energy.usage.new', 'Nouvel usage');
        usageNameInput.value = usage ? usage.name : '';
        usageColorInput.value = (usage && usage.color) || '#667eea';
        usageDialog.classList.add('show');
    }

    document.getElementById('newUsageBtn').addEventListener('click', () => openUsageDialog(null));

    usageForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        const payload = { name: usageNameInput.value.trim(), color: usageColorInput.value };
        const isEdit = !!editingUsageId;
        const url = isEdit ? `/api/energy/usages/${encodeURIComponent(editingUsageId)}` : '/api/energy/usages';
        try {
            await apiSend(url, isEdit ? 'PUT' : 'POST', payload);
        } catch (e) { return; }
        usageDialog.classList.remove('show');
        await loadUsages();
    });

    async function deleteUsage(id) {
        if (!confirm(energyText('energy.usage.deleteConfirm', 'Supprimer cet usage ?'))) return;
        try {
            await apiDelete(`/api/energy/usages/${encodeURIComponent(id)}`);
        } catch (e) { return; }
        await loadUsages();
    }

    // ─── Compteurs ──────────────────────────────────────────────────────────────
    let meters = [];
    let visibleMeters = [];
    let meterTree = null;
    let meterTreeEditor = null;
    let meterViews = null;
    const selectedMeterIds = new Set();
    const selectAllMeters = document.getElementById('meterCsvSelectAll');
    function updateMeterSelection() {
        const count = visibleMeters.filter(m => selectedMeterIds.has(m.id)).length;
        selectAllMeters.checked = visibleMeters.length > 0 && count === visibleMeters.length;
        selectAllMeters.indeterminate = count > 0 && count < visibleMeters.length;
        document.getElementById('meterCsvSelectionCount').textContent = energyText('energy.csv.selectionCount', '{count} sélectionnés', { count: selectedMeterIds.size });
    }
    selectAllMeters.addEventListener('change', () => {
        visibleMeters.forEach(m => selectAllMeters.checked ? selectedMeterIds.add(m.id) : selectedMeterIds.delete(m.id));
        renderMeters();
    });
    let meterAlertEvents = [];
    const metersBody = document.getElementById('metersBody');
    const meterFilters = window.InstantServiceMeterFilters.create({
        element: id => document.getElementById(id), text: energyText, locationPath, onChange: renderMeters,
    });
    const meterDialog = document.getElementById('meterDialog');
    const alertDetailsDialog = document.getElementById('alertDetailsDialog');
    const alertDetailsTitle = document.getElementById('alertDetailsTitle');
    const alertDetailsContent = document.getElementById('alertDetailsContent');
    const meterForm = document.getElementById('meterForm');
    const meterDialogTitle = document.getElementById('meterDialogTitle');
    const meterNameInput = document.getElementById('meterNameInput');
    const meterDescriptionInput = document.getElementById('meterDescriptionInput');
    const meterUnitInput = document.getElementById('meterUnitInput');
    const meterInputUnitField = document.getElementById('meterInputUnitField');
    const meterInputUnitInput = document.getElementById('meterInputUnitInput');
    const meterIntegrationFactorField = document.getElementById('meterIntegrationFactorField');
    const meterIntegrationFactorInput = document.getElementById('meterIntegrationFactorInput');
    const meterConversionPreview = document.getElementById('meterConversionPreview');
    let integrationUnits = null;
    const meterLocationSelect = document.getElementById('meterLocationSelect');
    const meterLocationToggle = document.getElementById('meterLocationToggle');
    const meterLocationTree = document.getElementById('meterLocationTree');
    const meterParentSelect = document.getElementById('meterParentSelect');
    const meterKindSelect = document.getElementById('meterKindSelect');
    const meterSourceField = document.getElementById('meterSourceField');
    const meterSourceSelect = document.getElementById('meterSourceSelect');
    const meterSourceHint = document.getElementById('meterSourceHint');
    const meterContextPathField = document.getElementById('meterContextPathField');
    const meterContextPathInput = document.getElementById('meterContextPathInput');
    const meterUnitPerCountField = document.getElementById('meterUnitPerCountField');
    const meterUnitPerCountInput = document.getElementById('meterUnitPerCountInput');
    const meterFormulaField = document.getElementById('meterFormulaField');
    const meterFormulaInput = document.getElementById('meterFormulaInput');
    const meterSamplingIntervalField = document.getElementById('meterSamplingIntervalField');
    const meterSamplingIntervalInput = document.getElementById('meterSamplingIntervalInput');
    const meterEnabledInput = document.getElementById('meterEnabledInput');
    const meterAlertRules = document.getElementById('meterAlertRules');
    let editingMeterId = null;

    meterLocationToggle.addEventListener('click', () => {
        meterLocationTree.hidden = !meterLocationTree.hidden;
        meterLocationToggle.setAttribute('aria-expanded', String(!meterLocationTree.hidden));
    });

    const meterAlertEditor = window.InstantServiceMeterAlertRules.create({
        container: meterAlertRules, text: energyText,
        samplingSeconds: () => Number(meterSamplingIntervalInput.value) || 60,
        meterKind: () => meterKindSelect.value, unit: () => meterUnitInput.value || 'unité',
    });

    function appendMeterAlertRule(rule = {}) { meterAlertEditor.append(rule); }

    function renderMeterAlertRules(rules) {
        meterAlertEditor.render(rules);
    }

    function serializeMeterAlertRules() {
        return meterAlertEditor.serialize();
    }

    meterKindSelect.addEventListener('change', () => meterAlertEditor.refresh());
    meterUnitInput.addEventListener('input', () => meterAlertEditor.refresh());
    document.getElementById('addMeterAlertRuleBtn').addEventListener('click', () => appendMeterAlertRule());

    function meterKindLabel(kind) {
        if (kind.PeriodConsumption) return energyText('energy.meter.kind.periodConsumption', 'Consommation par période') + ` (${kind.PeriodConsumption.period}, ${kind.PeriodConsumption.timezone})`;
        if (kind.Cumulative) return energyText('energy.meter.kind.cumulativeLabel', 'Index cumulatif ({path})', { path: kind.Cumulative.context_path });
        if (kind.Power) return energyText('energy.meter.kind.powerLabel', 'Puissance / débit ({path})', { path: kind.Power.context_path });
        if (kind.Estimated) return energyText('energy.meter.kind.estimatedLabel', 'Estimé');
        return '—';
    }

    function meterContextPath(kind) {
        if (kind.PeriodConsumption) return kind.PeriodConsumption.context_path;
        if (kind.Cumulative) return kind.Cumulative.context_path;
        if (kind.Power) return kind.Power.context_path;
        return '—';
    }

    function meterDescendantIds(id) {
        const ids = new Set();
        let changed = true;
        while (changed) {
            changed = false;
            meters.forEach((m) => {
                if (m.parent_meter_id && (m.parent_meter_id === id || ids.has(m.parent_meter_id)) && !ids.has(m.id)) {
                    ids.add(m.id);
                    changed = true;
                }
            });
        }
        return ids;
    }

    function populateMeterParentSelect(excludeId) {
        const excluded = excludeId ? meterDescendantIds(excludeId) : new Set();
        if (excludeId) excluded.add(excludeId);
        meterParentSelect.replaceChildren(new Option(energyText('energy.meter.none', '(aucun)'), ''));
        for (const m of meters) {
            if (!excluded.has(m.id)) meterParentSelect.add(new Option(m.name, m.id));
        }
    }

    function updateMeterKindFields() {
        const kind = meterKindSelect.value;
        const periodConsumption = kind === 'PeriodConsumption';
        document.getElementById('meterPeriodField').classList.toggle('hidden', !periodConsumption);
        document.getElementById('meterPeriodTimezone').required = periodConsumption;
        document.getElementById('meterPeriodTimezone').disabled = !periodConsumption;
        if (periodConsumption) meterSourceSelect.value = 'questdb';
        meterSourceSelect.disabled = periodConsumption;
        const external = meterSourceSelect.value === 'questdb';
        meterSourceField.classList.toggle('hidden', kind === 'Estimated');
        meterSourceHint.textContent = external
            ? energyText('energy.meter.source.questdbHint', 'Lecture seule des données au format Historian, alimentées par un autre producteur. Aucun abonnement créé.')
            : energyText('energy.meter.source.contextHint', 'La valeur du contexte est enregistrée périodiquement dans QuestDB.');
        meterContextPathField.querySelector('label').textContent = external
            ? energyText('energy.meter.seriesPath', 'Chemin de la série QuestDB')
            : energyText('energy.meter.contextPath', 'Chemin du contexte (context_path)');
        meterSamplingIntervalField.querySelector('label').textContent = external
            ? energyText('energy.meter.expectedSampling', 'Cadence attendue des données (secondes, pour les alertes)')
            : energyText('energy.meter.sampling', "Cadence d'échantillonnage Historian (secondes)");
        meterContextPathField.classList.toggle('hidden', kind === 'Estimated');
        meterUnitPerCountField.classList.toggle('hidden', kind !== 'Cumulative');
        meterFormulaField.classList.toggle('hidden', kind !== 'Estimated');
        meterSamplingIntervalField.classList.toggle('hidden', kind === 'Estimated' || periodConsumption);
        updateMeterConversion();
    }

    function updateMeterConversion() {
        const active = meterKindSelect.value === 'Power';
        meterInputUnitField.classList.toggle('hidden', !active);
        meterInputUnitInput.required = active;
        meterInputUnitInput.disabled = !active;
        meterInputUnitInput.setCustomValidity('');
        meterIntegrationFactorInput.setCustomValidity('');
        if (!active) {
            meterIntegrationFactorField.classList.add('hidden');
            meterIntegrationFactorInput.required = false;
            meterIntegrationFactorInput.disabled = true;
            return;
        }
        const input = meterInputUnitInput.value.trim();
        const output = meterUnitInput.value.trim();
        const result = window.InstantServiceMeterUnits.resolve(integrationUnits || [], input, output, meterIntegrationFactorInput.valueAsNumber);
        const suggestion = window.InstantServiceMeterUnits.resolve(integrationUnits || [], input, output, NaN);
        const unavailable = integrationUnits === null;
        meterIntegrationFactorField.classList.remove('hidden');
        meterIntegrationFactorInput.placeholder = suggestion.factor == null ? '' : String(suggestion.factor);
        meterIntegrationFactorInput.required = !unavailable && !suggestion.factor;
        meterIntegrationFactorInput.disabled = unavailable;
        const error = unavailable
            ? energyText('energy.meter.unitsUnavailable', 'Catalogue des conversions indisponible. Actualisez la page.')
            : !result.factor ? energyText('energy.meter.factorRequired', 'Renseignez un facteur fini strictement positif pour cette conversion personnalisée.') : '';
        meterInputUnitInput.setCustomValidity(error);
        const warning = result.incompatible
            ? energyText('energy.meter.unitsIncompatible', 'Attention : unités de familles différentes. Vérifiez la signification du facteur personnalisé.') : '';
        const preview = error || energyText('energy.meter.conversionPreview', '1 {input} pendant 1 h = {factor} {output}', {
            input, output, factor: Number(result.factor.toPrecision(10)),
        });
        meterConversionPreview.textContent = [warning, preview].filter(Boolean).join(' ');
    }
    meterInputUnitInput.addEventListener('input', () => {
        const output = window.InstantServiceMeterUnits.defaultOutput(integrationUnits || [], meterInputUnitInput.value.trim());
        if (output) meterUnitInput.value = output;
        updateMeterConversion();
        meterAlertEditor.refresh();
    });
    meterUnitInput.addEventListener('input', updateMeterConversion);
    meterIntegrationFactorInput.addEventListener('input', updateMeterConversion);
    meterKindSelect.addEventListener('change', updateMeterKindFields);
    meterSourceSelect.addEventListener('change', updateMeterKindFields);

    function formatAlertDuration(milliseconds) {
        let seconds = Math.round(milliseconds / 1000);
        const parts = [];
        const hours = Math.floor(seconds / 3600);
        seconds %= 3600;
        const minutes = Math.floor(seconds / 60);
        seconds %= 60;
        if (hours) parts.push(`${hours} h`);
        if (minutes) parts.push(`${minutes} min`);
        if (seconds || parts.length === 0) parts.push(`${seconds} s`);
        return parts.join(' ');
    }

    function addAlertDetail(label, value, details) {
        const term = document.createElement('dt');
        term.textContent = label;
        const description = document.createElement('dd');
        description.textContent = value;
        details.append(term, description);
    }

    function openAlertDetails(meter, alerts) {
        activeAlertDetails = { meter, alerts };
        alertDetailsTitle.textContent = energyText('energy.alert.activeTitle', 'Alertes actives — {name}', { name: meter.name });
        alertDetailsContent.replaceChildren();
        alerts.forEach((alert) => {
            const rule = (meter.alert_rules || []).find((item) => item.id === alert.rule_id);
            const card = document.createElement('section');
            card.className = 'alert-detail-card';
            const heading = document.createElement('h3');
            heading.textContent = alert.rule_name;
            card.appendChild(heading);

            const explanation = document.createElement('p');
            const metric = rule ? rule.metric : alert.metric;
            explanation.hidden = metric === 'consumption' || metric === 'index_decrease';
            explanation.textContent = metric === 'unaccounted_rate'
                ? energyText('energy.alert.detail.unaccounted', 'Cette alerte suit la différence entre le débit du compteur principal et celui de ses sous-compteurs directs. Un écart positif peut correspondre à une consommation qui n’est pas ventilée, ou à une mesure à vérifier.')
                : energyText('energy.alert.detail.consumption', 'Cette alerte suit le rythme de consommation de ce compteur, ramené à une heure à partir des relevés récents.');
            card.appendChild(explanation);

            const details = document.createElement('dl');
            const valueLabel = metric === 'consumption' ? energyText('energy.alert.detail.quantity', 'Quantité consommée')
                : metric === 'index_decrease' ? energyText('energy.alert.detail.drop', 'Baisse détectée')
                    : energyText('energy.alert.detail.observed', 'Débit observé');
            addAlertDetail(valueLabel, `${alert.current_rate.toLocaleString(energyLocale(), { maximumFractionDigits: 1 })} ${alert.unit_per_hour}`, details);
            const comparison = rule?.comparison === 'below' ? energyText('energy.alert.lessThan', 'moins de') : energyText('energy.alert.moreThan', 'plus de');
            addAlertDetail(energyText('energy.alert.detail.threshold', 'Seuil de déclenchement'), `${comparison} ${alert.threshold.toLocaleString(energyLocale(), { maximumFractionDigits: 1 })} ${alert.unit_per_hour}`, details);
            if (rule) {
                if (metric !== 'index_decrease') addAlertDetail(energyText('energy.alert.detail.period', 'Période examinée'), rule.period?.kind === 'calendar_day' ? `${energyText('energy.alert.calendarDay', 'Journée civile')} (${rule.period.timezone})` : formatAlertDuration(rule.window_ms), details);
                addAlertDetail(energyText('energy.alert.detail.duration', 'Durée nécessaire au déclenchement'), rule.for_ms > 0 ? formatAlertDuration(rule.for_ms) : energyText('energy.alert.detail.noDelay', 'aucun délai supplémentaire'), details);
            }
            addAlertDetail(energyText('energy.alert.detail.activeSince', 'Active depuis'), new Date(alert.triggered_at_ms).toLocaleString(energyLocale()), details);
            card.appendChild(details);

            const guidance = document.createElement('p');
            guidance.className = 'alert-detail-guidance';
            guidance.textContent = energyText('energy.alert.detail.guidance', 'L’alerte signale un dépassement, mais n’en identifie pas la cause. Vérifiez les équipements en fonctionnement et la cohérence des relevés du compteur.');
            card.appendChild(guidance);
            alertDetailsContent.appendChild(card);
        });
        alertDetailsDialog.classList.add('show');
    }

    function renderMeters() {
        metersBody.innerHTML = '';
        const visible = meterFilters.update(meters, locations, usages);
        visibleMeters = visible;
        updateMeterSelection();
        if (meterViews?.current() === 'tree') {
            meterTreeEditor?.refresh();
            // Un ancien module de filtres encore en cache ne doit pas bloquer le rendu.
            meterTree.update(meters, visible, usages, meterFilters.branch?.() || null);
            return;
        }
        if (!visible.length) {
            const row = document.createElement('tr');
            const cell = document.createElement('td');
            cell.colSpan = 10;
            cell.className = 'meter-filter-empty';
            cell.textContent = energyText('energy.meterFilters.empty', 'Aucun compteur ne correspond aux filtres');
            row.appendChild(cell);
            metersBody.appendChild(row);
        }
        visible.forEach((meter) => {
            const row = document.createElement('tr');
            const selectionCell = document.createElement('td');
            const selection = document.createElement('input');
            selection.type = 'checkbox';
            selection.checked = selectedMeterIds.has(meter.id);
            selection.setAttribute('aria-label', energyText('energy.csv.selectMeter', 'Sélectionner {name}', { name: meter.name }));
            selection.addEventListener('change', () => {
                if (selection.checked) selectedMeterIds.add(meter.id); else selectedMeterIds.delete(meter.id);
                updateMeterSelection();
            });
            selectionCell.appendChild(selection);
            row.appendChild(selectionCell);
            const nameCell = document.createElement('td');
            nameCell.textContent = meter.name;
            if (meter.description) nameCell.title = meter.description;
            if (!meter.kind.Estimated) {
                const curve = document.createElement('a');
                curve.className = 'meter-curve-link';
                curve.href = `/trends/?meter=${encodeURIComponent(meter.id)}`;
                curve.title = energyText('energy.alert.history', `Historique de ${meter.name}`, { name: meter.name });
                curve.setAttribute('aria-label', curve.title);
                curve.innerHTML = '<i data-lucide="chart-no-axes-combined"></i>';
                nameCell.appendChild(curve);
            }
            if (meter.description) {
                const description = document.createElement('div');
                description.className = 'meter-description';
                description.textContent = meter.description;
                nameCell.appendChild(description);
            }
            const alertsCell = document.createElement('td');
            const rules = meter.alert_rules || [];
            const enabledRules = rules.filter((rule) => rule.enabled !== false);
            const activeAlerts = meterAlertEvents.filter((alert) => alert.active && alert.meter_id === meter.id);
            if (rules.length > 0) {
                const badges = document.createElement('div');
                badges.className = 'meter-alerts-stack';
                const configured = document.createElement('span');
                configured.className = `meter-alert-configured${enabledRules.length ? '' : ' is-disabled'}`;
                configured.textContent = energyText('energy.alert.count', '{enabled}/{total} RÈGLES', { enabled: enabledRules.length, total: rules.length });
                configured.title = rules.map((rule) => `${energyText(rule.enabled === false ? 'energy.alert.disabled' : 'energy.alert.enabled', rule.enabled === false ? 'Désactivée' : 'Activée')} : ${rule.name}`).join('\n');
                badges.appendChild(configured);
                if (activeAlerts.length > 0) {
                    const active = document.createElement('button');
                    active.type = 'button';
                    active.className = 'meter-alert-active';
                    active.textContent = energyText('energy.alert.activeCount', '{count} ACTIVE', { count: activeAlerts.length });
                    active.title = activeAlerts.map((alert) => alert.rule_name).join('\n');
                    active.setAttribute('aria-haspopup', 'dialog');
                    active.addEventListener('click', () => openAlertDetails(meter, activeAlerts));
                    badges.appendChild(active);
                }
                alertsCell.appendChild(badges);
            } else {
                alertsCell.textContent = '—';
                alertsCell.className = 'meter-alerts-empty';
            }
            const usageCell = document.createElement('td');
            const usageIds = meter.usage_ids || [meter.usage_id].filter(Boolean);
            usageCell.textContent = usageIds.map((id) => {
                const usage = usages.find((u) => u.id === id);
                return usage ? usage.name : id;
            }).join(', ');
            const locationCell = document.createElement('td');
            const location = locations.find((l) => l.id === meter.location_id);
            locationCell.textContent = location ? locationPath(location.id) : '—';
            const kindCell = document.createElement('td');
            kindCell.textContent = meterKindLabel(meter.kind);
            const pathCell = document.createElement('td');
            pathCell.textContent = meterContextPath(meter.kind);
            const unitCell = document.createElement('td');
            unitCell.textContent = meter.unit;
            const enabledCell = document.createElement('td');
            enabledCell.textContent = energyText(meter.enabled ? 'energy.value.yes' : 'energy.value.no', meter.enabled ? 'oui' : 'non');
            const actionsCell = document.createElement('td');
            const editBtn = document.createElement('button');
            editBtn.className = 'btn btn-primary';
            editBtn.textContent = energyText('energy.action.edit', 'Modifier');
            editBtn.addEventListener('click', () => openMeterDialog(meter));
            const deleteBtn = document.createElement('button');
            deleteBtn.className = 'btn btn-danger';
            deleteBtn.textContent = energyText('energy.action.delete', 'Supprimer');
            deleteBtn.addEventListener('click', () => deleteMeter(meter.id));
            actionsCell.appendChild(editBtn);
            actionsCell.appendChild(deleteBtn);
            row.appendChild(nameCell);
            row.appendChild(alertsCell);
            row.appendChild(usageCell);
            row.appendChild(locationCell);
            row.appendChild(kindCell);
            row.appendChild(pathCell);
            row.appendChild(unitCell);
            row.appendChild(enabledCell);
            row.appendChild(actionsCell);
            metersBody.appendChild(row);
        });
        lucide.createIcons();
    }

    async function loadMeters() {
        meters = await apiGet('/api/energy/meters');
        for (const id of selectedMeterIds) if (!meters.some(m => m.id === id)) selectedMeterIds.delete(id);
        try { meterAlertEvents = await apiGet('/api/energy/alerts'); }
        catch (e) { meterAlertEvents = []; }
        renderMeters();
    }

    async function refreshMeterAlertEvents() {
        // Ne pas reconstruire les lignes pendant une saisie ou un déplacement de branche.
        if (meterViews?.current() === 'tree' && meterTreeEditor?.editing()) return;
        try {
            meterAlertEvents = await apiGet('/api/energy/alerts');
            if (meterViews?.current() === 'tree' && meterTreeEditor?.editing()) return;
            renderMeters();
        } catch (e) { /* conserve le dernier état connu si l'API est momentanément indisponible */ }
    }
    setInterval(refreshMeterAlertEvents, 30_000);
    window.addEventListener('energy:alerts-changed', refreshMeterAlertEvents);

    function openMeterDialog(meter) {
        editingMeterId = meter ? meter.id : null;
        meterDialogTitle.textContent = meter
            ? energyText('energy.meter.edit', "Modifier '{name}'", { name: meter.name })
            : energyText('energy.meter.new', 'Nouveau compteur');
        meterNameInput.value = meter ? meter.name : '';
        meterDescriptionInput.value = meter?.description || '';
        meterUnitInput.value = meter ? meter.unit : '';
        const selectedUsageIds = meter ? (meter.usage_ids || [meter.usage_id].filter(Boolean)) : (usages[0] ? [usages[0].id] : []);
        meterUsageOptions.querySelectorAll('input[type="checkbox"]').forEach((checkbox) => {
            checkbox.checked = selectedUsageIds.includes(checkbox.value);
        });
        meterLocationSelect.value = meter && meter.location_id ? meter.location_id : '';
        populateMeterLocationSelect();
        populateMeterParentSelect(editingMeterId);
        meterParentSelect.value = meter && meter.parent_meter_id ? meter.parent_meter_id : '';
        meterSourceSelect.value = meter ? (meter.source || 'context') : 'context';
        meterEnabledInput.checked = meter ? meter.enabled : true;
        meterSamplingIntervalInput.value = meter ? Math.round(meter.sampling_interval_ms / 1000) : 60;
        renderMeterAlertRules(meter ? (meter.alert_rules || []) : []);

        const kind = meter ? meter.kind : { Cumulative: { context_path: '', unit_per_count: 1 } };
        meterInputUnitInput.value = kind.Power?.input_unit || '';
        meterIntegrationFactorInput.value = kind.Power?.integration_factor ?? '';
        document.getElementById('meterPeriodSelect').value = kind.PeriodConsumption?.period || 'monthly';
        const timezone = kind.PeriodConsumption?.timezone || 'Europe/Paris';
        const timezoneSelect = document.getElementById('meterPeriodTimezone');
        timezoneSelect.replaceChildren(...window.InstantServiceTimezones.list([timezone]).map(zone => new Option(zone, zone)));
        timezoneSelect.value = timezone;
        if (kind.PeriodConsumption) {
            meterKindSelect.value = 'PeriodConsumption';
            meterContextPathInput.value = kind.PeriodConsumption.context_path;
            meterFormulaInput.value = '';
        } else if (kind.Cumulative) {
            meterKindSelect.value = 'Cumulative';
            meterContextPathInput.value = kind.Cumulative.context_path;
            meterUnitPerCountInput.value = kind.Cumulative.unit_per_count;
            meterFormulaInput.value = '';
        } else if (kind.Power) {
            meterKindSelect.value = 'Power';
            meterContextPathInput.value = kind.Power.context_path;
            meterUnitPerCountInput.value = 1;
            meterFormulaInput.value = '';
        } else {
            meterKindSelect.value = 'Estimated';
            meterContextPathInput.value = '';
            meterFormulaInput.value = kind.Estimated ? kind.Estimated.formula : '';
        }
        updateMeterKindFields();
        meterAlertEditor.refresh();
        meterDialog.classList.add('show');
    }

    document.getElementById('newMeterBtn').addEventListener('click', () => openMeterDialog(null));

    meterForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        const usageCheckboxes = Array.from(meterUsageOptions.querySelectorAll('input[type="checkbox"]'));
        const usageIds = usageCheckboxes.filter((checkbox) => checkbox.checked).map((checkbox) => checkbox.value);
        if (usageIds.length === 0) {
            if (usageCheckboxes.length > 0) {
                usageCheckboxes[0].setCustomValidity(energyText('energy.validation.usageRequired', 'Sélectionnez au moins un usage.'));
                usageCheckboxes[0].reportValidity();
            }
            return;
        }
        let kind;
        if (meterKindSelect.value === 'PeriodConsumption') {
            kind = { PeriodConsumption: { context_path: meterContextPathInput.value.trim(),
                period: document.getElementById('meterPeriodSelect').value,
                timezone: document.getElementById('meterPeriodTimezone').value.trim() } };
        } else if (meterKindSelect.value === 'Cumulative') {
            kind = { Cumulative: { context_path: meterContextPathInput.value.trim(), unit_per_count: parseFloat(meterUnitPerCountInput.value) || 1 } };
        } else if (meterKindSelect.value === 'Power') {
            updateMeterConversion();
            if (!meterForm.reportValidity()) return;
            const input = meterInputUnitInput.value.trim();
            const conversion = window.InstantServiceMeterUnits.resolve(integrationUnits || [], input, meterUnitInput.value.trim(), meterIntegrationFactorInput.valueAsNumber);
            kind = { Power: { context_path: meterContextPathInput.value.trim(), input_unit: input,
                integration_factor: conversion.automatic ? null : meterIntegrationFactorInput.valueAsNumber } };
        } else {
            kind = { Estimated: { formula: meterFormulaInput.value.trim() } };
        }
        const payload = {
            id: editingMeterId || '',
            name: meterNameInput.value.trim(),
            description: meterDescriptionInput.value.trim(),
            unit: meterUnitInput.value.trim(),
            usage_ids: usageIds,
            location_id: meterLocationSelect.value || null,
            parent_meter_id: meterParentSelect.value || null,
            kind,
            source: meterSourceSelect.value,
            enabled: meterEnabledInput.checked,
            sampling_interval_ms: Math.max(1, parseInt(meterSamplingIntervalInput.value, 10) || 60) * 1000,
            alert_rules: serializeMeterAlertRules(),
        };
        const isEdit = !!editingMeterId;
        const url = isEdit ? `/api/energy/meters/${encodeURIComponent(editingMeterId)}` : '/api/energy/meters';
        try {
            await apiSend(url, isEdit ? 'PUT' : 'POST', payload);
        } catch (e) { return; }
        meterDialog.classList.remove('show');
        await loadMeters();
    });

    async function deleteMeter(id) {
        if (!confirm(energyText('energy.meter.deleteConfirm', 'Supprimer ce compteur ?'))) return;
        try {
            await apiDelete(`/api/energy/meters/${encodeURIComponent(id)}`);
        } catch (e) { return; }
        await loadMeters();
    }

    meterTreeEditor = window.InstantServiceMeterTreeEditors.create({
        text: energyText, getMeters: () => meters, getUsages: () => usages,
        getLocations: () => locations, getSelected: () => selectedMeterIds, locationPath,
        selectOnly: id => { selectedMeterIds.clear(); selectedMeterIds.add(id); renderMeters(); },
        reload: loadMeters, reveal: id => meterTree?.reveal(id),
    });
    meterTree = window.InstantServiceMeterTree.create({
        editor: meterTreeEditor,
        text: energyText, getSelected: () => selectedMeterIds, locationPath,
        setSelected: (id, selected) => {
            if (selected) selectedMeterIds.add(id); else selectedMeterIds.delete(id);
            updateMeterSelection();
        },
        selectVisible: () => { visibleMeters.forEach(meter => selectedMeterIds.add(meter.id)); renderMeters(); },
        edit: openMeterDialog,
        isolate: id => meterFilters.isolate(id),
    });
    meterViews = window.InstantServiceMeterViews.create({ onChange: renderMeters });

    window.InstantServiceMeterCsvUi.create({
        text: energyText, getVisible: () => visibleMeters,
        getSelected: () => [...selectedMeterIds], getUsages: () => usages,
        getLocations: () => locations, locationPath,
        reload: async () => { await loadUsages(); await loadLocations(); await loadMeters(); },
    });

    // ─── Initialisation ─────────────────────────────────────────────────────────
    (async function init() {
        try {
            integrationUnits = await apiGet('/api/energy/integration-units');
            const suggestions = document.getElementById('meterInputUnitSuggestions');
            suggestions.replaceChildren(...[...new Set(integrationUnits.map(row => row.input_unit))].map(unit => {
                const option = document.createElement('option'); option.value = unit; return option;
            }));
            document.getElementById('meterUnitSuggestions').replaceChildren(...[...new Set(integrationUnits.map(row => row.output_unit))].map(unit => {
                const option = document.createElement('option'); option.value = unit; return option;
            }));
        } catch (error) { integrationUnits = null; }
        await loadLocations();
        await loadUsages();
        await loadMeters();
    })();
})();
