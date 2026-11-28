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
const { moveRoots, encode, create } = require('../web/energy/meter-tree-operations.js');
const { stringify } = require('../web/energy/meter-csv.js');
const meters = [
    { id: 'root', parent_meter_id: null, enabled: true, usage_ids: ['u'], alert_rules: [{ id: 'kept' }] },
    { id: 'parent', parent_meter_id: 'root', enabled: true },
    { id: 'child', parent_meter_id: 'parent', enabled: true },
    { id: 'other', parent_meter_id: null, enabled: true },
];
function setup(responses, reload = async () => {}) {
    const requests = [], notices = [];
    const operations = create({ getMeters: () => meters, stringify, reload,
        request: async (action, payload) => {
            requests.push({ action, payload });
            const response = responses.shift();
            if (response instanceof Error) throw response;
            if (!response) throw Error('Réponse de test manquante');
            return response;
        }, notify: (state, kind, detail) => notices.push({ state, kind, detail }),
    });
    return { operations, requests, notices };
}
const change = (before, after) => ({ before, after, action: 'updated' });
const valid = (changes, revision = 'r1') => ({ valid: true, changes, revision, diagnostics: [] });

test('Déplacer une sélection conserve les filiations internes des branches', () => {
    assert.deepEqual(moveRoots(meters, ['parent', 'child', 'parent'], 'other'), ['parent']);
    assert.deepEqual(moveRoots(meters, ['child', 'other'], null), ['child', 'other']);
});
test('Les cycles et références inconnues sont refusés avant tout appel serveur', () => {
    for (const parent of ['parent', 'child']) assert.throws(() => moveRoots(meters, ['parent'], parent), /PARENT_CYCLE/);
    assert.throws(() => moveRoots(meters, [], null), /EMPTY_SELECTION/);
    assert.throws(() => moveRoots(meters, ['unknown'], null), /REFERENCE_UNKNOWN/);
    assert.throws(() => moveRoots(meters, ['parent'], 'unknown'), /REFERENCE_UNKNOWN/);
});
test('Les modifications CSV sont limitées aux champs éditables sans toucher aux alertes', () => {
    assert.equal(encode([{ id: 'root', values: { enabled: false } }], stringify), 'id;enabled\r\nroot;false\r\n');
    assert.equal(encode([{ id: 'root', values: { parent_meter_id: null } }], stringify), 'id;parent_meter_id\r\nroot;\r\n');
    assert.match(encode([{ id: 'root', values: { usage_ids: ['a', 'b'] } }], stringify), /a\|b/);
    assert.throws(() => encode([{ id: 'root', values: { alert_rules_json: '[]' } }], stringify), /INVALID_PATCH/);
    assert.throws(() => encode([{ id: 'a', values: { enabled: true } }, { id: 'b', values: { location_id: null } }], stringify), /INVALID_PATCH/);
});
test('Une transaction prépare une annulation protégée par la révision suivante', async () => {
    const before = meters[0], after = { ...before, enabled: false };
    const p = setup([valid([change(before, after)]), valid([change(before, after)]), valid([change(after, before)], 'r2'), valid([change(after, before)], 'r2')]);
    await p.operations.execute([{ id: 'root', values: { enabled: false } }]);
    assert.equal(p.requests[1].payload.expected_revision, 'r1');
    assert.equal(p.operations.state().canUndo, true);
    assert.match(p.requests[2].payload.csv, /root;true/);
    await p.operations.undo();
    assert.equal(p.requests[3].payload.expected_revision, 'r2');
    assert.equal(p.operations.state().canUndo, false);
    assert.equal(p.operations.state().busy, false);
});
test('Un échec de validation ne déclenche aucune écriture', async () => {
    const p = setup([{ valid: false, changes: [], diagnostics: [{ level: 'error', code: 'PARENT_CYCLE', message: 'Cycle' }] }]);
    await p.operations.execute([{ id: 'parent', values: { parent_meter_id: 'child' } }]);
    assert.equal(p.requests.length, 1); assert.equal(p.operations.state().canUndo, false);
    assert.match(p.notices.find(n => n.kind === 'error').detail, /PARENT_CYCLE/);
});
test('Une valeur modifiée ailleurs depuis le chargement est refusée sans écriture', async () => {
    const before = { ...meters[0], enabled: false };
    const p = setup([valid([change(before, { ...before, enabled: true })])]);
    await p.operations.execute([{ id: 'root', values: { enabled: true } }]);
    assert.equal(p.requests.length, 1);
    assert.equal(p.notices.find(n => n.kind === 'error').detail, 'PREVIEW_STALE');
});
test('Un changement intervenu après l’aperçu bloque aussi la transaction', async () => {
    const before = meters[0], after = { ...before, enabled: false };
    const p = setup([valid([change(before, after)]), Error('PREVIEW_STALE')]);
    await p.operations.execute([{ id: 'root', values: { enabled: false } }]);
    assert.equal(p.requests.length, 2); assert.equal(p.operations.state().busy, false);
    assert.equal(p.operations.state().canUndo, false);
});
test('Une annulation obsolète ne réécrit pas la configuration et actualise la page', async () => {
    const before = meters[0], after = { ...before, enabled: false }; let reloads = 0;
    const p = setup([valid([change(before, after)]), valid([change(before, after)]), valid([change(after, before)], 'r2'), Error('PREVIEW_STALE')], async () => { reloads++; });
    await p.operations.execute([{ id: 'root', values: { enabled: false } }]); await p.operations.undo();
    assert.equal(reloads, 2); assert.equal(p.operations.state().canUndo, false);
    assert.equal(p.notices.find(n => n.kind === 'error').detail, 'PREVIEW_STALE');
});
test('Un aperçu inverse indisponible ne transforme pas une sauvegarde réussie en échec', async () => {
    const before = meters[0], after = { ...before, enabled: false };
    const p = setup([valid([change(before, after)]), valid([change(before, after)]), Error('Réseau')]);
    await p.operations.execute([{ id: 'root', values: { enabled: false } }]);
    assert.ok(p.notices.some(n => n.kind === 'saved'));
    assert.equal(p.operations.state().canUndo, false);
});
test('Une sauvegarde réussie avec actualisation impossible est annoncée distinctement', async () => {
    const before = meters[0], after = { ...before, enabled: false };
    const p = setup([valid([change(before, after)]), valid([change(before, after)]), valid([change(after, before)], 'r2')], async () => { throw Error('Réseau'); });
    await p.operations.execute([{ id: 'root', values: { enabled: false } }]);
    assert.ok(p.notices.some(n => n.kind === 'savedReloadFailed'));
    assert.equal(p.requests.filter(r => r.action === 'apply').length, 1);
});
