const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const settle = () => new Promise(resolve => setImmediate(resolve));

async function boot({ url = 'http://localhost/energy/public.html', saved = '', evaluate, empty = false } = {}) {
    class Element {
        constructor(tag = 'div') { this.tagName = tag; this.children = []; this.style = {}; this.events = {}; this.value = ''; }
        append(...children) { this.children.push(...children); }
        replaceChildren(...children) { this.children = children; }
        addEventListener(name, fn) { this.events[name] = fn; }
        setAttribute(name, value) { this[name] = value; }
        get options() { return this.children; }
    }
    const elements = new Map();
    for (const id of ['publicViewSelect', 'publicDashboardPanel', 'publicDashboardListStatus', 'publicViewLabel']) elements.set(id, new Element());
    elements.get('publicViewSelect').append(new Element('option'));
    const events = {}, requests = [], renders = [], changes = [];
    const location = { href: url };
    const dashboard = { id: 'published', name: 'Bilan', settings: { location_ids: [] }, widgets: [
        { id: 'usage', title: 'Usages', kind: 'usage_tree', overrides: {}, layout: {x:0,y:0,w:12,h:4} },
    ] };
    const window = {
        EnergyDashboardText: key => key,
        EnergyDashboardRender: { render: (content, result) => renders.push(result) },
        addEventListener: (name, fn) => { (events[name] ||= []).push(fn); },
        dispatchEvent: event => { for (const fn of events[event.type] || []) fn(event); },
    };
    const history = Object.fromEntries(['pushState', 'replaceState'].map(method => [method, (_, __, next) => {
        location.href = String(next); changes.push(method);
    }]));
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/dashboards/public.js'), 'utf8'), {
        window, location, history, URL, AbortController,
        document: { getElementById: id => elements.get(id), createElement: tag => new Element(tag) },
        localStorage: { getItem: () => saved, setItem: (_, value) => { saved = value; } },
        Option: function (text, value) { const option = new Element('option'); option.textContent = text; option.value = value; return option; },
        CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options?.detail; } },
        fetch: async (path, options) => {
            if (path.endsWith('/public')) return { ok: true, json: async () => empty ? [] : [dashboard, {...dashboard, id:'second', name:'Other'}] };
            requests.push({ path, ...options });
            return { ok: true, json: async () => evaluate ? evaluate(options) : { value: 'current' } };
        },
    });
    await settle();
    const context = { period: {mode:'month',from:'',to:''}, location_id:'site' };
    const dispatch = (type, detail) => window.dispatchEvent({type, detail});
    const select = id => { const control = elements.get('publicViewSelect'); control.value = id; control.events.change(); };
    return { elements, requests, renders, changes, window, location, context, dispatch, select };
}

test('first published dashboard is selected automatically and preserves shared context', async () => {
    const app = await boot();
    app.dispatch('instantservice:energy-contextchange', app.context);
    await settle();
    assert.equal(app.elements.get('publicDashboardPanel').hidden, false);
    const body = JSON.parse(app.requests[0].body);
    assert.equal(body.widget_id, 'usage');
    assert.equal(body.location_id, 'site');
    assert.equal(body.period.mode, 'month');
    assert.equal(body.widget, undefined);
    assert.equal(new URL(app.location.href).searchParams.get('dashboard'), 'published');
    assert.deepEqual(app.elements.get('publicViewSelect').options.map(o => o.value), ['published', 'second']);
});

test('deep links take priority over storage and removed dashboards fall back to first published dashboard', async () => {
    const linked = await boot({ url:'http://localhost/energy/public.html?dashboard=second', saved:'published' });
    linked.dispatch('instantservice:energy-contextchange', linked.context); await settle();
    assert.equal(linked.requests.length, 1);
    assert.match(linked.requests[0].path, /second\/evaluate$/);
    const removed = await boot({ saved:'deleted' });
    assert.equal(removed.elements.get('publicViewSelect').value, 'published');
    const saved = await boot({ saved:'second' });
    assert.equal(saved.elements.get('publicViewSelect').value, 'second');
});

test('changing filters cancels old reads and discards their late responses', async () => {
    const pending = [];
    const app = await boot({ evaluate: () => new Promise(resolve => pending.push(resolve)) });
    app.dispatch('instantservice:energy-contextchange', app.context);
    await settle();
    app.dispatch('instantservice:energy-contextchange', {...app.context, location_id:'other'}); await settle();
    assert.equal(app.requests[0].signal.aborted, true);
    pending[1]({value:'new'}); await settle();
    pending[0]({value:'old'}); await settle();
    assert.deepEqual(app.renders, [{value:'new'}]);
});

test('browser back restores the previous published dashboard', async () => {
    const app = await boot();
    app.dispatch('instantservice:energy-contextchange', app.context);
    app.select('second'); await settle();
    app.location.href = 'http://localhost/energy/public.html?dashboard=published';
    app.dispatch('popstate');
    assert.equal(app.elements.get('publicViewSelect').value, 'published');
    assert.equal(app.elements.get('publicDashboardPanel').hidden, false);
});

test('no published dashboard shows an empty state without any legacy consumption request', async () => {
    const app = await boot({empty:true});
    app.dispatch('instantservice:energy-contextchange', app.context);
    assert.equal(app.elements.get('publicViewSelect').disabled, true);
    assert.equal(app.elements.get('publicDashboardPanel').children[0].textContent, 'noPublicDashboards');
    assert.equal(app.requests.length, 0);
});
