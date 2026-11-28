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

// DOM et transport simulés : exercer les transitions du contrôleur et le rendu
// de l'aperçu sans démarrer le serveur ni modifier une base de données.
function setup(overrides = {}, rights = { can_import: true, can_edit: true }) {
    const elements = new Map();
    const el = id => {
        if (!elements.has(id)) elements.set(id, { value: '', textContent: '', children: [], handlers: {}, disabled: false,
            replaceChildren() { this.children = []; }, append(item) { this.children.push(item); },
            addEventListener(name, callback) { this.handlers[name] = callback; } });
        return elements.get(id);
    };
    const window = {};
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/readings-delete-preview.js'), 'utf8'), { window, document: { getElementById: el, createElement: () => ({ children: [], append(item) { this.children.push(item); } }) }, Date });
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/readings-manage.js'), 'utf8'), { window, document: { getElementById: el, createElement: () => ({ children: [], append(item) { this.children.push(item); } }) }, Date });
    let meter = 'meter';
    let message;
    let refreshes = 0;
    const calls = [];
    const api = { add: async (id, data) => { calls.push({ id, data }); return { message: 'Ajouté' }; },
        deletePeriod: async (id, data) => { calls.push({ id, data }); return { state: data.token ? 'committed' : 'preview', count: 2, token: 'snapshot', message: 'OK' }; }, ...overrides };
    const manager = window.EnergyReadingsManage.create(api, {
        meter: () => meter, message: value => { message = value; },
        refresh: async () => { refreshes++; }, busy: value => manager.setBusy(value),
    });
    manager.setPermissions(rights);
    el('readingsFrom').value = '2026-11-01T00:00';
    el('readingsTo').value = '2026-11-02T00:00';
    el('readingsDeleteReason').value = 'Erreur';
    return { el, calls, manager, setMeter: value => { meter = value; }, message: () => message, refreshes: () => refreshes };
}
test('ajout : transmet le compteur, la date UTC, le type et la qualité sans convertir la valeur', async () => {
    const s = setup();
    s.el('readingsAddDate').value = '2026-11-01T12:34:56.123';
    s.el('readingsAddValue').value = '9007199254740993';
    s.el('readingsAddType').value = 'int';
    s.el('readingsAddQuality').value = 'Uncertain';
    await s.el('readingsAddForm').handlers.submit({ preventDefault() {} });
    assert.equal(s.calls[0].id, 'meter');
    assert.equal(s.calls[0].data.value, '9007199254740993');
    assert.equal(s.calls[0].data.timestamp, new Date('2026-11-01T12:34:56.123').toISOString());
    assert.equal(s.calls[0].data.quality, 'Uncertain');
    assert.equal(s.el('readingsAddSave').disabled, false);
});
test('suppression : exige un aperçu et transmet son empreinte avec le motif', async () => {
    const s = setup();
    await s.el('readingsDeleteConfirm').handlers.click();
    assert.equal(s.calls.length, 0);
    await s.el('readingsDeletePreview').handlers.click();
    assert.equal(s.el('readingsDeleteConfirm').disabled, false);
    await s.el('readingsDeleteConfirm').handlers.click();
    assert.equal(s.calls[1].data.token, 'snapshot');
    assert.equal(s.calls[1].data.reason, 'Erreur');
    assert.equal(s.refreshes(), 1);
    assert.equal(s.el('readingsDeleteConfirm').disabled, true);
});
test('aperçu : présente les valeurs concernées en tableau avec le compteur et les bornes séparés', async () => {
    const s = setup({ deletePeriod: async () => ({ state: 'preview', count: 1, token: 'snapshot', message: 'Aperçu',
        readings: [{ timestamp_us: 1800000000000001, value: { Float: 123.45 }, quality: 'Good' }] }) });
    await s.el('readingsDeletePreview').handlers.click();
    assert.equal(s.el('readingsDeleteMeter').textContent, 'meter');
    assert.equal(s.el('readingsDeleteCount').textContent, '1 relevé(s) à supprimer');
    assert.equal(s.el('readingsDeleteReport').hidden, false);
    const row = s.el('readingsDeleteBody').children[0];
    assert.match(row.children[0].textContent, /\.000001 UTC$/);
    assert.equal(row.children[1].textContent, '123.45');
    assert.equal(row.children[2].textContent, 'Good');
});
test('un changement de compteur, de période ou de motif invalide la confirmation même sans événement input', async () => {
    for (const change of [s => s.setMeter('other'), s => { s.el('readingsTo').value = '2026-11-03T00:00'; }, s => { s.el('readingsDeleteReason').value = 'Autre'; }]) {
        const s = setup();
        await s.el('readingsDeletePreview').handlers.click();
        change(s);
        await s.el('readingsDeleteConfirm').handlers.click();
        assert.equal(s.calls.length, 1);
        assert.equal(s.el('readingsDeleteConfirm').disabled, true);
    }
});
test('la confirmation reste désactivée sans motif, y compris après une opération', async () => {
    for (const reason of ['', '   ']) {
        const s = setup();
        s.el('readingsDeleteReason').value = reason;
        await s.el('readingsDeletePreview').handlers.click();
        assert.equal(s.el('readingsDeleteConfirm').disabled, true);
        s.manager.setBusy(true);
        s.manager.setBusy(false);
        assert.equal(s.el('readingsDeleteConfirm').disabled, true);
        await s.el('readingsDeleteConfirm').handlers.click();
        assert.equal(s.calls.length, 1);

        s.el('readingsDeleteReason').value = 'Erreur';
        s.el('readingsDeleteReason').handlers.input();
        assert.equal(s.el('readingsDeleteConfirm').disabled, true);
        await s.el('readingsDeletePreview').handlers.click();
        assert.equal(s.el('readingsDeleteConfirm').disabled, false);
        s.el('readingsDeleteReason').value = '';
        s.el('readingsDeleteReason').handlers.input();
        assert.equal(s.el('readingsDeleteConfirm').disabled, true);
    }
});

test('un aperçu ancien est ignoré après invalidation', async () => {
    let finish;
    const s = setup({ deletePeriod: () => new Promise(resolve => { finish = resolve; }) });
    const pending = s.el('readingsDeletePreview').handlers.click();
    s.manager.invalidate();
    finish({ state: 'preview', count: 10, token: 'old', message: 'old' });
    await pending;
    assert.equal(s.el('readingsDeleteConfirm').disabled, true);
    assert.equal(s.el('readingsDeleteReport').hidden, true);
});
test('droits de consultation : aucune mutation même en appelant les événements', async () => {
    const s = setup({}, {});
    await s.el('readingsAddForm').handlers.submit({ preventDefault() {} });
    await s.el('readingsDeletePreview').handlers.click();
    await s.el('readingsDeleteConfirm').handlers.click();
    assert.equal(s.calls.length, 0);
    assert.equal(s.el('readingsAdd').hidden, true);
    assert.equal(s.el('readingsDelete').hidden, true);
});
test('double clic et rupture réseau : une seule suppression, sans relance', async () => {
    let fail;
    const s = setup({ deletePeriod: async (_id, data) => {
        if (!data.token) return { state: 'preview', count: 1, token: 'snapshot', message: 'OK' };
        s.calls.push(data);
        return new Promise((resolve, reject) => { fail = reject; });
    } });
    await s.el('readingsDeletePreview').handlers.click();
    const pending = s.el('readingsDeleteConfirm').handlers.click();
    await s.el('readingsDeleteConfirm').handlers.click();
    assert.equal(s.calls.length, 1);
    fail(new Error('network'));
    await pending;
    assert.match(s.message(), /non confirmé/);
    assert.equal(s.el('readingsDeleteConfirm').disabled, true);
});
