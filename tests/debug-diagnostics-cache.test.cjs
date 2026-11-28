const test = require('node:test');
const assert = require('node:assert/strict');
const { create } = require('../web/debug/api.js');

test('diagnostics reuse mappings while fetching fresh statuses and support explicit reload', async () => {
    const calls = [];
    let error = 'first failure';
    const api = create(async url => {
        calls.push(url);
        const data = url.endsWith('/mappings')
            ? [{ id: 'point', context_path: 'sensors.value' }]
            : [{ id: 'point', errors: { read: error } }];
        return { ok: true, json: async () => data };
    });
    assert.deepEqual((await api.loadDiagnostics()).get('sensors.value'), ['first failure']);
    error = 'new failure';
    assert.deepEqual((await api.loadDiagnostics()).get('sensors.value'), ['new failure']);
    assert.equal(calls.filter(url => url.endsWith('/mappings')).length, 1);
    assert.equal(calls.filter(url => url.endsWith('/status')).length, 2);
    await api.loadDiagnostics(undefined, {}, true);
    assert.equal(calls.filter(url => url.endsWith('/mappings')).length, 2);
});
