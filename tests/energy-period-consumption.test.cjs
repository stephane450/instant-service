const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const comparison = require('../web/trends/energy-comparison.js');

test('KPI missing-value warnings reach the chart alongside computed points', async () => {
    const window = {};
    vm.runInNewContext(fs.readFileSync('web/trends/kpi-sources.js', 'utf8'), { window, URLSearchParams });
    const warnings = [[0, ['Total / b : valeur absente, remplacée par 0']]];
    let received;
    const loader = window.EnergyTrendSources.create({
        series: () => [], mode: () => 'period',
        fetch: async () => ({ ok: true, json: async () => ({ samples: [[0, 12]], warnings }) }),
        onResult: (path, provisional, details) => { received = { path, details }; },
    });
    const samples = await loader.load({ path: 'kpi:sum', source_kind: 'kpi', source_id: 'sum' }, { from: 0, to: 100 });
    assert.equal(samples[0][1], 12);
    assert.equal(received.path, 'kpi:sum');
    assert.strictEqual(received.details, warnings);
});

test('period consumption uses the same server calendar for every comparison source', async () => {
    const requests = [];
    const window = {};
    vm.runInNewContext(fs.readFileSync('web/trends/kpi-sources.js', 'utf8'), { window, URLSearchParams });
    const sources = [
        { source_kind: 'meter', source_id: 'billing', consumption_period: 'monthly', consumption_timezone: 'Europe/Paris' },
        { source_kind: 'meter', source_id: 'index', is_cumulative: true },
    ];
    const loader = window.EnergyTrendSources.create({
        series: () => sources, mode: () => 'consumption',
        fetch: async url => { requests.push(new URL(url, 'https://test.local')); return {
            ok: true, json: async () => ({ samples: [[0, 100]], provisional: [] }),
        }; },
    });
    for (const source of sources) await loader.load(source, { from: 0, to: 100 });
    assert.equal(requests.length, 2);
    for (const request of requests) {
        assert.match(request.pathname, /\/period-samples$/);
        assert.equal(request.searchParams.get('calculation_period'), 'monthly');
        assert.equal(request.searchParams.get('timezone'), 'Europe/Paris');
    }
});

test('period quantities cannot accidentally be integrated as power', () => {
    const source = { consumption_period: 'monthly', is_cumulative: false };
    const points = [[0, 100]];
    assert.strictEqual(comparison.consumptionSamples(points, source, 'index'), points);
    assert.throws(() => comparison.consumptionSamples(points, source, 'consumption'), /période/);
});

test('monthly meter remains available beside a daily KPI or a different timezone', async () => {
    for (const [calculation_period, timezone, expectedPeriod, expectedTimezone] of [
        ['daily', 'Europe/Paris', 'monthly', 'Europe/Paris'],
        ['monthly', 'UTC', 'monthly', 'UTC'],
        ['yearly', 'Europe/Paris', 'yearly', 'Europe/Paris'],
    ]) {
        const requests = [];
        const window = {};
        vm.runInNewContext(fs.readFileSync('web/trends/kpi-sources.js', 'utf8'), { window, URLSearchParams });
        const meter = { source_kind: 'meter', source_id: 'billing', consumption_period: 'monthly', consumption_timezone: 'Europe/Paris' };
        const loader = window.EnergyTrendSources.create({
            series: () => [meter, { source_kind: 'kpi', calculation_period, timezone }],
            mode: () => 'consumption',
            fetch: async url => {
                requests.push(new URL(url, 'https://test.local'));
                return { ok: true, json: async () => ({ samples: [[0, 100]] }) };
            },
        });
        const samples = await loader.load(meter, { from: 0, to: 100 });
        assert.equal(samples[0][1], 100);
        assert.equal(requests[0].searchParams.get('calculation_period'), expectedPeriod);
        assert.equal(requests[0].searchParams.get('timezone'), expectedTimezone);
    }
});
