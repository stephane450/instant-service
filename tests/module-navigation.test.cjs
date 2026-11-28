const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

async function home(rights, options = {}) {
    const html = fs.readFileSync('web/index.html', 'utf8');
    const links = [...html.matchAll(/<a href="([^"]+)" class="module-link"( hidden)? data-module="([^"]+)" data-kind="([^"]+)"/g)]
        .map(([, href, hidden, module, kind]) => ({ href, hidden: !!hidden, dataset: { module, kind } }));
    assert.equal(links.length, 8);
    assert.ok(links.every(link => link.hidden), 'links stay hidden until permissions have loaded');
    let redirected;
    const window = {
        InstantServiceTopbarInitialized: true,
        location: { pathname: '/', replace(path) { redirected = path; } },
        addEventListener() {}
    };
    const document = {
        readyState: 'complete', currentScript: null,
        querySelectorAll(selector) { return selector.startsWith('.module-link') ? links : []; }
    };
    const context = {
        window, document, lucide: { createIcons() {} },
        async fetch(url) {
            if (options.offline) throw Error('offline');
            if (url === '/api/auth/me') return {
                ok: !options.loggedOut,
                json: async () => ({ builtin_rights: rights, must_change_password: !!options.mustChange })
            };
            assert.equal(url, '/api/modules');
            return { ok: true, json: async () => options.modules || {} };
        }
    };
    vm.runInNewContext(fs.readFileSync('web/common/topbar.js', 'utf8'), context);
    const inline = [...html.matchAll(/<script>([\s\S]*?)<\/script>/g)].at(-1)[1];
    vm.runInNewContext(inline, context);
    await new Promise(resolve => setImmediate(resolve));
    return { links: links.filter(link => !link.hidden), redirected };
}

test('home opens Planning directly for an operator who can only edit intervals', async () => {
    const result = await home(['schedulers.view', 'schedulers.edit_intervals']);
    assert.deepEqual(result.links.map(link => link.href), ['/schedulers/']);
    assert.equal(result.redirected, '/schedulers/');
});

test('home hides disabled modules and selects the public Energy destination', async () => {
    const result = await home(['schedulers.view', 'editor.view', 'energy.view_public'], { modules: { editor: false } });
    assert.deepEqual(result.links.map(link => link.href), ['/schedulers/', '/energy/public.html']);
    assert.equal(result.redirected, undefined);
});

test('home does not expose module links without usable authentication', async () => {
    for (const options of [{ loggedOut: true }, { offline: true }, { mustChange: true }]) {
        const result = await home(['editor.view', 'schedulers.view'], options);
        assert.equal(result.links.length, 0);
        assert.equal(result.redirected, undefined);
    }
});

test('home routes administration rights to an accessible administration page', async () => {
    for (const [right, target] of [
        ['admin.view', '/admin/rights.html'],
        ['admin.manage_profiles', '/admin/rights.html'],
        ['admin.manage_configuration', '/admin/configuration.html'],
        ['admin.manage_websocket', '/admin/websocket-monitor.html']
    ]) {
        const result = await home([right]);
        assert.deepEqual(result.links.map(link => link.href), [target]);
        assert.equal(result.redirected, target);
    }
});
