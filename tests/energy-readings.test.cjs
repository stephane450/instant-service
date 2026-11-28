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

// DOM minimal pour exercer les interactions du contrôleur et compter les lignes rendues.
async function setup(count, apiOverrides = {}) {
    function element(fragment = false) {
        return {
            children: [], handlers: {}, value: '', textContent: '', hidden: false, disabled: false, fragment,
            addEventListener(event, handler) { this.handlers[event] = handler; },
            append(...items) { for (const item of items) this.children.push(...(item.fragment ? item.children : [item])); },
            replaceChildren() { this.children = []; },
            removeAttribute(name) { delete this[name]; },
        };
    }
    const elements = new Map();
    const get = id => { if (!elements.has(id)) elements.set(id, element()); return elements.get(id); };
    let requests = 0;
    let management;
    const readings = Array.from({ length: count }, (_, index) => ({
        timestamp_us: 1800000000000000 - index * 1000000, value: { Float: index }, quality: 'Good',
    }));
    const tab = element();
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/readings.js'), 'utf8'), {
        document: { getElementById: get, createElement: () => element(), createDocumentFragment: () => element(true), querySelector: () => tab },
        window: {
            EnergyReadingsManage: { create: (_api, context) => { management = context; return { invalidate() {}, setBusy() {}, setPermissions() {} }; } },
            EnergyReadingsPicker: { create: () => ({ setMeters: (items, current) => items.find(item => item.id === current) || null }) },
            EnergyReadingsEditor: { create: () => ({ open() {} }) },
            EnergyReadingsApi: {
                permissions: async () => ({ can_import: true, can_edit: true }),
                meters: async () => [{ id: 'meter', name: 'Compteur', kind: { Power: { context_path: 'meter.value' } } }],
                exportUrl: (id, period) => `/export/${id}?from=${period.from}&to=${period.to}`, list: async () => { requests++; return { readings, truncated: false }; }, ...apiOverrides } },
        Date,
    });
    get('readingsMeter').value = 'meter';
    await tab.handlers.click();
    get('readingsLimit').value = '100000';
    return { get, requests: () => requests, management };
}

test('Actualiser après mutation conserve le tableau pendant la lecture et ajuste la page après suppression', async () => {
    let resolve;
    let first = true;
    const readings = Array.from({ length: 251 }, (_, i) => ({ timestamp_us: 1800000000000000 + i, value: { Float: i }, quality: 'Good' }));
    const s = await setup(0, { list: async () => {
        if (first) { first = false; return { readings, truncated: false }; }
        return new Promise(done => { resolve = done; });
    } });
    await s.get('readingsForm').handlers.submit({ preventDefault() {} });
    s.get('readingsNext').handlers.click();
    const refresh = s.management.refresh();
    assert.equal(s.get('readingsBody').children.length, 1);
    assert.equal(s.get('readingsBody').children[0].children[1].textContent, '250');
    resolve({ readings: readings.slice(0, 250), truncated: false });
    await refresh;
    assert.equal(s.get('readingsBody').children.length, 250);
    assert.equal(s.get('readingsPrevious').disabled, true);
    assert.equal(s.get('readingsNext').disabled, true);
});

test('100 000 relevés restent consultables avec seulement 250 lignes dans le DOM', async () => {
    const { get, requests } = await setup(100000);
    await get('readingsForm').handlers.submit({ preventDefault() {} });
    assert.equal(get('readingsBody').children.length, 250);
    assert.equal(get('readingsPrevious').disabled, true);
    assert.match(get('readingsPageInfo').textContent, /1–250 sur 100000/);
    for (let page = 1; page < 400; page++) get('readingsNext').handlers.click();
    assert.equal(get('readingsBody').children.length, 250);
    assert.match(get('readingsPageInfo').textContent, /99751–100000/);
    assert.equal(get('readingsNext').disabled, true);
    assert.equal(requests(), 1);
    get('readingsPrevious').handlers.click();
    assert.match(get('readingsPageInfo').textContent, /99501–99750/);
    get('readingsLimit').handlers.input();
    assert.equal(get('readingsPagination').hidden, true);
    assert.equal(get('readingsBody').children.length, 0);
});

test('La dernière page partielle ne perd aucun relevé', async () => {
    const { get } = await setup(501);
    await get('readingsForm').handlers.submit({ preventDefault() {} });
    get('readingsNext').handlers.click();
    get('readingsNext').handlers.click();
    assert.equal(get('readingsBody').children.length, 1);
    assert.equal(get('readingsBody').children[0].children[1].textContent, '500');
    assert.equal(get('readingsNext').disabled, true);
});

test('L’export conserve la période consultée sur toutes les pages et disparaît si les filtres changent', async () => {
    const { get } = await setup(1000);
    await get('readingsForm').handlers.submit({ preventDefault() {} });
    const url = get('readingsExport').href;
    assert.equal(get('readingsExport').hidden, false);
    assert.match(url, /from=\d+&to=\d+/);
    assert.doesNotMatch(url, /limit|page/);
    get('readingsNext').handlers.click();
    assert.equal(get('readingsExport').href, url);
    get('readingsFrom').handlers.input();
    assert.equal(get('readingsExport').hidden, true);
    assert.equal(get('readingsExport').href, undefined);
});

test('L’URL d’export ne transmet jamais la limite d’affichage', () => {
    const window = {};
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/readings-api.js'), 'utf8'), { window, URLSearchParams });
    assert.equal(window.EnergyReadingsApi.exportUrl('a/b', { from: 1, to: 2, limit: 250, page: 3 }),
        '/api/energy/meters/a%2Fb/readings/export?from=1&to=2');
});

test('Un CSV exporté peut être chargé directement dans la zone de préparation', async () => {
    const { get } = await setup(0);
    const csv = 'timestamp;value;quality;value_type\r\n2026-11-01T00:00:00Z;123.45;Good;float\r\n';
    await get('readingsCsvFile').handlers.change({ target: { files: [{ size: csv.length, text: async () => csv }] } });
    assert.equal(get('readingsCsv').value, csv);
    assert.match(get('readingsStatus').textContent, /Fichier chargé/);
});

test('Une lecture de fichier ancienne ne remplace pas une saisie plus récente', async () => {
    const { get } = await setup(0);
    let finish;
    const pending = get('readingsCsvFile').handlers.change({ target: { files: [{ size: 10, text: () => new Promise(resolve => { finish = resolve; }) }] } });
    get('readingsCsv').value = 'nouvelle saisie';
    get('readingsCsv').handlers.input();
    finish('ancien fichier');
    await pending;
    assert.equal(get('readingsCsv').value, 'nouvelle saisie');
});

test('L’écriture exige une prévisualisation valide et utilise exactement le CSV validé', async () => {
    const calls = [];
    const { get } = await setup(0, {
        preview: async () => ({ valid: true, rows: [{ line: 2, timestamp_us: 1, value: { Float: 1 }, quality: 'Good' }], diagnostics: [] }),
        apply: async (id, csv) => { calls.push({ id, csv }); return { state: 'committed', inserted: 1, skipped: 0, message: 'Enregistré', diagnostics: [] }; },
    });
    get('readingsCsv').value = 'timestamp;value\n1970-01-01T00:00:01Z;1';
    assert.equal(get('readingsApply').disabled, true);
    await get('readingsApply').handlers.click();
    assert.equal(calls.length, 0);
    await get('readingsPreview').handlers.click();
    assert.equal(get('readingsApply').disabled, false);
    await get('readingsApply').handlers.click();
    assert.deepEqual(calls, [{ id: 'meter', csv: get('readingsCsv').value }]);
    assert.equal(get('readingsApply').disabled, true);
    assert.match(get('readingsStatus').textContent, /1 relevé\(s\) inséré/);
});

test('Changer le contenu ou le compteur invalide l’autorisation d’import', async () => {
    let writes = 0;
    const { get } = await setup(0, {
        preview: async () => ({ valid: true, rows: [], diagnostics: [] }),
        apply: async () => { writes++; },
    });
    get('readingsCsv').value = 'initial';
    await get('readingsPreview').handlers.click();
    get('readingsMeter').value = 'autre';
    get('readingsMeter').handlers.input();
    await get('readingsApply').handlers.click();
    assert.equal(writes, 0);
    assert.equal(get('readingsApply').disabled, true);
});

test('Un double clic ne déclenche qu’une écriture et un conflit reste visible', async () => {
    let finish;
    let writes = 0;
    const { get } = await setup(0, {
        preview: async () => ({ valid: true, rows: [], diagnostics: [] }),
        apply: () => { writes++; return new Promise(resolve => { finish = resolve; }); },
    });
    await get('readingsPreview').handlers.click();
    const pending = get('readingsApply').handlers.click();
    assert.equal(get('readingsCsv').disabled, true);
    await get('readingsApply').handlers.click();
    assert.equal(writes, 1);
    finish({ state: 'conflict', inserted: 0, skipped: 0, message: 'Conflit détecté', diagnostics: [{ line: 2, message: 'Relevé différent' }] });
    await pending;
    assert.match(get('readingsStatus').textContent, /Conflit/);
    assert.match(get('readingsReport').textContent, /Ligne 2.*Relevé différent/);
    assert.equal(get('readingsCsv').disabled, false);
    assert.equal(get('readingsApply').disabled, true);
});

test('Une rupture réseau ne provoque aucune relance automatique', async () => {
    let writes = 0;
    const { get } = await setup(0, {
        preview: async () => ({ valid: true, rows: [], diagnostics: [] }),
        apply: async () => { writes++; throw new Error('network'); },
    });
    await get('readingsPreview').handlers.click();
    await get('readingsApply').handlers.click();
    assert.equal(writes, 1);
    assert.match(get('readingsStatus').textContent, /Vérifiez les relevés/);
    assert.equal(get('readingsApply').disabled, true);
});

test('L’API d’import transmet le CSV en POST au compteur sélectionné', async () => {
    let sent;
    const window = {};
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/readings-api.js'), 'utf8'), {
        window, URLSearchParams,
        fetch: async (url, options) => { sent = { url, options }; return { ok: true, json: async () => ({ state: 'committed' }) }; },
    });
    await window.EnergyReadingsApi.apply('meter/a', 'timestamp;value\n1970-01-01T00:00:01Z;1');
    assert.equal(sent.url, '/api/energy/meters/meter%2Fa/readings/apply');
    assert.equal(sent.options.method, 'POST');
    assert.equal(sent.options.credentials, 'include');
    assert.equal(JSON.parse(sent.options.body).csv, 'timestamp;value\n1970-01-01T00:00:01Z;1');
});

test('Un profil de consultation ne voit aucune commande d’écriture et ne peut pas importer', async () => {
    let writes = 0;
    const { get } = await setup(1, {
        permissions: async () => ({ can_import: false, can_edit: false }),
        apply: async () => { writes++; },
    });
    assert.equal(get('readingsImport').hidden, true);
    assert.equal(get('readingsEditHeading').hidden, true);
    await get('readingsApply').handlers.click();
    await get('readingsForm').handlers.submit({ preventDefault() {} });
    assert.equal(get('readingsBody').children[0].children.length, 3);
    assert.equal(writes, 0);
});

test('Le droit de correction ne donne pas le droit d’importer', async () => {
    const { get } = await setup(1, { permissions: async () => ({ can_import: false, can_edit: true }) });
    assert.equal(get('readingsImport').hidden, true);
    await get('readingsForm').handlers.submit({ preventDefault() {} });
    assert.equal(get('readingsBody').children[0].children.length, 4);
});

test('L’atelier CSV est replié par défaut et la sélection n’est plus une combo', () => {
    const html = fs.readFileSync(require.resolve('../web/energy/index.html'), 'utf8');
    const details = html.match(/<details[^>]+id="readingsImport"[^>]*>/)[0];
    assert.doesNotMatch(details, /\bopen\b/);
    assert.match(html, /id="readingsMeter" type="hidden"/);
    assert.match(html, /id="readingsChooseMeter"/);
});

test('browser readings picker, collapsed import and manual editing respect separate permissions', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    let value = 10;
    let canImport = true, canEdit = true;
    let correction = null;
    const timestamp = 1800000000000001;
    const meters = [
        { id: 'main', name: 'Compteur général', unit: 'kWh', usage_ids: ['u'], kind: { Cumulative: { context_path: 'test.main', unit_per_count: 1 } } },
        { id: 'sub', name: 'Sous-compteur', parent_meter_id: 'main', unit: 'kWh', usage_ids: ['u'], kind: { Cumulative: { context_path: 'test.sub', unit_per_count: 1 } } },
        { id: 'leaf', name: 'Compteur terminal', parent_meter_id: 'sub', unit: 'kWh', usage_ids: ['u'], kind: { Cumulative: { context_path: 'test.sub.child', unit_per_count: 1 } } },
        { id: 'other', name: 'Zone B', parent_meter_id: 'main', unit: 'kWh', usage_ids: ['u'], kind: { Cumulative: { context_path: 'test.other', unit_per_count: 1 } } },
    ];
    try {
        const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const url = new URL(route.request().url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'test', builtin_rights: ['energy.view', 'energy.import_readings', 'energy.edit_readings'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr' };
            if (url.pathname === '/api/energy/meters') data = meters;
            if (url.pathname === '/api/energy/usages') data = [{ id: 'u', name: 'Énergie' }];
            if (url.pathname === '/api/energy/readings/permissions') data = { can_import: canImport, can_edit: canEdit };
            if (url.pathname.endsWith('/readings')) data = { readings: [{ timestamp_us: timestamp, value: { Float: value }, quality: 'Good' }], truncated: false };
            if (url.pathname.endsWith('/readings/edit')) {
                correction = route.request().postDataJSON();
                assert.deepEqual(correction.expected, { Float: value });
                value = Number(correction.value);
                data = { state: 'committed', message: 'Valeur corrigée.' };
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'http://127.0.0.1:18766'}/energy/`);
        await page.locator('[data-tab="readings"]').click();
        await page.locator('#readingsChooseMeter').click();
        await page.getByRole('button', { name: 'Déplier ou replier Sous-compteur', exact: true }).click();
        assert.ok(await page.locator('#readingsMeterChoices .meter-tree-continuation').count() > 0);
        assert.ok(await page.locator('#readingsMeterChoices .meter-tree-last').count() > 0);
        assert.ok(await page.locator('#readingsMeterChoices .meter-tree-stem').count() > 0);
        await page.locator('#readingsMeterSearch').fill('test.sub');
        assert.ok(await page.locator('#readingsMeterChoices .meter-tree-branch').count() > 0);
        await page.locator('.readings-meter-select').filter({ hasText: 'Sous-compteur' }).click();
        assert.equal(await page.locator('#readingsMeter').inputValue(), 'sub');
        assert.equal(await page.locator('#readingsImport').getAttribute('open'), null);
        assert.equal(await page.locator('#readingsCsv').isVisible(), false);
        await page.locator('#readingsImport summary').click();
        assert.equal(await page.locator('#readingsCsv').isVisible(), true);
        await page.locator('#readingsImport summary').click();
        await page.locator('#readingsConsult').click();
        await page.locator('#readingsBody button').click();
        await page.locator('#readingsEditValue').fill('12.5');
        await page.locator('#readingsEditReason').fill('Rectification du relevé');
        await page.locator('#readingsEditSave').click();
        await page.locator('#readingsEditDialog').waitFor({ state: 'hidden' });
        assert.equal(correction.timestamp_us, timestamp);
        assert.equal(correction.reason, 'Rectification du relevé');
        await page.locator('#readingsConsult').click();
        await page.waitForFunction(() => document.getElementById('readingsBody').textContent.includes('12.5'));
        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), true);
        canImport = false; canEdit = false;
        await page.locator('[data-tab="readings"]').click();
        await page.locator('#readingsChooseMeter').waitFor({ state: 'visible' });
        await page.waitForFunction(() => !document.getElementById('readingsChooseMeter').disabled);
        await page.locator('#readingsConsult').click();
        await page.waitForFunction(() => document.getElementById('readingsBody').textContent.includes('12.5'));
        assert.equal(await page.locator('#readingsImport').isVisible(), false);
        assert.equal(await page.locator('#readingsBody button').count(), 0);
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});
