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
const test = require('node:test');
const assert = require('node:assert/strict');
const { buildDemo: buildAlertDemo, nextValue: nextAlertDemoValue } = require('../examples/demo/scripts/energy-alert-demo.cjs');
const { buildBoilerDemo } = require('../examples/demo/scripts/boiler-demo.cjs');
const { seedBoilerDemo } = require('../examples/demo/scripts/seed-boiler-demo.cjs');

test('real alert demo isolates paths and supplies sustained quantities and an index decrease', () => {
    const fixture = buildAlertDemo(Date.parse('2026-10-14T12:00:00Z'));
    assert.equal(fixture.series.length, 6);
    const dayStart = Date.parse('2026-10-14T00:00:00Z');
    for (const series of fixture.series) {
        assert.match(series.path, /^energy_alert_demo\.[a-z_]+$/);
        assert.equal(series.meter.unit, 'L');
        assert.ok(series.points.every(([timestamp, value]) => Number.isFinite(value) && timestamp <= fixture.to));
    }
    const quantity = code => {
        const series = fixture.series.find(series => series.code === code);
        return series.points.at(-1)[1] - series.points.find(([timestamp]) => timestamp === dayStart)[1];
    };
    assert.equal(quantity('daily_max'), 12);
    assert.equal(quantity('daily_min'), 2);
    const rolling = code => {
        const points = fixture.series.find(series => series.code === code).points;
        return points.at(-1)[1] - points.at(-5)[1];
    };
    assert.equal(rolling('rolling_max'), 12);
    assert.ok(rolling('rolling_min') < 1);
    assert.equal(rolling('normal'), 3);
    const indexes = fixture.series.find(series => series.code === 'index_drop').points;
    assert.ok(indexes.some((point, index) => index > 0 && point[1] < indexes[index - 1][1]));
    assert.ok(nextAlertDemoValue('rolling_max', 10, 'recovery') < 11);
    assert.ok(nextAlertDemoValue('daily_min', 10, 'recovery') > 10);
    assert.throws(() => nextAlertDemoValue('real_meter', 10, 'recovery'));
});

test('boiler demo supplies two complete years with honest monthly kWh per degree-day ratios', () => {
    const demo = buildBoilerDemo();
    assert.equal(new Date(demo.from).toISOString(), '2024-10-01T00:00:00.000Z');
    assert.equal(new Date(demo.to).toISOString(), '2026-10-01T00:00:00.000Z');
    for (const series of demo.series) {
        assert.equal(series.points.length, 17521);
        assert.equal(series.points[0][0], demo.from);
        assert.equal(series.points.at(-1)[0], demo.to);
        assert.ok(series.points.every((point, index) => Number.isFinite(point[1]) && (index === 0 || point[0] - series.points[index - 1][0] === 3600000)));
    }
    const [energy, temperature] = demo.series.map(series => series.points);
    assert.ok(energy.every((point, index) => index === 0 || point[1] >= energy[index - 1][1]));
    const months = new Map();
    for (let index = 1; index < energy.length; index++) {
        const key = new Date(energy[index - 1][0]).toISOString().slice(0, 7);
        const total = months.get(key) || { energy: 0, dju: 0 };
        total.energy += energy[index][1] - energy[index - 1][1];
        total.dju += (Math.max(18 - temperature[index - 1][1], 0) + Math.max(18 - temperature[index][1], 0)) / 48;
        months.set(key, total);
    }
    assert.equal(months.size, 24);
    const ratio = key => months.get(key).energy / months.get(key).dju;
    let met = 0;
    let missed = 0;
    let fixedMet = 0;
    for (const key of months.keys()) {
        if (key < '2025-10') continue;
        const month = Number(key.slice(5)) - 1;
        const referenceKey = `${Number(key.slice(0, 4)) - 1}${key.slice(4)}`;
        const change = ratio(key) / ratio(referenceKey);
        assert.ok(Math.abs(change - (month % 2 === 0 ? 0.92 : 0.98)) < 1e-9);
        if (ratio(key) <= ratio(referenceKey) * 0.95) met++; else missed++;
        if (ratio(key) <= 100) fixedMet++;
    }
    assert.equal(met, 6);
    assert.equal(missed, 6);
    assert.ok(fixedMet > 0 && fixedMet < 12);
    const config = require('./fixtures/energy/kpis.json');
    const boilerKpis = config.indicators.filter(item => item.category_id === 'demo-boiler');
    assert.equal(boilerKpis.length, 3);
    assert.deepEqual(boilerKpis.filter(item => item.objective).map(item => item.objective.mode), ['fixed', 'previous_year']);
    assert.equal(boilerKpis.find(item => item.objective?.mode === 'previous_year').objective.change_percent, -5);
});

test('boiler loader waits for WAL visibility and skips already imported samples', async () => {
    const demo = buildBoilerDemo();
    const dataset = demo.series.map(series => [series.path, series.points.length, new Date(demo.from).toISOString(), new Date(demo.to).toISOString()]);
    for (const alreadyLoaded of [false, true]) {
        let written = 0;
        let verificationReads = 0;
        const count = await seedBoilerDemo('http://isolated.invalid', async (url, options) => {
            assert.ok(url.startsWith('http://isolated.invalid/'));
            if (options?.method === 'POST') {
                written += options.body.trim().split('\n').length;
                return { ok: true };
            }
            const sql = new URL(url).searchParams.get('query');
            let result;
            if (sql.includes('tables()')) result = alreadyLoaded ? [['historian_data']] : [];
            else {
                verificationReads++;
                result = !alreadyLoaded && verificationReads === 1 ? [] : dataset;
            }
            return { ok: true, json: async () => ({ dataset: result }) };
        }, async () => {});
        assert.equal(count, 35042);
        assert.equal(written, alreadyLoaded ? 0 : 35042);
        assert.equal(verificationReads, 2);
    }
});
