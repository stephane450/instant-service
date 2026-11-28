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
const path = require('node:path');
const vm = require('node:vm');
const configurations = require('../web/trends/configurations.js');
const sources = require('../web/trends/kpi-sources.js');

function state() {
    return {
        energy: false, display_mode: 'index',
        range: { from: 1000, to: 5000 },
        period: { kind: 'relative', duration_ms: 4000 },
        series: [{ path: 'building.temperature', color: '#65b5ff', unit: 'C', samples: [[1, 2]] }],
    };
}

test('relative periods reopen at the current time; fixed dates remain identical', () => {
    assert.deepEqual(configurations.periodRange({ kind: 'relative', duration_ms: 4000 }, 10000), { from: 6000, to: 10000 });
    assert.deepEqual(configurations.periodRange({ kind: 'fixed', from: 1000, to: 5000 }, 10000), { from: 1000, to: 5000 });
    for (const period of [
        { kind: 'relative', duration_ms: 0 }, { kind: 'relative', duration_ms: -1 },
        { kind: 'fixed', from: 3, to: 2 }, { kind: 'fixed', from: NaN, to: 4 },
    ]) assert.throws(() => configurations.periodRange(period, 10000));
});

test('capture preserves preferences, never readings or cached source metadata', () => {
    const snapshot = state();
    const saved = configurations.capture(snapshot, ' Chauffage ');
    assert.equal(saved.title, 'Chauffage');
    assert.deepEqual(saved.series[0], {
        path: 'building.temperature', source_kind: 'context', source_id: null, unit: 'C', color: '#65b5ff',
    });
    assert.deepEqual(configurations.capture(snapshot, 'Incident', 'fixed').period, { kind: 'fixed', from: 1000, to: 5000 });
    snapshot.period = { kind: 'fixed', from: 1000, to: 5000 };
    assert.deepEqual(configurations.capture(snapshot, 'Suivi', 'relative').period, { kind: 'relative', duration_ms: 4000 });
    snapshot.series[0].color = '#ffffff';
    assert.equal(saved.series[0].color, '#65b5ff');
});

test('dirty comparison ignores saved ID but detects colors, modes, order and time changes', () => {
    const snapshot = state();
    const original = configurations.capture(snapshot, 'Suivi');
    assert.equal(configurations.signature(original), configurations.signature({ id: 'uuid', ...original }));
    snapshot.range = { from: 10000, to: 14000 };
    assert.equal(configurations.signature(original), configurations.signature(configurations.capture(snapshot, 'Suivi')));
    snapshot.series[0].color = '#ffffff';
    assert.notEqual(configurations.signature(original), configurations.signature(configurations.capture(snapshot, 'Suivi')));
    snapshot.series[0].color = '#65b5ff';
    snapshot.period = { kind: 'fixed', ...snapshot.range };
    assert.notEqual(configurations.signature(original), configurations.signature(configurations.capture(snapshot, 'Suivi')));
});

test('restoration resolves current authorized metadata and refuses a missing series without dropping it', () => {
    const saved = configurations.capture(state(), 'Suivi');
    const restored = configurations.restoreSeries(saved, [{
        id: 'building.temperature', source_kind: 'context', unit: '', label: 'Current label',
    }], sources.series);
    assert.equal(restored[0].label, 'Current label');
    assert.equal(restored[0].unit, 'C');
    assert.equal(restored[0].color, '#65b5ff');
    assert.throws(() => configurations.restoreSeries(saved, [], sources.series), /introuvable ou inaccessible/);
    const energy = { ...state(), energy: true, series: [{
        path: 'meter:abc', source_kind: 'meter', source_id: 'abc', unit: 'old', color: '#65b5ff',
    }] };
    const meter = configurations.capture(energy, 'Energy');
    assert.equal(meter.series[0].unit, '');
    const [current] = configurations.restoreSeries(meter, [{
        id: 'meter:abc', source_kind: 'meter', source_id: 'abc', unit: 'kWh', unit_per_count: 10,
    }], sources.series);
    assert.equal(current.source_unit, 'kWh');
    assert.equal(current.unit_per_count, 10);
});

test('transport uses authenticated JSON requests and exposes failed writes', async () => {
    const calls = [];
    const fetcher = async (url, options) => {
        calls.push({ url, ...options });
        return { ok: true, status: 201, json: async () => ({ id: 'saved' }) };
    };
    assert.deepEqual(await configurations.request('/api/test', 'POST', { title: 'A' }, fetcher), { id: 'saved' });
    assert.equal(calls[0].credentials, 'include');
    assert.equal(calls[0].headers['Content-Type'], 'application/json');
    assert.equal(calls[0].body, '{"title":"A"}');
    await assert.rejects(configurations.request('/api/test', 'PUT', {}, async () => ({
        ok: false, status: 503, text: async () => 'Stockage indisponible',
    })), /Stockage indisponible/);
    assert.equal(await configurations.request('/api/test', 'DELETE', null, async () => ({ ok: true, status: 204 })), null);
});

function uiHarness(initial = []) {
    const elements = new Map();
    class Element {
        constructor() { this.value = ''; this.dataset = {}; this.listeners = {}; this.disabled = false; }
        addEventListener(name, handler) { this.listeners[name] = handler; }
        replaceChildren(...children) { this.children = children; }
        querySelectorAll() { return []; }
        showModal() { this.open = true; }
        close() { this.open = false; }
        focus() {}
        select() {}
        async emit(name) { await this.listeners[name]({ preventDefault() {} }); }
    }
    const element = id => {
        if (!elements.has(id)) elements.set(id, new Element());
        return elements.get(id);
    };
    let current = state();
    let records = structuredClone(initial);
    let fail = false;
    let confirm = true;
    const window = {
        location: { href: 'https://localhost/trends/', search: '' },
        history: { replaceState(_state, _unused, url) { window.location.href = url; } },
        confirm: () => confirm,
        addEventListener(name, handler) { this[name] = handler; },
        EnergyTrendSources: sources,
        fetch: async (url, options) => {
            if (fail) return { ok: false, status: 503, text: async () => 'Ecriture impossible' };
            if (options.method === 'GET') return { ok: true, status: 200, json: async () => records };
            if (options.method === 'DELETE') {
                records = [];
                return { ok: true, status: 204 };
            }
            const saved = { id: 'saved', ...JSON.parse(options.body) };
            records = [saved];
            return { ok: true, status: 200, json: async () => saved };
        },
    };
    const sandbox = {
        window, URL, URLSearchParams, document: {
            getElementById: element, createElement: () => new Element(),
            addEventListener(name, handler) { this[name] = handler; },
        },
    };
    vm.createContext(sandbox);
    vm.runInContext(fs.readFileSync(path.join(__dirname, '../web/trends/configurations.js'), 'utf8'), sandbox);
    const controller = window.TrendConfigurations.create({
        snapshot: () => current,
        catalogue: async () => [{ id: 'building.temperature', source_kind: 'context', unit: 'C' }],
        reset: () => {
            current = { ...state(), series: [], period: { kind: 'relative', duration_ms: 3600000 } };
        },
        setPeriod: period => { current.period = period; },
        apply: (saved, series, range) => {
            current = { energy: saved.energy, display_mode: saved.display_mode, period: saved.period, series, range };
        },
    });
    return { controller, element, sandbox, current: () => current, fail: () => { fail = true; },
        cancel: () => { confirm = false; } };
}

test('UI creates, updates, renames, duplicates and deletes a configuration', async () => {
    const ui = uiHarness();
    await ui.controller.init(Promise.resolve());
    await ui.element('configurationSave').emit('click');
    ui.element('configurationTitle').value = 'Chauffage';
    ui.element('configurationPeriod').value = 'relative';
    await ui.element('configurationForm').emit('submit');
    assert.equal(ui.element('configurationHeading').textContent, 'Chauffage');
    assert.equal(ui.element('configurationDirty').hidden, true);
    ui.current().series[0].color = '#ffffff';
    ui.sandbox.document['trend-configuration-change']();
    assert.equal(ui.element('configurationDirty').hidden, false);
    await ui.element('configurationRename').emit('click');
    ui.element('configurationTitle').value = 'Nouveau titre';
    await ui.element('configurationForm').emit('submit');
    assert.equal(ui.element('configurationHeading').textContent, 'Nouveau titre');
    assert.equal(ui.element('configurationDirty').hidden, false);
    await ui.element('configurationUpdate').emit('click');
    await ui.element('configurationForm').emit('submit');
    assert.equal(ui.element('configurationDirty').hidden, true);
    await ui.element('configurationSave').emit('click');
    ui.element('configurationTitle').value = 'Copie';
    await ui.element('configurationForm').emit('submit');
    assert.equal(ui.element('configurationHeading').textContent, 'Copie');
    await ui.element('configurationDelete').emit('click');
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(ui.element('configurationHeading').textContent, 'Configuration non enregistrée');
    assert.equal(ui.element('configurationUpdate').disabled, true);
});

test('UI keeps failed writes visible in the dialog and does not claim a successful save', async () => {
    const ui = uiHarness();
    await ui.controller.init(Promise.resolve());
    await ui.element('configurationSave').emit('click');
    ui.element('configurationTitle').value = 'Incident';
    ui.fail();
    await ui.element('configurationForm').emit('submit');
    assert.equal(ui.element('configurationDialog').open, true);
    assert.equal(ui.element('configurationError').textContent, 'Ecriture impossible');
    assert.equal(ui.element('configurationHeading').textContent, 'Configuration non enregistrée');
    assert.equal(ui.element('configurationSubmit').disabled, false);
});

test('UI restores a saved configuration and can cancel replacement of dirty work', async () => {
    const saved = { id: 'saved', ...configurations.capture(state(), 'Rappel') };
    const ui = uiHarness([saved]);
    await ui.controller.init(Promise.resolve());
    ui.element('configurationSelect').value = 'saved';
    await ui.element('configurationSelect').emit('change');
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(ui.element('configurationHeading').textContent, 'Rappel');
    assert.equal(ui.element('configurationDirty').hidden, true);
    ui.current().series[0].color = '#ffffff';
    ui.cancel();
    await ui.element('configurationSelect').emit('change');
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(ui.current().series[0].color, '#ffffff');
    assert.equal(ui.element('configurationDirty').hidden, false);
});

test('new configuration clears active selection and dirty state without deleting the saved configuration', async () => {
    const saved = { id: 'saved', ...configurations.capture(state(), 'Rappel') };
    const ui = uiHarness([saved]);
    await ui.controller.init(Promise.resolve());
    ui.element('configurationSelect').value = 'saved';
    await ui.element('configurationSelect').emit('change');
    await new Promise(resolve => setImmediate(resolve));
    ui.current().series[0].color = '#ffffff';
    ui.sandbox.document['trend-configuration-change']();
    assert.equal(ui.element('configurationDirty').hidden, false);
    await ui.element('configurationNew').emit('click');
    assert.equal(ui.current().series.length, 0);
    assert.equal(ui.current().period.duration_ms, 3600000);
    assert.equal(ui.element('configurationHeading').textContent, 'Configuration non enregistrée');
    assert.equal(ui.element('configurationDirty').hidden, true);
    assert.equal(ui.element('configurationSelect').value, '');
    assert.equal(ui.element('configurationUpdate').disabled, true);
    assert.equal(ui.element('configurationRename').disabled, true);
    assert.equal(ui.element('configurationDelete').disabled, true);
    assert.equal(ui.element('configurationSave').disabled, true);
    assert.equal(new URL(ui.sandbox.window.location.href).searchParams.has('configuration'), false);
    let warned = false;
    ui.sandbox.window.beforeunload({ preventDefault() { warned = true; } });
    assert.equal(warned, false);
    ui.element('configurationSelect').value = 'saved';
    await ui.element('configurationSelect').emit('change');
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(ui.current().series.length, 1);
    assert.equal(ui.current().series[0].color, '#65b5ff');
    assert.equal(ui.element('configurationHeading').textContent, 'Rappel');
});

test('cancelling a new configuration preserves unsaved work and its active configuration', async () => {
    const ui = uiHarness([{ id: 'saved', ...configurations.capture(state(), 'Rappel') }]);
    await ui.controller.init(Promise.resolve());
    ui.element('configurationSelect').value = 'saved';
    await ui.element('configurationSelect').emit('change');
    await new Promise(resolve => setImmediate(resolve));
    ui.current().series[0].color = '#ffffff';
    ui.cancel();
    await ui.element('configurationNew').emit('click');
    assert.equal(ui.current().series[0].color, '#ffffff');
    assert.equal(ui.element('configurationHeading').textContent, 'Rappel');
    assert.equal(ui.element('configurationSelect').value, 'saved');
    assert.equal(new URL(ui.sandbox.window.location.href).searchParams.get('configuration'), 'saved');
});

test('browser saves and recalls configurations in the embedded graph on desktop and mobile', {
    skip: !process.env.TREND_PLAYWRIGHT,
}, async () => {
    const { chromium } = require(process.env.TREND_PLAYWRIGHT);
    const browser = await chromium.launch(process.env.TREND_BROWSER_CHANNEL
        ? { channel: process.env.TREND_BROWSER_CHANNEL } : {});
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 } });
        const page = await context.newPage();
        const errors = [];
        const saved = [];
        let failWrite = false;
        page.on('pageerror', error => errors.push(error.message));
        page.on('dialog', dialog => dialog.accept());
        await page.route('**/api/**', async route => {
            const url = new URL(route.request().url());
            const method = route.request().method();
            let data = {};
            if (url.pathname === '/api/auth/me') data = { username: 'Test', builtin_rights: ['energy.view_public'] };
            if (url.pathname === '/api/energy/trend-tags') data = [
                { id: 'demo', label: 'Compteur de test', unit: 'kWh', is_cumulative: true, group: ['Test'] },
            ];
            if (url.pathname === '/api/kpi/trend-tags') data = [];
            if (url.pathname === '/api/energy/meters/demo/trend') {
                data = { id: 'demo', label: 'Compteur de test', unit: 'kWh', is_cumulative: true };
            }
            if (url.pathname.endsWith('/samples')) {
                const from = Number(url.searchParams.get('from'));
                const to = Number(url.searchParams.get('to'));
                data = { samples: [[from, 100], [Math.round((from + to) / 2), 110], [to, 120]] };
            }
            if (url.pathname === '/api/energy/alerts/public') data = { events: [], total: 0 };
            if (url.pathname.startsWith('/api/trends/configurations')) {
                if (method === 'GET') data = saved;
                else if (failWrite) {
                    await route.fulfill({ status: 503, body: 'Stockage indisponible' });
                    return;
                } else if (method === 'DELETE') {
                    saved.splice(saved.findIndex(item => item.id === url.pathname.split('/').pop()), 1);
                    await route.fulfill({ status: 204 });
                    return;
                } else {
                    const body = route.request().postDataJSON();
                    const id = method === 'POST' ? `saved-${saved.length + 1}` : url.pathname.split('/').pop();
                    data = { id, ...body };
                    const index = saved.findIndex(item => item.id === id);
                    if (index < 0) saved.push(data);
                    else saved[index] = data;
                }
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.TREND_BASE_URL || 'https://127.0.0.1:3030'}/trends/?meter=demo&embedded=1`);
        await page.waitForFunction(() => !document.getElementById('configurationSave').disabled);
        await page.locator('[data-duration="86400000"]').click();
        await page.locator('#configurationSave').click();
        await page.locator('#configurationTitle').fill('Suivi chauffage');
        await page.locator('#configurationSubmit').click();
        await page.waitForFunction(() => !document.getElementById('configurationDialog').open);
        assert.equal(saved[0].period.kind, 'relative');
        assert.equal(saved[0].period.duration_ms, 86400000);
        assert.equal(saved[0].series[0].path, 'meter:demo');
        assert.equal(saved[0].series[0].samples, undefined);
        assert.equal(await page.locator('#configurationDirty').isVisible(), false);

        await page.locator('.series-color').evaluate(input => {
            input.value = '#ffffff';
            input.dispatchEvent(new Event('input', { bubbles: true }));
        });
        assert.equal(await page.locator('#configurationDirty').isVisible(), true);
        await page.locator('#configurationUpdate').click();
        await page.locator('#configurationSubmit').click();
        await page.waitForFunction(() => !document.getElementById('configurationDialog').open);
        assert.equal(saved[0].series[0].color, '#ffffff');
        await page.locator('#configurationRename').click();
        await page.locator('#configurationTitle').fill('Suivi renommé');
        await page.locator('#configurationSubmit').click();
        await page.waitForFunction(() => !document.getElementById('configurationDialog').open);
        assert.equal(saved[0].title, 'Suivi renommé');

        await page.locator('#configurationSave').click();
        await page.locator('#configurationTitle').fill('Incident');
        await page.locator('#configurationPeriod').selectOption('fixed');
        await page.locator('#configurationSubmit').click();
        await page.waitForFunction(() => !document.getElementById('configurationDialog').open);
        assert.equal(saved.length, 2);
        assert.equal(saved[1].period.kind, 'fixed');
        const dates = saved[1].period;
        await page.reload();
        await page.waitForFunction(() => document.getElementById('configurationHeading').textContent === 'Incident');
        assert.equal(await page.locator('#configurationDirty').isVisible(), false);
        assert.equal(await page.locator('.series-color').inputValue(), '#ffffff');
        assert.deepEqual(saved[1].period, dates);
        await page.waitForFunction(() => document.getElementById('trendStatus').dataset.state === 'ready');
        assert.equal(await page.locator('#trendPlot canvas').evaluate(canvas => canvas.width > 0 && canvas.height > 0), true);
        await page.setViewportSize({ width: 390, height: 844 });
        await page.waitForFunction(() => document.documentElement.scrollWidth <= document.documentElement.clientWidth);
        assert.equal(await page.locator('#configurationHeading').isVisible(), true);
        assert.equal(await page.locator('#configurationSave').isVisible(), true);

        failWrite = true;
        await page.locator('#configurationSave').click();
        await page.locator('#configurationTitle').fill('Echec');
        await page.locator('#configurationSubmit').click();
        await page.locator('#configurationError').filter({ hasText: 'Stockage indisponible' }).waitFor();
        assert.equal(await page.locator('#configurationDialog').isVisible(), true);
        assert.equal(await page.locator('#configurationHeading').innerText(), 'Incident');
        await page.locator('#configurationCancel').click();
        failWrite = false;
        await page.locator('#configurationDelete').click();
        await page.waitForFunction(() => document.getElementById('configurationHeading').textContent === 'Configuration non enregistrée');
        assert.equal(saved.length, 1);
        assert.deepEqual(errors, []);
    } finally {
        await browser.close();
    }
});
