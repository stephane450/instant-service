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
const csv = require('../web/energy/meter-csv.js');

function setup(respond = () => ({ valid: true, revision: 'r1', diagnostics: [], changes: [] })) {
    const elements = new Map();
    function element() {
        return {
            value: '', checked: false, disabled: false, children: [], listeners: {},
            addEventListener(name, listener) { this.listeners[name] = listener; },
            setAttribute() {}, appendChild(child) { this.children.push(child); },
            replaceChildren() { this.children = []; }, focus() {},
            showModal() { this.open = true; }, close() { this.open = false; },
            get childElementCount() { return this.children.length; },
            querySelectorAll() { return [...elements.values()]; },
            async emit(name, event = {}) { return this.listeners[name]?.(event); },
        };
    }
    const document = { getElementById(id) { if (!elements.has(id)) elements.set(id, element()); return elements.get(id); }, createElement: element };
    const requests = [], downloads = [], copies = [];
    let reloads = 0;
    const window = {
        InstantServiceMeterCsv: { ...csv, download: (name, content) => downloads.push({ name, content }) },
    };
    const context = { window, document, navigator: { clipboard: { writeText: async text => copies.push(text) } }, TextDecoder,
        fetch: async (url, options) => {
            const payload = JSON.parse(options.body); requests.push({ url, payload });
            const result = await respond(url, payload);
            return result.httpError ? { ok: false, text: async () => result.httpError } : { ok: true, json: async () => result };
        },
    };
    for (const file of ['meter-csv-preview.js', 'meter-csv-ui.js']) vm.runInNewContext(fs.readFileSync(`web/energy/${file}`, 'utf8'), context);
    const text = (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, k) => params[k] ?? `{${k}}`);
    window.InstantServiceMeterCsvUi.create({ text, getVisible: () => [{ id: 'visible' }], getSelected: () => ['selected'],
        getUsages: () => [{ id: 'u', name: 'Chauffage' }], getLocations: () => [{ id: 'l', name: 'Étage' }], locationPath: () => 'Site / Étage', reload: async () => { reloads++; } });
    const get = id => document.getElementById(`meterCsv${id}`);
    return { get, requests, downloads, copies, reloads: () => reloads };
}

test('Les utilitaires citent le JSON et les cellules multilignes et génèrent un modèle sans données', () => {
    assert.equal(csv.stringify([['a;b', '"x"', 'a\nb']]), '"a;b";"""x""";"a\nb"\r\n');
    assert.equal(csv.template().trim().split(';').length, 19);
    assert.equal(csv.template().split('\r\n').length, 2);
});
test('L’application reprend le texte validé et sa révision ; une édition invalide l’aperçu', async () => {
    const page = setup();
    page.get('Text').value = 'id;name\na;Compteur';
    await page.get('Validate').emit('click');
    assert.equal(page.get('Apply').disabled, false);
    await page.get('Apply').emit('click');
    assert.equal(page.requests[1].payload.expected_revision, 'r1');
    assert.equal(page.requests[1].payload.csv, page.requests[0].payload.csv);
    assert.equal(page.reloads(), 1);
    assert.equal(page.get('Apply').disabled, true);
    await page.get('Validate').emit('click');
    page.get('Text').value += ' modifié'; await page.get('Text').emit('input');
    assert.equal(page.get('Apply').disabled, true);
    const count = page.requests.length; await page.get('Apply').emit('click');
    assert.equal(page.requests.length, count);
});
test('Les erreurs bloquent l’application et sont exportables avec leur emplacement', async () => {
    const page = setup(() => ({ valid: false, revision: 'r', changes: [], diagnostics: [{ level: 'error', code: 'PARENT_CYCLE', line: 4, column: 'parent_meter_id', meter_id: 'a', message: 'Cycle' }] }));
    await page.get('Validate').emit('click');
    assert.equal(page.get('Apply').disabled, true);
    assert.equal(page.get('Report').disabled, false);
    await page.get('Report').emit('click');
    assert.match(page.downloads[0].content, /error;PARENT_CYCLE;4;parent_meter_id;a;Cycle/);
    await page.get('Apply').emit('click'); assert.equal(page.requests.length, 1);
});
test('Une configuration modifiée bloque l’application et impose un nouvel aperçu', async () => {
    const page = setup(url => url.endsWith('/apply') ? { httpError: 'PREVIEW_STALE: Configuration modifiée' } : { valid: true, revision: 'r', changes: [], diagnostics: [] });
    await page.get('Validate').emit('click'); await page.get('Apply').emit('click');
    assert.match(page.get('Status').textContent, /PREVIEW_STALE/);
    assert.equal(page.get('Apply').disabled, true); assert.equal(page.reloads(), 0);
});
test('Les périmètres utilisent les identifiants sélectionnés ou filtrés et l’option des ancêtres', async () => {
    const page = setup(() => ({ csv: 'id\r\na\r\n', external_parents: 2 }));
    page.get('Scope').value = 'filtered'; page.get('Ancestors').checked = true;
    await page.get('Export').emit('click');
    assert.deepEqual(page.requests[0].payload.ids, ['visible']); assert.equal(page.requests[0].payload.include_ancestors, true);
    page.get('Scope').value = 'selected'; await page.get('Copy').emit('click');
    assert.deepEqual(page.requests[1].payload.ids, ['selected']); assert.equal(page.requests[1].payload.clipboard, true);
    assert.equal(page.copies.length, 1);
    page.get('Scope').value = 'all'; await page.get('Export').emit('click');
    assert.equal(Object.hasOwn(page.requests[2].payload, 'ids'), false);
});
test('Un fichier UTF-8 invalide est refusé avant l’aperçu', async () => {
    const page = setup();
    await page.get('File').emit('change', { target: { files: [{ arrayBuffer: async () => Uint8Array.from([0xff]).buffer }] } });
    assert.match(page.get('Status').textContent, /CSV_ENCODING/); assert.equal(page.requests.length, 0);
});
test('Le balisage importé est affiché comme texte et les différences sont construites à la demande', async () => {
    const page = setup(() => ({ valid: true, revision: 'r', diagnostics: [], changes: [{ action: 'created', before: null, after: { id: 'a', name: '<img src=x onerror=alert(1)>' } }] }));
    await page.get('Validate').emit('click');
    const details = page.get('Preview').children[2];
    assert.match(details.children[0].textContent, /<img/);
    assert.equal(details.children.length, 1);
    details.open = true; await details.emit('toggle');
    assert.equal(details.children.length, 2); assert.match(details.children[1].textContent, /name/);
});

test('Usage creation is explicit and changing the option invalidates the preview', async () => {
    const page = setup();
    await page.get('Validate').emit('click');
    assert.equal(page.requests[0].payload.create_missing_usages, false);
    page.get('CreateUsages').checked = true;
    await page.get('CreateUsages').emit('change');
    assert.equal(page.get('Apply').disabled, true);
    await page.get('Validate').emit('click');
    await page.get('Apply').emit('click');
    assert.equal(page.requests[1].payload.create_missing_usages, true);
    assert.equal(page.requests[2].payload.create_missing_usages, true);
});

test('Warnings allow applying an import with usages to create', async () => {
    const page = setup(() => ({
        valid: true, revision: 'r1', changes: [],
        proposed_usages: [{ id: 'new', name: 'Nouvel usage', color: '#667eea' }],
        diagnostics: [{ level: 'warning', code: 'GENERATED_IDS', line: 2, column: 'id', message: 'Identifiant généré' }],
    }));
    page.get('CreateUsages').checked = true;
    page.get('Text').value = 'name;usage_names\nCompteur;Nouvel usage';
    await page.get('Validate').emit('click');
    assert.equal(page.get('Apply').disabled, false);
    assert.equal(page.get('Report').disabled, false);
    await page.get('Apply').emit('click');
    assert.equal(page.requests[1].payload.create_missing_usages, true);
    assert.equal(page.reloads(), 1);
});

test('Checking usage creation recalculates a rejected preview and exposes remaining errors', async () => {
    const page = setup((url, payload) => ({
        valid: false, revision: 'r1', changes: [],
        proposed_usages: [{ id: 'new', name: 'Electricité', color: '#667eea' }],
        diagnostics: payload.create_missing_usages
            ? [{ level: 'error', code: 'FIELD_REQUIRED', line: 117, column: 'unit', message: 'Valeur obligatoire manquante' }]
            : [{ level: 'error', code: 'REFERENCE_UNKNOWN', line: 2, column: 'usage_names', message: 'Usage inconnu' }],
    }));
    page.get('Text').value = 'name;usage_names\nCompteur;Electricité';
    await page.get('Validate').emit('click');
    assert.match(page.get('Status').textContent, /Import bloqué/);
    page.get('CreateUsages').checked = true;
    await page.get('CreateUsages').emit('change');
    assert.equal(page.requests.length, 2);
    assert.equal(page.requests[1].payload.create_missing_usages, true);
    assert.equal(page.get('Apply').disabled, true);
    assert.match(page.get('Status').textContent, /117, unit/);
    assert.match(page.get('Preview').children[1].textContent, /Usage à créer/);
});

test('Le modèle utilise les noms pour la modification en masse', () => {
    assert.ok(csv.columns.includes('usage_names'));
    assert.ok(csv.columns.includes('location_name'));
    assert.ok(!csv.columns.includes('usage_ids'));
    assert.ok(!csv.columns.includes('location_id'));
});
