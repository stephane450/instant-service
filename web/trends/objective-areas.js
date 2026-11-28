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

    function areas(samples, objective) {
        const targets = objective.samples;
        const comparisons = objective.comparisons || [];
        const polygons = [];
        let targetIndex = 0;
        let comparisonIndex = 0;
        for (let index = 1; index < samples.length; index++) {
            const [from, first] = samples[index - 1];
            const [to, last] = samples[index];
            if (first == null || last == null || to <= from) continue;
            while (targetIndex + 1 < targets.length && targets[targetIndex + 1][0] <= from) targetIndex++;
            for (let cursor = from; cursor < to && targetIndex + 1 < targets.length;) {
                const [targetFrom, target] = targets[targetIndex];
                const end = Math.min(to, targets[targetIndex + 1][0]);
                const start = Math.max(cursor, targetFrom);
                while (comparisonIndex + 1 < comparisons.length && comparisons[comparisonIndex + 1][0] <= start) comparisonIndex++;
                const comparison = comparisons[comparisonIndex];
                if (start < end && target != null && comparison && comparison[0] <= start
                    && ['met', 'missed'].includes(comparison[1].status)) {
                    const value = timestamp => first + (last - first) * (timestamp - from) / (to - from);
                    const left = value(start);
                    const right = value(end);
                    const crossing = (left - target) * (right - target) < 0
                        ? start + (end - start) * (target - left) / (right - left) : null;
                    const boundaries = crossing == null ? [start, end] : [start, crossing, end];
                    for (let part = 1; part < boundaries.length; part++) {
                        const a = boundaries[part - 1];
                        const b = boundaries[part];
                        const delta = value((a + b) / 2) - target;
                        if (delta === 0) continue;
                        const unfavorable = objective.definition.direction === 'at_most' ? delta > 0 : delta < 0;
                        polygons.push({
                            unfavorable,
                            points: [[a, value(a)], [b, value(b)], [b, target], [a, target]],
                        });
                    }
                }
                cursor = end;
                if (end === targets[targetIndex + 1][0]) targetIndex++;
            }
        }
        return polygons;
    }

    function plugin(loaded) {
        const entries = loaded.flatMap((item, index) => {
            if (!item.objective) return [];
            const parent = loaded.findIndex(source => source.path === item.objectiveParent);
            return parent < 0 ? [] : [{ index: index + 1, parent: parent + 1, polygons: areas(loaded[parent].plotSamples || loaded[parent].samples, item.objective) }];
        });
        return {
            hooks: {
                drawAxes: [plot => {
                    const context = plot.ctx;
                    context.save();
                    context.beginPath();
                    context.rect(plot.bbox.left, plot.bbox.top, plot.bbox.width, plot.bbox.height);
                    context.clip();
                    for (const entry of entries) {
                        if (!plot.series[entry.index].show || !plot.series[entry.parent].show) continue;
                        const scale = plot.series[entry.index].scale;
                        for (const polygon of entry.polygons) {
                            context.fillStyle = polygon.unfavorable ? 'rgba(248, 113, 113, 0.32)' : 'rgba(74, 222, 128, 0.14)';
                            context.beginPath();
                            polygon.points.forEach(([timestamp, value], index) => {
                                const x = plot.valToPos(timestamp / 1000, 'x', true);
                                const y = plot.valToPos(value, scale, true);
                                if (index === 0) context.moveTo(x, y);
                                else context.lineTo(x, y);
                            });
                            context.closePath();
                            context.fill();
                        }
                    }
                    context.restore();
                }],
            },
        };
    }

    function readings(loaded, timestamp) {
        return loaded.flatMap(item => {
            if (!item.objective) return [];
            const targets = item.objective.samples;
            if (!targets.length || timestamp >= targets[targets.length - 1][0]) return [];
            const comparisons = item.objective.comparisons || [];
            const next = comparisons.findIndex(point => point[0] > timestamp);
            const comparison = comparisons[next < 0 ? comparisons.length - 1 : next - 1];
            if (!comparison || !['met', 'missed'].includes(comparison[1].status)) return [];
            const parent = loaded.find(source => source.path === item.objectiveParent);
            const samples = parent?.plotSamples || parent?.samples || [];
            const right = samples.findIndex(point => point[0] >= timestamp);
            if (right < 0) return [];
            let actual = samples[right][1];
            if (samples[right][0] !== timestamp) {
                if (right === 0 || samples[right - 1][1] == null || actual == null) return [];
                const [from, first] = samples[right - 1];
                actual = first + (actual - first) * (timestamp - from) / (samples[right][0] - from);
            }
            const targetIndex = targets.findIndex(point => point[0] > timestamp);
            const target = targets[targetIndex < 0 ? targets.length - 1 : targetIndex - 1]?.[1];
            if (actual == null || target == null) return [];
            const delta = actual - target;
            const unfavorable = item.objective.definition.direction === 'at_most' ? delta > 0 : delta < 0;
            return [{
                label: `${item.label} — ${unfavorable ? 'Écart défavorable' : 'Écart favorable'}`,
                value: delta,
                unit: item.unit || '',
            }];
        });
    }

    const api = { areas, plugin, readings };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.EnergyObjectiveAreas = api;
})(typeof window === 'undefined' ? null : window);
