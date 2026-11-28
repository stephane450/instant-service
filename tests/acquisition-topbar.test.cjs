const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

async function page(rights = ['acquisition.view']) {
    const nodes = [];
    const timers = [];
    let statuses = [];
    let available = true;
    const requests = [];
    function element() {
        const node = { children: [], classList: { add() {} },
            setAttribute(key, value) { this[key] = value; },
            appendChild(child) { this.children.push(child); },
            insertBefore(child) { this.children.unshift(child); },
        };
        nodes.push(node);
        return node;
    }
    const window = { location: { pathname: '/viewer/' }, addEventListener() {} };
    const document = { readyState: 'complete', currentScript: null,
        body: element(), createElement: element };
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../web/common/topbar.js'), 'utf8'), {
        window, document,
        setTimeout(callback) { timers.push(callback); }, clearTimeout() {},
        async fetch(url) {
            requests.push(url);
            return { ok: url !== '/api/acquisition/status' || available,
                json: async () => url === '/api/config/modules' ? { acquisition: true }
                    : url === '/api/auth/me' ? { builtin_rights: rights } : statuses };
        },
    });
    await new Promise(resolve => setImmediate(resolve));
    return { requests, indicator: nodes.find(node => node.className === 'instant-acquisition-health'),
        async poll(next, ok = true) { statuses = next; available = ok; await timers.shift()(); } };
}

test('acquisition failures are visible from another page and clear on recovery', async () => {
    const { indicator, poll } = await page();
    assert.equal(indicator.hidden, true);
    await poll([{ id: 'temp', state: 'error', errors: { read: 'BadSessionIdInvalid' } }]);
    assert.equal(indicator.hidden, false);
    assert.match(indicator.textContent, /1 erreur/);
    assert.match(indicator.title, /BadSessionIdInvalid/);
    assert.equal(indicator.href, '/acquisition/#mappings');
    await poll([]);
    assert.equal(indicator.hidden, true);
    await poll([], false);
    assert.equal(indicator.hidden, false);
    assert.match(indicator.textContent, /indisponible/);
});

test('runtime status is not requested without acquisition permission', async () => {
    const { indicator, requests } = await page([]);
    assert.equal(indicator, undefined);
    assert.equal(requests.includes('/api/acquisition/status'), false);
});
