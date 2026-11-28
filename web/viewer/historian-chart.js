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

    class HistorianChartWidget {
        constructor(shape, root) {
            this.shape = shape;
            this.root = root;
            this.destroyed = false;
            this.series = [];
            this.root.innerHTML = `
                <div class="historian-chart-header">
                    <span></span>
                    ${shape.showPicker ? '<button type="button" class="historian-chart-picker">Parcourir les tags</button>' : ''}
                </div>
                <div class="historian-chart-status" role="status" aria-live="polite">Initialisation...</div>
                <div class="historian-chart-plot"></div>
                <div class="historian-chart-readout" aria-live="polite">Survolez la courbe pour lire les valeurs</div>
            `;

            const heading = this.root.querySelector('.historian-chart-header span');
            heading.textContent = shape.name || 'Courbe Historian';
            this.status = this.root.querySelector('.historian-chart-status');
            this.readout = this.root.querySelector('.historian-chart-readout');
            this.plotElement = this.root.querySelector('.historian-chart-plot');
            this.trend = new global.HistorianTrend(this.plotElement, {
                minHeight: 90,
                dataSource: (item, range, signal) => this.fetchSamples(item, range, signal),
                onStatus: (state, message) => {
                    this.status.dataset.state = state;
                    this.status.textContent = message;
                },
                onCursor: (reading) => this.updateReadout(reading),
            });

            if (shape.showPicker && global.TagPicker) this.setupPicker();
            this.initialize();
        }

        async initialize() {
            try {
                let initialSeries;
                if (this.shape.sourceType === 'meter') {
                    const meterId = String(this.shape.meterId || '').trim();
                    if (!meterId) throw new Error('Choisissez un EnergyMeter dans les propriétés');
                    const response = await fetch(`/api/energy/meters/${encodeURIComponent(meterId)}/trend`, { credentials: 'include' });
                    if (!response.ok) throw new Error(await response.text());
                    const meter = await response.json();
                    initialSeries = [{ path: meter.id, label: meter.label, unit: meter.unit || '' }];
                } else {
                    const path = String(this.shape.sourcePath || '').trim();
                    if (!path) throw new Error('Renseignez un chemin Historian dans les propriétés');
                    initialSeries = [{ path, label: path, unit: this.shape.unit || '' }];
                }

                if (this.destroyed) return;
                this.series = initialSeries;
                const rangeMs = Math.max(60000, Number(this.shape.rangeMs) || 3600000);
                const to = Date.now();
                this.trend.setRange(to - rangeMs, to);
                this.syncSeries();
            } catch (error) {
                if (!this.destroyed) {
                    this.status.dataset.state = 'error';
                    this.status.textContent = error.message;
                }
            }
        }

        matches(shape) {
            return this.shape.id === shape.id
                && this.shape.componentType === shape.componentType
                && this.shape.sourceType === shape.sourceType
                && this.shape.sourcePath === shape.sourcePath
                && this.shape.meterId === shape.meterId
                && this.shape.unit === shape.unit
                && Number(this.shape.rangeMs) === Number(shape.rangeMs)
                && (this.shape.showPicker !== false) === (shape.showPicker !== false);
        }

        rebind(root, shape) {
            if (root !== this.root) root.replaceWith(this.root);
            this.shape = shape;
            this.root.querySelector('.historian-chart-header span').textContent = shape.name || 'Courbe Historian';
        }

        async fetchSamples(item, range, signal) {
            if (this.shape.sourceType !== 'meter') {
                return global.HistorianTrend.fetchSamples(item, range, signal);
            }
            const params = new URLSearchParams(range);
            const response = await fetch(`/api/energy/meters/${encodeURIComponent(item.path)}/samples?${params}`, {
                credentials: 'include',
                signal,
            });
            if (!response.ok) throw new Error(await response.text());
            return (await response.json()).samples;
        }

        setupPicker() {
            this.picker = new global.TagPicker({
                selectedIds: () => this.series.map(item => item.path),
                maxSelected: 8,
                loadTags: () => this.loadTags(),
                onSelect: (tags) => {
                    for (const tag of tags) {
                        if (this.series.length >= 8) break;
                        if (!this.series.some(item => item.path === tag.id)) {
                            this.series.push({
                                path: tag.id,
                                label: tag.label,
                                unit: tag.unit || this.shape.unit || '',
                            });
                        }
                    }
                    this.syncSeries();
                },
            });
            this.root.querySelector('.historian-chart-picker').addEventListener('click', () => this.picker.open());
        }

        async loadTags() {
            const url = this.shape.sourceType === 'meter' ? '/api/energy/trend-tags' : '/api/historian/paths';
            const response = await fetch(url, { credentials: 'include' });
            if (!response.ok) throw new Error(await response.text());
            const tags = await response.json();
            if (this.shape.sourceType === 'meter') return tags;
            return tags.map(path => {
                const parts = path.split('.');
                const name = parts.pop();
                return { id: path, label: path, name, group: parts, unit: '' };
            });
        }

        syncSeries() {
            this.trend.setSeries(this.series);
            this.trend.load();
        }

        updateReadout(reading) {
            if (!reading) return;
            const time = document.createElement('time');
            time.textContent = new Date(reading.timestamp).toLocaleString('fr-FR');
            const values = reading.values.map(item => {
                const value = document.createElement('span');
                const formatted = item.value == null
                    ? '—'
                    : Number(item.value).toLocaleString('fr-FR', { maximumFractionDigits: 3 });
                value.textContent = `${item.label} : ${formatted}${item.unit ? ` ${item.unit}` : ''}`;
                return value;
            });
            this.readout.replaceChildren(time, ...values);
        }

        destroy() {
            this.destroyed = true;
            this.picker?.destroy();
            this.trend.destroy();
            this.root.replaceChildren();
        }
    }

    global.HistorianChartWidget = HistorianChartWidget;
})(window);