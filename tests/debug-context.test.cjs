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
// Tests des droits, de la navigation et du cycle de vie de l’explorateur.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const { displayPath } = require('../web/debug/paths.js');

test('collection sizes distinguish empty collections from scalar values and busy objects', () => {
    const { formatValue } = require('../web/debug/format-value.js');
    const tr = (key, params) => `${key}:${params.count}`;
    for (const field_type of ['List', 'Map']) {
        const node = { field_type, value: 0, value_format: 'collection_size' };
        assert.equal(formatValue(node, tr).text, 'emptyCollection:0');
        assert.equal(formatValue({ ...node, value: 2 }, tr).text, 'collectionSize:2');
        assert.equal(formatValue({ ...node, error: 'busy' }, tr).text, 'busy');
    }
    assert.equal(formatValue({ field_type: 'Int', value: 0 }, tr).text, '0');
});

async function page(rights, respond, search = '', storage) {
    const elements = new Map(), calls = [], timers = [], listeners = new Map(), banners = [];
    function element() {
        return {
            children: [], listeners: {}, attributes: {}, style: {}, value: '', hidden: false, checked: false,
            classList: { add() {} },
            scrollIntoView() { this.scrolled = true; },
            set innerHTML(value) { this.children = []; },
            setAttribute(k,v) { this.attributes[k] = v; },
            appendChild(child) { this.children.push(child); },
            addEventListener(k,v) { this.listeners[k] = v; },
            async emit(k) { await this.listeners[k]({ preventDefault() {} }); },
        };
    }
    const document = {
        hidden: false,
        querySelector(selector) { return selector === 'tr.selected' ? elements.get('nodes')?.children.find(row => row.className === 'selected') : null; },
        createElement: element,
        getElementById(id) { if (!elements.has(id)) elements.set(id, element()); return elements.get(id); },
    };
    const window = {
        localStorage: storage,
        location: { search },
        InstantServiceErrorBanner: { show(message) { banners.push(message); }, hide() { banners.length = 0; } },
        addEventListener(k,v) { listeners.set(k,v); },
        InstantServiceI18n: { ready: Promise.resolve(), tr(key, params = {}) { return key + JSON.stringify(params); } },
    };
    const sandbox = {
        window, document, URLSearchParams, AbortController,
        setTimeout(fn) { timers.push(fn); return timers.length; }, clearTimeout() {},
        async fetch(url) {
            calls.push(url);
            if (url === '/api/auth/me') return { ok: true, json: async () => ({ builtin_rights: rights }) };
            const data = respond(url);
            return { ok: !data.status, status: data.status, text: async () => data.error, json: async () => data };
        },
    };
    const context = vm.createContext(sandbox);
    for (const file of ['paths.js', 'api.js', 'format-value.js', 'refresh-selection.js', 'tree.js', 'navigation-state.js', 'app.js']) {
        vm.runInContext(fs.readFileSync(`web/debug/${file}`, 'utf8'), context);
    }
    await new Promise(resolve => setImmediate(resolve));
    return { get: document.getElementById.bind(document), calls, timers, banners, listeners };
}
const rights = ['debug.view_context', 'context.read_variables'];
const response = nodes => ({ nodes, total: nodes.length, limited: false, read_at: '2026-10-18T12:00:00Z' });
const root = { name: 'sensor', path: ['sensor'], field_type: 'IoFloat', value: null, expandable: true };
const leaf = { name: 'data', path: ['sensor', 'data'], field_type: 'Float', value: 21.5, expandable: false };

function memoryStorage() {
    const values = new Map();
    return { getItem: key => values.get(key) ?? null, setItem: (key, value) => values.set(key, value) };
}

test('navigation and both input drafts survive leaving the module before search debounce', async () => {
    const storage = memoryStorage();
    const respond = url => response(JSON.parse(new URL(url, 'http://localhost').searchParams.get('path')).length ? [leaf] : [root]);
    const first = await page(rights, respond, '', storage);
    await first.get('nodes').children[0].children[0].children[0].children[0].emit('click');
    first.get('pathInput').value = 'sensor.data';
    await first.get('pathInput').emit('input');
    first.get('searchInput').value = '  temperature  ';
    await first.get('searchInput').emit('input');
    first.listeners.get('pagehide')({});
    const second = await page(rights, respond, '', storage);
    assert.equal(second.get('pathInput').value, 'sensor.data');
    assert.equal(second.get('searchInput').value, '  temperature  ');
    assert.ok(second.calls.some(url => url.includes('q=temperature')));
    // Effacer la recherche retrouve les branches precedemment ouvertes.
    second.get('searchInput').value = '';
    await second.get('searchInput').emit('input');
    await second.timers.at(-1)();
    await new Promise(resolve => setImmediate(resolve));
    assert.equal(second.get('nodes').children.length, 2);
});

test('restoration removes a deleted instance and its descendants but retains the search draft', async () => {
    const storage = memoryStorage();
    const navigation = require('../web/debug/navigation-state.js');
    navigation.create(() => storage).save({
        selected: ['plant', 'deleted', 'data'],
        expanded: new Set(['["plant"]', '["plant","deleted"]', '["plant","deleted","nested"]']),
    }, '', 'plant.deleted.data');
    const requests = [];
    const result = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        requests.push(path);
        if (path.length > 1) return { status: 404, error: 'gone' };
        return response(path.length ? [] : [{ ...root, name: 'plant', path: ['plant'] }]);
    }, '', storage);
    assert.deepEqual(requests, [[], ['plant'], ['plant', 'deleted']]);
    assert.equal(result.banners.length, 0);
    assert.equal(result.get('pathInput').value, 'plant.deleted.data');
    const saved = navigation.create(() => storage).load();
    assert.deepEqual(saved.expanded, [['plant']]);
    assert.deepEqual(saved.selected, ['plant']);
});

test('invalid or unavailable navigation storage never prevents browsing', async () => {
    const navigation = require('../web/debug/navigation-state.js');
    assert.equal(navigation.create(() => { throw Error('blocked'); }).load(), null);
    const storage = memoryStorage();
    storage.setItem('instant-service.debug.navigation.v1', '{broken');
    const result = await page(rights, () => response([root]), '', storage);
    assert.equal(result.get('nodes').children.length, 1);
    assert.equal(result.banners.length, 0);
});

test('restored expanded branches are found beyond the first page', async () => {
    const storage = memoryStorage();
    require('../web/debug/navigation-state.js').create(() => storage).save({
        selected: [], expanded: new Set(['["sensor"]']),
    }, '', '');
    const result = await page(rights, url => {
        const params = new URL(url, 'http://localhost').searchParams;
        if (JSON.parse(params.get('path')).length) return response([leaf]);
        if (params.get('offset') === '100') return { ...response([root]), total: 101 };
        return { ...response(Array.from({ length: 100 }, (_, i) => ({
            name: `other${i}`, path: [`other${i}`], field_type: 'Int', expandable: false,
        }))), total: 101 };
    }, '', storage);
    assert.ok(result.calls.some(url => url.includes('offset=100')));
    assert.equal(result.get('nodes').children.length, 102);
});

test('temporary read failures preserve saved navigation', async () => {
    const storage = memoryStorage();
    const navigation = require('../web/debug/navigation-state.js').create(() => storage);
    navigation.save({ selected: ['sensor', 'data'], expanded: new Set(['["sensor"]']) }, '', 'sensor.data');
    await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        return path.length ? { status: 503, error: 'busy' } : response([root]);
    }, '', storage);
    assert.deepEqual(navigation.load().expanded, [['sensor']]);
    assert.deepEqual(navigation.load().selected, ['sensor', 'data']);
});

test('paths preserve map key types and list indices', () => {
    assert.equal(displayPath(['root', 's:a.b', '0', 'i:1']), 'root["a.b"][0][1]');
});

test('browser requires both rights before making any data request', async () => {
    for (const granted of [[], [rights[0]], [rights[1]]]) {
        const { calls, banners } = await page(granted, () => { throw Error('must not fetch data'); });
        assert.deepEqual(calls, ['/api/auth/me']);
        assert.equal(banners.length, 1);
    }
});

test('expands objects and displays values without fetching acquisition data without its right', async () => {
    const { get, calls } = await page(rights, url => {
        const query = new URL(url, 'http://localhost').searchParams;
        return response(JSON.parse(query.get('path')).length ? [leaf] : [root]);
    });
    assert.equal(get('nodes').children.length, 1);
    await get('nodes').children[0].children[0].children[0].children[0].emit('click');
    assert.equal(get('nodes').children.length, 2);
    assert.equal(get('nodes').children[1].children[2].textContent, '—');
    assert.equal(calls.some(url => url.startsWith('/api/acquisition')), false);
});

test('revoked read permission removes previously displayed values and stops auto refresh', async () => {
    let denied = false;
    const { get, banners } = await page(rights, () => denied ? { status: 403, error: 'Forbidden' } : response([leaf]));
    assert.equal(get('nodes').children.length, 1);
    get('autoRefresh').checked = true;
    denied = true;
    await get('refresh').emit('click');
    assert.equal(get('nodes').children.length, 0);
    assert.equal(get('autoRefresh').checked, false);
    assert.equal(banners.at(-1), 'Forbidden');
});

test('mapping deep link opens parent objects and highlights the target', async () => {
    const { get } = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        return response(path.length ? [leaf] : [root]);
    }, '?path=sensor.data');
    assert.equal(get('nodes').children.length, 2);
    assert.equal(get('nodes').children[1].className, 'selected');
});

test('go to path resolves a short alias and reveals the canonical section tree', async () => {
    const section = { name: 'plant', path: ['plant'], field_type: 'Section', value: null, expandable: true };
    const sensor = { ...root, path: ['plant', 'sensor'] };
    const value = { ...leaf, path: ['plant', 'sensor', 'data'] };
    const { get, calls } = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        if (path[0] === 'sensor') return { ...response([]), path: ['plant', 'sensor', 'data'] };
        return { ...response(path.length === 0 ? [section] : path.length === 1 ? [sensor] : [value]), path };
    });
    get('pathInput').value = 'sensor.data';
    await get('pathForm').emit('submit');
    assert.equal(get('nodes').children.length, 3);
    assert.equal(get('nodes').children[2].className, 'selected');
    assert.equal(get('nodes').children[2].scrolled, true);
    assert.equal(get('nodes').children[2].children[2].textContent, '—');
    assert.ok(calls.some(url => url.includes('plant')));
});

test('go to a missing path displays an explicit error', async () => {
    const { get, banners } = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        return path.length ? { status: 404, error: 'Chemin absent du contexte' } : response([root]);
    });
    get('pathInput').value = 'missing.data';
    await get('pathForm').emit('submit');
    assert.equal(banners.length, 1);
    assert.equal(banners.at(-1), 'Chemin absent du contexte');
});


test('acquisition diagnostics follow short mapping paths into their canonical section', async () => {
    const { get } = await page([...rights, 'acquisition.view'], url => {
        if (url === '/api/acquisition/mappings') return [{ id: 'point', context_path: 'sensor.data' }];
        if (url === '/api/acquisition/status') return [{ id: 'point', errors: { read: 'Connection lost' } }];
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        if (path[0] === 'sensor') return { ...response([]), path: ['plant', 'sensor', 'data'] };
        const nodes = !path.length ? [{ ...root, name: 'plant', path: ['plant'], field_type: 'Section' }]
            : path.length === 1 ? [{ ...root, path: ['plant', 'sensor'] }]
            : [{ ...leaf, path: ['plant', 'sensor', 'data'] }];
        return { ...response(nodes), path, aliases: { sensor: ['plant', 'sensor'] } };
    });
    get('pathInput').value = 'sensor.data';
    await get('pathForm').emit('submit');
    assert.equal(get('nodes').children[2].children[3].textContent, 'Connection lost');
    assert.equal(get('nodes').children[2].children[3].className, 'error');
});


test('measurement timestamps show dates with microseconds and keep their raw value', async () => {
    const { formatValue } = require('../web/debug/format-value.js');
    const timestamp = Date.UTC(2026, 9, 18, 12, 34, 56) * 1000 + 123456;
    const node = { ...leaf, name: 'reception_time', field_type: 'Int', value: timestamp, value_format: 'unix_microseconds' };
    const formatted = formatValue(node, key => key, 'fr-FR', 'UTC');
    assert.match(formatted.text, /18\/10\/2026/);
    assert.match(formatted.text, /12:34:56,123456/);
    assert.equal(formatted.raw, `${timestamp} µs Unix`);
    assert.equal(formatValue({ ...node, value: 0 }, key => key).text, 'notReceived');
    assert.equal(formatValue({ ...node, value_format: undefined }, key => key).text, String(timestamp));
    const { get } = await page(rights, () => response([node]));
    const watch = get('nodes').children[0].children[0].children[0].children[1];
    watch.checked = true;
    await watch.emit('change');
    await get('refresh').emit('click');
    const cell = get('nodes').children[0].children[2];
    assert.notEqual(cell.textContent, String(timestamp));
    assert.equal(cell.children[0].textContent, `${timestamp} µs Unix`);
});


test('network failures use the shared bottom banner without displaying browser error text', async () => {
    let disconnected = false;
    const { get, banners } = await page(rights, () => {
        if (disconnected) throw new TypeError('Failed to fetch');
        return response([leaf]);
    });
    disconnected = true;
    await get('refresh').emit('click');
    assert.equal(banners.at(-1), 'debug.networkError{}');
    assert.ok(banners.every(message => !message.includes('Failed to fetch')));
    // Un nouveau chargement réussi ne masque pas automatiquement la bannière commune.
    disconnected = false;
    await get('refresh').emit('click');
    assert.equal(banners.length, 1);
    assert.equal(get('nodes').children.length, 1);
});

test('intentional request cancellation does not display an error banner', async () => {
    let cancel = false;
    const { get, banners } = await page(rights, () => {
        if (cancel) { const error = new Error('cancelled'); error.name = 'AbortError'; throw error; }
        return response([leaf]);
    });
    cancel = true;
    await get('refresh').emit('click');
    assert.equal(banners.length, 0);
});

test('refresh selection inherits parent choices and supports excluding a child', () => {
    const { RefreshSelection } = require('../web/debug/refresh-selection.js');
    const selection = new RefreshSelection();
    selection.set(['plant'], true);
    assert.equal(selection.includes(['plant', 'sensor', 'data']), true);
    selection.set(['plant', 'sensor', 'quality'], false);
    assert.equal(selection.includes(['plant', 'sensor', 'quality']), false);
    assert.equal(selection.includes(['plant', 'sensor', 'data']), true);
    assert.equal(selection.status(['plant']).indeterminate, true);
    selection.clear();
    assert.equal(selection.active, false);
    assert.equal(selection.includes(['plant', 'sensor', 'data']), false);
});

test('manual refresh and reopening preserve unchecked values and send selection to the API', async () => {
    let value = 10;
    const { get, calls } = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        return response(path.length ? [{ ...leaf, value }] : [root]);
    });
    const toggle = () => get('nodes').children[0].children[0].children[0].children[0].emit('click');
    await toggle();
    assert.equal(get('nodes').children[1].children[2].textContent, '—');
    assert.deepEqual(JSON.parse(new URL(calls.at(-1), 'http://localhost').searchParams.get('value_selection')), []);
    let watch = get('nodes').children[1].children[0].children[0].children[1];
    watch.checked = true;
    await watch.emit('change');
    await get('refresh').emit('click');
    assert.equal(get('nodes').children[1].children[2].textContent, '10');
    watch = get('nodes').children[1].children[0].children[0].children[1];
    watch.checked = false;
    await watch.emit('change');
    value = 99;
    await get('refresh').emit('click');
    assert.equal(get('nodes').children[1].children[2].textContent, '10');
    await toggle();
    await toggle();
    assert.equal(get('nodes').children[1].children[2].textContent, '10');
});

test('automatic refresh updates checked values only, and deselect all stops requests', async () => {
    let value = 10;
    const section = { ...root, name: 'plant', path: ['plant'], field_type: 'Section' };
    const a = { ...leaf, name: 'a', path: ['plant', 'a'], value: 10 };
    const b = { ...leaf, name: 'b', path: ['plant', 'b'], value: 10 };
    const { get, calls, timers } = await page(rights, url => {
        const path = JSON.parse(new URL(url, 'http://localhost').searchParams.get('path'));
        return response(path.length ? [{ ...a, value }, { ...b, value }] : [section]);
    });
    // Aucune sélection : activer l’horloge ne provoque aucune lecture.
    get('autoRefresh').checked = true;
    let previous = calls.length;
    await timers.at(-1)();
    assert.equal(calls.length, previous);
    await get('nodes').children[0].children[0].children[0].children[0].emit('click');
    const watchA = get('nodes').children[1].children[0].children[0].children[1];
    watchA.checked = true;
    await watchA.emit('change');
    assert.equal(get('nodes').children[0].children[0].children[0].children[1].indeterminate, true);
    value = 99;
    previous = calls.length;
    await timers.at(-1)();
    assert.equal(calls.length, previous + 1);
    assert.deepEqual(JSON.parse(new URL(calls.at(-1), 'http://localhost').searchParams.get('path')), ['plant']);
    assert.equal(get('nodes').children[1].children[2].textContent, '99');
    assert.equal(get('nodes').children[2].children[2].textContent, '—');
    await get('clearWatches').emit('click');
    assert.equal(get('clearWatches').disabled, true);
    previous = calls.length;
    await timers.at(-1)();
    assert.equal(calls.length, previous);
});

test('deselect all ignores an automatic response already in flight', async () => {
    let finish;
    let pendingRead = false;
    const { get, timers } = await page(rights, () => pendingRead
        ? new Promise(resolve => { finish = resolve; }) : response([leaf]));
    const watch = get('nodes').children[0].children[0].children[0].children[1];
    watch.checked = true;
    await watch.emit('change');
    get('autoRefresh').checked = true;
    pendingRead = true;
    const pending = timers.at(-1)();
    await new Promise(resolve => setImmediate(resolve));
    await get('clearWatches').emit('click');
    finish(response([{ ...leaf, value: 99 }]));
    await pending;
    assert.equal(get('nodes').children[0].children[2].textContent, '—');
});


test('automatic refresh resumes after a page is restored from browser history', async () => {
    let value = 21.5;
    const { get, calls, timers, listeners } = await page(rights, () => response([{ ...leaf, value }]));
    const watch = get('nodes').children[0].children[0].children[0].children[1];
    watch.checked = true;
    await watch.emit('change');
    get('autoRefresh').checked = true;
    listeners.get('pagehide')({ persisted: true });
    const count = calls.length;
    await timers.at(-1)();
    assert.equal(calls.length, count);
    value = 99;
    await listeners.get('pageshow')?.({ persisted: true });
    assert.equal(get('nodes').children[0].children[2].textContent, '99');
    value = 100;
    await timers.at(-1)();
    assert.equal(get('nodes').children[0].children[2].textContent, '100');
});


test('automatic refresh recovers after contention and clears the obsolete error', async () => {
    let busy = false;
    const { get, timers, banners } = await page(rights, () => busy
        ? { status: 503, error: 'Objet occupé' } : response([{ ...leaf, value: 99 }]));
    const watch = get('nodes').children[0].children[0].children[0].children[1];
    watch.checked = true;
    await watch.emit('change');
    get('autoRefresh').checked = true;
    busy = true;
    await timers.at(-1)();
    assert.equal(banners.length, 1);
    assert.equal(get('autoRefresh').checked, true);
    busy = false;
    await timers.at(-1)();
    assert.equal(banners.length, 0);
    assert.equal(get('nodes').children[0].children[2].textContent, '99');
});
