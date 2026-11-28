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
globalThis.crypto ??= require('node:crypto').webcrypto;
const Workspace = require('../web/acquisition/mapping-workspace.js');

test('10000 points remain isolated from baseline through edits, additions and removals', () => {
    const points = Array.from({ length: 10000 }, (_, i) => ({ id: String(i), context_path: `sensor${i}`, scaling: { raw_min: 0 } }));
    const state = new Workspace();
    state.reset(points);
    state.points[0].scaling.raw_min = 10;
    state.remove('1');
    const added = state.add({ context_path: 'new' });
    assert.ok(added.id);
    assert.equal(points[0].scaling.raw_min, 0);
    assert.deepEqual(state.summary(), { added: 1, changed: 1, removed: 1 });
    assert.equal(state.dirty, true);
    state.reset(state.baseline);
    assert.equal(state.points.length, 10000);
    assert.equal(state.dirty, false);
});

