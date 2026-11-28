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

    function tag(kind, item) {
        return { ...item, id: `${kind}:${item.id}`, source_id: item.id, source_kind: kind,
            group: [kind === 'kpi' ? 'KPI' : 'Compteurs', ...(item.group || [])] };
    }

    function series(item, color) {
        return { ...item, path: item.id, source_unit: item.unit, color };
    }

    function create(options) {
        const fetcher = options.fetch || global.fetch.bind(global);
        async function read(url, signal) {
            const response = await fetcher(url, { credentials: 'include', signal });
            if (!response.ok) throw new Error(await response.text());
            return response.json();
        }
        async function kpis() {
            const response = await fetcher('/api/kpi/trend-tags', { credentials: 'include' });
            if (response.status === 403) return [];
            if (response.status === 404) throw new Error('Catalogue KPI indisponible (HTTP 404)');
            if (!response.ok) throw new Error(await response.text());
            return (await response.json()).map(item => tag('kpi', item));
        }
        async function catalogue(meterMode) {
            const primary = await read(meterMode ? '/api/energy/trend-tags' : '/api/historian/paths');
            const tags = meterMode ? primary.map(item => tag('meter', item)) : primary.map(path => {
                const group = path.split('.');
                const name = group.pop();
                return { id: path, label: path, name, group: ['Variables', ...group], unit: '', source_kind: 'context' };
            });
            return [...tags, ...await kpis()];
        }
        async function load(item, range, signal) {
            const params = new URLSearchParams(range);
            let data;
            if (item.source_kind === 'kpi') {
                data = await read(`/api/kpi/${encodeURIComponent(item.source_id)}/trend?${params}`, signal);
            } else if (item.source_kind === 'meter') {
                const reference = options.series().find(source => source.source_kind === 'kpi');
                const periodic = options.series().find(source => source.consumption_period);
                if (reference || periodic) {
                    const periods = ['daily', 'monthly', 'yearly'];
                    let period = reference?.calculation_period || (options.mode() === 'daily' ? 'daily' : periodic.consumption_period);
                    let timezone = reference?.timezone || periodic?.consumption_timezone || 'UTC';
                    // A monthly quantity cannot be split into daily KPI windows.
                    // Keep its own calendar when the reference cannot contain whole periods.
                    if (item.consumption_period &&
                        periods.indexOf(period) < periods.indexOf(item.consumption_period)) {
                        period = item.consumption_period;
                        timezone = item.consumption_timezone || 'UTC';
                    }
                    params.set('calculation_period', period);
                    params.set('timezone', timezone);
                    data = await read(`/api/energy/meters/${encodeURIComponent(item.source_id)}/period-samples?${params}`, signal);
                } else {
                    data = await read(`/api/energy/meters/${encodeURIComponent(item.source_id)}/samples?${params}`, signal);
                    return global.EnergyComparison.consumptionSamples(data.samples, item, options.mode());
                }
            } else {
                return global.HistorianTrend.fetchSamples(item, range, signal);
            }
            if (!signal?.aborted) {
                options.onResult?.(item.path, data.provisional || [], data.warnings || []);
            }
            if (data.objective) {
                const definition = data.objective.definition;
                const direction = definition.direction === 'at_most' ? '≤' : '≥';
                const reference = definition.mode === 'fixed'
                    ? `${definition.value} ${data.unit}`
                    : `N−1 (${definition.change_percent > 0 ? '+' : ''}${definition.change_percent} %)`;
                const plotSamples = data.samples.slice();
                const last = plotSamples[plotSamples.length - 1];
                const end = data.objective.samples[data.objective.samples.length - 1]?.[0];
                const comparison = data.objective.comparisons?.find(point => point[0] === last?.[0]);
                if (last && end > last[0] && ['met', 'missed'].includes(comparison?.[1].status)) {
                    plotSamples.push([end, last[1]]);
                }
                return {
                    samples: data.samples,
                    plotSamples,
                    overlays: [{
                        path: `${item.path}:objective`,
                        label: `${item.label || item.path} — Objectif ${direction} ${reference}`,
                        samples: data.objective.samples,
                        dash: [6, 4],
                        stepped: true,
                        color: '#f5e6a8',
                        width: 3,
                        objectiveParent: item.path,
                        objective: data.objective,
                    }],
                };
            }
            return data.samples;
        }

        async function loadAlerts(item, range, signal) {
            if (item.source_kind !== 'meter') return [];
            async function readPages(active) {
                const events = [];
                const limit = 500;
                let offset = 0;
                let total = 0;
                do {
                    const params = new URLSearchParams({
                        meter_id: item.source_id,
                        active: String(active),
                        limit: String(limit),
                        offset: String(offset),
                    });
                    if (active) {
                        params.set('to_ms', String(range.to));
                    } else {
                        params.set('from_ms', String(range.from));
                        params.set('to_ms', String(range.to));
                    }
                    const data = await read(`/api/energy/alerts/public?${params}`, signal);
                    if (!Array.isArray(data.events) || !Number.isFinite(data.total)) {
                        throw new Error('Réponse invalide lors du chargement des alertes de la courbe');
                    }
                    events.push(...data.events);
                    total = data.total;
                    offset += data.events.length;
                    if (!data.events.length && offset < total) {
                        throw new Error('Chargement incomplet des alertes de la courbe');
                    }
                } while (offset < total);
                return events;
            }
            const [active, past] = await Promise.all([readPages(true), readPages(false)]);
            return [...active, ...past].filter(event =>
                event.triggered_at_ms <= range.to && (event.active || event.triggered_at_ms >= range.from));
        }

        async function initial(meterIds, kpiIds) {
            const items = await Promise.all(meterIds.map(async id => tag('meter', await read(`/api/energy/meters/${encodeURIComponent(id)}/trend`))));
            if (kpiIds.length) {
                const available = await kpis();
                for (const id of kpiIds) {
                    const item = available.find(item => item.source_id === id);
                    if (!item) throw new Error('KPI introuvable ou inaccessible');
                    items.push(item);
                }
            }
            return items.slice(0, 8);
        }
        return { catalogue, load, loadAlerts, initial };
    }

    const api = { tag, series, create };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.EnergyTrendSources = api;
})(typeof window === 'undefined' ? null : window);
