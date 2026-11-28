const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const context = { window: { EnergyDashboardText: (key) => key, EnergyDashboardModel: require('../web/energy/dashboards/model.js') }, document: { documentElement: { lang: 'en' } }, Intl };
const source = fs.readFileSync(require.resolve('../web/energy/dashboards/render.js'), 'utf8');
vm.runInNewContext(source.replace('render, escape, number, date, color', 'render, escape, number, date, color, plot, crosshair, sourceCoverage'), context);
const plot = context.window.EnergyDashboardRender.plot;
const row = (values, reference = []) => ({ name: 'Heating', unit: 'kWh', timezone: 'UTC',
    samples: values.map((value, index) => [index * 1000, value]),
    reference_samples: reference.map((value, index) => [index * 1000, value]) });
const render = (rows, autoscale, compare = false) => plot(rows, { kind: 'line', title: 'Heating', autoscale }, compare, ['#000']);
const positions = (svg) => [...svg.matchAll(/<circle[^>]+cy="([^"]+)"/g)].map((match) => Number(match[1]));

test('Every dashboard widget displays missing-source warnings, including reference warnings', () => {
    function node() {
        return { children: [], setAttribute() {}, append(...items) { this.children.push(...items); },
            replaceChildren() { this.children = []; }, querySelector() { return null; }, querySelectorAll() { return []; } };
    }
    context.document.createElement = node;
    for (const kind of ['card', 'table', 'line', 'bar', 'donut', 'pie']) {
        const container = node();
        const warnings = ['Total / source vide remplacée par 0', 'Référence : source vide remplacée par 0'];
        context.window.EnergyDashboardRender.render(container, {
            period: { from: 0, to: 1000 }, updated_at: 1000, coverage: [],
            rows: [{ ...row([0, 0]), value: 0, provisional: [], warnings }],
        }, { kind, source: 'kpi', decimals: 0, grouping: 'time', title: 'Total' });
        const warning = container.children.find(child => child.className?.includes('dashboard-missing-warning'));
        assert.ok(warning, kind);
        assert.ok(!warning.open, kind);
        assert.match(warning.innerHTML, /^<summary>warning<\/summary><ul>/);
        for (const message of warnings) assert.ok(warning.innerHTML.includes(`<li>${message}</li>`), kind);
    }
});

test('Public and admin KPI cards retain warnings even when the formula fails', () => {
    const nodes = new Map();
    const node = () => ({ children: [], replaceChildren() { this.children = []; },
        appendChild(item) { this.children.push(item); }, querySelector() { return { addEventListener() {} }; } });
    const window = { InstantServiceKpiObjectives: { description: () => '' } };
    vm.runInNewContext(fs.readFileSync('web/energy/kpi/dashboard.js', 'utf8'), { window, document: { createElement: node } });
    const ui = { element(id) { if (!nodes.has(id)) nodes.set(id, { ...node(), value: '' }); return nodes.get(id); },
        text: (_, fallback) => fallback, escapeHtml: String, iconButton: () => '', formatValue: String, icons() {} };
    for (const actions of [null, { edit() {}, remove() {} }]) {
        window.InstantServiceKpiDashboard(ui, actions).render({ categories: [], indicators: [{ id: 'total', name: 'Total', unit: 'kWh' }] },
            { results: [{ id: 'total', error: 'Division par zéro', warnings: ['Source vide remplacée par 0'] }] });
        const html = nodes.get('kpiResults').children[0].innerHTML;
        assert.ok(html.includes('Division par zéro'));
        assert.ok(html.includes('Source vide remplacée par 0'));
        assert.match(html, /<details class="kpi-warnings"><summary>Attention<\/summary><ul><li>Source vide remplacée par 0<\/li><\/ul><\/details>/);
    }
});

test('Source coverage distinguishes missing readings and read failures without implying full coverage', () => {
    const html = context.window.EnergyDashboardRender.sourceCoverage({ contributors: [['a', '<Heating>']], coverage: [
        { name: '<Source>', samples: 2, from: 0, to: 1000, unavailable: false },
        { name: 'Empty', samples: 0, from: null, to: null, unavailable: false },
        { name: 'Failed', samples: 1, from: 0, to: 1000, unavailable: true }
    ] }, 'UTC');
    assert.match(html, /<table/);
    assert.doesNotMatch(html, /dashboard-contributors|&lt;Heating&gt;/);
    assert.match(html, /&lt;Source&gt;/);
    assert.match(html, /readingsAvailable/);
    assert.match(html, /noData/);
    assert.match(html, /unavailable/);
    assert.doesNotMatch(html, /null|undefined|Invalid Date/);
});

test('Autoscale reveals small variations while disabling it includes zero', () => {
    const rows = [row([1000, 1010])];
    const standard = positions(render(rows, false));
    const scaled = positions(render(rows, true));
    assert.ok(Math.abs(standard[1] - standard[0]) < 2);
    assert.ok(Math.abs(scaled[1] - scaled[0]) > 160);
});

test('Autoscale is enabled for new curves and older definitions without the option', () => {
    const model = require('../web/energy/dashboards/model.js');
    assert.equal(model.widget('line', 'Heating').autoscale, true);
    const rows = [row([1000, 1010])];
    assert.equal(render(rows, undefined), render(rows, true));
    assert.notEqual(render(rows, false), render(rows, true));
});

test('Autoscale includes visible references and ignores hidden references', () => {
    const rows = [row([1000, 1010], [0, 10])];
    assert.deepEqual(positions(render(rows, true)), positions(render([row([1000, 1010])], true)));
    const points = positions(render(rows, true, true));
    assert.equal(points.length, 4);
    assert.ok(points.every((y) => y >= 30 && y <= 215));
});

test('Autoscale handles constant, zero, negative and missing values', () => {
    for (const values of [[1000, 1000], [0, 0], [-10, -9], [null, 1000]]) {
        const svg = render([row(values)], true);
        assert.doesNotMatch(svg, /NaN|Infinity/);
        assert.ok(positions(svg).every((y) => y >= 30 && y <= 215));
    }
});

test('Crosshair follows the nearest date, displays values and supports keyboard navigation', () => {
    function node() {
        return { attrs: {}, children: [], events: {}, classList: { add() {} },
            setAttribute(key, value) { this.attrs[key] = String(value); },
            getAttribute(key) { return this.attrs[key]; },
            append(...children) { this.children.push(...children); },
            replaceChildren(...children) { this.children = children; },
            addEventListener(key, handler) { this.events[key] = handler; } };
    }
    const point = (x, y, title) => {
        const p = node(); p.setAttribute('cx', x); p.setAttribute('cy', y);
        p.querySelector = () => ({ textContent: title }); return p;
    };
    const points = [point(65, 100, 'Heating: 100 kWh'), point(575, 80, 'Heating: 120 kWh'), point(575, 150, 'Reference: 90 kWh')];
    const svg = node(); svg.querySelectorAll = () => points;
    svg.getScreenCTM = () => ({ inverse: () => ({}) });
    svg.createSVGPoint = () => ({ matrixTransform() { return this; } });
    const visual = node(); visual.querySelector = () => svg;
    context.document.createElement = node;
    context.document.createElementNS = node;
    context.window.EnergyDashboardRender.crosshair(visual);
    const guides = svg.children[0], tooltip = visual.children[0];
    svg.events.pointermove({ clientX: 570, clientY: 145 });
    assert.equal(guides.children[0].attrs.x1, '575');
    assert.equal(guides.children[1].attrs.y1, '150');
    assert.equal(tooltip.hidden, false);
    assert.deepEqual(Array.from(tooltip.children, (line) => line.textContent), ['Heating: 120 kWh', 'Reference: 90 kWh']);
    svg.events.keydown({ key: 'ArrowLeft', preventDefault() {} });
    assert.equal(guides.children[0].attrs.x1, '65');
    assert.equal(points[0].attrs.r, '5');
    svg.events.pointerleave();
    assert.equal(tooltip.hidden, true);
    assert.equal(guides.attrs.visibility, 'hidden');
    assert.ok(points.every((p) => p.attrs.r === '3'));
});
