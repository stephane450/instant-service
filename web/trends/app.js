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
    const fromInput = document.getElementById('fromInput');
    const toInput = document.getElementById('toInput');
    const pathInput = document.getElementById('pathInput');
    const unitInput = document.getElementById('unitInput');
    const status = document.getElementById('trendStatus');
    const cursorReadout = document.getElementById('trendCursorReadout');
    const exportBtn = document.getElementById('exportBtn');
    const query = new URLSearchParams(location.search);
    const meterIds = [...new Set(query.getAll('meter'))].slice(0, 8);
    const kpiIds = [...new Set(query.getAll('kpi'))].slice(0, 8);
    const meterMode = meterIds.length > 0 || kpiIds.length > 0 || query.get('energy') === '1';
    const displayMode = document.getElementById('displayMode');
    displayMode.value = meterMode ? 'consumption' : 'index';
    document.getElementById('displayModeLabel').hidden = !meterMode;
    document.getElementById('compareMetersBtn').hidden = !meterMode;
    const embedded = query.get('embedded') === '1';
    document.body.classList.toggle('trend-embedded', embedded);
    const series = [];
    const colors = ['#65b5ff', '#f9ba55', '#57d5a0', '#ee8f9e', '#c0a4ff', '#78d6df', '#e5dc6d', '#f0a0db'];
    const sources = EnergyTrendSources.create({ series: () => series, mode: () => displayMode.value,
        onResult: (path, provisional, warnings) => {
            const item = series.find(item => item.path === path);
            if (item) item.provisional = provisional;
            if (item) item.warnings = warnings;
            document.getElementById('trendMissingStatus').textContent = series.flatMap(source =>
                (source.warnings || []).map(([timestamp, messages]) =>
                    `${source.label || source.path} — ${new Date(timestamp).toLocaleDateString('fr-FR')} : ${messages.join(' ; ')}`)).join(' · ');
            document.getElementById('trendProvisionalStatus').textContent = series.some(item => item.provisional?.length) ? 'Certaines périodes sont partielles.' : '';
        },
    });
    function renderAlertLegend(loaded) {
        const alerts = loaded.flatMap(item => item.alerts || []);
        const activeCount = alerts.filter(alert => alert.active).length;
        const pastCount = alerts.length - activeCount;
        const legend = document.getElementById('trendAlertLegend');
        legend.hidden = !alerts.length;
        document.getElementById('trendActiveAlertCount').textContent = String(activeCount);
        document.getElementById('trendPastAlertCount').textContent = String(pastCount);
        document.getElementById('trendAlertStatus').textContent = loaded
            .filter(item => item.annotationError)
            .map(item => `Alertes indisponibles pour ${item.label || item.path} : ${item.annotationError}`)
            .join(' · ');
    }
    const trend = new HistorianTrend(document.getElementById('trendPlot'), {
        minHeight: embedded ? 150 : 280,
        dataSource: sources.load,
        plugins: loaded => [EnergyObjectiveAreas.plugin(loaded)],
        cursorReadings: EnergyObjectiveAreas.readings,
        annotationSource: sources.loadAlerts,
        onAnnotations: loaded => {
            renderAlertLegend(loaded);
            document.getElementById('trendObjectiveLegend').hidden = !loaded.some(item => item.objective);
        },
        onStatus: (state, message) => {
            status.dataset.state = state;
            status.textContent = message;
            exportBtn.disabled = state !== 'ready';
        },
        onCursor: (reading) => {
            if (!reading) return;
            const time = document.createElement('span');
            time.className = 'trend-cursor-time';
            time.textContent = new Date(reading.timestamp).toLocaleString('fr-FR');
            const values = reading.values.map((item) => {
                const value = document.createElement('span');
                value.className = 'trend-cursor-value';
                const formatted = item.value == null
                    ? '—'
                    : Number(item.value).toLocaleString('fr-FR', { maximumFractionDigits: 3 });
                value.textContent = `${item.label} : ${formatted}${item.unit ? ` ${item.unit}` : ''}`;
                return value;
            });
            cursorReadout.replaceChildren(time, ...values);
        },
        onRangeChange: ({ from, to }) => changeRange(from, to),
    });
    let initialRange;
    let relativeDuration = null;
    let initialDuration = null;

    function configurationChanged() {
        document.dispatchEvent(new Event('trend-configuration-change'));
    }

    function localDate(timestamp) {
        const date = new Date(timestamp);
        return new Date(timestamp - date.getTimezoneOffset() * 60000).toISOString().slice(0, 19);
    }

    function changeRange(from, to, initial = false, duration = null, reload = true) {
        try {
            trend.setRange(Math.round(from), Math.round(to));
            fromInput.value = localDate(from);
            toInput.value = localDate(to);
            relativeDuration = duration;
            if (initial) {
                initialRange = { ...trend.range };
                initialDuration = duration;
            }
            document.querySelectorAll('[data-duration]').forEach((button) => button.classList.remove('active'));
            if (reload && series.length) trend.load();
            configurationChanged();
        } catch (error) {
            status.dataset.state = 'error';
            status.textContent = error.message;
        }
    }

    function syncSeries() {
        const hasKpis = series.some(item => item.source_kind === 'kpi');
        const timezones = [...new Set(series.map(item => item.source_kind === 'kpi'
            ? item.timezone || 'UTC' : item.consumption_timezone).filter(Boolean))];
        document.getElementById('trendTimezoneStatus').textContent = timezones.length > 1
            ? `Fuseaux différents (${timezones.join(', ')}) : les périodes sont alignées sur le graphique comme si les fuseaux étaient identiques.` : '';
        const periodMode = displayMode.querySelector('[value="period"]');
        periodMode.hidden = !hasKpis;
        displayMode.disabled = hasKpis;
        if (hasKpis) displayMode.value = 'period';
        else if (displayMode.value === 'period') displayMode.value = meterMode ? 'consumption' : 'index';
        document.getElementById('trendProvisionalStatus').textContent = '';
        document.getElementById('trendMissingStatus').textContent = '';
        series.forEach(item => { item.warnings = []; });
        series.forEach(item => { item.provisional = []; });
        if (meterMode) {
            series.forEach(item => { if (item.source_kind !== 'kpi') item.unit = EnergyComparison.consumptionUnit({ ...item, unit: item.source_unit }, displayMode.value); });
            const heading = series.length === 1 ? `Historique — ${series[0].label}` : hasKpis ? 'Comparaison des consommations et KPI' : 'Comparaison des consommations';
            document.querySelector('h1').textContent = heading;
            document.title = heading;
        }
        trend.setSeries(series);
        const list = document.getElementById('seriesList');
        list.replaceChildren(...series.map((item, index) => {
            const row = document.createElement('div');
            row.className = 'series-row';
            const color = document.createElement('input');
            color.type = 'color';
            color.className = 'series-color';
            color.value = item.color;
            color.title = `Couleur de ${item.label || item.path}`;
            color.setAttribute('aria-label', color.title);
            color.addEventListener('input', () => {
                item.color = color.value;
                trend.setSeries(series);
                const loaded = trend.loaded.find((loaded) => loaded.path === item.path);
                if (loaded) {
                    trend.loaded.filter(loaded => loaded.path === item.path)
                        .forEach(loaded => { loaded.color = color.value; });
                    trend.render();
                }
                configurationChanged();
            });
            const name = document.createElement('span');
            name.className = 'series-name';
            name.textContent = (item.label || item.path) + (item.unit ? ` (${item.unit})` : '');
            if (item.source_kind === 'kpi') name.textContent += ` · ${({ daily: 'Journalier', monthly: 'Mensuel', yearly: 'Annuel' })[item.calculation_period || 'daily']} · ${item.timezone || 'UTC'}`;
            const remove = document.createElement('button');
            remove.type = 'button';
            remove.title = `Retirer ${item.label || item.path}`;
            remove.setAttribute('aria-label', remove.title);
            remove.innerHTML = '<i data-lucide="x"></i>';
            remove.addEventListener('click', () => { series.splice(index, 1); syncSeries(); });
            row.append(color, name, remove);
            return row;
        }));
        lucide.createIcons();
        trend.load();
        pathInput.disabled = series.length >= 8;
        document.querySelector('#seriesForm button').disabled = series.length >= 8;
        configurationChanged();
    }

    document.getElementById('seriesForm').addEventListener('submit', (event) => {
        event.preventDefault();
        const path = pathInput.value.trim();
        if (!path || series.some((item) => item.path === path) || series.length >= 8) return;
        series.push({ path, unit: unitInput.value.trim(), color: colors[series.length] });
        pathInput.value = '';
        syncSeries();
    });
    const picker = new TagPicker({
        title: meterMode ? 'Compteurs et KPI' : 'Variables et KPI',
        expandedGroups: ['KPI'],
        selectedIds: () => series.map((item) => item.path),
        maxSelected: 8,
        loadTags: () => sources.catalogue(meterMode),
        onSelect: (tags) => {
            for (const tag of tags) {
                if (series.length >= 8) break;
                if (!series.some((item) => item.path === tag.id)) {
                    series.push(EnergyTrendSources.series(tag, colors[series.length]));
                }
            }
            syncSeries();
        },
    });
    document.getElementById('browseTagsBtn').addEventListener('click', () => picker.open());
    document.getElementById('compareMetersBtn').addEventListener('click', () => picker.open());
    displayMode.addEventListener('change', syncSeries);
    document.getElementById('rangeForm').addEventListener('submit', (event) => {
        event.preventDefault();
        changeRange(new Date(fromInput.value).getTime(), new Date(toInput.value).getTime(), true);
    });
    document.querySelectorAll('[data-duration]').forEach((button) => button.addEventListener('click', () => {
        const now = Date.now();
        changeRange(now - Number(button.dataset.duration), now, true, Number(button.dataset.duration));
        button.classList.add('active');
    }));
    const shift = (direction) => {
        const { from, to } = trend.range;
        changeRange(from + (to - from) * direction, to + (to - from) * direction);
    };
    document.getElementById('previousBtn').addEventListener('click', () => shift(-1));
    document.getElementById('nextBtn').addEventListener('click', () => shift(1));
    document.getElementById('resetBtn').addEventListener('click', () => {
        const now = Date.now();
        changeRange(initialDuration ? now - initialDuration : initialRange.from,
            initialDuration ? now : initialRange.to, false, initialDuration);
    });
    document.getElementById('refreshBtn').addEventListener('click', () => trend.load());
    exportBtn.addEventListener('click', () => {
        const url = URL.createObjectURL(new Blob([trend.exportCsv()], { type: 'text/csv;charset=utf-8' }));
        const link = document.createElement('a');
        link.href = url;
        link.download = trend.exportFileName();
        link.click();
        URL.revokeObjectURL(url);
    });
    window.addEventListener('pagehide', () => { picker.destroy(); trend.destroy(); }, { once: true });
    lucide.createIcons();
    const now = Date.now();
    changeRange(now - 3600000, now, true, 3600000);
    exportBtn.disabled = true;
    let initialization;
    if (meterMode) {
        document.getElementById('seriesForm').hidden = true;
        document.querySelector('aside h2').textContent = 'Compteurs et KPI';
        document.getElementById('browseTagsBtn').innerHTML = '<i data-lucide="list-tree"></i> Ajouter une série';
        const back = document.querySelector('header a');
        back.href = query.get('public') === '1' ? '/energy/public.html' : '/energy/';
        back.textContent = query.get('public') === '1' ? 'Ma consommation' : 'Compteurs';
        const from = Number(query.get('from'));
        const to = Number(query.get('to'));
        if (query.has('from') && query.has('to')) changeRange(from, to, true);
        initialization = sources.initial(meterIds, kpiIds).then(items => {
            items.forEach((item, index) => series.push(EnergyTrendSources.series(item, colors[index])));
            syncSeries();
            if (!items.length && !query.has('configuration')) picker.open();
        }).catch((error) => { status.dataset.state = 'error'; status.textContent = error.message; });
    } else initialization = fetch('/api/historian/paths', { credentials: 'include' }).then(async (response) => {
        if (!response.ok) throw new Error(await response.text());
        const paths = await response.json();
        document.getElementById('knownPaths').replaceChildren(...paths.map((path) => {
            const option = document.createElement('option');
            option.value = path;
            return option;
        }));
    }).catch((error) => { status.dataset.state = 'error'; status.textContent = error.message; });
    const configurations = TrendConfigurations.create({
        snapshot: () => ({
            energy: meterMode, display_mode: displayMode.value, series, range: { ...trend.range },
            period: relativeDuration ? { kind: 'relative', duration_ms: relativeDuration }
                : { kind: 'fixed', ...trend.range },
        }),
        catalogue: energy => sources.catalogue(energy),
        reset: () => {
            series.splice(0, series.length);
            displayMode.value = meterMode ? 'consumption' : 'index';
            pathInput.value = '';
            unitInput.value = '';
            cursorReadout.textContent = 'Survolez le graphique pour lire les valeurs au réticule';
            const now = Date.now();
            changeRange(now - 3600000, now, true, 3600000, false);
            syncSeries();
        },
        setPeriod: period => {
            relativeDuration = period.kind === 'relative' ? period.duration_ms : null;
        },
        apply: (saved, restored, range) => {
            series.splice(0, series.length, ...restored);
            displayMode.value = saved.display_mode;
            changeRange(range.from, range.to, true, saved.period.kind === 'relative' ? saved.period.duration_ms : null, false);
            syncSeries();
        },
    });
    configurations.init(initialization);
})();
