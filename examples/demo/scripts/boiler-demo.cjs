'use strict';

function buildBoilerDemo() {
    const from = Date.UTC(2024, 9, 1);
    const to = Date.UTC(2026, 9, 1);
    const secondYear = Date.UTC(2025, 9, 1);
    const hour = 3600000;
    const energy = [];
    const temperature = [];
    let index = 0;
    let previousDeficit = 0;
    for (let time = from; time <= to; time += hour) {
        const days = (time - from) / (24 * hour);
        const outside = 11 - 9 * Math.sin(2 * Math.PI * days / 365)
            - 5 * Math.cos(2 * Math.PI * days) + (time >= secondYear ? 1 : 0);
        const deficit = Math.max(18 - outside, 0);
        if (time > from) {
            // Attribute the hour ending at midnight to the preceding month.
            const start = time - hour;
            const even = new Date(start).getUTCMonth() % 2 === 0;
            const baseline = even ? 100 : 105;
            const factor = start < secondYear ? 1 : even ? 0.92 : 0.98;
            index += baseline * factor * (previousDeficit + deficit) / 48;
        }
        energy.push([time, index]);
        temperature.push([time, outside]);
        previousDeficit = deficit;
    }
    return { from, to, series: [
        { path: 'boiler_demo.values.energy_index', points: energy },
        { path: 'boiler_demo.values.temperature', points: temperature },
    ] };
}

module.exports = { buildBoilerDemo };
