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
const fs = require('node:fs');
const vm = require('node:vm');
const { buildObjective, editor, description } = require('../web/energy/kpi/objectives.js');
const { buildBoilerDemo } = require('../project/scripts/boiler-demo.cjs');
const { create } = require('../web/trends/kpi-sources.js');
const { areas, readings, plugin } = require('../web/trends/objective-areas.js');

test('both objective modes roundtrip and reject invalid configurations', () => {
    assert.equal(buildObjective('none', 'at_most', ''), null);
    assert.deepEqual(buildObjective('fixed', 'at_least', '0'), { mode: 'fixed', direction: 'at_least', value: 0 });
    assert.deepEqual(buildObjective('previous_year', 'at_most', '-5'), { mode: 'previous_year', direction: 'at_most', change_percent: -5 });
    for (const args of [['fixed', 'at_most', ''], ['fixed', 'at_most', 'Infinity'], ['previous_year', 'at_most', '-101'], ['previous_month', 'at_most', '5'], ['fixed', 'bad', '5']]) {
        assert.throws(() => buildObjective(...args));
    }
    const fields = new Map();
    const element = id => {
        if (!fields.has(id)) fields.set(id, { value: '', hidden: false, addEventListener() {} });
        return fields.get(id);
    };
    const form = editor(element);
    for (const objective of [buildObjective('fixed', 'at_least', 100), buildObjective('previous_year', 'at_most', -5)]) {
        form.reset(objective);
        assert.deepEqual(form.value(), objective);
        assert.equal(element('kpiObjectiveSettings').hidden, false);
        assert.equal(element('kpiObjectiveValue').required, true);
    }
    form.reset(null);
    assert.equal(form.value(), null);
    assert.equal(element('kpiObjectiveSettings').hidden, true);
    assert.equal(element('kpiObjectiveValue').required, false);
});

test('objective cards distinguish missing references, partial periods and zero targets', () => {
    const ui = { text: (_, fallback) => fallback, formatValue: String };
    assert.match(description({ status: 'met', target: 0, deviation: 0, deviation_percent: null }, ui, 'kWh'), /Cible : 0 kWh/);
    assert.match(description({ status: 'missed', target: 95, reference: 100, deviation: 1, deviation_percent: 100 / 95 }, ui, 'kWh/DJU'), /Référence N−1 : 100 kWh\/DJU/);
    for (const status of ['partial', 'unavailable', 'incompatible_period']) {
        const result = description({ status }, ui, 'kWh');
        assert.ok(result.length);
        assert.ok(!result.includes('atteint'));
    }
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
    const config = JSON.parse(fs.readFileSync('project/config/kpis.json', 'utf8'));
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
        let complete;
        let fail;
        const finished = new Promise((resolve, reject) => { complete = resolve; fail = reject; });
        const processStub = { argv: ['node', 'seed-boiler-demo.cjs'] };
        vm.runInNewContext(fs.readFileSync('project/scripts/seed-boiler-demo.cjs', 'utf8'), {
            __dirname: require('node:path').resolve('project/scripts'),
            require: name => name === 'node:fs' ? { readFileSync: () => JSON.stringify({ questdb: { rest_url: 'http://isolated.invalid' } }) } : name === './boiler-demo.cjs' ? { buildBoilerDemo } : require(name),
            process: processStub, URLSearchParams, AbortSignal, setTimeout: callback => callback(),
            console: { log: message => { if (message.startsWith('Verified')) complete(message); }, error: fail },
            fetch: async (url, options) => {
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
            },
        });
        assert.match(await finished, /Verified 35042 samples/);
        assert.equal(processStub.exitCode, undefined);
        assert.equal(written, alreadyLoaded ? 0 : 35042);
        assert.equal(verificationReads, 2);
    }
});

test('KPI adapter and shared chart load objective overlays on the same unit and export them', async () => {
    const from = Date.parse('2026-01-01T00:00:00Z');
    const to = Date.parse('2026-02-01T00:00:00Z');
    const samples = [[from, 96]];
    const target = [[from, 95], [to - 1, 95], [to, 95]];
    const sources = create({
        series: () => [], mode: () => 'period',
        fetch: async () => ({ ok: true, json: async () => ({
            unit: 'kWh/DJU', samples, provisional: [],
            objective: { definition: { mode: 'previous_year', direction: 'at_most', change_percent: -5 }, samples: target },
        }) }),
    });
    const sandbox = { window: {}, AbortController, ResizeObserver: class { observe() {} disconnect() {} } };
    vm.runInNewContext(fs.readFileSync('web/common/historian-trend.js', 'utf8'), sandbox);
    const trend = new sandbox.window.HistorianTrend({ replaceChildren() {} }, { dataSource: sources.load });
    trend.render = () => {};
    trend.setSeries([{ path: 'kpi:boiler', source_id: 'boiler', source_kind: 'kpi', label: 'Chaudière', unit: 'kWh/DJU', color: '#123456' }]);
    trend.setRange(from, to);
    await trend.load();
    assert.equal(trend.loaded.length, 2);
    assert.equal(trend.series.length, 1);
    assert.deepEqual(trend.loaded[0].samples, samples);
    assert.deepEqual(trend.loaded[1].samples, target);
    assert.match(trend.loaded[1].label, /Objectif ≤ N−1 \(-5 %\)/);
    assert.equal(trend.loaded[1].unit, 'kWh/DJU');
    assert.equal(trend.loaded[1].color, '#f5e6a8');
    assert.equal(trend.loaded[1].stepped, true);
    assert.deepEqual(trend.loaded[1].dash, [6, 4]);
    assert.match(trend.exportCsv(), /Objectif ≤ N−1/);
    await trend.load();
    assert.equal(trend.loaded.length, 2);
});

test('browser edits and persists both objective modes without overflowing on mobile', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    let indicator = {
        id: 'boiler', name: 'Chaudière - objectif', unit: 'kWh/DJU', calculation_period: 'monthly', timezone: 'UTC',
        formula: '100', inputs: [], objective: { mode: 'previous_year', direction: 'at_most', change_percent: -5 },
    };
    let writes = 0;
    const errors = [];
    try {
        const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const url = new URL(route.request().url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Validation', builtin_rights: ['energy.view', 'energy.edit_meters', 'context.read_variables'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/config/modules') data = {};
            if (url.pathname === '/api/kpi/config') {
                if (route.request().method() === 'PUT') {
                    indicator = route.request().postDataJSON().indicators[0];
                    writes++;
                }
                data = { categories: [], indicators: [indicator] };
            }
            if (url.pathname === '/api/kpi/evaluate') data = {
                from: 0, to: 1000, coverage: [],
                results: [{ id: 'boiler', value: 96, error: null, objective: indicator.objective ? { target: 95, reference: 100, deviation: 1, deviation_percent: 1.05263, status: 'missed' } : null }],
            };
            if (url.pathname === '/api/energy/alerts/health') data = { evaluation_enabled: true, unavailable_rules: [] };
            await route.fulfill({ json: data });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/`);
        await page.locator('[data-tab="kpi"]').click();
        await page.locator('.kpi-objective').waitFor();
        assert.match(await page.locator('.kpi-objective').innerText(), /Référence N−1/);
        const open = async () => {
            await page.locator('.kpi-card [data-action="edit"]').click();
            await page.locator('#kpiDialog').waitFor();
        };
        const save = async () => {
            await page.locator('#kpiForm button[type="submit"]').click();
            await page.waitForFunction(() => !document.getElementById('kpiDialog').open);
            await page.waitForFunction(() => !document.getElementById('kpiNew').disabled);
        };
        await open();
        assert.equal(await page.locator('#kpiObjectiveMode').inputValue(), 'previous_year');
        assert.equal(await page.locator('#kpiObjectiveValue').inputValue(), '-5');
        await page.locator('#kpiObjectiveMode').selectOption('fixed');
        await page.locator('#kpiObjectiveDirection').selectOption('at_least');
        await page.locator('#kpiObjectiveValue').fill('95');
        await save();
        assert.deepEqual(indicator.objective, { mode: 'fixed', direction: 'at_least', value: 95 });
        await open();
        assert.equal(await page.locator('#kpiObjectiveValue').inputValue(), '95');
        await page.locator('#kpiObjectiveMode').selectOption('previous_year');
        await page.locator('#kpiObjectiveDirection').selectOption('at_most');
        await page.locator('#kpiObjectiveValue').fill('-5');
        await page.setViewportSize({ width: 375, height: 812 });
        assert.equal(await page.locator('#kpiDialog').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        await save();
        assert.deepEqual(indicator.objective, { mode: 'previous_year', direction: 'at_most', change_percent: -5 });
        await open();
        await page.locator('#kpiObjectiveMode').selectOption('none');
        assert.equal(await page.locator('#kpiObjectiveSettings').isVisible(), false);
        await save();
        assert.equal(indicator.objective, null);
        assert.equal(writes, 3);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
    }
});

test('browser renders the objective as a distinct dashed curve and cursor value', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    const from = Date.parse('2026-01-01T00:00:00Z');
    const to = Date.parse('2026-03-01T00:00:00Z');
    const february = Date.parse('2026-02-01T00:00:00Z');
    const errors = [];
    try {
        const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
        await page.addInitScript(() => {
            window.objectiveDashDrawn = false;
            window.objectiveAreaColors = [];
            const original = CanvasRenderingContext2D.prototype.setLineDash;
            const fill = CanvasRenderingContext2D.prototype.fill;
            CanvasRenderingContext2D.prototype.fill = function (...args) {
                if (['rgba(248, 113, 113, 0.32)', 'rgba(74, 222, 128, 0.14)'].includes(this.fillStyle)) {
                    window.objectiveAreaColors.push(this.fillStyle);
                }
                return fill.apply(this, args);
            };
            CanvasRenderingContext2D.prototype.setLineDash = function (segments) {
                if (segments.length === 2 && segments[0] === 6 && segments[1] === 4) window.objectiveDashDrawn = true;
                return original.call(this, segments);
            };
        });
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const url = new URL(route.request().url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Validation', builtin_rights: ['energy.view'] };
            if (url.pathname === '/api/config/modules') data = {};
            if (url.pathname === '/api/kpi/trend-tags') data = [{ id: 'boiler', name: 'Chaudière', label: 'Chaudière', unit: 'kWh/DJU', calculation_period: 'monthly', timezone: 'UTC' }];
            if (url.pathname === '/api/kpi/boiler/trend') data = {
                unit: 'kWh/DJU', samples: [[from, 96], [february, 92]], provisional: [],
                objective: {
                    definition: { mode: 'previous_year', direction: 'at_most', change_percent: -5 },
                    samples: [[from, 95], [february - 1, 95], [february, 97], [to, 97]],
                    comparisons: [[from, {status: 'missed', target: 95, deviation: 1}], [february, {status: 'met', target: 97, deviation: -5}]],
                },
            };
            await route.fulfill({ json: data });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/trends/?energy=1&kpi=boiler&from=${from}&to=${to}`);
        await page.locator('.uplot').waitFor();
        await page.waitForFunction(() => window.objectiveDashDrawn);
        await page.waitForFunction(() => window.objectiveAreaColors.includes('rgba(248, 113, 113, 0.32)') && window.objectiveAreaColors.includes('rgba(74, 222, 128, 0.14)'));
        assert.equal(await page.locator('.trend-objective-legend').innerText(), 'Objectif respecté\nÉcart défavorable');
        assert.match(await page.locator('.u-legend').innerText(), /Objectif ≤ N−1 \(-5 %\)/);
        assert.equal(await page.locator('.u-legend .u-series').count(), 3);
        await page.locator('.u-over').hover();
        await page.waitForFunction(() => document.getElementById('trendCursorReadout').textContent.includes('Objectif'));
        assert.match(await page.locator('#trendCursorReadout').innerText(), /Objectif/);
        assert.match(await page.locator('#trendCursorReadout').innerText(), /Écart favorable/);
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/trends/?embedded=1&energy=1&kpi=boiler&from=${from}&to=${to}`);
        await page.locator('.uplot').waitFor();
        async function assertSeparateLegends() {
            await page.waitForFunction(() => {
                const objective = document.getElementById('trendObjectiveLegend').getBoundingClientRect();
                const plot = document.getElementById('trendPlot').getBoundingClientRect();
                const legend = document.querySelector('.u-legend').getBoundingClientRect();
                const cursor = document.getElementById('trendCursorReadout').getBoundingClientRect();
                const chart = document.querySelector('.uplot').getBoundingClientRect();
                return objective.bottom <= plot.top + 1 && legend.bottom <= cursor.top + 1
                    && Math.abs(chart.bottom - plot.bottom) <= 2;
            });
            const heights = await page.locator('.plot-region').evaluate(region => ({
                objective: region.querySelector('#trendObjectiveLegend').getBoundingClientRect().height,
                legend: region.querySelector('.u-legend').getBoundingClientRect().height,
                cursor: region.querySelector('#trendCursorReadout').getBoundingClientRect().height,
            }));
            assert.ok(heights.objective <= 20, `Objective legend: ${heights.objective}px`);
            assert.ok(heights.legend <= 22, `Series legend: ${heights.legend}px`);
            assert.ok(heights.cursor <= 24, `Cursor readout: ${heights.cursor}px`);
            const swatch = await page.locator('.trend-objective-legend .favorable').evaluate(node => {
                const style = getComputedStyle(node, '::before');
                return { width: style.width, background: style.backgroundColor };
            });
            assert.equal(swatch.width, '14px');
            assert.notEqual(swatch.background, 'rgba(0, 0, 0, 0)');
        }
        await assertSeparateLegends();
        await page.setViewportSize({ width: 1000, height: 600 });
        await assertSeparateLegends();
        await page.setViewportSize({ width: 375, height: 812 });
        await page.waitForFunction(() => document.body.scrollWidth <= document.body.clientWidth);
        assert.equal(await page.locator('body').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
    }
});

test('objective areas split at crossings and reverse favorable side for minimum targets', () => {
    const objective = {
        definition: { direction: 'at_most' },
        samples: [[0, 10], [100, 10]],
        comparisons: [[0, { status: 'missed', target: 10 }]],
    };
    const samples = [[0, 14], [100, 6]];
    const result = areas(samples, objective);
    assert.equal(result.length, 2);
    assert.deepEqual(result[0], { unfavorable: true, points: [[0, 14], [50, 10], [50, 10], [0, 10]] });
    assert.deepEqual(result[1], { unfavorable: false, points: [[50, 10], [100, 6], [100, 10], [50, 10]] });
    assert.deepEqual(areas(samples, { ...objective, definition: { direction: 'at_least' } }).map(p => p.unfavorable), [false, true]);
    assert.deepEqual(areas([[0, 10], [100, 10]], objective), []);
    assert.deepEqual(areas([[0, null], [100, 14]], objective), []);
    assert.deepEqual(areas([[0, 14], [100, null]], objective), []);
    assert.deepEqual(areas([[0, 14]], objective), []);
    for (const status of ['partial', 'unavailable', 'incompatible_period']) {
        assert.deepEqual(areas(samples, { ...objective, comparisons: [[0, { status }]] }), []);
    }
    assert.deepEqual(areas(samples, { ...objective, comparisons: [] }), []);
    assert.deepEqual(areas(samples, { ...objective, samples: [[0, null], [100, null]] }), []);
});

test('one completed KPI period is visible through its end without fabricating exported readings', async () => {
    for (const status of ['met', 'missed', 'partial', 'unavailable']) {
        const objective = {
            definition: { mode: 'fixed', direction: 'at_most', value: 10 },
            samples: [[0, 10], [99, 10], [100, 10]],
            comparisons: [[0, { status, target: 10 }]],
        };
        const sources = create({
            series: () => [], mode: () => 'period',
            fetch: async () => ({ ok: true, json: async () => ({ samples: [[0, 15]], unit: 'kWh', objective }) }),
        });
        const result = await sources.load({ source_kind: 'kpi', source_id: 'a', path: 'kpi:a' }, { from: 0, to: 100 });
        assert.deepEqual(result.samples, [[0, 15]]);
        const completed = ['met', 'missed'].includes(status);
        assert.deepEqual(result.plotSamples, completed ? [[0, 15], [100, 15]] : [[0, 15]]);
        assert.equal(areas(result.plotSamples, objective).length > 0, completed);
    }
});

test('objective areas follow stepped targets, leave missing periods blank and never fill down to zero', () => {
    const objective = {
        definition: { direction: 'at_most' },
        samples: [[0, 10], [100, null], [200, 20], [300, 20]],
        comparisons: [[0, { status: 'met' }], [100, { status: 'unavailable' }], [200, { status: 'met' }]],
    };
    const samples = [[0, 15], [100, 15], [200, 15], [300, 15]];
    const result = areas(samples, objective);
    assert.equal(result.length, 2);
    assert.equal(result[0].unfavorable, true);
    assert.equal(result[1].unfavorable, false);
    assert.deepEqual(result.map(p => p.points.map(point => point[0])), [[0, 100, 100, 0], [200, 300, 300, 200]]);
    assert.ok(result.every(p => p.points.every(point => point[1] >= 10)));
    const loaded = [
        { path: 'a', samples },
        { path: 'a:objective', objectiveParent: 'a', unit: 'kWh', label: 'Cible A', objective },
    ];
    assert.equal(readings(loaded, 50)[0].value, 5);
    assert.match(readings(loaded, 50)[0].label, /défavorable/);
    assert.equal(readings(loaded, 250)[0].value, -5);
    assert.match(readings(loaded, 250)[0].label, /favorable/);
    assert.deepEqual(readings(loaded, 150), []);
    assert.deepEqual(readings(loaded, 300), []);
    assert.deepEqual(readings(loaded, -1), []);
});

test('objective shading uses the correct axis, clips to plot and respects hidden series', () => {
    const objective = { definition: { direction: 'at_least' }, samples: [[0, 10], [100, 10]], comparisons: [[0, { status: 'missed' }]] };
    const loaded = [
        { path: 'other', unit: 'L', samples: [] },
        { path: 'a', unit: 'kWh', samples: [[0, 5], [100, 5]] },
        { path: 'a:objective', objectiveParent: 'a', objective },
    ];
    const calls = [];
    const context = Object.fromEntries(['save', 'restore', 'beginPath', 'clip', 'closePath', 'fill', 'rect', 'moveTo', 'lineTo'].map(name => [name, (...args) => calls.push([name, ...args])]));
    const plot = {
        ctx: context, bbox: { left: 10, top: 20, width: 200, height: 100 },
        series: [{}, { show: true }, { show: true }, { show: true, scale: 'energy' }],
        valToPos: (value, scale, canvas) => { assert.equal(canvas, true); assert.ok(['x', 'energy'].includes(scale)); return value; },
    };
    const draw = plugin(loaded).hooks.drawAxes[0];
    draw(plot);
    assert.ok(calls.some(call => call[0] === 'fill'));
    assert.deepEqual(calls.find(call => call[0] === 'rect'), ['rect', 10, 20, 200, 100]);
    assert.equal(context.fillStyle, 'rgba(248, 113, 113, 0.32)');
    for (const index of [2, 3]) {
        calls.length = 0;
        plot.series[index].show = false;
        draw(plot);
        assert.ok(!calls.some(call => call[0] === 'fill'));
        plot.series[index].show = true;
    }
});
