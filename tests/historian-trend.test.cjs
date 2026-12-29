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
const path = require('node:path');
const { consumptionSamples, consumptionUnit } = require('../web/trends/energy-comparison.js');

test('comparison consumption normalizes indexes and handles counter resets', () => {
    const samples = [[0, 1000], [3600000, 1010], [7200000, 4], [10800000, 9]];
    assert.deepEqual(consumptionSamples(samples, { is_cumulative: true }, 'consumption'), [[0, 0], [3600000, 10], [7200000, 14], [10800000, 19]]);
    assert.deepEqual(consumptionSamples(samples, {}, 'index'), samples);
    assert.throws(() => consumptionSamples([[1000, 1], [1000, 2]], {}, 'consumption'));
});

test('comparison integrates power and keeps engineering unit casing', () => {
    const power = { is_cumulative: false, unit: 'kW', consumption_unit: 'kWh', integration_factor: 1 };
    assert.deepEqual(consumptionSamples([[0, 2], [3600000, 4], [7200000, 4]], power, 'consumption'), [[0, 0], [3600000, 3], [7200000, 7]]);
    assert.equal(consumptionUnit(power, 'daily'), 'kWh');
    assert.equal(consumptionUnit({ is_cumulative: true, unit: 'MWh' }, 'daily'), 'MWh');
    assert.equal(consumptionUnit({ is_cumulative: true, unit: 'mWh' }, 'daily'), 'mWh');
});

test('power and flow curves preserve instantaneous readings and convert only integrals', () => {
    const raw = [[0, 10], [3600000, 10], [7200000, 20]];
    const flow = { is_cumulative: false, unit: 'L/min', consumption_unit: 'm³', integration_factor: 0.06 };
    assert.strictEqual(consumptionSamples(raw, flow, 'index'), raw);
    assert.equal(consumptionUnit(flow, 'index'), 'L/min');
    assert.equal(consumptionUnit(flow, 'consumption'), 'm³');
    const cumulative = consumptionSamples(raw, flow, 'consumption');
    assert.ok(Math.abs(cumulative[1][1] - 0.6) < 1e-12);
    assert.equal(cumulative[2][1], 1.5);
    assert.equal(consumptionSamples(raw, flow, 'daily')[0][1], 1.5);
    const watts = { is_cumulative: false, unit: 'W', consumption_unit: 'kWh', integration_factor: 0.001 };
    const power = [[0, 1000], [3600000, 3000]];
    assert.strictEqual(consumptionSamples(power, watts, 'index'), power);
    assert.equal(consumptionSamples(power, watts, 'consumption')[1][1], 2);
    assert.equal(consumptionUnit(watts, 'index'), 'W');
    assert.equal(consumptionUnit(watts, 'daily'), 'kWh');
});

test('comparison preserves signed readings like the existing energy calculations', () => {
    const counter = [[0, 15], [3600000, -10], [7200000, 4]];
    assert.deepEqual(consumptionSamples(counter, { is_cumulative: true }, 'consumption'), [[0, 0], [3600000, -10], [7200000, 4]]);
    assert.deepEqual(consumptionSamples(counter, { is_cumulative: true }, 'daily'), [[0, 4]]);
    const power = [[0, -2], [3600000, -4], [7200000, 2]];
    assert.deepEqual(consumptionSamples(power, { is_cumulative: false, integration_factor: 1 }, 'consumption'), [[0, 0], [3600000, -3], [7200000, -4]]);
    assert.deepEqual(consumptionSamples(power, { is_cumulative: false, integration_factor: 1 }, 'daily'), [[0, -4]]);
    assert.throws(() => consumptionSamples([[0, 1e308], [3600000, 1e308]], { is_cumulative: false }, 'consumption'), /Consommation invalide/);
});

test('comparison daily buckets preserve missing readings and midnight boundaries', () => {
    const samples = [[0, 100], [3600000, 110], [86400000, 140], [90000000, 142]];
    assert.deepEqual(consumptionSamples(samples, {}, 'daily'), [[0, 40], [86400000, 2]]);
    assert.deepEqual(consumptionSamples([[0, 100], [3600000, null], [7200000, 120]], {}, 'daily'), [[0, null]]);
});

function makeTrend(dataSource, options = {}) {
    const sandbox = {
        window: {}, AbortController, ResizeObserver: class { observe() {} disconnect() {} },
    };
    vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(path.join(__dirname, '../web/common/historian-trend.js'), 'utf8'), sandbox);
    const status = [];
    const trend = new sandbox.window.HistorianTrend({ replaceChildren() {} }, {
        dataSource, ...options, onStatus: (state, message) => status.push({ state, message }),
    });
    trend.render = () => {};
    return { trend, status };
}

test('empty KPI windows are not counted as readings', async () => {
    const { trend, status } = makeTrend(async () => [[0, null], [1000, null]]);
    trend.setSeries([{ path: 'kpi:ratio' }]);
    await trend.load();
    assert.equal(status.at(-1).state, 'empty');
    const partial = makeTrend(async () => [[0, null], [1000, 12], [2000, null]]);
    partial.trend.setSeries([{ path: 'kpi:ratio' }]);
    await partial.trend.load();
    assert.equal(partial.status.at(-1).state, 'ready');
    assert.equal(partial.status.at(-1).message, '1 relevés');
});

test('ranges and series definitions are bounded and copied', () => {
    const { trend } = makeTrend(async () => []);
    assert.throws(() => trend.setRange(20, 10));
    assert.throws(() => trend.setRange(NaN, 10));
    assert.throws(() => trend.setSeries(Array(9).fill({ path: 'sensor' })));
    const series = [{ path: 'sensor', unit: 'mWh' }];
    trend.setSeries(series);
    series[0].path = 'changed';
    assert.equal(trend.series[0].path, 'sensor');
});

test('alert chart annotation includes the metric, observed value and threshold', () => {
    const { trend } = makeTrend(async () => []);
    assert.equal(
        trend.constructor.formatAlertAnnotation({
            metric: 'index_decrease', trigger_value: 205.25, current_rate: 1, threshold: 10, unit_per_hour: 'L',
        }),
        'Baisse d’index : 205,25 L · seuil 10 L',
    );
});

test('late responses do not overwrite a newer range', async () => {
    const pending = [];
    const { trend } = makeTrend(() => new Promise((resolve) => pending.push(resolve)));
    trend.setSeries([{ path: 'sensor' }]);
    trend.setRange(0, 1000);
    const older = trend.load();
    trend.setRange(1000, 2000);
    const newer = trend.load();
    pending[1]([[1500, 42]]);
    await newer;
    pending[0]([[500, 1]]);
    await older;
    assert.equal(trend.loaded[0].samples[0][1], 42);
});

test('meter trend loads alert annotations while keeping alert failures separate from samples', async () => {
    const alerts = [];
    const { trend } = makeTrend(async () => [[500, 12]], {
        annotationSource: async () => [{
            id: 'active-alert', active: true, triggered_at_ms: 500, rule_name: 'Alerte maximum',
            metric: 'index_decrease', trigger_value: 12, threshold: 8, unit_per_hour: 'L',
        }],
        onAnnotations: loaded => alerts.push(loaded),
    });
    trend.setSeries([{ path: 'meter:1', source_kind: 'meter' }]);
    await trend.load();
    assert.equal(trend.loaded[0].samples[0][1], 12);
    assert.equal(trend.loaded[0].alerts[0].active, true);
    assert.equal(alerts[0][0].alerts[0].id, 'active-alert');
    assert.equal(trend.constructor.formatAlertAnnotation(trend.loaded[0].alerts[0]), 'Baisse d’index : 12 L · seuil 8 L');

    const failed = makeTrend(async () => [[500, 12]], {
        annotationSource: async () => { throw new Error('Registre indisponible'); },
    });
    failed.trend.setSeries([{ path: 'meter:1', source_kind: 'meter' }]);
    await failed.trend.load();
    assert.equal(failed.trend.loaded[0].samples[0][1], 12);
    assert.equal(failed.trend.loaded[0].alerts.length, 0);
    assert.equal(failed.trend.loaded[0].annotationError, 'Registre indisponible');
});

test('CSV preserves units, missing values and neutralizes formula names', async () => {
    const { trend } = makeTrend(async () => [[1000, 3], [2000, null]]);
    trend.setSeries([{ path: '=sensor', unit: 'mWh' }]);
    await trend.load();
    const csv = trend.exportCsv();
    assert.ok(csv.includes('"\'=sensor";"mWh";3'));
    assert.ok(csv.includes('1970-01-01T00:00:02.000Z'));
    assert.ok(csv.endsWith(';"mWh";'));
});

test('CSV and filename use the displayed series label rather than its ID', async () => {
    const { trend } = makeTrend(async () => [[1000, 3]]);
    trend.setSeries([{ path: 'meter-uuid', label: 'T3000TD_01 général', unit: 'kWh' }]);
    await trend.load();
    assert.ok(trend.exportCsv().includes('"T3000TD_01 général";"kWh";3'));
    assert.ok(!trend.exportCsv().includes('meter-uuid'));
    assert.equal(trend.exportFileName(), 'T3000TD_01 général.csv');
});

test('CSV filename handles several labels and forbidden filename characters', async () => {
    const { trend } = makeTrend(async () => [[1000, 3]]);
    trend.setSeries([{ path: 'a', label: 'Bâtiment/Index' }, { path: 'b', label: 'CVC' }]);
    await trend.load();
    assert.equal(trend.exportFileName(), 'Bâtiment_Index - CVC.csv');
    trend.loaded = [{ path: 'CON', samples: [] }];
    assert.equal(trend.exportFileName(), '_CON.csv');
});

test('failed reads clear stale data and expose errors', async () => {
    const { trend, status } = makeTrend(async () => { throw new Error('Historian indisponible'); });
    trend.setSeries([{ path: 'sensor' }]);
    trend.loaded = [{ path: 'old', samples: [[0, 1]] }];
    await trend.load();
    assert.equal(trend.loaded.length, 0);
    assert.equal(status.at(-1).state, 'error');
});

function pickerType() {
    const sandbox = { window: {} };
    vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(path.join(__dirname, '../web/common/tag-picker.js'), 'utf8'), sandbox);
    return sandbox.window.TagPicker;
}

test('tag tree keeps homonymous tags distinct and ignores duplicate IDs', () => {
    const tree = pickerType().buildTree([
        { id: 'a', label: 'Index', group: ['Site A', 'Niveau 0'] },
        { id: 'b', label: 'Index', group: ['Site B', 'Niveau 0'] },
        { id: 'a', label: 'Duplicate', group: ['Site A'] },
    ]);
    assert.equal(tree.children.get('Site A').children.get('Niveau 0').tags[0].id, 'a');
    assert.equal(tree.children.get('Site B').children.get('Niveau 0').tags[0].id, 'b');
    assert.equal(tree.children.get('Site A').tags.length, 0);
});

function pickerStub(loadTags) {
    const picker = Object.create(pickerType().prototype);
    Object.assign(picker, {
        options: { selectedIds: () => [], loadTags }, requestId: 0, pending: new Map(),
        dialog: { open: false, showModal() { this.open = true; } },
        search: {}, tree: { replaceChildren() {} }, confirm: {}, status: {}, render() {},
    });
    return picker;
}

test('picker reloads on reopening and ignores previous catalogue responses', async () => {
    const pending = [];
    const picker = pickerStub(() => new Promise((resolve) => pending.push(resolve)));
    const first = picker.open();
    picker.dialog.open = false;
    const second = picker.open();
    pending[1]([{ id: 'authorized' }]);
    await second;
    pending[0]([{ id: 'obsolete' }]);
    await first;
    assert.equal(picker.tags[0].id, 'authorized');
});

test('picker clears previous catalogue when authorization fails', async () => {
    const picker = pickerStub(async () => { throw new Error('Accès refusé'); });
    picker.tags = [{ id: 'previous' }];
    await picker.open();
    assert.equal(picker.tags.length, 0);
    assert.equal(picker.confirm.disabled, true);
    assert.equal(picker.status.textContent, 'Accès refusé');
});

test('browser comparison overlays eight meters in the embedded drawer', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const profile = { from: '2026-01-01T00:00:00Z', to: '2026-01-03T00:00:00Z' };
    const selected = Array.from({ length: 8 }, (_, index) => ({ id: `test-meter-${index}`, name: `Compteur ${index}`, unit: 'kWh' }));
    const tags = selected.map(meter => ({ id: meter.id, label: meter.name, unit: meter.unit, group: ['Site de test'], is_cumulative: true }));
    const samples = new Map(selected.map((meter, index) => [meter.id, [
        [Date.parse(profile.from), 100 + index],
        [Date.parse(profile.from) + 86400000, 200 + index],
        [Date.parse(profile.to), 400 + index],
    ]]));
    const browser = await chromium.launch();
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 }, timezoneId: 'UTC' });
        const page = await context.newPage();
        const errors = [];
        const forbidden = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const url = new URL(route.request().url());
            let data = {};
            if (url.pathname.startsWith('/api/historian/')) forbidden.push(url.pathname);
            if (url.pathname === '/api/auth/me') data = { username: 'Occupant', builtin_rights: ['energy.view_public'] };
            if (url.pathname === '/api/energy/trend-tags') data = tags;
            if (url.pathname === '/api/kpi/trend-tags') data = [];
            if (url.pathname === '/api/trends/configurations') data = [];
            const match = url.pathname.match(/^\/api\/energy\/meters\/([^/]+)\/(trend|samples)$/);
            if (match) data = match[2] === 'trend' ? tags.find(tag => tag.id === match[1]) : { samples: samples.get(match[1]) };
            if (url.pathname === '/api/energy/alerts/public') {
                const active = url.searchParams.get('active') === 'true';
                const meterId = url.searchParams.get('meter_id');
                const meter = selected.find(item => item.id === meterId);
                const timestamp = Date.parse(profile.from) + 3600000;
                const event = {
                    id: `${active ? 'active' : 'past'}-${meterId}`, meter_id: meterId, meter_name: meter.name,
                    rule_name: active ? 'Alerte en cours' : 'Alerte passée', active,
                    triggered_at_ms: timestamp, resolved_at_ms: active ? null : timestamp + 1000,
                };
                data = { events: [event], total: 1, active_count: active ? 1 : 0, health: { available: true } };
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        const query = new URLSearchParams({ meter: selected[0].id, from: Date.parse(profile.from), to: Date.parse(profile.to), embedded: '1', public: '1' });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/trends/?${query}`);
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'ready');
        assert.equal(await page.locator('#compareMetersBtn').isVisible(), true);
        await page.locator('#compareMetersBtn').click();
        await page.locator('.tag-picker-search input').fill('Compteur');
        for (const meter of selected.slice(1)) await page.locator(`.tag-picker-choice input[value="meter:${meter.id}"]`).check();
        assert.equal(await page.locator('.tag-picker-choice input:not(:checked):not(:disabled)').count(), 0);
        await page.locator('.tag-picker [data-confirm]').click();
        await page.waitForFunction(() => document.querySelectorAll('.series-row').length === 8 && document.getElementById('trendStatus').dataset.state === 'ready');
        await page.waitForFunction(() => document.getElementById('trendAlertLegend').hidden === false
            && document.getElementById('trendActiveAlertCount').textContent === '8'
            && document.getElementById('trendPastAlertCount').textContent === '8');
        assert.equal(await page.locator('#trendPlot canvas').evaluate(canvas => canvas.width > 0 && canvas.height > 0), true);
        assert.equal(await page.locator('.u-legend').innerText().then(text => selected.every(meter => text.includes(meter.name))), true);
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-energy-comparison-desktop.png'), fullPage: true });
        await page.locator('#displayMode').selectOption('daily');
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'ready');
        const downloadPromise = page.waitForEvent('download');
        await page.locator('#exportBtn').click();
        const download = await downloadPromise;
        const stream = await download.createReadStream();
        const chunks = [];
        for await (const chunk of stream) chunks.push(chunk);
        const csv = Buffer.concat(chunks).toString('utf8');
        assert.ok(selected.every(meter => csv.includes(meter.name)));
        assert.ok(csv.includes('"kWh"'));
        await page.setViewportSize({ width: 390, height: 844 });
        await page.waitForFunction(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
        await page.screenshot({ path: path.join(directory, 'instant-service-energy-comparison-mobile.png'), fullPage: true });
        await page.locator('.series-row button').first().click();
        await page.waitForFunction(() => document.querySelectorAll('.series-row').length === 7 && document.getElementById('trendStatus').dataset.state === 'ready');
        assert.deepEqual(errors, []);
        assert.deepEqual(forbidden, []);
    } finally { await browser.close(); }
});

test('KPI and meter sources keep distinct identities and engineering unit casing', () => {
    const sources = require('../web/trends/kpi-sources.js');
    const meter = sources.tag('meter', { id: 'shared', unit: 'mWh', group: ['Bâtiment'] });
    const kpi = sources.tag('kpi', { id: 'shared', unit: 'MWh', calculation_period: 'monthly', timezone: 'Europe/Paris' });
    assert.notEqual(meter.id, kpi.id);
    assert.equal(sources.series(meter, '#ffffff').source_unit, 'mWh');
    assert.equal(sources.series(kpi, '#ffffff').unit, 'MWh');
});

test('meter trend alerts include active incidents spanning the range and past alerts in range', async () => {
    const requests = [];
    const module = require('../web/trends/kpi-sources.js');
    const sources = module.create({
        fetch: async url => {
            const parsed = new URL(url, 'https://example.test');
            requests.push(parsed);
            const active = parsed.searchParams.get('active') === 'true';
            const event = active
                ? { id: 'active', meter_id: 'meter-1', active: true, triggered_at_ms: 50 }
                : { id: 'past', meter_id: 'meter-1', active: false, triggered_at_ms: 150 };
            return { ok: true, json: async () => ({ events: [event], total: 1 }) };
        },
    });
    const events = await sources.loadAlerts(
        module.tag('meter', { id: 'meter-1' }),
        { from: 100, to: 200 },
    );
    assert.deepEqual(events.map(event => event.id), ['active', 'past']);
    assert.equal(requests.length, 2);
    assert.ok(requests.some(url => url.searchParams.get('active') === 'true'
        && !url.searchParams.has('from_ms') && url.searchParams.get('to_ms') === '200'));
    assert.ok(requests.some(url => url.searchParams.get('active') === 'false'
        && url.searchParams.get('from_ms') === '100' && url.searchParams.get('to_ms') === '200'));
});

test('missing KPI catalogue is reported instead of silently hiding KPI choices', async () => {
    const sources = require('../web/trends/kpi-sources.js').create({
        fetch: async url => url === '/api/kpi/trend-tags'
            ? { status: 404, ok: false }
            : { ok: true, json: async () => [] },
    });
    await assert.rejects(sources.catalogue(true), /Catalogue KPI indisponible/);
});

test('browser KPI selection preserves an open meter curve and aligns its periods', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 } });
        const page = await context.newPage();
        const errors = [];
        const reads = [];
        const writes = [];
        let failed = false;
        page.on('pageerror', error => errors.push(error.message));
        const meter = { id: 'shared', name: 'Compteur principal', label: 'Compteur principal', unit: 'kWh', is_cumulative: true, group: ['Bâtiment'] };
        const kpi = { id: 'shared', name: 'Ratio énergie', label: 'Ratio énergie', unit: 'kWh/pièce', calculation_period: 'monthly', timezone: 'Europe/Paris', group: ['Production'] };
        await page.route('**/api/**', async route => {
            const request = route.request();
            if (request.method() !== 'GET') writes.push(request.url());
            const url = new URL(request.url());
            let data = {};
            let status = 200;
            if (url.pathname === '/api/auth/me') data = { username: 'Occupant', builtin_rights: ['energy.view_public'] };
            if (url.pathname === '/api/energy/trend-tags') data = [meter];
            if (url.pathname === '/api/kpi/trend-tags') data = [kpi];
            if (url.pathname === '/api/trends/configurations') data = [];
            if (url.pathname === '/api/energy/locations') data = [];
            if (url.pathname === '/api/energy/dashboards/public') data = [];
            if (url.pathname === '/api/energy/alerts/public') data = { events: [], total: 0, active_count: 0, health: { available: true, evaluation_enabled: true, unavailable_rule_count: 0 } };
            if (url.pathname === '/api/kpi/public') data = { categories: [], indicators: [{ id: kpi.id, name: kpi.name, unit: kpi.unit, value: 3 }], partial: false };
            if (url.pathname === '/api/historian/paths') data = ['context.value'];
            if (url.pathname === '/api/energy/meters/shared/trend') data = meter;
            if (url.pathname.endsWith('/samples') || url.pathname.endsWith('/period-samples') || url.pathname === '/api/kpi/shared/trend') {
                const from = Number(url.searchParams.get('from'));
                const to = Number(url.searchParams.get('to'));
                reads.push({ path: url.pathname, from, to, period: url.searchParams.get('calculation_period'), timezone: url.searchParams.get('timezone') });
                data = { samples: [[from, 10], [Math.floor((from + to) / 2), 20], [to - 1, 15]], provisional: [from] };
                if (failed && url.pathname === '/api/kpi/shared/trend') status = 503;
            }
            await route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(data) });
        });
        const base = process.env.KPI_BASE_URL || 'https://127.0.0.1:3030';
        const from = Date.parse('2026-01-01T00:00:00Z');
        const to = Date.parse('2026-04-01T00:00:00Z');
        await page.goto(`${base}/trends/?meter=shared&from=${from}&to=${to}&public=1`);
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'ready');
        await page.locator('#compareMetersBtn').click();
        assert.equal(await page.locator('.tag-picker').getAttribute('aria-label'), 'Compteurs et KPI');
        await page.locator('.tag-picker-choice input[value="kpi:shared"]').waitFor({ state: 'visible' });
        await page.locator('.tag-picker-search input').fill('Ratio');
        await page.locator('.tag-picker-choice input[value="kpi:shared"]').check();
        await page.locator('.tag-picker [data-confirm]').click();
        await page.waitForFunction(() => document.querySelectorAll('.series-row').length === 2 && document.getElementById('trendStatus').dataset.state === 'ready');
        assert.ok((await page.locator('#seriesList').innerText()).includes('Compteur principal'));
        assert.ok((await page.locator('#seriesList').innerText()).includes('Mensuel · Europe/Paris'));
        assert.equal(await page.locator('#displayMode').inputValue(), 'period');
        assert.equal(await page.locator('#displayMode').isDisabled(), true);
        assert.equal(await page.locator('#trendProvisionalStatus').innerText(), 'Certaines périodes sont partielles.');
        assert.ok(reads.some(read => read.path.endsWith('/period-samples') && read.period === 'monthly' && read.timezone === 'Europe/Paris' && read.from === from && read.to === to));
        assert.ok(reads.some(read => read.path === '/api/kpi/shared/trend' && read.from === from && read.to === to));
        assert.equal(await page.locator('#trendPlot canvas').evaluate(canvas => canvas.width > 0 && canvas.height > 0), true);
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-kpi-comparison-desktop.png'), fullPage: true });
        await page.setViewportSize({ width: 390, height: 844 });
        await page.waitForFunction(() => document.documentElement.scrollWidth <= window.innerWidth);
        await page.screenshot({ path: path.join(directory, 'instant-service-kpi-comparison-mobile.png'), fullPage: true });
        await page.locator('.series-row button').last().click();
        await page.waitForFunction(() => document.querySelectorAll('.series-row').length === 1 && document.getElementById('trendStatus').dataset.state === 'ready');
        assert.equal(await page.locator('#displayMode').isDisabled(), false);
        failed = true;
        await page.locator('#compareMetersBtn').click();
        await page.locator('.tag-picker-search input').fill('Ratio');
        await page.locator('.tag-picker-choice input[value="kpi:shared"]').check();
        await page.locator('.tag-picker [data-confirm]').click();
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'error');
        failed = false;
        await page.goto(`${base}/trends/?kpi=shared&from=${from}&to=${to}&public=1`);
        await page.waitForFunction(() => document.querySelectorAll('.series-row').length === 1 && document.getElementById('trendStatus').dataset.state === 'ready');
        assert.ok((await page.locator('#seriesList').innerText()).includes('Ratio énergie'));
        await page.goto(`${base}/trends/`);
        await page.locator('#browseTagsBtn').click();
        await page.locator('.tag-picker-search input').fill('Ratio');
        await page.locator('.tag-picker-choice input[value="kpi:shared"]').check();
        await page.locator('.tag-picker [data-confirm]').click();
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'ready');
        await page.setViewportSize({ width: 1440, height: 1000 });
        await page.goto(`${base}/energy/public.html`);
        await require('./fixtures/energy/public-kpi.cjs')(page);
        const parentUrl = page.url();
        await page.locator('#publicKpiResults a[data-trend-link]').first().click();
        await page.locator('#energy-trend-drawer').waitFor({ state: 'visible' });
        assert.equal(page.url(), parentUrl);
        const frameUrl = new URL(await page.locator('.trend-drawer-frame').getAttribute('src'));
        assert.equal(frameUrl.searchParams.get('embedded'), '1');
        assert.equal(frameUrl.searchParams.get('kpi'), kpi.id);
        const frame = page.frameLocator('.trend-drawer-frame');
        await frame.locator('#trendStatus[data-state="ready"]').waitFor();
        await frame.locator('#compareMetersBtn').click();
        await frame.locator('.tag-picker-choice input[value="kpi:shared"]').waitFor({ state: 'visible' });
        assert.equal(await frame.locator('.tag-picker-choice input[value="kpi:shared"]').isDisabled(), true);
        await frame.locator('.tag-picker-search input').fill('Compteur');
        await frame.locator('.tag-picker-choice input[value="meter:shared"]').check();
        await frame.locator('.tag-picker [data-confirm]').click();
        await frame.locator('#trendStatus[data-state="ready"]').waitFor();
        assert.equal(await frame.locator('.series-row').count(), 2);
        const handle = page.getByRole('separator', { name: 'Redimensionner le volet', exact: true });
        const before = Number(await handle.getAttribute('aria-valuenow'));
        await handle.focus();
        await handle.press('ArrowUp');
        assert.equal(Number(await handle.getAttribute('aria-valuenow')), Math.min(90, before + 4));
        await page.screenshot({ path: path.join(directory, 'instant-service-kpi-drawer-desktop.png'), fullPage: true });
        await page.setViewportSize({ width: 390, height: 844 });
        assert.ok(await page.locator('#energy-trend-drawer').evaluate(node => node.getBoundingClientRect().right <= window.innerWidth));
        assert.equal(await frame.locator('.u-legend').isVisible(), false);
        assert.equal(await frame.locator('#trendCursorReadout').isVisible(), true);
        await page.screenshot({ path: path.join(directory, 'instant-service-kpi-drawer-mobile.png'), fullPage: true });
        await page.locator('.trend-drawer-close').click();
        assert.equal(await page.locator('#energy-trend-drawer').isVisible(), false);
        assert.equal(page.url(), parentUrl);
        assert.deepEqual(errors, []);
        assert.deepEqual(writes, []);
    } finally { await browser.close(); }
});
