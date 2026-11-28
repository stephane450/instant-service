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
(function () {
    'use strict';

    function periodBounds(mode, now = Date.now(), from = '', to = '') {
        let start;
        let end = now;
        if (mode === 'custom') {
            start = new Date(from).getTime();
            end = new Date(to).getTime();
        } else if (mode === 'month' || mode === 'year') {
            const date = new Date(now);
            start = new Date(date.getFullYear(), mode === 'year' ? 0 : date.getMonth(), 1).getTime();
        } else {
            start = now - (mode === 'week' ? 7 : 1) * 86400000;
        }
        if (!Number.isFinite(start) || !Number.isFinite(end) || start >= end) throw new Error('Période invalide');
        return { from: start, to: end };
    }

    function buildInput(fields) {
        const name = fields.name.trim();
        if (!/^[a-zA-Z][a-zA-Z0-9_]*$/.test(name) || ['pi', 'e'].includes(name)) throw new Error('Nom de source invalide');
        const input = { name, type: fields.type };
        if (fields.type === 'constant') {
            if (String(fields.value).trim() === '' || !Number.isFinite(Number(fields.value))) throw new Error('Constante invalide');
            input.value = Number(fields.value);
        } else if (fields.type === 'context') {
            input.path = fields.path.trim();
            input.aggregation = fields.aggregation;
            input.factor = Number(fields.factor);
            input.sample_formula = fields.sample_formula.trim() || null;
            if (!input.path || String(fields.factor).trim() === '' || !Number.isFinite(input.factor)) throw new Error('Source invalide');
        } else if (fields.type === 'meter' || fields.type === 'kpi') {
            const key = fields.type === 'meter' ? 'meter_id' : 'kpi_id';
            input[key] = fields[key];
            if (!input[key]) throw new Error('Référence manquante');
        } else throw new Error('Type de source inconnu');
        return input;
    }

    if (typeof module !== 'undefined' && module.exports) module.exports = { periodBounds, buildInput };
    if (typeof document === 'undefined' || !document.getElementById('tab-kpi')) return;

    const element = (id) => document.getElementById(id);
    const text = (key, fallback, params = {}) => (window.InstantServiceI18n?.tr(key, params, fallback) || fallback)
        .replace(/\{(\w+)\}/g, (token, name) => params[name] ?? token);
    const escapeHtml = (value) => String(value ?? '').replace(/[&<>"']/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]);
    const icons = () => window.lucide?.createIcons();
    let config = { categories: [], indicators: [] };
    let meters = [];
    let evaluation = null;
    let editingId = null;
    let editingCategoryId = null;
    let loaded = false;
    let busy = false;
    const ui = { element, text, escapeHtml, option, iconButton, formatValue, icons,
        curveUrl: indicator => `/trends/?${queryPeriod()}&energy=1&kpi=${encodeURIComponent(indicator.id)}`,
    };
    const sources = window.InstantServiceKpiSourceEditor(element('kpiSources'), {
        config: () => config, meters: () => meters, editingId: () => editingId,
    }, ui);
    const dashboard = window.InstantServiceKpiDashboard(ui, { edit: openEditor, remove: removeIndicator });
    const objectives = window.InstantServiceKpiObjectives.editor(element);

    function status(id, message, error = false) {
        element(id).textContent = message;
        element(id).classList.toggle('error', error);
    }

    function setBusy(value) {
        busy = value;
        document.querySelectorAll('#tab-kpi button, #tab-kpi input, #tab-kpi select, .kpi-dialog button, .kpi-dialog input, .kpi-dialog select').forEach((control) => { control.disabled = value; });
    }

    async function request(url, method = 'GET', payload) {
        const response = await fetch(url, {
            method, credentials: 'include',
            ...(payload === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) }),
        });
        if (!response.ok) {
            const message = await response.text();
            throw new Error(message || `${response.status}`);
        }
        return response.json();
    }

    function queryPeriod() {
        const bounds = periodBounds(element('kpiPeriod').value, Date.now(), element('kpiFrom').value, element('kpiTo').value);
        return new URLSearchParams(bounds).toString();
    }

    function option(value, label, selected) {
        return `<option value="${escapeHtml(value)}"${selected === value ? ' selected' : ''}>${escapeHtml(label)}</option>`;
    }
    function categoryOptions(selected, all = false) {
        return option('', all ? text('kpi.allCategories', 'Toutes les catégories') : text('kpi.noCategory', 'Sans catégorie'), selected)
            + config.categories.map((category) => option(category.id, category.name, selected)).join('');
    }

    function renderCategories() {
        const filter = element('kpiCategoryFilter').value;
        element('kpiCategoryFilter').innerHTML = categoryOptions(filter, true);
        element('kpiCategory').innerHTML = categoryOptions(element('kpiCategory').value);
        element('kpiCategoryList').replaceChildren();
        config.categories.forEach((category) => {
            const row = document.createElement('div');
            row.className = 'kpi-category-row';
            row.innerHTML = `<span>${escapeHtml(category.name)}</span>${iconButton('pencil', text('energy.action.edit', 'Modifier'), 'edit')}${iconButton('trash-2', text('energy.action.delete', 'Supprimer'), 'delete')}`;
            row.querySelector('[data-action="edit"]').addEventListener('click', () => {
                editingCategoryId = category.id;
                element('kpiCategoryName').value = category.name;
                element('kpiCategoryName').focus();
            });
            row.querySelector('[data-action="delete"]').addEventListener('click', () => removeCategory(category.id));
            element('kpiCategoryList').appendChild(row);
        });
        icons();
    }

    function iconButton(icon, label, action) {
        return `<button type="button" class="btn btn-secondary kpi-icon" data-action="${action}" data-kpi-write title="${escapeHtml(label)}" aria-label="${escapeHtml(label)}"><i data-lucide="${icon}"></i></button>`;
    }

    function formatValue(value) {
        return new Intl.NumberFormat(window.InstantServiceI18n?.language || 'fr', { maximumFractionDigits: 4 }).format(value);
    }

    function renderResults() {
        dashboard.render(config, evaluation);
    }

    function renderCoverage() {
        dashboard.coverage(evaluation);
    }

    async function refresh() {
        if (busy || !loaded) return;
        setBusy(true);
        status('kpiStatus', text('kpi.calculating', 'Calcul en cours…'));
        try {
            evaluation = await request(`/api/kpi/evaluate?${queryPeriod()}`);
            renderResults();
            renderCoverage();
            const partial = evaluation.coverage.some((source) => source.from > evaluation.from || source.to < evaluation.to);
            status('kpiStatus', partial ? text('kpi.partial', 'Période partiellement couverte') : text('kpi.updated', 'Calcul terminé'));
        } catch (error) {
            evaluation = null;
            renderResults();
            renderCoverage();
            status('kpiStatus', error.message, true);
        } finally { setBusy(false); }
    }

    async function load() {
        if (busy || loaded) return;
        setBusy(true);
        try {
            const responses = await Promise.all([request('/api/kpi/config'), request('/api/energy/meters')]);
            config = responses[0];
            meters = responses[1];
            loaded = true;
            renderCategories();
            renderResults();
        } catch (error) { status('kpiStatus', error.message, true); }
        finally { setBusy(false); }
        if (loaded) await refresh();
    }

    function openEditor(indicator = null) {
        editingId = indicator?.id || crypto.randomUUID();
        element('kpiForm').reset();
        element('kpiName').value = indicator?.name || '';
        element('kpiUnit').value = indicator?.unit || '';
        element('kpiCalculationPeriod').value = indicator?.calculation_period || 'daily';
        objectives.reset(indicator?.objective);
        const timezone = indicator?.timezone || 'UTC';
        const timezoneSelect = element('kpiTimezone');
        timezoneSelect.replaceChildren(...window.InstantServiceTimezones.list([timezone]).map(zone => new Option(zone, zone)));
        timezoneSelect.value = timezone;
        element('kpiCategory').innerHTML = categoryOptions(indicator?.category_id || '');
        element('kpiFormula').value = indicator?.formula || '';
        sources.reset(indicator?.inputs || []);
        status('kpiPreviewResult', '');
        element('kpiDialogTitle').textContent = text(indicator ? 'kpi.edit' : 'kpi.new', indicator ? 'Modifier le KPI' : 'Nouveau KPI');
        element('kpiDialog').showModal();
        element('kpiName').focus();
    }

    function draftConfig() {
        const draft = {
            id: editingId, name: element('kpiName').value.trim(), unit: element('kpiUnit').value.trim(),
            category_id: element('kpiCategory').value || null, formula: element('kpiFormula').value.trim(),
            calculation_period: element('kpiCalculationPeriod').value, timezone: element('kpiTimezone').value.trim(),
            inputs: sources.values().map(buildInput),
            objective: objectives.value(),
        };
        return { ...config, indicators: [...config.indicators.filter((indicator) => indicator.id !== editingId), draft] };
    }

    async function persist(candidate) {
        config = await request('/api/kpi/config', 'PUT', candidate);
        evaluation = null;
        renderCategories();
        renderResults();
        renderCoverage();
    }

    async function submitIndicator(event) {
        event.preventDefault();
        if (busy) return;
        setBusy(true);
        try {
            await persist(draftConfig());
            element('kpiDialog').close();
        } catch (error) { status('kpiPreviewResult', error.message, true); }
        finally { setBusy(false); }
        if (!element('kpiDialog').open) await refresh();
    }

    async function preview() {
        if (busy || !element('kpiForm').reportValidity()) return;
        setBusy(true);
        status('kpiPreviewResult', text('kpi.calculating', 'Calcul en cours…'));
        try {
            const result = await request(`/api/kpi/evaluate?${queryPeriod()}`, 'POST', draftConfig());
            const indicator = result.results.find((item) => item.id === editingId);
            status('kpiPreviewResult', indicator.error || `${formatValue(indicator.value)} ${element('kpiUnit').value}`, Boolean(indicator.error));
            if (indicator.warnings?.length) {
                const warnings = document.createElement('details');
                warnings.className = 'kpi-warnings';
                warnings.innerHTML = `<summary>${escapeHtml(text('kpi.warning', 'Attention'))}</summary><ul>${indicator.warnings.map(message => `<li>${escapeHtml(message)}</li>`).join('')}</ul>`;
                element('kpiPreviewResult').appendChild(warnings);
            }
        } catch (error) { status('kpiPreviewResult', error.message, true); }
        finally { setBusy(false); }
    }

    async function removeIndicator(id) {
        if (busy || !window.confirm(text('kpi.deleteConfirm', 'Supprimer ce KPI ?'))) return;
        setBusy(true);
        let removed = false;
        try { await persist({ ...config, indicators: config.indicators.filter((indicator) => indicator.id !== id) }); removed = true; }
        catch (error) { status('kpiStatus', error.message, true); }
        finally { setBusy(false); }
        if (removed) await refresh();
    }

    async function removeCategory(id) {
        if (busy || !window.confirm(text('kpi.deleteCategoryConfirm', 'Supprimer cette catégorie ? Les KPI seront conservés sans catégorie.'))) return;
        setBusy(true);
        try {
            await persist({
                categories: config.categories.filter((category) => category.id !== id),
                indicators: config.indicators.map((indicator) => indicator.category_id === id ? { ...indicator, category_id: null } : indicator),
            });
            if (editingCategoryId === id) { editingCategoryId = null; element('kpiCategoryForm').reset(); }
            status('kpiCategoryStatus', '');
        } catch (error) { status('kpiCategoryStatus', error.message, true); }
        finally { setBusy(false); }
    }

    element('kpiCategoryForm').addEventListener('submit', async (event) => {
        event.preventDefault();
        if (busy) return;
        setBusy(true);
        try {
            const id = editingCategoryId || crypto.randomUUID();
            await persist({ ...config, categories: [...config.categories.filter((category) => category.id !== id), { id, name: element('kpiCategoryName').value.trim() }] });
            editingCategoryId = null;
            element('kpiCategoryForm').reset();
            status('kpiCategoryStatus', '');
        } catch (error) { status('kpiCategoryStatus', error.message, true); }
        finally { setBusy(false); }
    });
    element('kpiForm').addEventListener('submit', submitIndicator);
    element('kpiPreview').addEventListener('click', preview);
    element('kpiCancel').addEventListener('click', () => element('kpiDialog').close());
    element('kpiNew').addEventListener('click', () => { if (loaded) openEditor(); });
    element('kpiAddSource').addEventListener('click', () => sources.add());
    element('kpiRefresh').addEventListener('click', async () => { if (loaded) await refresh(); else await load(); });
    element('kpiCategories').addEventListener('click', () => {
        if (!loaded) return;
        editingCategoryId = null;
        element('kpiCategoryForm').reset();
        status('kpiCategoryStatus', '');
        element('kpiCategoryDialog').showModal();
    });
    element('kpiCategoryClose').addEventListener('click', () => element('kpiCategoryDialog').close());
    element('kpiCategoryFilter').addEventListener('change', renderResults);
    element('kpiPeriod').addEventListener('change', () => {
        element('kpiCustomPeriod').hidden = element('kpiPeriod').value !== 'custom';
        evaluation = null;
        renderResults();
        renderCoverage();
        status('kpiStatus', '');
    });
    for (const id of ['kpiFrom', 'kpiTo']) element(id).addEventListener('change', () => {
        evaluation = null; renderResults(); renderCoverage(); status('kpiStatus', '');
    });
    document.querySelector('[data-tab="kpi"]').addEventListener('click', load);
    window.addEventListener('instantservice:languagechange', () => {
        updateDateInputs();
        const values = sources.values();
        renderCategories(); renderResults(); renderCoverage();
        sources.reset(values);
    });
    const localDate = (timestamp) => {
        const date = new Date(timestamp);
        return new Date(timestamp - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    };
    element('kpiFrom').value = localDate(Date.now() - 86400000);
    element('kpiTo').value = localDate(Date.now());
    function updateDateInputs() {
        for (const id of ['kpiFrom', 'kpiTo']) {
            const input = element(id);
            input.type = 'datetime-local';
            input.lang = window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
        }
    }
    updateDateInputs();
    icons();
})();
