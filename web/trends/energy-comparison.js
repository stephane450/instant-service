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

    function consumptionUnit(series, mode) {
        return mode !== 'index' && series.is_cumulative === false ? series.consumption_unit : series.unit;
    }

    function consumptionSamples(samples, series, mode) {
        if (mode === 'index') return samples;
        if (series.consumption_period) throw new Error('Utiliser les consommations calculées par période pour cette source');
        if (!['consumption', 'daily'].includes(mode)) throw new Error('Mode de comparaison invalide');
        const result = [];
        const days = new Map();
        let previous = null;
        let total = 0;
        for (const [timestamp, value] of samples) {
            if (!Number.isSafeInteger(timestamp) || (previous && timestamp <= previous[0])) throw new Error('Releves non chronologiques');
            const valid = value != null && Number.isFinite(value);
            let consumption = null;
            if (previous && valid && previous[1] != null && Number.isFinite(previous[1])) {
                consumption = series.is_cumulative === false
                    ? (previous[1] + value) / 2 * (timestamp - previous[0]) / 3600000 * series.integration_factor
                    : value >= previous[1] ? value - previous[1] : value;
                if (!Number.isFinite(consumption)) throw new Error('Consommation invalide');
                total += consumption;
            }
            if (mode === 'daily' && previous) {
                const day = Math.floor((timestamp - 1) / 86400000) * 86400000;
                const accumulated = days.has(day) ? days.get(day) : 0;
                days.set(day, consumption == null || accumulated == null ? null : accumulated + consumption);
            } else if (mode === 'consumption') {
                result.push([timestamp, valid && (!previous || consumption != null) ? total : null]);
            }
            previous = [timestamp, valid ? value : null];
        }
        return mode === 'daily' ? [...days.entries()] : result;
    }

    const api = { consumptionUnit, consumptionSamples };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.EnergyComparison = api;
})(typeof window === 'undefined' ? null : window);
