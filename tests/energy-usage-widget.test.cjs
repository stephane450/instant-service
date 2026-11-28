const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function setup() {
    // Minimal DOM surface, retaining templates so escaping and bar widths can be checked.
    class Element {
        constructor() { this.children = []; this.style = {}; this.attrs = {}; this.events = {}; this.parts = new Map(); }
        append(...items) { this.children.push(...items); }
        appendChild(item) { this.append(item); }
        setAttribute(name, value) { this.attrs[name] = value; }
        addEventListener(name, fn) { this.events[name] = fn; }
        set innerHTML(html) {
            this.html = html;
            if (!html) this.children = [];
            for (const match of html.matchAll(/class="([^"]+)"([^>]*)/g)) {
                for (const name of match[1].split(' ')) {
                    const part = new Element();
                    if (match[2].includes('display:none')) part.style.display = 'none';
                    this.parts.set(`.${name}`, part);
                }
            }
        }
        querySelector(selector) { return this.parts.get(selector); }
    }
    const window = {lucide: {createIcons() {}}};
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/usage-widget.js'), 'utf8'), {
        window, URLSearchParams, document: { createElement: () => new Element(), createTextNode: text => ({textContent:text}) },
        lucide: { createIcons() {} },
    });
    return {render:window.EnergyUsageWidget.render, Element};
}

test('usage widget labels partial totals and unavailable meters', () => {
    const { render, Element } = setup();
    const root = new Element();
    render(root, [{ usage_name: 'Heating', unit: 'kWh', total: 120, meters: [
        {meter_id: 'valid', meter_name: 'Valid', total: 120, partial: true, counted_in_total: true},
        {meter_id: 'missing', meter_name: 'Missing', total: 0, unavailable: true, counted_in_total: true},
    ]}], {from: 0, to: 1000});
    const usage = root.children[0];
    assert.match(usage.html, /total partiel/);
    const meters = usage.querySelector('.usage-row-meters').children;
    assert.match(meters[0].querySelector('.meter-node-label').children[2].textContent, /périodes complètes disponibles/);
    assert.match(meters[1].querySelector('.meter-node-label').children[2].textContent, /Aucune donnée/);
});

test('usage widget keeps nested meters, parent proportions, period links and accessible disclosure', () => {
    const { render, Element } = setup();
    const root = new Element();
    render(root, [{usage_name:'<Heating>', unit:'kWh', total:100, color:'red;"onclick="alert(1)', meters:[
        {meter_id:'parent', meter_name:'General', total:100, counted_in_total:true},
        {meter_id:'child', parent_meter_id:'parent', meter_name:'Floor', total:25, remaining_to_count:5, counted_in_total:false},
    ]}], {from:1000,to:2000});
    const usage = root.children[0];
    assert.match(usage.html, /&lt;Heating&gt;/);
    assert.doesNotMatch(usage.html, /onclick/);
    const meters = usage.querySelector('.usage-row-meters');
    const toggle = usage.querySelector('.usage-toggle');
    assert.equal(toggle.attrs['aria-expanded'], 'false');
    toggle.events.click();
    assert.equal(toggle.attrs['aria-expanded'], 'true');
    assert.equal(meters.style.display, 'block');
    assert.equal(meters.children.length, 1);
    const parent = meters.children[0];
    const children = parent.querySelector('.meter-node-children');
    assert.equal(children.children.length, 1);
    const child = children.children[0];
    assert.match(child.html, /width:25%/);
    const label = child.querySelector('.meter-node-label');
    const link = label.children[1];
    assert.equal(new URL(link.href, 'http://localhost').searchParams.get('from'), '1000');
    assert.equal(new URL(link.href, 'http://localhost').searchParams.get('meter'), 'child');
    assert.match(label.children[2].textContent, /sous-comptage/);
    const childToggle = child.querySelector('.meter-toggle');
    childToggle.events.click();
    assert.equal(childToggle.attrs['aria-expanded'], 'true');
});

test('progressive usage batches append without erasing earlier results', () => {
    const {render, Element} = setup();
    const root = new Element();
    const usage = {usage_name:'Water',unit:'m3',total:0,meters:[]};
    render(root, [usage], {from:0,to:1000});
    render(root, [usage], {from:0,to:1000}, true);
    assert.equal(root.children.length, 2);
    render(root, [], {from:0,to:1000});
    assert.equal(root.children.length, 0);
});

test('one usage displays every unit group and its meters without summing different units', () => {
    const {render, Element} = setup();
    const root = new Element();
    const parts = ['l', 'I', 'm3'].map((unit, index) => ({
        usage_id:'water', usage_name:'Eau', unit, total:index + 1,
        meters:[{meter_id:`meter-${index}`, meter_name:`Water ${index}`, total:index + 1, counted_in_total:true}],
    }));
    render(root, parts, {from:0,to:1000});
    assert.equal(root.children.length, 1);
    const usage = root.children[0];
    assert.match(usage.html, /1,0 l · 2,0 I · 3,0 m3/);
    const details = usage.querySelector('.usage-row-meters');
    assert.equal(details.children.length, 6);
    for (let i = 0; i < 3; i++) {
        assert.equal(details.children[i * 2].textContent, parts[i].unit);
        assert.equal(details.children[i * 2 + 1].querySelector('.meter-node-label').children[0].textContent, `Water ${i}`);
    }
});
