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
const csv = require('../web/acquisition/mapping-csv.js');
const point = (id, connection_id = 'plc') => ({ id, connection_id, context_path: `sensors.${id}`, address: 'HR0:INT16',
    direction: 'read', deadband: 0, io_type: 'int', description: null, scaling: null });

test('CSV and clipboard round trips preserve all settings, quotes, separators and newlines', () => {
    const p = { ...point('a'), description: 'Température; "été"\nZone, nord\tA',
        scaling: { enabled: false, raw_min: -5, raw_max: 100, eng_min: 0, eng_max: 10, clamp: true } };
    for (const separator of [';', ',', '\t']) {
        const result = csv.parse('\uFEFF' + csv.stringify([p], separator));
        assert.deepEqual(result.errors, []);
        assert.deepEqual(result.points, [p]);
    }
});

test('parser validates headers and reports every invalid row without mutation', () => {
    assert.throws(() => csv.parse('id;address\na;b'), /requises/);
    assert.throws(() => csv.parse('address;address;connection_id;context_path'), /dupliquées/);
    assert.throws(() => csv.parse('connection_id;context_path;address\nplc;a;"unfinished'), /terminée/);
    const result = csv.parse('connection_id;context_path;address;direction;deadband\nplc;a;HR0;wrong;0\nplc;b;HR1;read;-1');
    assert.equal(result.errors.length, 2);
    assert.equal(result.points.length, 0);
    const duplicate = csv.parse(csv.stringify([point('a'), point('a')]));
    assert.match(duplicate.errors[0], /dupliqué/);
});

test('update preserves absent points and their order, updates IDs and allocates new ones', () => {
    const current = [point('a'), point('b'), point('outside', 'other')];
    const imported = [{ ...point('a'), address: 'HR2:INT16' }, point('')];
    const result = csv.prepare(current, imported, 'update', 'plc', ['plc', 'other'], () => 'new-id');
    assert.deepEqual(result.count, { added: 1, changed: 1, removed: 0 });
    assert.deepEqual(result.points.map(p => p.id), ['a', 'b', 'outside', 'new-id']);
    assert.equal(current[0].address, 'HR0:INT16');
});

test('replace deletes only absent points in the explicit scope', () => {
    const current = [point('a'), point('b'), point('outside', 'other')];
    const result = csv.prepare(current, [point('a')], 'replace', 'plc', ['plc', 'other'], () => 'new');
    assert.deepEqual(result.count, { added: 0, changed: 0, removed: 1 });
    assert.ok(result.points.some(p => p.id === 'outside'));
    assert.equal(csv.prepare(current, [], 'replace', '', ['plc', 'other'], () => 'new').count.removed, 3);
});

test('scope mismatches, ID collisions and unknown connections block import', () => {
    const current = [point('a', 'other')];
    assert.throws(() => csv.prepare(current, [point('a')], 'update', 'plc', ['plc', 'other'], () => 'new'), /hors périmètre/);
    assert.throws(() => csv.prepare([], [point('a', 'other')], 'replace', 'plc', ['plc', 'other'], () => 'new'), /hors périmètre/);
    assert.throws(() => csv.prepare([], [point('a')], 'update', '', [], () => 'new'), /inconnue/);
});

test('large replacement computes counts for 10000 points', () => {
    const points = Array.from({ length: 10000 }, (_, i) => point(String(i)));
    const result = csv.prepare(points, points.slice(1), 'replace', '', ['plc'], () => 'new');
    assert.deepEqual(result.count, { added: 0, changed: 0, removed: 1 });
});

test('unchanged reimport preserves original objects and does not dirty the draft', () => {
    const current = [{ direction: 'read', id: 'a', connection_id: 'plc', context_path: 'x', address: 'HR0', deadband: 0, io_type: null }];
    const imported = csv.parse(csv.stringify(current)).points;
    const result = csv.prepare(current, imported, 'update', '', ['plc'], () => 'new');
    assert.deepEqual(result.count, { added: 0, changed: 0, removed: 0 });
    assert.equal(JSON.stringify(result.points), JSON.stringify(current));
});
