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
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const tree = require('../web/energy/meter-tree-model.js');
const meter = (id, parent = null, name = id) => ({ id, parent_meter_id: parent, name, usage_ids: ['u'], unit: 'kWh', enabled: true });

test('Les filtres conservent les ancêtres et comptent les descendants hors filtre', () => {
    const meters = [meter('general'), meter('etage', 'general'), meter('chauffage', 'etage'), meter('eclairage', 'etage'), meter('eau')];
    const model = tree.build(meters, [meters[2]]);
    const rows = tree.flatten(model, new Set(['general', 'etage']));
    assert.deepEqual(rows.map(row => row.id), ['general', 'etage', 'chauffage']);
    assert.deepEqual(rows.map(row => row.context), [true, true, false]);
    assert.equal(rows[0].descendants, 3); assert.equal(rows[0].hidden, 1);
    assert.equal(model.matched.size, 1);
});
test('Replier une branche masque ses lignes sans changer la filiation ni les comptes', () => {
    const meters = [meter('a'), meter('b', 'a'), meter('c', 'b')];
    const model = tree.build(meters, meters);
    assert.deepEqual(tree.flatten(model, new Set()).map(row => row.id), ['a']);
    assert.deepEqual(tree.flatten(model, new Set(['a'])).map(row => row.id), ['a', 'b']);
    assert.equal(model.descendants.get('a'), 2);
    assert.equal(meters[2].parent_meter_id, 'b');
});
test('Les parents manquants et cycles restent visibles sans modifier les données', () => {
    const meters = [meter('a', 'b'), meter('b', 'a'), meter('orphan', 'absent'), meter('self', 'self')];
    const model = tree.build(meters, meters);
    const rows = tree.flatten(model, new Set(meters.map(m => m.id)));
    assert.equal(rows.length, 4); assert.equal(new Set(rows.map(row => row.id)).size, 4);
    assert.equal(model.issues.get('orphan'), 'orphan');
    assert.equal(model.issues.get('self'), 'cycle');
    assert.equal(meters[0].parent_meter_id, 'b');
});
test('Les racines et les enfants sont triés et une recherche vide ne montre rien', () => {
    const meters = [meter('z'), meter('b', 'z', 'Étage 10'), meter('a', 'z', 'Étage 2'), meter('eau')];
    const model = tree.build(meters, meters);
    assert.deepEqual(tree.flatten(model, new Set(['z'])).map(row => row.id), ['eau', 'z', 'a', 'b']);
    assert.deepEqual(tree.flatten(tree.build(meters, []), new Set()), []);
});
test('Un arbre de dix mille niveaux reste parcourable sans récursion', () => {
    const meters = Array.from({ length: 10000 }, (_, i) => meter(String(i), i ? String(i - 1) : null));
    const model = tree.build(meters, [meters.at(-1)]);
    const rows = tree.flatten(model, new Set(meters.map(m => m.id)));
    assert.equal(rows.length, 10000); assert.equal(rows.at(-1).depth, 9999);
    assert.equal(rows[0].descendants, 9999);
});

function page(preference = null, storageError = false, request = async () => { throw Error("Requête inattendue"); }) {
    const elements = new Map();
    function element(tag = 'div') {
        const classes = new Set();
        const node = { tagName: tag.toUpperCase(), value: '', children: [], listeners: {}, attributes: {}, style: {}, dataset: {},
            classList: { toggle(name, yes) { if (yes) classes.add(name); else classes.delete(name); }, add(name) { classes.add(name); }, remove(name) { classes.delete(name); }, contains(name) { return classes.has(name); } },
            addEventListener(name, callback) { this.listeners[name] = callback; },
            setAttribute(name, value) { this.attributes[name] = value; },
            appendChild(child) { child.parentNode = this; this.children.push(child); }, append(...children) { this.children.push(...children); }, replaceChildren(...children) { this.children = [...children]; children.forEach(child => { child.parentNode = this; }); },
            remove() { if (this.parentNode) this.parentNode.children = this.parentNode.children.filter(child => child !== this); },
            focus() { document.activeElement = this; },
            querySelectorAll(selector) {
                return this.children.flatMap(child => [child, ...child.querySelectorAll('*')]).filter(child => {
                    if (selector === '[data-meter-toggle]') return Object.hasOwn(child.dataset, 'meterToggle');
                    if (selector === '[data-tree-write]') return Object.hasOwn(child.dataset, 'treeWrite');
                    if (selector === '[data-location-expand][aria-expanded="true"]') return child.attributes['aria-expanded'] === 'true';
                    if (selector === '.meter-tree-drop-target') return child.classList.contains('meter-tree-drop-target');
                    if (selector === 'details[open], select:focus') return (child.tagName === 'DETAILS' && child.open) || (child.tagName === 'SELECT' && document.activeElement === child);
                    return true;
                });
            },
            querySelector(selector) { return this.querySelectorAll(selector)[0] || null; },
            emit(name, event = {}) { return this.listeners[name]?.(event); },
        }; return node;
    }
    const document = { addEventListener() {}, createElement: element, getElementById(id) { if (!elements.has(id)) elements.set(id, element()); return elements.get(id); } };
    const saved = [];
    const window = { InstantServiceMeterCsv: require('../web/energy/meter-csv.js'), InstantServiceMeterTreeModel: tree, localStorage: {
        getItem() { if (storageError) throw Error('stockage indisponible'); return preference; },
        setItem(key, value) { if (storageError) throw Error('stockage indisponible'); saved.push(value); },
    } };
    const context = { document, window, fetch: async (url, options) => ({ ok: true, json: async () => request(url, JSON.parse(options.body)) }) };
    for (const file of ['meter-filters.js', 'meter-views.js', 'meter-tree-guides.js', 'meter-tree-operations.js', 'meter-tree-editors.js', 'meter-tree.js']) vm.runInNewContext(fs.readFileSync(`web/energy/${file}`, 'utf8'), context);
    return { window, document, get: id => document.getElementById(id), saved };
}
test('Le sélecteur affiche une seule vue, restaure la préférence et conserve les données externes', () => {
    const p = page('tree'); let changes = 0;
    const views = p.window.InstantServiceMeterViews.create({ onChange: () => changes++ });
    assert.equal(views.current(), 'tree');
    assert.equal(p.get('meterGridPanel').hidden, true); assert.equal(p.get('meterTreePanel').hidden, false);
    assert.equal(p.get('meterViewTree').attributes['aria-pressed'], 'true');
    p.get('meterViewGrid').emit('click');
    assert.equal(views.current(), 'grid'); assert.equal(p.get('meterTreePanel').hidden, true);
    assert.equal(p.get('meterGridPanel').hidden, false); assert.equal(changes, 1);
});
test('Le sélecteur reste utilisable sans stockage local', () => {
    const p = page(null, true);
    const views = p.window.InstantServiceMeterViews.create({ onChange() {} });
    p.get('meterViewTree').emit('click'); assert.equal(views.current(), 'tree');
});
test('Le rendu limite les lignes, préserve la sélection et désactive les ancêtres hors filtre', () => {
    const p = page(); const selected = new Set(['match']);
    const text = (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, key) => params[key]);
    const view = p.window.InstantServiceMeterTree.create({ text, getSelected: () => selected, setSelected: (id, yes) => yes ? selected.add(id) : selected.delete(id), selectVisible() {}, locationPath: id => id, edit() {} });
    const meters = [meter('parent'), meter('match', 'parent')];
    view.update(meters, [meters[1]], [{ id: 'u', name: '<script>usage</script>' }]);
    const rows = p.get('meterTreeBody').children;
    assert.equal(rows.length, 2);
    assert.equal(rows[0].children[0].children[0].disabled, true);
    assert.equal(rows[1].children[0].children[0].checked, true);
    assert.equal(rows[1].children[2].children[0].children[0].textContent, '<script>usage</script>');
    const many = Array.from({ length: 250 }, (_, i) => meter(String(i)));
    view.update(many, many, []);
    assert.equal(p.get('meterTreeBody').children.length, 200);
    assert.equal(p.get('meterTreeNext').disabled, false);
    p.get('meterTreeNext').emit('click');
    assert.equal(p.get('meterTreeBody').children.length, 50);
    assert.equal(p.get('meterTreeNext').disabled, true);
});

test('Les tracés prolongent les ancêtres et terminent la dernière fratrie par un coude', () => {
    const meters = [meter('root'), meter('a', 'root'), meter('a1', 'a'), meter('a2', 'a'), meter('b', 'root')];
    const rows = tree.flatten(tree.build(meters, meters), new Set(['root', 'a']));
    assert.equal(rows[1].last, false);
    assert.deepEqual(rows[2].ancestors, [true]);
    assert.equal(rows[2].last, false); assert.equal(rows[3].last, true);
    assert.equal(rows[4].last, true);
    const p = page();
    const cell = p.document.createElement('td');
    p.window.InstantServiceMeterTreeGuides.draw(cell, rows[3], false);
    const guides = cell.children[0];
    assert.equal(guides.attributes['aria-hidden'], 'true');
    assert.equal(guides.children[0].className, 'meter-tree-continuation');
    assert.equal(guides.children[1].className, 'meter-tree-branch meter-tree-last');
    const rootCell = p.document.createElement('td');
    p.window.InstantServiceMeterTreeGuides.draw(rootCell, rows[0], true);
    assert.equal(rootCell.children[0].children[0].className, 'meter-tree-stem');
});
test('Les coudes sont recalculés sur les enfants conservés par le filtre', () => {
    const meters = [meter('root'), meter('a', 'root'), meter('b', 'root')];
    const rows = tree.flatten(tree.build(meters, [meters[1]]), new Set(['root']));
    assert.equal(rows[1].id, 'a'); assert.equal(rows[1].last, true);
});

test('Isoler une branche retire les autres filtres et inclut tous ses descendants', () => {
    const p = page(); let changes = 0;
    const text = (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, key) => params[key]);
    const filters = p.window.InstantServiceMeterFilters.create({ element: p.get, text, locationPath: id => id, onChange: () => changes++ });
    for (const id of ['Search', 'Usage', 'Location', 'Status', 'Role']) p.get(`meterFilter${id}`).value = 'filtre';
    filters.isolate('parent');
    assert.equal(changes, 1); assert.equal(filters.branch(), 'parent');
    for (const id of ['Search', 'Usage', 'Location', 'Status', 'Role']) assert.equal(p.get(`meterFilter${id}`).value, '');
    const meters = [meter('grandparent'), meter('parent', 'grandparent'), meter('a', 'parent'), meter('b', 'parent'), meter('grandchild', 'a'), meter('outside')]
        .map(m => ({ ...m, kind: { Cumulative: { context_path: 'p' } } }));
    const visible = filters.update(meters, [], [{ id: 'u', name: 'Usage' }]);
    assert.deepEqual(Array.from(visible, m => m.id), ['parent', 'a', 'b', 'grandchild']);
    assert.equal(p.get('meterBranchScope').hidden, false);
    assert.match(p.get('meterBranchLabel').textContent, /parent/);
    const rows = tree.flatten(tree.build(meters, visible, filters.branch()), new Set(visible.map(m => m.id)));
    assert.equal(rows[0].id, 'parent'); assert.equal(rows[0].depth, 0);
    assert.equal(rows[0].issue, undefined);
    assert.equal(rows.some(row => row.id === 'grandparent'), false);
    p.get('meterFilterSearch').value = 'a';
    p.get('meterBranchClear').emit('click');
    assert.equal(filters.branch(), ''); assert.equal(p.get('meterFilterSearch').value, '');
    assert.equal(filters.update(meters, [], []).length, meters.length);
});
test('Le périmètre isolé peut ensuite être filtré et réinitialisé normalement', () => {
    const { filterMeters, subtreeIds } = require('../web/energy/meter-filters.js');
    const meters = [meter('p'), meter('a', 'p'), meter('b', 'p'), meter('external')]
        .map(m => ({ ...m, kind: { Power: { context_path: 'p' } } }));
    assert.deepEqual(filterMeters(meters, [], { branch: 'p', search: 'a' }).map(m => m.id), ['a']);
    const cycle = [meter('a', 'b'), meter('b', 'a')];
    assert.deepEqual([...subtreeIds(cycle, 'a')].sort(), ['a', 'b']);
});
test('Le bouton d’isolation reste disponible si le filtre masque tous les enfants', () => {
    const p = page(); let isolated = null;
    const view = p.window.InstantServiceMeterTree.create({ text: (key, fallback) => fallback, getSelected: () => new Set(), setSelected() {}, selectVisible() {}, locationPath: id => id, edit() {}, isolate: id => { isolated = id; } });
    const meters = [meter('p'), meter('a', 'p')];
    view.update(meters, [meters[0]], []);
    const row = p.get('meterTreeBody').children[0];
    const actions = row.children.at(-1).children;
    assert.equal(actions.length, 2); actions[1].emit('click'); assert.equal(isolated, 'p');
});

test('Les dépendances de la vue sont versionnées ensemble pour éviter les mélanges en cache', () => {
    const html = fs.readFileSync('web/energy/index.html', 'utf8');
    const names = ['app.js', 'meter-filters.js', 'meter-views.js', 'meter-tree.js', 'meter-tree-model.js', 'meter-tree-guides.js', 'meter-tree-i18n.js', 'meter-tree.css', 'meter-tree-operations.js', 'meter-tree-editors.js'];
    const versions = names.map(name => {
        const url = Array.from(html.matchAll(/(?:src|href)="([^"]+)"/g), match => match[1]).find(url => url.startsWith(`/energy/${name}?`));
        assert.ok(url, `${name} doit être versionné`);
        return new URL(url, 'http://localhost').searchParams.get('v');
    });
    assert.equal(new Set(versions).size, 1);
});
test('Le raccordement filtre et arborescence affiche les compteurs à plusieurs niveaux', () => {
    const p = page();
    const text = (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, key) => params[key]);
    const filters = p.window.InstantServiceMeterFilters.create({ element: p.get, text, locationPath: id => id, onChange() {} });
    const view = p.window.InstantServiceMeterTree.create({ text, getSelected: () => new Set(), setSelected() {}, selectVisible() {}, locationPath: id => id, edit() {}, isolate: id => filters.isolate(id) });
    const meters = [meter('root'), meter('parent', 'root'), meter('child', 'parent')].map(m => ({ ...m, kind: { Power: { context_path: 'p' } } }));
    view.update(meters, filters.update(meters, [], []), [], filters.branch() || null);
    assert.equal(p.get('meterTreeBody').children.length, 2);
    filters.isolate('parent');
    view.update(meters, filters.update(meters, [], []), [], filters.branch() || null);
    assert.equal(p.get('meterTreeBody').children.length, 2);
    assert.match(p.get('meterTreeBody').children[0].children[1].children[0].children.at(-1).textContent, /parent/);
});

function editablePage() {
    const requests = [];
    const p = page(null, false, async (url, payload) => {
        requests.push({ url, payload });
        return { valid: false, changes: [], diagnostics: [{ level: 'error', code: 'TEST_STOP', message: 'Validation simulée sans écriture' }] };
    });
    const meters = [meter('root'), meter('parent', 'root'), meter('child', 'parent'), meter('target')];
    const selected = new Set(['parent']);
    const text = (key, fallback, params = {}) => fallback.replace(/\{(\w+)\}/g, (_, key) => params[key]);
    let treeView;
    const editor = p.window.InstantServiceMeterTreeEditors.create({ text, getMeters: () => meters, getUsages: () => [{ id: 'u', name: 'Usage' }, { id: 'v', name: 'Autre usage' }], getLocations: () => [{ id: 'location', name: 'Étage' }], getSelected: () => selected,
        selectOnly: id => { selected.clear(); selected.add(id); }, locationPath: id => id, reload: async () => {}, reveal: id => treeView.reveal(id),
    });
    treeView = p.window.InstantServiceMeterTree.create({ text, editor, getSelected: () => selected, setSelected() {}, selectVisible() {}, locationPath: id => id, edit() {}, isolate() {} });
    editor.refresh(); treeView.update(meters, meters, [{ id: 'u', name: 'Usage' }]);
    return { ...p, editor, treeView, meters, selected, requests };
}
test('Les contrôles en ligne et le déplacement clavier sont raccordés sans dialogue', async () => {
    const p = editablePage();
    const rootRow = p.get('meterTreeBody').children[0];
    const name = rootRow.children[1].children[0];
    const handle = name.children.at(-1);
    assert.equal(handle.draggable, true); assert.equal(handle.disabled, false);
    handle.emit('click');
    assert.deepEqual([...p.selected], ['root']);
    assert.equal(p.document.activeElement, p.get('meterTreeParentTarget'));
    rootRow.children[3].children[0].emit('click');
    const location = rootRow.children[3].children[0];
    assert.equal(location.tagName, 'SELECT'); assert.equal(location.children.length, 2);
    location.value = 'location'; await location.emit('change');
    assert.match(p.requests[0].payload.csv, /id;location_id/);
    assert.match(p.requests[0].payload.csv, /root;location/);
    assert.equal(p.requests.length, 1);
});
test('Les usages multiples sont validés explicitement et conservent au moins un usage', async () => {
    const p = editablePage();
    const row = p.get('meterTreeBody').children[0];
    const details = row.children[2].children.at(-1);
    details.open = true; details.emit('toggle');
    const choices = details.children[1];
    choices.children[1].children[0].checked = true;
    await choices.children.at(-1).emit('click');
    assert.match(p.requests[0].payload.csv, /root;u\|v/);
    const bulk = p.get('meterTreeBulkUsages').children[0];
    bulk.open = true; bulk.emit('toggle');
    await bulk.children[1].children.at(-1).emit('click');
    assert.equal(p.requests.length, 1);
    assert.match(p.get('meterTreeWriteStatus').textContent, /au moins un usage/);
});
test('Le glisser-déposer refuse les cycles et transmet seulement le compteur déplacé', async () => {
    const p = editablePage(); p.get('meterTreeExpandAll').emit('click');
    const rows = p.get('meterTreeBody').children;
    const parent = rows[1], child = rows[2], target = rows[3];
    let prevented = 0;
    const event = { preventDefault() { prevented++; }, dataTransfer: { setData() {}, dropEffect: '', effectAllowed: '' } };
    parent.children[1].children[0].children.at(-1).emit('dragstart', event);
    child.emit('dragover', event);
    assert.equal(prevented, 0); assert.equal(event.dataTransfer.dropEffect, 'none');
    target.emit('dragover', event); assert.equal(prevented, 1);
    assert.equal(target.classList.contains('meter-tree-drop-target'), true);
    target.emit('drop', event);
    await new Promise(resolve => setImmediate(resolve));
    assert.match(p.requests[0].payload.csv, /parent;target/);
    assert.doesNotMatch(p.requests[0].payload.csv, /child;/);
});
