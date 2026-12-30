const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

async function load(saved, storageFails = false, onConsumption = () => {}, dashboard, locations = [{ id: 'site', name: 'Site' }]) {
    const elements = new Map();
    const get = id => {
        if (!elements.has(id)) elements.set(id, {
            replaceChildren(...options) { this.options = options; },
            add(option) { this.options.push(option); },
            value: '', style: {}, classList: { toggle() {} }, addEventListener() {}, setAttribute(name, value) { this[name] = value; },
        });
        return elements.get(id);
    };
    const buttons = ['month', '30d', 'year', 'custom'].map(period => ({
        dataset: { period }, classList: { toggle() {} }, addEventListener() {},
    }));
    const requests = [];
    const events = {};
    const contexts = [];
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/public.js'), 'utf8'), {
        document: { getElementById: get, querySelectorAll: () => buttons },
        Option: class { constructor(text, value) { Object.assign(this, { text, value }); } },
        window: {
            addEventListener: (name, handler) => { events[name] = handler; }, dispatchEvent(event) { if (event.type === 'instantservice:energy-contextchange') contexts.push(event.detail); },
            EnergyPublicDashboard: dashboard,
            InstantServicePublicAlerts: () => ({ refresh: async () => {} }),
        },
        localStorage: {
            getItem() { if (storageFails) throw new Error('Storage blocked'); return JSON.stringify(saved); },
            setItem() { if (storageFails) throw new Error('Storage blocked'); },
        },
        fetch: async url => {
            requests.push(url);
            if (url.includes('/consumption')) await onConsumption(url, get);
            return { ok: true, json: async () => url.includes('/locations')
                ? locations
                : url.includes('/usages') ? [{ id: 'electricity' }, { id: 'water' }]
                : { historian_enabled: true, by_usage: [] } };
        },
        URLSearchParams, Date, CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options?.detail; } }, setInterval() {}, lucide: { createIcons() {} },
    });
    await new Promise(resolve => setImmediate(resolve));
    return { query: new URL(requests.find(url => url.includes('/consumption')) || '/', 'http://localhost').searchParams, get, requests, events, contexts };
}


test('public locations keep markup in legacy names and IDs as literal option data', async () => {
    const child = { id: 'a"&b', name: '<img onerror=...>', parent_id: 'site' };
    const app = await load(null, false, undefined, undefined, [{ id: 'site', name: 'Site' }, child]);
    const select = app.get('publicLocationSelect');
    assert.equal(select.innerHTML, undefined);
    assert.equal(select.options[2].text, '　' + child.name);
    assert.equal(select.options[2].value, child.id);
});

test('occupant loads only locations and publishes the dashboard filter context', async () => {
    const app = await load(null);
    assert.deepEqual(app.requests, ['/api/energy/locations']);
    assert.equal(app.contexts[0].period.mode, 'month');
    assert.equal(app.contexts[0].location_id, '');
});
test('restores custom dates and location before publishing the dashboard context', async () => {
    const app = await load({period:'custom', location:'site', dates:['1','10','2026','31','10','2026']});
    assert.equal(app.contexts[0].location_id, 'site');
    assert.equal(app.contexts[0].period.from, '2026-10-01');
    assert.equal(app.contexts[0].period.to, '2026-10-31');
    assert.equal(app.get('publicCustomRange').style.display, 'flex');
});
test('unavailable storage still allows dashboard context initialization', async () => {
    const app = await load(null, true);
    assert.equal(app.contexts.length, 1);
    assert.equal(app.contexts[0].period.mode, 'month');
});
test('removed locations do not leave the dashboard filtered by an unknown site', async () => {
    const app = await load({period:'30d',location:'deleted',dates:[]});
    assert.equal(app.contexts[0].location_id, '');
    assert.equal(app.contexts[0].period.mode, '30d');
});
test('occupant HTML contains only the dashboard renderer and no legacy usage or KPI panels', () => {
    const html = fs.readFileSync(require.resolve('../web/energy/public.html'), 'utf8');
    assert.match(html, /id="publicDashboardPanel"/);
    assert.doesNotMatch(html, /publicOverview|publicUsageList|publicKpiPanel|kpi\/public-dashboard.js/);
    assert.match(html, /dashboards\/public.js\?v=/);
});
