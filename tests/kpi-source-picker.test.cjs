const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function setup() {
    class Element {
        constructor(tag) { this.tag = tag; this.children = []; this.style = {}; this.events = {}; this.attrs = {}; this.value = ''; this.classList = { toggle() {} }; }
        append(...items) { this.children.push(...items); }
        appendChild(item) { this.append(item); }
        replaceChildren() { this.children = []; }
        setAttribute(key, value) { this.attrs[key] = value; }
        addEventListener(key, fn) { this.events[key] = fn; }
        focus() { this.focused = true; }
        showModal() { this.open = true; }
        close() { this.open = false; this.events.close?.(); }
        remove() { this.removed = true; }
    }
    const body = new Element('body');
    const window = { InstantServiceMeterTreeModel: require('../web/energy/meter-tree-model.js') };
    vm.runInNewContext(fs.readFileSync('web/energy/meter-tree-guides.js', 'utf8'), {
        window, document: { createElement: tag => new Element(tag) },
    });
    vm.runInNewContext(fs.readFileSync('web/energy/kpi/source-picker.js', 'utf8'), {
        window, document: { body, createElement: tag => new Element(tag) },
    });
    const all = node => [node, ...node.children.flatMap(all)];
    return { open: window.InstantServiceKpiSourcePicker.open, body, all };
}
const text = (_key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, key) => params[key]);
const meter = (id, parent, description = '') => ({ id, name: id, description, parent_meter_id: parent, enabled: true, unit: 'l', kind: { Cumulative: { context_path: id } } });

test('meter search reveals nested matches by description and selects the exact reference', () => {
    const p = setup(); let selected;
    const meters = [meter('root'), meter('floor', 'root'), meter('child', 'floor', 'Eau adoucie'), meter('other')];
    p.open({ type: 'meter', text, current: 'child', state: { meters: () => meters, config: () => ({indicators: [], categories: []}), editingId: () => 'new' }, onSelect: item => selected = item });
    const dialog = p.body.children[0];
    assert.equal(dialog.open, true);
    const search = p.all(dialog).find(node => node.type === 'search');
    assert.equal(search.focused, true);
    search.value = 'adoucie'; search.events.input();
    const buttons = p.all(dialog).filter(node => node.className?.includes('kpi-source-choice'));
    assert.equal(buttons.length, 3);
    assert.ok(p.all(dialog).some(node => node.className === 'meter-tree-guides'));
    assert.equal(p.all(dialog).find(node => node.attrs.role === 'status').textContent, '1 source(s) disponible(s)');
    const child = buttons.find(node => node.attrs['aria-pressed'] === 'true');
    child.events.click();
    assert.equal(selected.id, 'child');
    assert.equal(dialog.removed, true);
});

test('KPI categories exclude the edited KPI and all its transitive dependents', () => {
    const p = setup();
    const indicators = [
        {id:'edited', name:'Edited'},
        {id:'dependent', name:'Dependent', inputs:[{type:'kpi',kpi_id:'edited'}]},
        {id:'transitive', name:'Transitive', inputs:[{type:'kpi',kpi_id:'dependent'}]},
        {id:'safe',name:'Safe',category_id:'water',unit:'l'},
    ];
    p.open({type:'kpi',text,state:{meters:()=>[],config:()=>({indicators,categories:[{id:'water',name:'Water'}]}),editingId:()=> 'edited'},onSelect() {}});
    const dialog = p.body.children[0];
    const buttons = p.all(dialog).filter(node => node.className?.includes('kpi-source-choice'));
    assert.equal(buttons.length, 1);
    assert.equal(buttons[0].children[0].textContent, 'Safe (l)');
    assert.equal(p.all(dialog).find(node => node.tag === 'summary').textContent, 'Water');
    const search = p.all(dialog).find(node => node.type === 'search');
    search.value = 'absent'; search.events.input();
    assert.equal(p.all(dialog).filter(node => node.className?.includes('kpi-source-choice')).length, 0);
});

test('KPI translation helper substitutes source count in French fallback and translations', () => {
    const code = fs.readFileSync('web/energy/kpi.js', 'utf8');
    const helper = code.match(/const text = [\s\S]*?;/)[0];
    for (const language of [undefined, {tr: () => '{count} available sources'}]) {
        const context = {window: {InstantServiceI18n: language}};
        const result = vm.runInNewContext(`${helper}\ntext('kpi.sourceMatches', '{count} source(s) disponible(s)', {count: 42})`, context);
        assert.match(result, /^42 /);
        assert.doesNotMatch(result, /\{count\}/);
    }
});
