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
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { test } = require('node:test');

test('l’historique pagine par curseur et repart de la première page quand la période change', async () => {
    const element = () => ({
        children: [], handlers: {}, value: '',
        append(...children) { this.children.push(...children); },
        addEventListener(event, listener) { this.handlers[event] = listener; },
    });
    const container = { ...element(), ownerDocument: { createElement: element } };
    const requests = [];
    const ready = [];
    const window = {
        setTimeout, clearTimeout,
        async fetch(url) {
            const query = new URL(url, 'http://localhost').searchParams;
            requests.push(query);
            return { ok: true, json: async () => ({
                rows: [{ id: query.get('cursor') || 'first' }],
                next_cursor: query.has('cursor') ? null : 'next',
            }) };
        },
    };
    const source = fs.readFileSync(require.resolve('../web/common/alarm-history.js'), 'utf8');
    vm.runInNewContext(source, { window, AbortController, URLSearchParams });
    const history = window.AlarmHistory.create(container, () => ({ search: 'cuve' }), (state, rows) => {
        if (state === 'ready') ready.push(rows[0].id);
    });
    const tick = () => new Promise(resolve => setImmediate(resolve));
    history.refresh();
    await tick();
    const [since, until, previous, next] = container.children;
    assert.equal(previous.disabled, true);
    assert.equal(next.disabled, false);
    next.handlers.click();
    await tick();
    assert.equal(requests[1].get('cursor'), 'next');
    assert.equal(previous.disabled, false);
    assert.equal(next.disabled, true);
    since.children[1].value = '2026-11-20';
    until.children[1].value = '2026-11-21';
    since.children[1].handlers.change();
    await tick();
    assert.equal(requests[2].has('cursor'), false);
    assert.ok(Number(requests[2].get('from')) < Number(requests[2].get('to')));
    assert.equal(requests[2].get('search'), 'cuve');
    assert.deepEqual(ready, ['first', 'next', 'first']);
    history.stop();
});
