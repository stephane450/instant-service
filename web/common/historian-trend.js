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

    function formatAlertAnnotation(alert) {
        const metrics = {
            consumption_rate: 'Débit',
            unaccounted_rate: 'Débit non réparti',
            consumption: 'Consommation',
            index_decrease: 'Baisse d’index',
        };
        const value = Number(alert.trigger_value ?? alert.current_rate);
        const threshold = Number(alert.threshold);
        const unit = alert.unit_per_hour || '';
        const format = number => Number.isFinite(number)
            ? number.toLocaleString('fr-FR', { maximumFractionDigits: 3 })
            : '—';
        return `${metrics[alert.metric] || 'Valeur'} : ${format(value)} ${unit} · seuil ${format(threshold)} ${unit}`.trim();
    }

    class HistorianTrend {
        constructor(container, options = {}) {
            this.container = container;
            this.series = [];
            this.range = { from: Date.now() - 3600000, to: Date.now() };
            this.minHeight = options.minHeight ?? 280;
            this.dataSource = options.dataSource || HistorianTrend.fetchSamples;
            this.annotationSource = options.annotationSource || null;
            this.onAnnotations = options.onAnnotations || (() => {});
            this.onRangeChange = options.onRangeChange || (() => {});
            this.onStatus = options.onStatus || (() => {});
            this.onCursor = options.onCursor || (() => {});
            this.plugins = options.plugins || (() => []);
            this.cursorReadings = options.cursorReadings || (() => []);
            this.plot = null;
            this.loaded = [];
            this.requestId = 0;
            this.destroyed = false;
            this.observer = new ResizeObserver(() => {
                if (this.plot) this.plot.setSize(this.dimensions());
            });
            this.observer.observe(container);
        }

        static async fetchSamples(series, range, signal) {
            const params = new URLSearchParams({ path: series.path, from: range.from, to: range.to });
            const response = await fetch(`/api/historian/samples?${params}`, { credentials: 'include', signal });
            if (!response.ok) throw new Error(await response.text());
            return (await response.json()).samples;
        }

        setSeries(series) {
            if (series.length > 8) throw new Error('Huit courbes maximum');
            const palette = ['#65b5ff', '#f9ba55', '#57d5a0', '#ee8f9e', '#c0a4ff', '#78d6df', '#e5dc6d', '#f0a0db'];
            this.series = series.map((item, index) => ({ ...item, color: item.color || palette[index] }));
        }

        setRange(from, to) {
            if (!Number.isSafeInteger(from) || !Number.isSafeInteger(to) || from >= to) {
                throw new Error('Période invalide');
            }
            this.range = { from, to };
        }

        dimensions() {
            const legendHeight = this.plot?.root.querySelector('.u-legend')?.offsetHeight || 0;
            return {
                width: Math.max(260, this.container.clientWidth),
                height: Math.max(this.minHeight, this.container.clientHeight - legendHeight),
            };
        }

        async load() {
            const requestId = ++this.requestId;
            this.controller?.abort();
            this.controller = new AbortController();
            const range = { ...this.range };
            const series = this.series.map((item) => ({ ...item }));
            this.onStatus('loading', 'Chargement des relevés...');
            try {
                const loaded = await Promise.all(series.map(async (item) => {
                    const [result, annotations] = await Promise.all([
                        this.dataSource(item, range, this.controller.signal),
                        this.annotationSource && item.source_kind === 'meter'
                            ? this.annotationSource(item, range, this.controller.signal).then(alerts => ({ alerts, error: '' })).catch(error => {
                                if (error.name === 'AbortError') throw error;
                                return { alerts: [], error: error.message };
                            })
                            : Promise.resolve({ alerts: [], error: '' }),
                    ]);
                    const samples = Array.isArray(result) ? result : result.samples;
                    const overlays = Array.isArray(result) ? [] : result.overlays || [];
                    return [
                        { ...item, samples, plotSamples: Array.isArray(result) ? undefined : result.plotSamples, alerts: annotations.alerts, annotationError: annotations.error },
                        ...overlays.map(overlay => ({ ...item, ...overlay, alerts: [], annotationError: '', isOverlay: true })),
                    ];
                }));
                if (this.destroyed || requestId !== this.requestId) return;
                this.loaded = loaded.flat();
                this.onAnnotations(this.loaded);
                this.render();
                const count = this.loaded.filter(item => !item.isOverlay).reduce((sum, item) =>
                    sum + item.samples.filter(([, value]) => value != null && Number.isFinite(value)).length, 0);
                this.onStatus(count ? 'ready' : 'empty', count ? `${count.toLocaleString('fr-FR')} relevés` : 'Aucun relevé sur cette période');
            } catch (error) {
                if (this.destroyed || requestId !== this.requestId || error.name === 'AbortError') return;
                this.loaded = [];
                this.onAnnotations([]);
                this.plot?.destroy();
                this.plot = null;
                this.container.replaceChildren();
                this.onStatus('error', error.message);
            }
        }

        render() {
            this.plot?.destroy();
            this.plot = null;
            this.container.replaceChildren();
            if (!this.loaded.length) return;
            const units = [...new Set(this.loaded.map((item) => item.unit || 'Valeur'))];
            const scales = { x: { time: true } };
            const axes = [{
                stroke: '#9ca3af',
                grid: { stroke: '#343b45' },
                space: 80,
                values: (_, ticks) => ticks.map((tick) => {
                    const date = new Date(tick * 1000);
                    return date.toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' })
                        + '\n' + date.toLocaleDateString('fr-FR', { day: '2-digit', month: '2-digit' });
                }),
            }];
            units.forEach((unit, index) => {
                const scale = `unit${index}`;
                scales[scale] = { auto: true };
                axes.push({ scale, label: unit, side: index % 2 ? 1 : 3, stroke: '#9ca3af', grid: { show: index === 0, stroke: '#343b45' } });
            });
            const tables = this.loaded.map((item) => {
                const samples = item.plotSamples || item.samples;
                return [samples.map((sample) => sample[0] / 1000), samples.map((sample) => sample[1])];
            });
            const data = uPlot.join(tables);
            const options = {
                ...this.dimensions(),
                scales,
                plugins: this.plugins(this.loaded),
                axes,
                legend: { show: true },
                cursor: { drag: { x: true, y: false, setScale: false } },
                series: [
                    { label: 'Date', value: (_, value) => value == null ? '—' : new Date(value * 1000).toLocaleString('fr-FR') },
                    ...this.loaded.map((item) => ({
                        label: item.label || item.path,
                        stroke: item.color,
                        width: item.width || 2,
                        dash: item.dash,
                        ...(item.stepped ? { paths: uPlot.paths.stepped({ align: 1 }) } : {}),
                        scale: `unit${units.indexOf(item.unit || 'Valeur')}`,
                        spanGaps: false,
                        points: { show: true, size: 4 },
                        value: (_, value) => value == null ? '—' : `${Number(value).toLocaleString('fr-FR', { maximumFractionDigits: 3 })} ${item.unit || ''}`,
                    })),
                ],
                hooks: {
                    draw: [(plot) => {
                        const markers = this.loaded.flatMap((item) => (item.alerts || []).map((alert) => ({
                            ...alert,
                            markerTimestamp: Math.max(alert.triggered_at_ms, this.range.from),
                        })));
                        const left = plot.bbox.left;
                        const right = left + plot.bbox.width;
                        const top = plot.bbox.top;
                        const bottom = top + plot.bbox.height;
                        let layer = plot.root.querySelector('.trend-alert-overlay');
                        if (!layer) {
                            plot.root.style.position = 'relative';
                            layer = document.createElement('div');
                            layer.className = 'trend-alert-overlay';
                            plot.root.append(layer);
                        }
                        layer.replaceChildren();
                        if (!markers.length) return;
                        const labelWidth = Math.min(320, Math.max(200, plot.bbox.width - 8));
                        const labelHeight = 48;
                        const laneEnds = [];
                        const positioned = markers.map(alert => ({
                            alert,
                            x: plot.valToPos(alert.markerTimestamp / 1000, 'x', true),
                            active: alert.active,
                        })).filter(marker => marker.x >= left && marker.x <= right)
                            .sort((a, b) => a.x - b.x || Number(b.active) - Number(a.active));
                        for (const marker of positioned) {
                            const { alert, x, active } = marker;
                            const gap = 9;
                            const placeRight = x + gap + labelWidth <= right - 4;
                            const labelX = Math.max(left + 4, Math.min(right - labelWidth - 4,
                                placeRight ? x + gap : x - gap - labelWidth));
                            let lane = laneEnds.findIndex(end => labelX >= end + 3);
                            if (lane < 0) lane = laneEnds.length;
                            const labelY = top + 4 + lane * (labelHeight + 5);
                            laneEnds[lane] = labelX + labelWidth;
                            const stem = document.createElement('span');
                            stem.className = `trend-alert-stem${active ? ' active' : ' past'}`;
                            Object.assign(stem.style, {
                                left: `${x}px`,
                                top: `${labelY + labelHeight / 2}px`,
                                height: `${Math.max(0, bottom - labelY - labelHeight / 2)}px`,
                            });
                            const connector = document.createElement('span');
                            connector.className = `trend-alert-connector${active ? ' active' : ' past'}`;
                            Object.assign(connector.style, {
                                left: `${Math.min(x, placeRight ? labelX : labelX + labelWidth)}px`,
                                top: `${labelY + labelHeight / 2}px`,
                                width: `${Math.abs(x - (placeRight ? labelX : labelX + labelWidth))}px`,
                            });
                            const label = document.createElement('div');
                            label.className = `trend-alert-callout${active ? ' active' : ' past'}`;
                            Object.assign(label.style, { left: `${labelX}px`, top: `${labelY}px`, width: `${labelWidth}px` });
                            label.title = `${alert.rule_name || 'Alerte'} — ${formatAlertAnnotation(alert)}`;
                            const heading = document.createElement('span');
                            heading.className = 'trend-alert-callout-heading';
                            const state = document.createElement('strong');
                            state.textContent = active ? 'EN COURS' : 'PASSÉE';
                            const rule = document.createElement('span');
                            rule.textContent = alert.rule_name || 'Alerte';
                            heading.append(state, rule);
                            const detail = document.createElement('span');
                            detail.className = 'trend-alert-callout-detail';
                            detail.textContent = formatAlertAnnotation(alert);
                            label.append(heading, detail);
                            layer.append(stem, connector, label);
                        }
                    }],
                    setCursor: [(plot) => {
                        const index = plot.cursor.idx;
                        const timestamp = index == null ? null : plot.data[0]?.[index];
                        if (timestamp == null) {
                            this.onCursor(null);
                            return;
                        }
                        this.onCursor({
                            timestamp: timestamp * 1000,
                            values: [...this.loaded.map((item, seriesIndex) => ({
                                label: item.label || item.path,
                                value: plot.data[seriesIndex + 1]?.[index],
                                unit: item.unit || '',
                            })), ...this.cursorReadings(this.loaded, timestamp * 1000)],
                        });
                    }],
                    setSelect: [(plot) => {
                        if (plot.select.width < 8) return;
                        const from = Math.round(plot.posToVal(plot.select.left, 'x') * 1000);
                        const to = Math.round(plot.posToVal(plot.select.left + plot.select.width, 'x') * 1000);
                        plot.setSelect({ left: 0, top: 0, width: 0, height: 0 }, false);
                        if (from < to) this.onRangeChange({ from, to });
                    }],
                },
            };
            this.plot = new uPlot(options, data, this.container);
            this.plot.setSize(this.dimensions());
            this.plot.setScale('x', { min: this.range.from / 1000, max: this.range.to / 1000 });
        }

        exportCsv() {
            const quote = (value) => `"${String(value).replace(/"/g, '""')}"`;
            const textCell = (value) => quote(/^[=+@-]/.test(value) ? `'${value}` : value);
            const rows = ['Horodatage UTC;Série;Unité;Valeur'];
            for (const item of this.loaded) {
                for (const [timestamp, value] of item.samples) {
                    rows.push([quote(new Date(timestamp).toISOString()), textCell(item.label || item.path), textCell(item.unit || ''), value == null ? '' : value].join(';'));
                }
            }
            return '\uFEFF' + rows.join('\r\n');
        }

        exportFileName() {
            let name = this.loaded.map((item) => item.label || item.path).join(' - ')
                .replace(/[<>:"/\\|?*\u0000-\u001f]/g, '_').slice(0, 180).replace(/[. ]+$/, '');
            if (!name) name = 'historian';
            if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(name)) name = '_' + name;
            return name + '.csv';
        }

        destroy() {
            this.destroyed = true;
            ++this.requestId;
            this.controller?.abort();
            this.observer.disconnect();
            this.plot?.destroy();
            this.container.replaceChildren();
        }
    }

    HistorianTrend.formatAlertAnnotation = formatAlertAnnotation;
    global.HistorianTrend = HistorianTrend;
})(window);
