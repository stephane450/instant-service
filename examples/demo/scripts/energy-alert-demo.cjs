'use strict';

// Litres per quarter hour in the incident and recovery scenarios.
const rates = {
    daily_max: [0.25, 0],
    daily_min: [1 / 24, 1],
    rolling_max: [3, 0.5],
    rolling_min: [0.125, 1],
    normal: [0.75, 0.75],
    index_drop: [-5, 0.75],
};

function nextValue(code, index, mode = 'incident') {
    if (!Object.hasOwn(rates, code)) throw new Error('Unknown demo meter: ' + code);
    return index + rates[code][mode === 'recovery' ? 1 : 0];
}

function buildDemo(now = Date.now()) {
    const step = 15 * 60000;
    const to = Math.floor(now / step) * step;
    const from = to - 24 * 3600000;
    const series = Object.keys(rates).map(code => {
        const path = 'energy_alert_demo.' + code;
        const meter = { id: code, name: code, unit: 'L', kind: { Cumulative: { context_path: path, unit_per_count: 1 } } };
        const points = [[from, 100]];
        for (let time = from + step; time <= to; time += step) {
            const mode = code === 'index_drop' && time < to ? 'recovery' : 'incident';
            // Compute constant rates from elapsed time to avoid cumulative rounding.
            const value = code === 'index_drop' ? nextValue(code, points.at(-1)[1], mode)
                : points[0][1] + rates[code][0] * ((time - from) / step);
            points.push([time, value]);
        }
        return { code, path, meter, points };
    });
    return { from, to, series };
}

module.exports = { buildDemo, nextValue };
