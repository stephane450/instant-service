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
    const endpoint = '/api/trends/configurations';

    function periodRange(period, now = Date.now()) {
        const range = period.kind === 'relative'
            ? { from: now - period.duration_ms, to: now }
            : { from: period.from, to: period.to };
        if (![range.from, range.to].every(value => Number.isSafeInteger(value) && Math.abs(value) <= 8640000000000000)
            || range.from >= range.to) throw new Error('Période de configuration invalide');
        return range;
    }

    function capture(state, title, kind = state.period.kind) {
        const period = kind === 'relative'
            ? { kind, duration_ms: state.period.kind === 'relative' ? state.period.duration_ms : state.range.to - state.range.from }
            : { kind, from: state.range.from, to: state.range.to };
        return {
            title: title.trim(), energy: state.energy, display_mode: state.display_mode, period,
            series: state.series.map(item => ({
                path: item.path, source_kind: item.source_kind || 'context',
                source_id: item.source_id || null,
                unit: item.source_kind === 'meter' || item.source_kind === 'kpi' ? '' : item.unit || '',
                color: item.color,
            })),
        };
    }

    function signature(configuration) {
        return JSON.stringify({
            title: configuration.title, energy: configuration.energy,
            display_mode: configuration.display_mode, period: configuration.period,
            series: configuration.series,
        });
    }

    function restoreSeries(configuration, catalogue, makeSeries = global.EnergyTrendSources.series) {
        return configuration.series.map(saved => {
            const tag = catalogue.find(item => item.id === saved.path
                && (item.source_kind || 'context') === saved.source_kind);
            if (!tag) throw new Error(`Courbe introuvable ou inaccessible : ${saved.path}. La configuration n’a pas été appliquée.`);
            const item = makeSeries(tag, saved.color);
            if (saved.source_kind === 'context') item.unit = saved.unit;
            return item;
        });
    }

    async function request(url, method = 'GET', body, fetcher = global.fetch.bind(global)) {
        const response = await fetcher(url, {
            method, credentials: 'include',
            ...(body ? { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) } : {}),
        });
        if (!response.ok) throw new Error(await response.text() || `Échec de sauvegarde (HTTP ${response.status})`);
        return response.status === 204 ? null : response.json();
    }

    function create(options) {
        const element = id => document.getElementById(id);
        const select = element('configurationSelect');
        const status = element('configurationStatus');
        const heading = element('configurationHeading');
        const dialog = element('configurationDialog');
        const form = element('configurationForm');
        const title = element('configurationTitle');
        const period = element('configurationPeriod');
        const error = element('configurationError');
        const toolbar = element('configurationToolbar');
        let configurations = [];
        let active = null;
        let busy = true;
        let operation = 'create';
        let leaving = false;

        function updateUrl() {
            const url = new URL(global.location.href);
            ['meter', 'kpi', 'from', 'to', 'configuration'].forEach(key => url.searchParams.delete(key));
            url.searchParams.set('energy', options.snapshot().energy ? '1' : '0');
            if (active) url.searchParams.set('configuration', active.id);
            global.history.replaceState(null, '', url.href);
        }

        function dirty() {
            return active && signature(capture(options.snapshot(), active.title)) !== signature(active);
        }

        function reflect() {
            heading.textContent = active ? active.title : 'Configuration non enregistrée';
            element('configurationDirty').hidden = !dirty();
            toolbar.querySelectorAll('button, select').forEach(control => { control.disabled = busy; });
            ['configurationUpdate', 'configurationRename', 'configurationDelete'].forEach(id => {
                element(id).disabled = busy || !active;
            });
            element('configurationSave').disabled = busy || !options.snapshot().series.length;
            element('configurationNew').disabled = busy;
            element('configurationUpdate').disabled ||= !options.snapshot().series.length;
            select.value = active?.id || '';
        }

        function renderList() {
            const placeholder = document.createElement('option');
            placeholder.value = '';
            placeholder.textContent = 'Choisir une configuration';
            select.replaceChildren(placeholder, ...configurations.map(saved => {
                const option = document.createElement('option');
                option.value = saved.id;
                option.textContent = saved.title;
                return option;
            }));
            reflect();
        }

        async function run(action) {
            busy = true;
            status.textContent = '';
            reflect();
            try {
                await action();
            } catch (failure) {
                status.textContent = failure.message;
                status.dataset.state = 'error';
            } finally {
                busy = false;
                reflect();
            }
        }

        async function load(saved) {
            if (dirty() && !global.confirm('Abandonner les modifications non enregistrées ?')) return;
            if (saved.energy !== options.snapshot().energy) {
                const url = new URL(global.location.href);
                ['meter', 'kpi', 'from', 'to'].forEach(key => url.searchParams.delete(key));
                url.searchParams.set('energy', saved.energy ? '1' : '0');
                url.searchParams.set('configuration', saved.id);
                leaving = true;
                global.location.assign(url.href);
                return;
            }
            const restored = restoreSeries(saved, await options.catalogue(saved.energy));
            const range = periodRange(saved.period);
            options.apply(saved, restored, range);
            active = saved;
            updateUrl();
            status.textContent = 'Configuration chargée.';
            status.dataset.state = 'ready';
        }

        select.addEventListener('change', () => {
            const saved = configurations.find(item => item.id === select.value);
            if (saved) run(() => load(saved));
            else reflect();
        });

        function openDialog(mode) {
            operation = mode;
            title.value = active?.title || '';
            period.value = options.snapshot().period.kind;
            element('configurationPeriodLabel').hidden = mode === 'rename';
            element('configurationDialogTitle').textContent = mode === 'rename'
                ? 'Renommer la configuration' : mode === 'update' ? 'Mettre à jour la configuration' : 'Enregistrer sous…';
            error.textContent = '';
            dialog.showModal();
            title.focus();
            title.select();
        }
        element('configurationNew').addEventListener('click', () => {
            if (dirty() && !global.confirm('Abandonner les modifications non enregistrées et créer une nouvelle configuration ?')) return;
            options.reset();
            active = null;
            updateUrl();
            reflect();
            status.textContent = 'Nouvelle configuration : ajoutez des courbes, puis utilisez « Enregistrer sous… ».';
            status.dataset.state = 'ready';
        });
        element('configurationSave').addEventListener('click', () => openDialog('create'));
        element('configurationUpdate').addEventListener('click', () => openDialog('update'));
        element('configurationRename').addEventListener('click', () => openDialog('rename'));
        element('configurationCancel').addEventListener('click', () => dialog.close());
        element('configurationDelete').addEventListener('click', () => {
            if (!global.confirm(`Supprimer la configuration « ${active.title} » ? Les relevés ne seront pas supprimés.`)) return;
            run(async () => {
                await request(`${endpoint}/${encodeURIComponent(active.id)}`, 'DELETE');
                configurations = configurations.filter(item => item.id !== active.id);
                active = null;
                updateUrl();
                renderList();
                status.textContent = 'Configuration supprimée.';
                status.dataset.state = 'ready';
            });
        });
        form.addEventListener('submit', async event => {
            event.preventDefault();
            const submit = element('configurationSubmit');
            submit.disabled = true;
            element('configurationCancel').disabled = true;
            busy = true;
            reflect();
            error.textContent = '';
            try {
                const body = operation === 'rename'
                    ? { title: title.value.trim(), energy: active.energy, display_mode: active.display_mode, period: active.period, series: active.series }
                    : capture(options.snapshot(), title.value, period.value);
                const saved = await request(operation === 'create' ? endpoint : `${endpoint}/${encodeURIComponent(active.id)}`,
                    operation === 'create' ? 'POST' : 'PUT', body);
                if (operation !== 'rename') options.setPeriod(saved.period);
                const index = configurations.findIndex(item => item.id === saved.id);
                if (index < 0) configurations.push(saved);
                else configurations[index] = saved;
                active = saved;
                updateUrl();
                renderList();
                status.textContent = 'Configuration enregistrée.';
                status.dataset.state = 'ready';
                dialog.close();
            } catch (failure) {
                error.textContent = failure.message;
            } finally {
                busy = false;
                submit.disabled = false;
                element('configurationCancel').disabled = false;
                reflect();
            }
        });
        dialog.addEventListener('cancel', event => { if (busy) event.preventDefault(); });
        document.addEventListener('trend-configuration-change', reflect);
        global.addEventListener('beforeunload', event => {
            if (!leaving && dirty()) { event.preventDefault(); event.returnValue = ''; }
        });
        reflect();
        return {
            async init(ready) {
                await run(async () => {
                    const [saved] = await Promise.all([request(endpoint), ready]);
                    configurations = saved;
                    renderList();
                    const id = new URLSearchParams(global.location.search).get('configuration');
                    if (id) {
                        const selected = saved.find(item => item.id === id);
                        if (!selected) throw new Error('Configuration introuvable ou inaccessible.');
                        await load(selected);
                    }
                });
            },
        };
    }

    const api = { periodRange, capture, signature, restoreSeries, request, create };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.TrendConfigurations = api;
})(typeof window === 'undefined' ? null : window);
