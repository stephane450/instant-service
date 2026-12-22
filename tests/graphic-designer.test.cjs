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
const GraphicDesigner = require('../web/viewer/designer/designer.js');
global.ViewSymbolEngine = require('../web/viewer/symbol-engine.js');
const fs = require('node:fs');
const vm = require('node:vm');
const DesignerGeometry = require('../web/viewer/designer/designer-geometry.js');
const DesignerStyles = require('../web/viewer/designer/designer-styles.js');
const DesignerLibrary = require('../web/viewer/designer/designer-library.js');
const DesignerLibraryPanel = require('../web/viewer/designer/designer-library-panel.js');
const DesignerCatalogSearch = require('../web/viewer/designer/designer-catalog-search.js');
const DesignerFaceplates = require('../web/viewer/faceplates.js');
const DesignerPropertiesPanel = require('../web/viewer/designer/designer-properties.js');
const DesignerSymbolProperties = require('../web/viewer/designer/designer-symbol-properties.js');
const DesignerFaceplateEditor = require('../web/viewer/designer/designer-faceplate-editor.js');
const DesignerVariablePicker = require('../web/viewer/designer/designer-variable-picker.js');
const DesignerColorBindings = require('../web/viewer/designer/designer-color-bindings.js');

test('variable picker searches paths and types and inserts without discarding the expression', () => {
    const variables = [{ path: 'plant.temperature', field_type: 'real' }, { path: 'plant.running', field_type: 'bool' }];
    assert.deepEqual(DesignerVariablePicker.filter(variables, ' plant real '), [variables[0]]);
    assert.deepEqual(DesignerVariablePicker.filter(variables, 'missing'), []);
    assert.equal(DesignerVariablePicker.insert(' * 2', 'plant.temperature', 0, 0), 'plant.temperature * 2');
    assert.equal(DesignerVariablePicker.insert('old * 2', 'plant.temperature', 0, 3), 'plant.temperature * 2');
    const tree = DesignerVariablePicker.tree([...variables, { path: 'plant.pump.speed', field_type: 'real' },
        { path: 'props.value', field_type: 'number' }]);
    assert.deepEqual([...tree.keys()], ['plant', 'props']);
    assert.equal(tree.get('plant').children.get('pump').children.get('speed').variable.path, 'plant.pump.speed');
    assert.equal(tree.get('props').children.get('value').variable.field_type, 'number');
});

test('variable picker pins this first and alphabetizes all other entries and relative fields', () => {
    const roots = DesignerVariablePicker.tree([
        { path: 'zebra.value' }, { path: 'this.zebra' }, { path: 'alpha' },
        { path: 'props.level' }, { path: 'this.alpha' }, { path: 'beta.value' }
    ]);
    assert.deepEqual([...roots.values()].sort(DesignerVariablePicker.compareNodes).map(node => node.path),
        ['this', 'alpha', 'beta', 'props', 'zebra']);
    assert.deepEqual([...roots.get('this').children.values()].sort(DesignerVariablePicker.compareNodes).map(node => node.label),
        ['alpha', 'zebra']);
    const nested = DesignerVariablePicker.tree([{ path: 'plant.this.value' }, { path: 'plant.alpha' }]);
    assert.deepEqual([...nested.get('plant').children.values()].sort(DesignerVariablePicker.compareNodes).map(node => node.label),
        ['alpha', 'this']);
});

test('faceplates decorate their source graphic and inject typed paths without mutating the definition', () => {
    const view = { name: 'pump-symbol', library: 'project', title: 'Pump' };
    const faceplate = { id: 'pump-compact', name: 'Pompe compacte', template: 'Pump',
        symbolName: 'pump-symbol', symbolLibrary: 'project',
        mappings: [{ templateField: 'running', shapeId: 'lamp', property: 'fill' }] };
    const [decorated] = DesignerFaceplates.decorateViews([view], [faceplate]);
    assert.equal(decorated.faceplateLabel, 'Pompe compacte : Pump');
    assert.equal(DesignerFaceplates.forView(view, [faceplate]), faceplate);

    const source = [{ id: 'group', type: 'group', shapes: [{ id: 'lamp', type: 'ellipse', bindings: { opacity: { variable: 'base.opacity' } } }] }];
    const expanded = DesignerFaceplates.applyMappings(source, faceplate.mappings, 'pump');
    assert.deepEqual(expanded[0].shapes[0].bindings, {
        opacity: { variable: 'base.opacity' }, fill: { type: 'direct', variable: 'pump.running' }
    });
    assert.deepEqual(source[0].shapes[0].bindings, { opacity: { variable: 'base.opacity' } });
});

test('faceplate templates expose native leaf fields through references and matching instances', () => {
    const templates = [
        { name: 'Pump', is_builtin: false, fields: [{ name: 'active', field_type: 'bool' }, { name: 'motor', field_type: 'Motor' }] },
        { name: 'Motor', is_builtin: false, fields: [{ name: 'speed', field_type: 'float' }] },
        { name: 'Builtin', is_builtin: true, fields: [] }
    ];
    assert.deepEqual(DesignerFaceplates.fieldsForTemplate(templates, 'Pump'), [
        { path: 'active', fieldType: 'bool' }, { path: 'motor.speed', fieldType: 'float' }
    ]);
    assert.deepEqual(DesignerFaceplates.templateInstances({
        global_instances: [{ name: 'plant.pump1', template: 'Pump' }, { name: 'plant.motor1', template: 'Motor' }],
        global_sections: [{ name: 'plant', instances: [{ name: 'pump1', template: 'Pump' }] }]
    }, 'Pump'), [{ path: 'pump1', template: 'Pump' }]);
    assert.deepEqual(DesignerFaceplates.compatibleProperties('bool', ['checked', 'opacity', 'fill']), ['checked']);
    assert.deepEqual(DesignerFaceplates.compatibleProperties('float', ['checked', 'opacity', 'text']), ['opacity', 'text']);
    assert.deepEqual(DesignerFaceplates.compatibleProperties('string', ['fill', 'width']), ['fill']);
});

test('faceplate creation starts from templates, including those without associated graphics', () => {
    const pump = { name: 'Pump', is_builtin: false };
    const motor = { name: 'Motor', is_builtin: false };
    const compact = { id: 'compact', template: 'Pump' };
    const detailed = { id: 'detailed', template: 'Pump' };
    assert.deepEqual(DesignerFaceplateEditor.creationGroups([pump, motor, { name: 'bool', is_builtin: true }],
        [compact, detailed, { id: 'other', template: 'Other' }]), [
        { template: motor, faceplates: [] }, { template: pump, faceplates: [compact, detailed] }
    ]);
});

test('faceplate creation can use a blank graphic even when entered from an existing view', async () => {
    const source = { name: 'existing', library: 'project' };
    const definition = { id: 'new-pump', name: 'New Pump', template: 'Pump', symbolName: 'new-pump', symbolLibrary: 'project', mappings: [] };
    const calls = [];
    const editor = new DesignerFaceplateEditor({
        availableViews: [source], updateViewsList: async () => {},
        getFaceplateClient: () => ({ metadata: async () => [{ name: 'Pump', is_builtin: false }],
            save: async item => calls.push(['definition', item]) }),
        getLibraryClient: () => ({ saveView: async (filename, content, overwrite) => {
            calls.push(['graphic', filename, content.shapes, overwrite]);
            return { ok: true, json: async () => ({ success: true }) };
        } })
    });
    editor.requestDefinition = async () => definition;
    editor.open = async id => { calls.push(['open', id]); return true; };
    assert.equal(await editor.createFromView(source), true);
    assert.deepEqual(calls, [['graphic', 'new-pump.json', [], false], ['definition', definition], ['open', 'new-pump']]);
});

test('faceplate template explorer opens an attached faceplate without creating a definition', async () => {
    const editor = new DesignerFaceplateEditor({ availableViews: [], updateViewsList: async () => {},
        getFaceplateClient: () => ({ metadata: async () => [{ name: 'Pump', is_builtin: false }] }) });
    editor.requestDefinition = async () => ({ openId: 'existing-pump' });
    let opened;
    editor.open = async id => { opened = id; return true; };
    assert.equal(await editor.createFromView(), true);
    assert.equal(opened, 'existing-pump');
});

test('faceplate explorer groups compatible graphics and instances by template', () => {
    const pump = { name: 'pump', faceplate: { template: 'Pump' } };
    const compact = { name: 'compact', faceplate: { template: 'Pump' } };
    const motor = { name: 'motor', faceplate: { template: 'Motor' } };
    const groups = DesignerFaceplateEditor.placementGroups([pump, compact, motor, { name: 'plain' }], {
        global_instances: [{ name: 'pump1', template: 'Pump' }, { name: 'motor1', template: 'Motor' }]
    }, 'motor');
    assert.deepEqual(groups, [{ template: 'Pump', instances: [{ path: 'pump1', template: 'Pump' }], views: [pump, compact] }]);
    assert.deepEqual(DesignerFaceplateEditor.placementGroups([motor], {}, ''), [
        { template: 'Motor', instances: [], views: [motor] }
    ]);
});

test('faceplate editor exposes an edit action and replaces an existing binding mapping', async () => {
    const editor = new DesignerFaceplateEditor({ getBindableProperties: () => ['fill', 'stroke'] });
    const shape = { id: 'lamp', type: 'ellipse' };
    editor.fields = [{ path: 'running', fieldType: 'string' }];
    editor.definition = { mappings: [{ templateField: 'running', shapeId: 'lamp', property: 'fill' }] };
    const html = editor.mappingEditor(shape, ['fill', 'stroke']);
    assert.match(html, /data-faceplate-edit="0"/);
    assert.match(html, /data-faceplate-unmap="0"/);
    let saved;
    editor.persistMappings = async mappings => { saved = mappings; };
    await editor.addMapping(shape, 'running', 'stroke', 0);
    assert.deepEqual(saved, [{ templateField: 'running', shapeId: 'lamp', property: 'stroke' }]);
});

test('faceplate mapping edit button loads the current values and updates the same row', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    global.document = { createElement: () => ({}) };
    const input = () => ({ value: '', textContent: '', hidden: true, disabled: false, dataset: {}, children: [], listeners: {},
        addEventListener(name, listener) { this.listeners[name] = listener; },
        replaceChildren(...children) { this.children = children; if (!children.some(child => child.value === this.value)) this.value = children[0]?.value || ''; } });
    const fieldSelect = input();
    const propertySelect = input();
    const addButton = input();
    const cancelButton = input();
    const editButton = input();
    editButton.dataset.faceplateEdit = '0';
    const panel = {
        querySelector(selector) {
            return { '#faceplate-field': fieldSelect, '#faceplate-property': propertySelect,
                '#faceplate-add-mapping': addButton, '#faceplate-cancel-mapping': cancelButton }[selector] || null;
        },
        querySelectorAll(selector) { return selector === '[data-faceplate-edit]' ? [editButton] : []; }
    };
    const shape = { id: 'lamp', type: 'ellipse' };
    const editor = new DesignerFaceplateEditor({ getBindableProperties: () => ['fill', 'stroke'] });
    editor.fields = [{ path: 'running', fieldType: 'string' }];
    editor.definition = { mappings: [{ templateField: 'running', shapeId: 'lamp', property: 'fill' }] };
    let update;
    editor.addMapping = async (...args) => { update = args; };
    editor.setupMappingEditor(panel, shape, ['fill', 'stroke']);
    editButton.listeners.click();
    assert.equal(fieldSelect.value, 'running');
    assert.equal(propertySelect.value, 'fill');
    assert.equal(addButton.textContent, 'Mettre à jour');
    addButton.listeners.click();
    assert.deepEqual(update, [shape, 'running', 'fill', 0]);
});

test('faceplate instance can be changed without modifying its definition', async () => {
    const definition = { id: 'pump-faceplate', template: 'Pump' };
    const calls = { saves: 0, renders: 0, panels: 0, statuses: [] };
    const designer = {
        availableFaceplates: [definition],
        saveState() { calls.saves++; },
        render() { calls.renders++; },
        updatePropertiesPanel() { calls.panels++; },
        updateStatus(message) { calls.statuses.push(message); }
    };
    const editor = new DesignerFaceplateEditor(designer);
    editor.chooseInstance = async selected => {
        assert.equal(selected, definition);
        return 'pump_backup';
    };
    const shape = { id: 'pump-symbol', faceplateId: definition.id, faceplateInstancePath: 'pump' };
    assert.equal(await editor.changeInstance(shape), true);
    assert.equal(shape.faceplateInstancePath, 'pump_backup');
    assert.deepEqual(calls, { saves: 1, renders: 1, panels: 1, statuses: ['Faceplate lié à pump_backup'] });
    assert.equal(definition.template, 'Pump');
});

test('symbol engine applies a faceplate mapping when expanding its associated symbol', async () => {
    const faceplate = { id: 'pump-compact', name: 'Pompe compacte', template: 'Pump',
        symbolName: 'pump-symbol', symbolLibrary: 'project',
        mappings: [{ templateField: 'running', shapeId: 'lamp', property: 'fill' }] };
    const view = { name: 'pump-symbol', width: 100, height: 60, shapes: [
        { id: 'lamp', type: 'ellipse', x: 10, y: 10, rx: 8, ry: 8, fill: '#888888' }
    ] };
    const fetcher = async url => url === '/api/faceplates'
        ? { ok: true, json: async () => [faceplate] }
        : { ok: true, json: async () => view };
    const engine = new ViewSymbolEngine(fetcher);
    const instance = { id: 'faceplate', type: 'symbol', viewName: 'pump-symbol',
        faceplateId: faceplate.id, faceplateInstancePath: 'pump', x: 0, y: 0, width: 100, height: 60 };
    await engine.loadSymbols([instance]);
    const expanded = engine.expandShapes([instance])[0];
    assert.deepEqual(expanded.shapes[0].bindings.fill, { type: 'direct', variable: 'pump.running' });
});

test('faceplate insertion stores the selected instance path and cannot be dragged as a plain view', async () => {
    const designer = makeDesigner();
    designer.symbolEngine.loadFaceplates = async () => {};
    designer.symbolEngine.loadView = async name => ({ name, width: 220, height: 110 });
    designer.snapPointToGrid = (x, y) => ({ x, y });
    designer.generateShapeName = () => 'symbol0';
    designer.selectShape = shape => { designer.selectedShape = shape; designer.selectedShapes = [shape]; };
    designer.selectTool = tool => { designer.currentTool = tool; };
    const inserted = await designer.insertSymbolAt({ x: 40, y: 60 }, {
        name: 'FaceplatePump', faceplateId: 'pump-faceplate-demo', faceplateInstancePath: 'pump'
    });
    assert.equal(inserted, true);
    assert.equal(designer.shapes[0].faceplateId, 'pump-faceplate-demo');
    assert.equal(designer.shapes[0].faceplateInstancePath, 'pump');

    let prevented = false;
    assert.equal(designer.startViewDrag({ preventDefault() { prevented = true; }, dataTransfer: {} }, {
        name: 'FaceplatePump', faceplate: { id: 'pump-faceplate-demo' }
    }), false);
    assert.equal(prevented, true);
});

test('variable picker keyboard traversal excludes descendants of collapsed branches even with layout rectangles', () => {
    const folder = { tagName: 'DETAILS', open: false, parentElement: null };
    const summary = { parentElement: folder, getClientRects: () => [{}] };
    folder.firstElementChild = summary;
    const leaf = { parentElement: folder, getClientRects: () => [{}] };
    assert.equal(DesignerVariablePicker.isVisible(summary), true);
    assert.equal(DesignerVariablePicker.isVisible(leaf), false);
    folder.open = true;
    assert.equal(DesignerVariablePicker.isVisible(leaf), true);
    const nested = { tagName: 'DETAILS', open: true, parentElement: folder };
    const nestedSummary = { parentElement: nested, getClientRects: () => [{}] };
    nested.firstElementChild = nestedSummary;
    folder.open = false;
    assert.equal(DesignerVariablePicker.isVisible(nestedSummary), false);
});

test('designer keeps the state bar stylesheet import before every CSS rule', () => {
    const stylesheet = fs.readFileSync(require.resolve('../web/viewer/designer.css'), 'utf8');
    assert.ok(stylesheet.trimStart().startsWith("@import url('view-tabs.css');"));
});

test('symbol property declarations and instance expressions survive serialization, state changes and undo', async () => {
    const designer = makeDesigner();
    Object.assign(designer, { history: [], historyIndex: -1, maxHistory: 50,
        saveState: GraphicDesigner.prototype.saveState, selectedShape: null,
        selectTool() {}, updateGroupButtons() {} });
    designer.saveState();
    designer.propertyDefinitions = [{ name: 'value', type: 'number', defaultExpression: '0' }];
    designer.shapes.push({ id: 'instance', type: 'symbol', viewName: 'Gauge', propertyExpressions: { value: 'plant.value * 2' } });
    designer.saveState();
    const data = JSON.parse(JSON.stringify(designer.getViewData()));
    assert.deepEqual(data.propertyDefinitions, designer.propertyDefinitions);
    assert.deepEqual(data.shapes[0].propertyExpressions, { value: 'plant.value * 2' });
    data.propertyDefinitions[0].name = 'copy';
    assert.equal(designer.propertyDefinitions[0].name, 'value');
    designer.propertyDefinitions[0].defaultExpression = '10';
    designer.saveState();
    designer.undo();
    assert.equal(designer.propertyDefinitions[0].defaultExpression, '0');
    designer.undo();
    assert.deepEqual(designer.propertyDefinitions, []);
    assert.equal(designer.getViewData().propertyDefinitions, undefined);
    designer.redo();
    assert.equal(designer.propertyDefinitions[0].name, 'value');
    assert.equal(designer.shapes[0].propertyExpressions.value, 'plant.value * 2');
    designer.getTabsController().model.add('Autre');
    designer.getTabsController().activate('main');
    assert.equal(designer.propertyDefinitions[0].name, 'value');
    designer.confirmViewReplacement = async () => true;
    await designer.newView();
    assert.deepEqual(designer.propertyDefinitions, []);
});

test('dedicated property panel validates declarations and edits only instance overrides', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const elements = new Map();
    function element(tagName) {
        return { tagName, children: [], listeners: {}, attributes: {}, value: '', validation: '',
            set id(value) { this._id = value; elements.set(value, this); },
            get id() { return this._id; },
            appendChild(child) { this.children.push(child); },
            append(...children) { this.children.push(...children); },
            setAttribute(name, value) { this.attributes[name] = value; },
            addEventListener(name, callback) { this.listeners[name] = callback; },
            setCustomValidity(message) { this.validation = message; },
            reportValidity() { this.reported = true; }
        };
    }
    global.document = { createElement: element };
    const designer = makeDesigner();
    designer.propertyDefinitions = [{ name: 'value', type: 'number', defaultExpression: '1' }];
    let saves = 0;
    designer.saveState = () => { saves++; };
    const panel = new DesignerSymbolProperties(designer);
    const root = element('div');
    panel.renderDefinitions(root);
    const name = elements.get('symbol-property-name-0');
    name.value = 'invalid.name';
    name.listeners.change();
    assert.match(name.validation, /invalide/);
    assert.equal(designer.propertyDefinitions[0].name, 'value');
    assert.equal(saves, 0);
    name.value = 'pressure';
    name.listeners.input();
    name.listeners.change();
    assert.equal(designer.propertyDefinitions[0].name, 'pressure');
    assert.equal(saves, 1);
    const source = { propertyDefinitions: [{ name: 'value', type: 'number', defaultExpression: '10' }] };
    designer.symbolEngine.views.set('Gauge', source);
    const instance = { id: 'gauge', type: 'symbol', viewName: 'Gauge' };
    panel.renderInstance(root, instance);
    let input = elements.get('symbol-property-expression-0');
    assert.equal(input.placeholder, '10');
    assert.equal(input.autocomplete, 'off');
    assert.equal(input.attributes.list, undefined);
    assert.equal(instance.propertyExpressions, undefined);
    input.value = 'plant.value * 2';
    input.listeners.change();
    assert.equal(instance.propertyExpressions.value, 'plant.value * 2');
    assert.equal(source.propertyDefinitions[0].defaultExpression, '10');
    panel.renderInstance(root, instance);
    const group = root.children.at(-1);
    const row = group.children.find(child => child.children?.some(item => item.id === 'symbol-property-expression-0'));
    const reset = row.children.at(-1);
    assert.equal(reset.children[0].src, 'icons/undo.svg');
    reset.listeners.click();
    assert.equal(instance.propertyExpressions, undefined);
    assert.equal(saves, 3);
    designer.selectedShape = instance;
    designer.bindableVariables = [{ path: 'plant.value', field_type: 'real' }];
    panel.renderInstance(root, instance);
    input = elements.get('symbol-property-expression-0');
    input.value = ' * 2';
    input.selectionStart = 0;
    input.selectionEnd = 0;
    global.document.activeElement = input;
    const browseRow = root.children.at(-1).children.find(child => child.children?.some(item => item === input));
    const browse = browseRow.children.at(-2);
    assert.equal(browse.children[0].src, 'icons/folder-input.svg');
    const picker = context.mock.method(DesignerVariablePicker, 'choose', async () => null);
    await browse.listeners.click();
    assert.equal(instance.propertyExpressions, undefined);
    assert.equal(saves, 3);
    picker.mock.mockImplementation(async variables => {
        assert.equal(variables.find(variable => variable.path === 'plant.value').path, 'plant.value');
        return 'plant.value';
    });
    await browse.listeners.click();
    assert.equal(instance.propertyExpressions.value, 'plant.value * 2');
    assert.equal(saves, 4);
    picker.mock.mockImplementation(async () => {
        designer.selectedShape = null;
        return 'plant.other';
    });
    await browse.listeners.click();
    assert.equal(instance.propertyExpressions.value, 'plant.value * 2');
    assert.equal(saves, 4);

});

test('symbol state rules edit expressions and preserve the manual state', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const elements = new Map();
    const element = tagName => ({ tagName, children: [], listeners: {}, value: '', isConnected: true, classList: { add() {} },
        set id(value) { this._id = value; elements.set(value, this); }, get id() { return this._id; },
        appendChild(child) { this.children.push(child); child.parentElement = this; },
        append(...children) { children.forEach(child => this.appendChild(child)); },
        setAttribute() {}, addEventListener(name, callback) { this.listeners[name] = callback; } });
    global.document = { createElement: element };
    const designer = makeDesigner();
    const source = { name: 'Indicator', defaultTabId: 'normal', tabs: [
        { id: 'normal', name: 'Normal', shapes: [] }, { id: 'fault', name: 'Alarme', shapes: [] }
    ] };
    const instance = { id: 'indicator', type: 'symbol', viewName: 'Indicator', tabId: 'normal',
        bindings: { opacity: { variable: 'plant.opacity' } } };
    designer.selectedShape = instance;
    let saves = 0;
    designer.saveState = () => { saves++; };
    const owner = new DesignerPropertiesPanel(designer);
    const container = element('div');
    owner.renderSymbolTabSelector(container, instance, source);
    assert.ok(owner.getBindableProperties(instance).includes('tabId'));
    assert.deepEqual(DesignerFaceplates.compatibleProperties('string', ['tabId']), ['tabId']);
    const group = element('div');
    instance.bindings.tabId = { type: 'stateRules', rules: [{ state: 'fault', expression: 'plant.fault' }] };
    owner.symbolProperties.renderStateBinding(group, instance, null, source);
    const expression = elements.get('symbol-state-expression-0');
    expression.value = 'plant.alarm';
    expression.listeners.change();
    assert.deepEqual(instance.bindings.tabId, { type: 'stateRules', rules: [{ state: 'fault', expression: 'plant.alarm' }] });
    assert.equal(instance.tabId, 'normal');
    assert.equal(instance.bindings.opacity.variable, 'plant.opacity');
});
test('binding browsing inserts into the draft without autocomplete or saving and ignores stale selections', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const row = { children: [], appendChild(child) { this.children.push(child); } };
    const input = { value: 'old * 2', selectionStart: 0, selectionEnd: 3, parentElement: row, isConnected: true, focus() {} };
    global.document = { activeElement: input, createElement: () => ({ children: [], listeners: {},
        appendChild(child) { this.children.push(child); }, setAttribute() {},
        addEventListener(name, callback) { this.listeners[name] = callback; } }) };
    const designer = makeDesigner();
    const shape = { id: 'text', type: 'text' };
    designer.selectedShape = shape;
    designer.bindableVariables = [{ path: 'plant.value', field_type: 'real' }];
    designer.setupBindingsListeners = () => {};
    const owner = new DesignerPropertiesPanel(designer);
    designer.getBindableProperties = selected => owner.getBindableProperties(selected);
    const panel = { innerHTML: '', querySelector: selector => selector === '#binding-variable' ? input : null };
    owner.updateBindingsTab(panel);
    assert.doesNotMatch(panel.innerHTML, /datalist|\blist="/);
    assert.match(panel.innerHTML, /autocomplete="off"/);
    const button = row.children[0];
    assert.equal(button.children[0].src, 'icons/folder-input.svg');
    const picker = context.mock.method(DesignerVariablePicker, 'choose', async () => null);
    await button.listeners.click();
    assert.equal(input.value, 'old * 2');
    picker.mock.mockImplementation(async () => 'plant.value');
    await button.listeners.click();
    assert.equal(input.value, 'plant.value * 2');
    assert.equal(shape.bindings, undefined);
    picker.mock.mockImplementation(async () => { designer.selectedShape = null; return 'plant.other'; });
    await button.listeners.click();
    assert.equal(input.value, 'plant.value * 2');
});

test('tag browser updates the visible expression even when the owner does not rebuild the palette', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const input = { value: '', isConnected: true };
    global.document = { activeElement: null, createElement: () => ({
        listeners: {}, setAttribute() {}, appendChild() {},
        addEventListener(name, callback) { this.listeners[name] = callback; },
    }) };
    context.mock.method(DesignerVariablePicker, 'choose', async () => 'this.enabled');
    let saved;
    const button = DesignerVariablePicker.browseButton(input, [], {
        apply: value => { saved = value; assert.equal(input.value, value); },
    });
    await button.listeners.click();
    assert.equal(input.value, 'this.enabled');
    assert.equal(saved, 'this.enabled');
});

test('variable actions browse complete writable paths and ignore cancelled or stale choices', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const row = { style: {}, children: [], appendChild(child) { this.children.push(child); } };
    const input = { value: 'old.path', selectionStart: 0, selectionEnd: 3, parentElement: row, isConnected: true, focus() {} };
    const container = { innerHTML: '' };
    global.document = { activeElement: input,
        getElementById: id => id === 'event-action-params' ? container : id === 'action-variable' ? input : null,
        createElement: () => ({ children: [], listeners: {}, appendChild(child) { this.children.push(child); },
            setAttribute() {}, addEventListener(name, callback) { this.listeners[name] = callback; } }) };
    const designer = makeDesigner();
    designer.selectedShape = { id: 'button', type: 'button' };
    designer.bindableVariables = [{ path: 'plant.value', field_type: 'real' }];
    designer.propertyDefinitions = [{ name: 'value', type: 'number' }];
    designer.activeFaceplate = { template: 'Pump' };
    designer.getFaceplateEditor = () => ({ fields: [{ path: 'enabled', fieldType: 'bool' }] });
    designer.clearAutocompletes = () => {};
    const owner = new DesignerPropertiesPanel(designer);
    const picker = context.mock.method(DesignerVariablePicker, 'choose', async variables => {
        assert.deepEqual(variables.map(variable => variable.path), ['this.enabled', 'plant.value']);
        return 'this.enabled';
    });
    for (const action of ['set_variable', 'toggle_variable']) {
        owner.updateEventActionParams(action);
        const button = row.children.at(-1);
        assert.equal(button.children[0].src, 'icons/folder-input.svg');
        await button.listeners.click();
        assert.equal(input.value, 'this.enabled');
    }
    picker.mock.mockImplementation(async () => null);
    await row.children.at(-1).listeners.click();
    assert.equal(input.value, 'this.enabled');
    picker.mock.mockImplementation(async () => { designer.selectedShape = null; return 'plant.other'; });
    await row.children.at(-1).listeners.click();
    assert.equal(input.value, 'this.enabled');
});

test("la vitesse d'un groupe accepte une constante ou une expression et le pivot central conserve le réglage", context => {
    const designer = makeDesigner();
    const owner = new DesignerPropertiesPanel(designer);
    const rotor = { id: 'rotor', type: 'group', rotationRpm: 72, rotationPivotX: 35, shapes: [] };
    designer.selectedShape = rotor;
    designer.getBindableProperties = shape => owner.getBindableProperties(shape);
    designer.setupBindingsListeners = () => {};
    designer.updatePropertiesPanel = () => {};
    designer.render = () => {};
    let saves = 0;
    designer.saveState = () => { saves++; };

    const speed = new EventTarget();
    const buttons = [];
    speed.parentElement = { appendChild(button) { buttons.push(button); } };
    speed.isConnected = true;
    const checkbox = new EventTarget();
    const customPivot = { hidden: false };
    const otherSpeed = { value: '72' };
    const otherCheckbox = { checked: false };
    const otherPivot = { hidden: false };
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const counterparts = {
        'prop-rotationRpm': otherSpeed, 'prop-rotationPivotCentered': otherCheckbox,
        'prop-rotationCustomPivot': otherPivot,
    };
    global.document = {
        getElementById: id => counterparts[id],
        createElement: () => ({ children: [], attributes: {},
            appendChild(child) { this.children.push(child); },
            setAttribute(key, value) { this.attributes[key] = value; }, addEventListener() {} }),
    };
    const inputs = {
        '#prop-binding-rotationRpm': speed, '#prop-binding-rotationPivotCentered': checkbox,
        '#prop-binding-rotationCustomPivot': customPivot,
    };
    const panel = { innerHTML: '', querySelector: selector => inputs[selector] || null };
    owner.updateBindingsTab(panel);
    assert.match(panel.innerHTML, /type="text" id="prop-binding-rotationRpm" value="72"/);
    assert.match(panel.innerHTML, /value="rotationRpm">Vitesse de rotation/);
    assert.deepEqual(buttons.map(button => button.className), ['expression-help-command', 'variable-browse-command']);
    assert.equal(buttons[0].attributes['data-help-guide'], 'designer.expressions');

    for (const expression of ['props.vitesse', 'cta.ventilateur.data * 72', '72 * 2']) {
        speed.value = expression;
        speed.dispatchEvent(new Event('change'));
        assert.deepEqual(rotor.bindings.rotationRpm, { type: 'expression', expression });
        assert.equal(otherSpeed.value, expression);
    }
    speed.value = '-30';
    speed.dispatchEvent(new Event('change'));
    assert.equal(rotor.rotationRpm, -30);
    assert.equal(rotor.bindings.rotationRpm, undefined);
    assert.equal(otherSpeed.value, '-30');

    for (const centered of [true, false]) {
        checkbox.checked = centered;
        checkbox.dispatchEvent(new Event('change'));
        assert.equal(rotor.rotationPivotCentered, centered);
        assert.equal(otherCheckbox.checked, centered);
        assert.equal(customPivot.hidden, centered);
        assert.equal(otherPivot.hidden, centered);
        assert.equal(rotor.rotationPivotX, 35);
    }
    assert.equal(saves, 6);
});

test('faceplate bindings expose context variables, symbol properties and relative template fields', () => {
    const designer = makeDesigner();
    const owner = new DesignerPropertiesPanel(designer);
    designer.selectedShape = { id: 'body', type: 'rectangle', bindings: { opacity: { expression: 'props.level / 100' } } };
    designer.propertyDefinitions = [{ name: 'level', type: 'number' }];
    designer.bindableVariables = [{ path: 'plant.temperature', field_type: 'float' }];
    designer.activeFaceplate = { template: 'Pump' };
    const editor = new DesignerFaceplateEditor(designer);
    editor.definition = { template: 'Pump', mappings: [] };
    editor.fields = [{ path: 'enabled', fieldType: 'bool' }];
    designer.getFaceplateEditor = () => editor;
    designer.getBindableProperties = shape => owner.getBindableProperties(shape);
    designer.setupBindingsListeners = () => {};
    const panel = { innerHTML: '', querySelector: () => null, querySelectorAll: () => [] };
    owner.updateBindingsTab(panel);
    assert.match(panel.innerHTML, /id="faceplate-field"/);
    assert.match(panel.innerHTML, /id="binding-variable"/);
    assert.match(panel.innerHTML, /props.level \/ 100/);
    assert.deepEqual(owner.symbolProperties.variables().map(variable => variable.path),
        ['$faceplate', '$instance', '$state', 'this.enabled', 'plant.temperature', 'props.level']);
    editor.definition.mappings = [{ shapeId: 'body', property: 'opacity', templateField: 'enabled' }];
    owner.updateBindingsTab(panel);
    assert.match(panel.innerHTML, /value="opacity" disabled>opacity \(mapping IS\)/);
    assert.match(panel.innerHTML, /data-prop="opacity" disabled title="Mapping IS prioritaire"/);
});

test('color binding editor preserves draft thresholds, validates them and restores independent copies', () => {
    const editor = new DesignerColorBindings();
    Object.assign(editor, { container: {}, property: { value: 'fill' }, shape: { fill: '#abc' },
        mode: 'steps', base: { value: '#112233' }, steps: [{ threshold: '20', color: '#00ff00' }, { threshold: '80', color: '#ff0000' }],
        radios: [{ value: 'expression' }, { value: 'steps' }], form: {}, status: {}, renderSteps() {} });
    assert.equal(editor.baseColor(), '#aabbcc');
    const binding = editor.read('plant.value');
    assert.deepEqual(binding.steps.map(step => step.threshold), [20, 80]);
    editor.steps[0].threshold = '-20.5';
    editor.steps[1].threshold = '-10';
    assert.deepEqual(editor.read('plant.value').steps.map(step => step.threshold), [-20.5, -10]);
    editor.steps[0].threshold = '20';
    editor.steps[1].threshold = '';
    assert.throws(() => editor.read('plant.value'), /finis/);
    editor.steps[1].threshold = '10';
    assert.throws(() => editor.read('plant.value'), /croissants/);
    editor.load(binding);
    assert.equal(editor.mode, 'steps');
    editor.steps[0].threshold = 5;
    assert.equal(binding.steps[0].threshold, 20);
    editor.property.value = 'opacity';
    editor.refresh();
    assert.equal(editor.container.hidden, true);
    assert.equal(editor.read('plant.value'), null);
    editor.property.value = 'stroke';
    editor.reset();
    assert.equal(editor.mode, 'expression');
    assert.equal(editor.read('"#ff0000"'), null);
});

test('invalid color steps never delete the old binding, and valid changes participate in undo', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const handlers = {};
    const button = { dataset: { editing: 'fill' }, addEventListener(name, callback) { handlers[name] = callback; } };
    const fields = { 'add-binding-btn': button, 'binding-property': { value: 'stroke' }, 'binding-variable': { value: 'plant.value' } };
    global.document = { getElementById: id => fields[id] || null, querySelectorAll: () => [] };
    const designer = makeDesigner();
    const shape = { id: 'body', type: 'rectangle', bindings: { fill: { expression: '"#112233"', type: 'expression' } } };
    Object.assign(designer, { selectedShape: shape, shapes: [shape], history: [], historyIndex: -1, maxHistory: 50,
        saveState: GraphicDesigner.prototype.saveState });
    const panel = new DesignerPropertiesPanel(designer);
    Object.assign(panel.colorBindings, { container: {}, property: fields['binding-property'], mode: 'steps',
        base: { value: '#0000ff' }, steps: [{ threshold: 20, color: '#00ff00' }, { threshold: 10, color: '#ff0000' }], status: {} });
    designer.saveState();
    panel.setupBindingsListeners();
    handlers.click();
    assert.equal(shape.bindings.fill.expression, '"#112233"');
    assert.equal(shape.bindings.stroke, undefined);
    assert.equal(designer.history.length, 1);
    assert.match(panel.colorBindings.status.textContent, /croissants/);
    panel.colorBindings.steps[1].threshold = 80;
    handlers.click();
    assert.equal(shape.bindings.fill, undefined);
    assert.equal(shape.bindings.stroke.type, 'colorSteps');
    assert.equal(designer.history.length, 2);
    assert.deepEqual(JSON.parse(JSON.stringify(designer.getViewData())).shapes[0].bindings.stroke.steps.map(step => step.threshold), [20, 80]);
    designer.undo();
    assert.equal(designer.shapes[0].bindings.fill.expression, '"#112233"');
    designer.redo();
    assert.equal(designer.shapes[0].bindings.stroke.type, 'colorSteps');
});

test('catalog search combines words across title, name, faceplate and toolset without accents or case sensitivity', () => {
    const view = Object.freeze({ title: 'Pompe r\u00e9seau', name: 'Pump01', toolset: 'Chauffage/Primaire',
        faceplateLabel: 'Pompe compacte : Pump' });
    assert.equal(DesignerCatalogSearch.matches(view, ' RESEAU primaire '), true);
    assert.equal(DesignerCatalogSearch.matches(view, 'pump01'), true);
    assert.equal(DesignerCatalogSearch.matches(view, 'compacte pump'), true);
    assert.equal(DesignerCatalogSearch.matches(view, 'moteur'), false);
    assert.equal(DesignerCatalogSearch.matches({}, ''), true);
    const entries = [{ view, element: {} }, { view: { name: 'Motor' }, element: {} }];
    assert.equal(DesignerCatalogSearch.filterEntries(entries, 'pompe'), 1);
    assert.deepEqual(entries.map(entry => entry.element.hidden), [false, true]);
    assert.equal(DesignerCatalogSearch.filterEntries(entries, '', candidate => candidate.name === 'Motor'), 1);
    assert.equal(DesignerCatalogSearch.filterEntries(entries, ''), 2);
});

test('catalog search reveals matching folders and restores their expansion when cleared', () => {
    const matching = { open: false, querySelectorAll: () => [{ hidden: false }] };
    const empty = { open: true, querySelectorAll: () => [{ hidden: true }] };
    const list = { querySelectorAll: () => [matching, empty] };
    DesignerCatalogSearch.filterFolders(list, true);
    assert.equal(matching.open, true);
    assert.equal(matching.hidden, false);
    assert.equal(empty.hidden, true);
    DesignerCatalogSearch.filterFolders(list, true);
    DesignerCatalogSearch.filterFolders(list, false);
    assert.equal(matching.open, false);
    assert.equal(empty.open, true);
    assert.equal(empty.hidden, false);
});

test('library panel search persists across catalog refreshes and reports empty results', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const element = () => ({ children: [], dataset: {}, style: {}, listeners: {}, value: '',
        appendChild(child) { this.children.push(child); },
        insertBefore(child, reference) { this.children.splice(this.children.indexOf(reference), 0, child); },
        setAttribute() {},
        addEventListener(name, listener) { this.listeners[name] = listener; },
        querySelectorAll() { return []; } });
    const list = element();
    const section = element();
    section.children.push(list);
    const container = element();
    global.document = {
        getElementById: id => id === 'views-list' ? list : id === 'explorer-graphics' ? section : null,
        createElement: element
    };
    const designer = makeDesigner();
    designer.getLibraryClient = () => ({ getCatalog: async () => ({
        views: [{ name: 'Pump', title: 'Pompe', filename: 'Pump.json' }, { name: 'Motor', title: 'Moteur', filename: 'Motor.json' }],
        folders: [], sharedFolders: [], toolsetsSupported: true
    }) });
    designer.getFaceplateClient = () => ({ list: async () => [{ id: 'pump-compact', name: 'Pompe compacte', template: 'Pump',
        symbolName: 'Pump', symbolLibrary: 'project', mappings: [] }] });
    designer.renderToolsetFolders = () => { container.children = []; return new Map([['project:', container]]); };
    designer.toolsetButton = element;
    designer.refreshToolsetSelector = () => {};
    const panel = new DesignerLibraryPanel(designer);
    await panel.updateViewsList();
    assert.equal(panel.search.type, 'search');
    assert.equal(section.children[0], panel.search);
    panel.search.value = 'pompe';
    panel.search.listeners.input();
    assert.deepEqual(container.children.map(item => item.hidden), [false, true]);
    await panel.updateViewsList();
    assert.equal(section.children.filter(child => child === panel.search).length, 1);
    assert.deepEqual(container.children.map(item => item.hidden), [false, true]);
    assert.equal(container.children[0].children[0].children[0].textContent, 'Pompe compacte : Pump');
    panel.faceplatesOnly.checked = true;
    panel.faceplatesOnly.listeners.change();
    assert.deepEqual(container.children.map(item => item.hidden), [false, true]);
    panel.search.value = 'moteur';
    panel.search.listeners.input();
    assert.deepEqual(container.children.map(item => item.hidden), [true, true]);
    assert.equal(panel.empty.textContent, 'Aucun faceplate correspondant.');
    panel.search.value = '';
    panel.search.listeners.input();
    panel.faceplatesOnly.checked = false;
    panel.faceplatesOnly.listeners.change();
    panel.search.value = 'absent';
    panel.search.listeners.input();
    assert.equal(panel.empty.hidden, false);
    panel.search.value = '';
    panel.search.listeners.input();
    assert.equal(panel.empty.hidden, true);
    assert.ok(container.children.every(item => !item.hidden));
});

test('designer geometry and styles are standalone helpers that do not mutate their inputs', () => {
    const points = Object.freeze([
        Object.freeze({ x: 10, y: 20 }), Object.freeze({ x: 110, y: 20 }),
        Object.freeze({ x: 110, y: 80 }), Object.freeze({ x: 10, y: 80 })
    ]);
    assert.equal(DesignerGeometry.isValidPolygon(points), true);
    assert.deepEqual(DesignerGeometry.getPolygonBounds({ points }), { x: 10, y: 20, width: 100, height: 60 });
    assert.deepEqual(DesignerGeometry.getPolygonBounds({ points: [] }), { x: 0, y: 0, width: 0, height: 0 });
    const shape = Object.freeze({ type: 'rectangle', fillType: 'linear', gradientAngle: 90,
        gradientColor1: '#123456', gradientColor2: '#abcdef' });
    assert.deepEqual(DesignerStyles.getPresetPatch(shape, 'reverseGradient'), {
        gradientColor1: '#abcdef', gradientColor2: '#123456'
    });
    assert.equal(shape.gradientColor1, '#123456');
    assert.equal(DesignerStyles.getPresetPatch(shape, 'gradientAngle', 90), null);
    assert.equal(DesignerStyles.getPresetPatch(shape, 'strokeLinecap', 'round'), null);
    assert.equal(DesignerStyles.normalizeGradientAngle(-90), 270);
    assert.equal(DesignerStyles.getGradientPreview(shape), 'linear-gradient(90deg, #123456, #abcdef)');
});

test('library client owns catalog and mutation requests with an injected fetcher and no DOM', async () => {
    const requests = [];
    const library = new DesignerLibrary(async (url, options) => {
        requests.push({ url, options });
        const data = url === '/api/views' ? [{ filename: 'Pump.json', toolset: 'Equipment' }] :
            url === '/api/view-toolsets' && !options ? ['Equipment'] :
                url === '/api/view-toolsets?library=shared' ? ['Shared/Pumps'] : { success: true };
        return new Response(JSON.stringify(data), { status: 200 });
    });
    const catalog = await library.getCatalog();
    assert.equal(catalog.views[0].filename, 'Pump.json');
    assert.deepEqual(catalog.folders, ['Equipment']);
    assert.deepEqual(catalog.sharedFolders, ['Shared/Pumps']);
    assert.equal(catalog.toolsetsSupported, true);
    assert.deepEqual(requests.slice(0, 3).map(request => request.url), [
        '/api/views', '/api/view-toolsets', '/api/view-toolsets?library=shared'
    ]);
    const content = Object.freeze({ name: 'Pump', toolset: 'Equipment', library: 'project' });
    await library.saveView('Pump.json', content, false);
    assert.deepEqual(JSON.parse(requests.at(-1).options.body), { content, toolset: 'Equipment', library: 'project', overwrite: false });
    await library.renameView('Pump.json', 'Motor');
    assert.equal(requests.at(-1).url, '/api/views/Pump.json/Motor.json');
    assert.equal(requests.at(-1).options.method, 'PATCH');
    await library.deleteView('Pump.json');
    assert.equal(requests.at(-1).options.method, 'DELETE');
    await library.moveView('Pump.json', { library: 'shared', toolset: '' });
    assert.deepEqual(JSON.parse(requests.at(-1).options.body), { filename: 'Pump.json', library: 'shared', toolset: '' });
    await library.changeToolset('PATCH', 'Equipment', 'Machines');
    assert.deepEqual(JSON.parse(requests.at(-1).options.body), { path: 'Equipment', new_path: 'Machines', library: 'project' });
});

test('library catalog preserves legacy empty toolsets and rejects malformed catalog data', async () => {
    const library = new DesignerLibrary(async url => url === '/api/views'
        ? new Response('[]', { status: 200 }) : new Response(null, { status: 404 }));
    assert.deepEqual(await library.getCatalog(), { views: [], folders: [], sharedFolders: [], toolsetsSupported: false });
    const invalid = new DesignerLibrary(async url => new Response(url === '/api/views' ? '[]' : '{}', { status: 200 }));
    await assert.rejects(() => invalid.getCatalog(), /Liste des toolsets invalide/);
});

test('library panel ignores stale catalogs and uses the coordinator callbacks', async context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const element = () => ({ children: [], dataset: {}, style: {}, listeners: {},
        appendChild(child) { this.children.push(child); },
        addEventListener(name, listener) { this.listeners[name] = listener; } });
    const list = element();
    const container = element();
    list.querySelectorAll = () => [];
    global.document = { getElementById: id => id === 'views-list' ? list : null, createElement: element };
    const designer = makeDesigner();
    const pending = [];
    designer.getLibraryClient = () => ({ getCatalog: () => new Promise(resolve => pending.push(resolve)) });
    designer.getFaceplateClient = () => ({ list: async () => [] });
    designer.renderToolsetFolders = () => new Map([['project:', container]]);
    designer.toolsetButton = element;
    designer.refreshToolsetSelector = () => {};
    let opened;
    designer.openListedView = filename => { opened = filename; };
    const panel = new DesignerLibraryPanel(designer);
    const older = panel.updateViewsList();
    const newer = panel.updateViewsList();
    const catalog = filename => ({ views: [{ filename, name: filename, title: filename }], folders: [], sharedFolders: [], toolsetsSupported: true });
    pending[1](catalog('new.json'));
    await newer;
    pending[0](catalog('old.json'));
    await older;
    assert.equal(designer.availableViews[0].filename, 'new.json');
    assert.equal(container.children.length, 1);
    container.children[0].listeners.dblclick();
    assert.equal(opened, 'new.json');
});

test('properties panel renders the current view through an explicit coordinator', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const properties = { innerHTML: '', children: [], appendChild(child) { this.children.push(child); } };
    const bindings = { innerHTML: '' };
    global.document = { getElementById: id => id === 'properties-tab-properties' ? properties :
        id === 'properties-tab-bindings' ? bindings : null,
        createElement: () => ({ children: [], appendChild(child) { this.children.push(child); },
            setAttribute() {}, addEventListener() {} }) };
    const designer = makeDesigner();
    let listeners = 0;
    let folders = 0;
    designer.setupPropertyListeners = () => { listeners++; };
    designer.refreshToolsetSelector = () => { folders++; };
    const panel = new DesignerPropertiesPanel(designer);
    designer.propertiesPanel = panel;
    assert.equal(designer.getPropertiesPanel(), panel);
    panel.updatePropertiesPanel();
    assert.match(properties.innerHTML, /id="prop-viewName" value="current"/);
    assert.match(properties.innerHTML, /id="prop-viewToolset"/);
    assert.match(bindings.innerHTML, /Aucun binding disponible/);
    assert.equal(listeners, 1);
    assert.equal(folders, 1);
});

test('property listeners mutate the coordinator only on a valid dimension change', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const handlers = {};
    const input = { tagName: 'INPUT', type: 'number', value: '1600', addEventListener(name, handler) { handlers[name] = handler; } };
    global.document = { querySelectorAll: () => [], getElementById: id => id === 'prop-viewWidth' ? input : null };
    const designer = makeDesigner();
    let saved = 0;
    designer.saveState = () => { saved++; };
    const panel = new DesignerPropertiesPanel(designer);
    panel.setupPropertyListeners();
    handlers.input({ target: input });
    assert.equal(designer.viewWidth, 1200);
    handlers.change({ target: input });
    assert.equal(designer.viewWidth, 1600);
    assert.equal(saved, 1);
    input.value = 'invalid';
    handlers.change({ target: input });
    assert.equal(designer.viewWidth, 1600);
    assert.equal(input.value, 1600);
    assert.equal(saved, 1);
});

test('standalone geometry preserves bounds for every supported shape without mutating them', () => {
    const rectangle = { x: 10, y: 20, width: 100, height: 60 };
    for (const type of ['rectangle', 'button', 'image']) {
        const shape = Object.freeze({ ...rectangle, type });
        assert.deepEqual(DesignerGeometry.getShapeBounds(shape), {
            x: 10, y: 20, left: 10, top: 20, right: 110, bottom: 80,
            centerX: 60, centerY: 50, width: 100, height: 60
        });
    }
    const fixtures = [
        [{ type: 'ellipse', cx: 30, cy: 40, rx: 20, ry: 10 }, [10, 30, 50, 50]],
        [{ type: 'line', x1: 80, y1: 10, x2: 20, y2: 50 }, [20, 10, 80, 50]],
        [{ type: 'text', text: 'AB', fontSize: 10, x: 40, y: 50, textAnchor: 'end' }, [28, 40, 40, 52]],
        [{ type: 'checkbox', x: 10, y: 20, width: 16, height: 16, labelOffset: 4, label: 'AB', fontSize: 10 }, [10, 20, 42, 36]],
        [{ type: 'polygon', points: [{ x: -10, y: 5 }, { x: 20, y: 5 }, { x: 0, y: 25 }] }, [-10, 5, 20, 25]]
    ];
    for (const [shape, expected] of fixtures) {
        const bounds = DesignerGeometry.getShapeBounds(Object.freeze(shape));
        assert.deepEqual([bounds.left, bounds.top, bounds.right, bounds.bottom], expected);
        assert.equal(bounds.x, bounds.left);
        assert.equal(bounds.y, bounds.top);
    }
    assert.deepEqual(DesignerGeometry.getArcBounds(Object.freeze({ cx: 10, cy: 20, r: 10, startAngle: 0, endAngle: 90 })),
        { x: 10, y: 20, width: 10, height: 10 });
    assert.equal(DesignerGeometry.getShapeBounds({ type: 'polygon', points: [] }).width, 0);
    assert.equal(DesignerGeometry.getShapeBounds({ type: 'unknown' }).width, 0);
});

test('geometry resolves nested symbol bounds through an explicit callback, without a runtime dependency', () => {
    const symbol = Object.freeze({ type: 'symbol', x: 100, y: 200, width: 30, height: 40 });
    const resolved = { x: 80, y: 190, left: 80, top: 190, right: 150, bottom: 250,
        centerX: 115, centerY: 220, width: 70, height: 60 };
    const group = { type: 'group', shapes: [
        { type: 'rectangle', x: 0, y: 0, width: 10, height: 20 },
        { type: 'group', shapes: [symbol] }
    ] };
    let calls = 0;
    const bounds = DesignerGeometry.getShapeBounds(group, shape => {
        calls++;
        assert.equal(shape, symbol);
        return resolved;
    });
    assert.equal(calls, 1);
    assert.deepEqual([bounds.left, bounds.top, bounds.right, bounds.bottom], [0, 0, 150, 250]);
    assert.equal(DesignerGeometry.getShapeBounds(symbol).width, 30);
    assert.equal(DesignerGeometry.getShapeBounds({ type: 'group', shapes: [] }).width, 0);
    const source = fs.readFileSync(require.resolve('../web/viewer/designer/designer-geometry.js'), 'utf8');
    assert.doesNotMatch(source, /symbol-engine|window\.ViewSymbolEngine/);
});

test('designer browser scripts load their helpers before the facade without requiring a DOM', () => {
    const html = fs.readFileSync(require.resolve('../web/viewer/designer.html'), 'utf8');
    const scripts = ['alarm-banner-columns.js', 'alarm-banner.js', 'view-tabs.js', 'view-tabs-bar.js', 'symbol-properties.js', 'color-bindings.js', 'shape-geometry.js', 'designer/designer-geometry.js', 'designer/designer-styles.js',
        'designer/designer-library.js', 'designer/designer-catalog-search.js', 'designer/designer-rubber-band.js', 'designer/designer-library-panel.js',
        'designer/designer-variable-picker.js', 'designer/designer-symbol-properties.js', 'designer/designer-color-bindings.js', 'designer/designer-alarm-columns.js', 'designer/designer-properties.js', 'designer/designer-view-tabs.js', 'designer/designer.js'];
    const context = vm.createContext({ window: {} });
    const sources = [...html.matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g)]
        .map(match => match[1].split('?')[0]);
    let previousIndex = -1;
    for (const script of scripts) {
        const index = sources.indexOf(script);
        assert.ok(index > previousIndex);
        previousIndex = index;
        vm.runInContext(fs.readFileSync(require.resolve(`../web/viewer/${script}`), 'utf8'), context, { filename: script });
    }
    assert.equal(typeof context.window.DesignerGeometry.isValidPolygon, 'function');
    assert.equal(typeof context.window.DesignerStyles.getPresetPatch, 'function');
    assert.deepEqual(JSON.parse(vm.runInContext(`(() => {
        const designer = Object.assign(Object.create(GraphicDesigner.prototype), {
            currentTool: 'alarmBanner', shapeCounter: 0, shapeNameCounters: { alarmBanner: 0 },
            shapes: [], snapPointToGrid: (x, y) => ({ x, y }),
            renderTempShape() {}, render() {}, saveState() {}, selectShape() {}, selectTool() {},
            getTabsController() { return { serialize: () => ({ shapes: this.shapes }) }; }
        });
        designer.startDrawing({ x: 10, y: 20 });
        designer.updateDrawing({ x: 250, y: 140 });
        designer.endDrawing({ x: 250, y: 140 });
        designer.shapes[0].alarmSeverities = 'Equipe A';
        return JSON.stringify(designer.getViewData().shapes[0]);
    })()`, context)), {
        id: 'shape_0', type: 'rectangle', componentType: 'alarmBanner', name: 'alarmes_1',
        x: 10, y: 20, width: 240, height: 120, opacity: 1, alarmState: 'follow',
        alarmSeverities: 'Equipe A', alarmPath: '', alarmQuery: '',
        alarmSortBy: 'priority', alarmSortDirection: 'desc', alarmScroll: true
    });
    assert.equal(vm.runInContext(`(() => {
        const designer = Object.create(GraphicDesigner.prototype);
        return designer.isValidPolygon([{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 0, y: 20 }]) &&
            designer.propertyGradientControls({ fillType: 'linear', gradientAngle: 90 }).includes('prop-gradientAngle');
    })()`, context), true);
});

test('runtime retains its shared scripts and never imports designer-only modules', () => {
    const runtime = fs.readFileSync(require.resolve('../web/viewer/runtime.html'), 'utf8');
    const scripts = [...runtime.matchAll(/<script\b[^>]*\bsrc="([^"]+)"/g)].map(match => match[1]);
    const localScripts = scripts.filter(source => !source.startsWith('/'))
        .map(source => new URL(source, 'http://localhost/').pathname.slice(1));
    assert.deepEqual(localScripts, [
        'modal.js', 'alarm-banner-columns.js', 'alarm-banner.js', 'shape-renderer.js', 'view-tabs.js', 'symbol-properties.js', 'color-bindings.js', 'faceplates.js', 'shape-geometry.js', 'symbol-engine.js', 'historian-chart.js', 'drilldown.js',
        'expression-evaluator.js', 'websocket-client.js', 'pubsub-manager.js', 'runtime-view-tabs.js', 'runtime-viewer.js'
    ]);
    assert.ok(scripts.every(source => !source.startsWith('designer/')));
    assert.doesNotMatch(runtime, /view-tabs-bar\.js|view-tabs\.css|id="runtime-view-tabs"/);
    for (const source of localScripts) {
        assert.ok(fs.existsSync(require.resolve(`../web/viewer/${source}`)));
    }
    const designer = fs.readFileSync(require.resolve('../web/viewer/designer.html'), 'utf8');
    const alarmBannerSource = scripts.find(source => source.startsWith('alarm-banner.js'));
    const symbolSource = scripts.find(source => source.startsWith('symbol-engine.js'));
    assert.equal(new URL(symbolSource, 'http://localhost/').searchParams.get('v'), '20261012-content-bounds');
    assert.equal(new ViewSymbolEngine().getLoadStatus('Vue chargée'), 'Vue chargée');
    const rendererSource = scripts.find(source => source.startsWith('shape-renderer.js'));
    assert.ok(scripts.some(source => source.startsWith('/common/alarm-feed.js')));
    for (const source of ['modal.js', alarmBannerSource, rendererSource, 'faceplates.js', symbolSource]) {
        assert.ok(designer.includes(`<script src="${source}"></script>`));
    }
    assert.ok(designer.includes('<script src="designer/variable-autocomplete.js"></script>'));
    const styles = runtime.match(/<style>([\s\S]*?)<\/style>/)[1];
    assert.doesNotMatch(styles.match(/\*\s*\{([^}]*)\}/)[1], /display\s*:/);
    assert.match(styles.match(/body\s*\{([^}]*)\}/)[1], /height:\s*100vh/);
    assert.match(styles.match(/body\s*\{([^}]*)\}/)[1], /display:\s*flex/);
    assert.match(styles.match(/#viewer-container\s*\{([^}]*)\}/)[1], /flex:\s*1/);
});

function makeRenderer(window = {}) {
    const document = {
        createElementNS(namespace, tagName) {
            return {
                tagName, attributes: {}, children: [], style: {},
                setAttributeNS(_namespace, name, value) { this.setAttribute(name, value); },
                setAttribute(name, value) { this.attributes[name] = String(value); },
                appendChild(child) { this.children.push(child); }
            };
        }
    };
    const context = { window, document };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    return { renderer: new context.window.ShapeRenderer(), document };
}

test('la vignette rend le bandeau imbriqué en SVG et reprend les titres de colonnes', () => {
    const { renderer } = makeRenderer({ AlarmBannerColumns: require('../web/viewer/alarm-banner-columns.js') });
    const banner = {
        type: 'rectangle', componentType: 'alarmBanner', x: 20, y: 30, width: 150, height: 80,
        alarmColumns: [{ id: 'state', title: 'État procédé' }],
    };
    renderer.thumbnailMode = true;
    const group = renderer.createShapeElement({ type: 'group', shapes: [banner] });
    const preview = group.children[0];
    assert.equal(preview.tagName, 'svg');
    assert.equal(preview.attributes.x, '20');
    assert.equal(preview.attributes.width, '150');
    assert.deepEqual(Array.from(preview.children, element => element.tagName), ['rect', 'rect', 'text', 'text']);
    assert.match(preview.children[3].textContent, /^État procédé/);

    renderer.thumbnailMode = false;
    renderer.runtimeMode = true;
    assert.equal(renderer.createShapeElement(banner).tagName, 'foreignObject');
});

test('text selection bounds follow start, middle and end SVG anchors', () => {
    const designer = Object.create(GraphicDesigner.prototype);
    const source = { type: 'text', text: 'DEPUIS LES LOCAUX', x: 1333, y: 520, fontSize: 12 };
    const start = designer.getShapeBounds(source);
    const middle = designer.getShapeBounds({ ...source, textAnchor: 'middle' });
    const end = designer.getShapeBounds({ ...source, textAnchor: 'end' });
    assert.equal(start.left, source.x);
    assert.equal(middle.centerX, source.x);
    assert.equal(end.right, source.x);
    assert.equal(end.left, source.x - start.width);
    for (const bounds of [start, middle, end]) {
        assert.equal(bounds.x, bounds.left);
        assert.equal(bounds.width, start.width);
        assert.equal(bounds.top, start.top);
        assert.equal(bounds.bottom, start.bottom);
    }
    const group = designer.getShapeBounds({ type: 'group', shapes: [{ ...source, textAnchor: 'end' }] });
    assert.equal(group.left, end.left);
    assert.equal(group.right, end.right);
    assert.equal(source.x, 1333);
});

test('linear and radial fills render on rectangles, ellipses and polygons', () => {
    const { renderer, document } = makeRenderer();
    const defs = document.createElementNS('', 'defs');
    for (const type of ['rectangle', 'ellipse', 'polygon']) {
        for (const fillType of ['linear', 'radial']) {
            const shape = {
                type, fillType, x: 10, y: 20, width: 100, height: 80,
                cx: 60, cy: 60, rx: 50, ry: 40,
                points: [{ x: 10, y: 20 }, { x: 110, y: 20 }, { x: 60, y: 100 }],
                fill: '#000000', gradientColor1: '#ff0000', gradientColor2: '#0000ff',
                gradientAngle: 90, fillOpacity: 0.5
            };
            const element = renderer.createShapeElement(shape, defs);
            const gradient = defs.children.at(-1);
            assert.equal(gradient.tagName, fillType === 'linear' ? 'linearGradient' : 'radialGradient');
            assert.equal(element.attributes.fill, `url(#${gradient.attributes.id})`);
            assert.equal(element.attributes['fill-opacity'], '0.5');
            assert.equal(gradient.children[0].attributes['stop-color'], '#ff0000');
            assert.equal(gradient.children[1].attributes['stop-color'], '#0000ff');
            if (fillType === 'linear') {
                assert.equal(gradient.attributes.x1, '0%');
                assert.equal(gradient.attributes.x2, '100%');
            } else {
                assert.equal(gradient.attributes.cx, '50%');
                assert.equal(gradient.attributes.r, '50%');
            }
        }
    }
    assert.equal(new Set(defs.children.map(gradient => gradient.attributes.id)).size, 6);
});

test('visual style presets preserve compatible shapes and create one undo step', () => {
    const designer = makeDesigner();
    const rectangle = { id: 'rect', type: 'rectangle', fillType: 'linear', gradientAngle: 0 };
    const polygon = { id: 'poly', type: 'polygon', fillType: 'linear-gradient', gradientAngle: 0 };
    const line = { id: 'line', type: 'line' };
    const chart = { id: 'chart', type: 'rectangle', componentType: 'historianChart' };
    designer.selectedShapes = [rectangle, polygon, line, chart];
    let saved = 0;
    designer.saveState = () => { saved++; };
    assert.equal(designer.applyStylePreset('gradientAngle', '90'), true);
    assert.equal(rectangle.gradientAngle, 90);
    assert.equal(polygon.gradientAngle, 90);
    assert.equal(line.gradientAngle, undefined);
    assert.equal(chart.gradientAngle, undefined);
    assert.equal(saved, 1);
    assert.equal(designer.applyStylePreset('gradientAngle', '90'), false);
    assert.equal(designer.applyStylePreset('gradientAngle', 'invalid'), false);
    assert.equal(saved, 1);
    assert.equal(designer.applyStylePreset('reverseGradient'), true);
    assert.equal(rectangle.gradientColor1, '#e74c3c');
    assert.equal(rectangle.gradientColor2, '#3498db');
    assert.equal(rectangle.gradientAngle, 90);
    assert.equal(designer.applyStylePreset('strokeLinecap', 'square'), true);
    assert.equal(line.strokeLinecap, 'square');
    assert.equal(rectangle.strokeLinecap, undefined);
    assert.equal(designer.applyStylePreset('strokeLinejoin', 'bevel'), true);
    assert.equal(polygon.strokeLinejoin, 'bevel');
    assert.equal(line.strokeLinejoin, undefined);
});

test('no-stroke preset preserves color and custom pattern, restores a visible stroke and supports undo', () => {
    const designer = makeDesigner();
    const rectangle = { id: 'rect', type: 'rectangle', stroke: '#123456', strokeWidth: 3.5, strokeDasharray: '3,7,11,2' };
    const line = { id: 'line', type: 'line', strokeWidth: 4, strokeDasharray: 'none' };
    const text = { id: 'text', type: 'text' };
    const group = { id: 'group', type: 'group', shapes: [rectangle, line, text] };
    Object.assign(designer, { selectedShape: group, selectedShapes: [group], shapes: [group],
        history: [], historyIndex: -1, maxHistory: 50, saveState: GraphicDesigner.prototype.saveState });
    designer.saveState();
    assert.equal(designer.applyStylePreset('strokeDasharray', 'no-stroke'), true);
    assert.equal(rectangle.strokeWidth, 0);
    assert.equal(rectangle.stroke, '#123456');
    assert.equal(rectangle.strokeDasharray, '3,7,11,2');
    assert.equal(line.strokeWidth, 0);
    assert.equal(text.strokeWidth, undefined);
    assert.equal(designer.history.length, 2);
    assert.equal(designer.applyStylePreset('strokeDasharray', 'no-stroke'), false);
    assert.equal(designer.history.length, 2);
    assert.equal(designer.getViewData().shapes[0].shapes[0].strokeWidth, 0);
    designer.undo();
    assert.equal(designer.shapes[0].shapes[0].strokeWidth, 3.5);
    designer.redo();
    assert.equal(designer.shapes[0].shapes[0].strokeWidth, 0);
    designer.selectedShape = designer.shapes[0];
    designer.selectedShapes = [designer.selectedShape];
    assert.equal(designer.applyStylePreset('strokeDasharray', 'none'), true);
    assert.equal(designer.shapes[0].shapes[0].strokeWidth, 2);
    assert.equal(designer.shapes[0].shapes[1].strokeWidth, 2);
    assert.equal(designer.shapes[0].shapes[0].strokeDasharray, 'none');
});

test('zero stroke width remains visible in the property field when reselecting shapes', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    global.document = { getElementById: id => id === 'delete-shape-btn' ? { addEventListener() {} } : null };
    const designer = makeDesigner();
    designer.setupPropertyListeners = () => {};
    const properties = new DesignerPropertiesPanel(designer);
    for (const type of ['rectangle', 'ellipse', 'line', 'polygon', 'arc', 'button', 'checkbox']) {
        const shape = { id: 'test', type, strokeWidth: 0, stroke: '#123456', strokeDasharray: '5,5',
            points: [{ x: 0, y: 0 }, { x: 40, y: 0 }, { x: 0, y: 40 }] };
        designer.selectedShape = shape;
        designer.selectedShapes = [shape];
        const panel = { querySelector: () => null };
        properties.updatePropertiesTab(panel);
        assert.match(panel.innerHTML, /id="prop-strokeWidth" value="0"/, type);
        if (!['button', 'checkbox'].includes(type)) {
            assert.match(panel.innerHTML, /data-style-value="no-stroke"\s+aria-label="Sans trait" title="Sans trait" aria-pressed="true"/, type);
        }
        properties.updatePropertiesTab(panel);
        assert.match(panel.innerHTML, /id="prop-strokeWidth" value="0"/, type);
        assert.equal(shape.strokeWidth, 0);
    }
});

test('static visibility persists and reaches SVG for shapes and drawable controls', context => {
    const previous = { document: global.document, window: global.window };
    context.after(() => Object.assign(global, previous));
    global.window = { DesignerAlarmColumns: { mount() {} }, AlarmBanner: { sortOptions: [], render() {} } };
    const select = { addEventListener(type, listener) {
        assert.equal(type, 'change');
        this.change = listener;
    } };
    const button = { addEventListener() {} };
    global.document = {
        getElementById: id => ({
            'prop-visibility': select, 'delete-shape-btn': button, 'prop-sourcePath': {}
        })[id] ?? null,
        querySelectorAll: () => []
    };
    const { renderer } = makeRenderer(global.window);
    const designer = makeDesigner();
    designer.refreshStylePreviews = () => {};
    designer.getShapeBounds = () => ({ x: 0, y: 0, width: 40, height: 40 });
    designer.renderSymbolTextProperties = () => {};
    designer.loadPublishedCollectionOptions = () => {};
    const properties = designer.getPropertiesPanel();
    properties.symbolProperties.renderInstance = () => {};
    properties.renderSymbolTransformReset = () => {};
    properties.renderSymbolSourceState = () => {};
    const panel = { querySelector: id => id === '#symbol-source-name' ? null : {} };
    const types = ['rectangle', 'ellipse', 'line', 'polygon', 'text', 'image',
        'arc', 'button', 'checkbox', 'group', 'symbol', 'alarmBanner', 'historianChart', 'drilldown'];
    for (const kind of types) {
        const componentType = ['alarmBanner', 'historianChart', 'drilldown'].includes(kind) ? kind : undefined;
        const binding = { visibility: { type: 'direct', variable: 'plant.running' } };
        const shape = { id: 'test', type: componentType ? 'rectangle' : kind, componentType,
            x: 0, y: 0, width: 40, height: 40, radius: 20, label: 'Test', viewName: 'source',
            points: [{ x: 0, y: 0 }, { x: 20, y: 0 }, { x: 0, y: 20 }], shapes: [], bindings: binding };
        designer.selectedShape = shape;
        designer.selectedShapes = [shape];
        designer.shapes = [shape];
        properties.updatePropertiesTab(panel);
        assert.match(panel.innerHTML, /<select id="prop-visibility">/, kind);
        assert.match(panel.innerHTML, /value="visible" selected/, kind);
        select.value = 'hidden';
        select.change();
        assert.equal(shape.visibility, 'hidden', kind);
        assert.equal(designer.getViewData().shapes[0].visibility, 'hidden', kind);
        assert.equal(shape.bindings, binding, kind);
        if (kind === 'symbol') designer.symbolEngine.views.set('source', { name: 'source', width: 40, height: 40, shapes: [] });
        const renderedShape = kind === 'symbol' ? designer.symbolEngine.expandShapes([shape])[0] : shape;
        const element = renderer.createShapeElement(renderedShape);
        assert.equal(element.attributes.visibility, 'hidden', kind);
        assert.equal(element.attributes.display, 'none', kind);
        properties.updatePropertiesTab(panel);
        assert.match(panel.innerHTML, /value="hidden" selected/, kind);
        select.value = 'visible';
        select.change();
        assert.equal(shape.visibility, 'visible', kind);
    }
});

test('zero stroke width is preserved by SVG rendering and component previews', () => {
    const { renderer } = makeRenderer();
    for (const type of ['rectangle', 'ellipse', 'line', 'polygon', 'arc', 'button', 'checkbox']) {
        const element = renderer.createShapeElement({ type, x: 0, y: 0, width: 120, height: 80,
            strokeWidth: 0, points: [{ x: 0, y: 0 }, { x: 40, y: 0 }, { x: 0, y: 40 }] });
        const stroked = element.tagName === 'g' ? element.children[0] : element;
        assert.equal(stroked.attributes['stroke-width'], '0', type);
    }
    for (const method of ['createHistorianChartPreview', 'createDrilldownPreview']) {
        const shape = { x: 0, y: 0, width: 120, height: 80, strokeWidth: 0 };
        assert.equal(renderer[method](shape).children[0].attributes['stroke-width'], '0');
        delete shape.strokeWidth;
        assert.equal(renderer[method](shape).children[0].attributes['stroke-width'], '1');
    }
});

test('zero-width stroke controls select Sans trait but preserve the editable custom pattern', () => {
    const designer = makeDesigner();
    const markup = designer.propertyStrokeStyleControls('3,7,11,2', '', 0);
    assert.match(markup, /data-style-value="no-stroke"\s+aria-label="Sans trait" title="Sans trait" aria-pressed="true"/);
    assert.match(markup, /src="icons\/stroke-none\.svg"/);
    const icon = fs.readFileSync(require.resolve('../web/viewer/icons/stroke-none.svg'), 'utf8');
    assert.match(icon, /viewBox="0 0 64 32"/);
    assert.match(icon, /d="m22 6 20 20m0-20-20 20"/);
    assert.match(icon, /stroke="#b71c1c"/);
    assert.match(markup, /id="prop-strokeDasharray" value="3,7,11,2"/);
    assert.doesNotMatch(markup, /id="prop-strokeDasharray" value="no-stroke"/);
});

test('visual fill presets initialize editable defaults inside nested groups and support undo', () => {
    const designer = makeDesigner();
    const rectangle = { id: 'rect', type: 'rectangle', fill: '#ffffff' };
    const line = { id: 'line', type: 'line' };
    const group = { id: 'group', type: 'group', shapes: [{ id: 'nested', type: 'group', shapes: [rectangle, line] }] };
    Object.assign(designer, { selectedShape: group, selectedShapes: [group], shapes: [group],
        history: [], historyIndex: -1, maxHistory: 50, saveState: GraphicDesigner.prototype.saveState });
    designer.saveState();
    assert.equal(designer.applyStylePreset('fillType', 'linear'), true);
    assert.equal(rectangle.fillType, 'linear');
    assert.equal(rectangle.gradientColor1, '#3498db');
    assert.equal(rectangle.gradientColor2, '#e74c3c');
    assert.equal(rectangle.gradientAngle, 0);
    assert.equal(line.fillType, undefined);
    designer.undo();
    assert.equal(designer.shapes[0].shapes[0].shapes[0].fillType, undefined);
    designer.redo();
    assert.equal(designer.shapes[0].shapes[0].shapes[0].fillType, 'linear');
});

test('style controls use external SVG previews, accessible selection and preserve custom values', () => {
    const designer = makeDesigner();
    const options = designer.getFillStyleOptions();
    const markup = designer.propertyStyleChoices('Type', 'fillType', 'radial', options);
    assert.match(markup, /aria-label="Dégradé radial" title="Dégradé radial" aria-pressed="true"/);
    assert.match(markup, /icons\/style-presets\.svg#fill-radial/);
    assert.doesNotMatch(markup, /<svg/);
    const gradient = designer.propertyGradientControls({ fillType: 'linear-gradient', gradientAngle: 17.5 });
    assert.match(gradient, /data-style-value="90"\s+aria-label="Horizontal"/);
    assert.match(gradient, /data-style-value="0"\s+aria-label="Vertical"/);
    assert.match(gradient, /id="prop-gradientAngle" value="17.5"/);
    assert.match(gradient, /data-style-prop="reverseGradient"/);
    assert.doesNotMatch(designer.propertyGradientControls({ fillType: 'radial' }), /prop-gradientAngle/);
    assert.match(designer.propertyStrokeStyleControls('3,7,11,2'), /value="3,7,11,2"/);
    const asset = fs.readFileSync(require.resolve('../web/viewer/icons/style-presets.svg'), 'utf8');
    for (const option of [...options, ...designer.getStrokeStyleOptions('strokeDasharray'),
        ...designer.getStrokeStyleOptions('strokeLinecap'), ...designer.getStrokeStyleOptions('strokeLinejoin')]) {
        if (option.src) assert.ok(fs.existsSync(require.resolve(`../web/viewer/${option.src}`)));
        else assert.ok(asset.includes(`id="${option.icon}"`));
    }
});

test('gradient previews follow SVG angles and keep the first selected stroke in mixed selections', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const preview = { style: {} };
    const dashButton = { dataset: { styleValue: '5,5' }, setAttribute(name, value) { this[name] = value; } };
    global.document = { querySelectorAll: selector => selector === '[data-style-preview]' ? [preview] :
        selector === '[data-style-prop="strokeDasharray"]' ? [dashButton] : [] };
    const designer = makeDesigner();
    const line = { type: 'line', strokeDasharray: '5,5' };
    const rectangle = { type: 'rectangle', fillType: 'linear', gradientAngle: 90, gradientColor1: '#123456', gradientColor2: '#abcdef' };
    designer.selectedShape = line;
    designer.selectedShapes = [line, rectangle];
    designer.refreshStylePreviews();
    assert.equal(preview.style.background, 'linear-gradient(90deg, #123456, #abcdef)');
    assert.equal(dashButton['aria-pressed'], 'true');
    rectangle.fillType = 'radial-gradient';
    designer.refreshStylePreviews();
    assert.equal(preview.style.background, 'radial-gradient(ellipse closest-side, #123456, #abcdef)');
    line.strokeWidth = 0;
    designer.refreshStylePreviews();
    assert.equal(dashButton['aria-pressed'], 'false');
    dashButton.dataset.styleValue = 'no-stroke';
    designer.refreshStylePreviews();
    assert.equal(dashButton['aria-pressed'], 'true');
});

test('gradient aliases remain supported and defaults match the properties panel', () => {
    const { renderer, document } = makeRenderer();
    const defs = document.createElementNS('', 'defs');
    for (const fillType of ['linear-gradient', 'radial-gradient']) {
        assert.match(renderer.getFillValue({ fillType }, defs), /^url\(#gradient-/);
        const gradient = defs.children.at(-1);
        assert.equal(gradient.children[0].attributes['stop-color'], '#3498db');
        assert.equal(gradient.children[1].attributes['stop-color'], '#e74c3c');
    }
    assert.equal(renderer.getFillValue({ fillType: 'solid', fill: '#123456' }, defs), '#123456');
    assert.equal(renderer.getFillValue({ fillType: 'linear', fill: '#123456' }, null), '#123456');
});

function makeDesigner() {
    const designer = Object.create(GraphicDesigner.prototype);
    Object.assign(designer, {
        viewName: 'current', viewTitle: 'Current', viewWidth: 1200, viewHeight: 800,
        fitWidth: false, viewBackground: '#ffffff', showGrid: true, gridSize: 20,
        snapToGrid: true, shapes: [], loadedViewFilename: 'current.json',
        symbolEngine: new ViewSymbolEngine(), shapeNameCounters: { symbol: 0 }, shapeCounter: 0,
        isReplacingView: false, canvas: { setAttribute() {}, style: {} },
        rebuildNameCounters() {}, saveState() {}, render() {},
        async updateViewsList() {},
        updatePropertiesPanel() {}, updateExplorer() {}, updateStatus() {}
    });
    designer.savedViewSnapshot = designer.getViewSnapshot();
    return designer;
}

function makeRubberBandDesigner(context) {
    const previous = { document: global.document, window: global.window };
    context.after(() => { global.document = previous.document; global.window = previous.window; });
    const handlers = new Map();
    const target = prefix => ({
        addEventListener(type, listener) { handlers.set(prefix + type, listener); },
        removeEventListener(type, listener) { assert.equal(handlers.get(prefix + type), listener); handlers.delete(prefix + type); }
    });
    global.document = target('document:');
    global.window = target('window:');
    const designer = makeDesigner();
    designer.closeContextMenus = () => {};
    designer.updateGroupButtons = () => {};
    designer.renderRubberBand = () => {};
    designer.getMousePoint = event => ({ x: event.clientX, y: event.clientY });
    designer.getShapeBounds = shape => ({ left: shape.x, top: shape.y, right: shape.x + shape.width, bottom: shape.y + shape.height });
    designer.shapes = [{ id: 'inside', x: 20, y: 20, width: 20, height: 20 },
        { id: 'outside', x: 200, y: 200, width: 20, height: 20 }];
    designer.selectedShapes = [];
    return { designer, handlers };
}

test('rubber band can leave the canvas, return and select at the final release position', context => {
    const { designer, handlers } = makeRubberBandDesigner(context);
    designer.startRubberBand({ x: 0, y: 0 });
    handlers.get('document:mousemove')({ clientX: 1500, clientY: 1000, buttons: 1 });
    assert.equal(designer.selectionRect.width, 1500);
    designer.onMouseMove({ currentTarget: designer.canvas, clientX: 100, clientY: 100, buttons: 1 });
    handlers.get('document:mousemove')({ clientX: 100, clientY: 100, buttons: 1 });
    designer.onMouseUp({ clientX: 50, clientY: 50, button: 0 });
    assert.deepEqual(designer.selectedShapes.map(shape => shape.id), ['inside']);
    assert.equal(designer.isSelecting, false);
    assert.equal(designer.selectionRect, null);
    assert.equal(handlers.size, 0);
});

test('rubber band ignores locked shapes and locked shapes cannot be deleted', context => {
    const { designer } = makeRubberBandDesigner(context);
    const lockedShape = designer.shapes[0];
    lockedShape.locked = true;
    designer.selectionRect = { x: 0, y: 0, width: 100, height: 100 };
    designer.isSelecting = true;
    designer.endRubberBand();
    assert.deepEqual(designer.selectedShapes, []);

    designer.selectedShape = lockedShape;
    designer.selectedShapes = [lockedShape];
    designer.deleteShape();
    assert.equal(designer.shapes.length, 2);
    assert.equal(designer.selectedShape, lockedShape);
});

test('locking defaults to false, propagates through groups and stays designer-only in SVG rendering', context => {
    const designer = makeDesigner();
    assert.equal(designer.normalizeShape({ id: 'legacy', type: 'rectangle' }).locked, false);
    assert.equal(designer.isShapeLocked({ type: 'group', shapes: [{ type: 'rectangle', locked: true }] }), true);

    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const elements = [];
    global.document = { createElementNS: (_namespace, type) => {
        const element = { type, attributes: {}, children: [], setAttribute(name, value) { this.attributes[name] = value; },
            appendChild(child) { this.children.push(child); } };
        elements.push(element);
        return element;
    } };
    const rendererContext = { window: {}, document: global.document };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), rendererContext);
    const renderer = new rendererContext.window.ShapeRenderer();
    const locked = renderer.createShapeElement({ id: 'locked', type: 'group', locked: true, shapes: [] });
    assert.equal(locked.attributes['pointer-events'], 'none');
    renderer.runtimeMode = true;
    const runtime = renderer.createShapeElement({ id: 'runtime', type: 'group', locked: true, shapes: [] });
    assert.equal(runtime.attributes['pointer-events'], undefined);
});

test('open faceplates can be dissociated or deleted and cancellation preserves them', async context => {
    const previousModal = global.modal;
    context.after(() => { global.modal = previousModal; });
    global.modal = { confirm: async () => true, error: error => assert.fail(error) };
    const calls = [];
    const definition = { id: 'disjoncteur', name: 'Disjoncteur', symbolName: 'source' };
    let replace = false;
    const designer = makeDesigner();
    designer.getFaceplateClient = () => ({ remove: async (id, options) => calls.push([id, options]) });
    designer.confirmViewReplacement = async () => replace;
    designer.updateViewsList = async () => {};
    designer.loadViewFromServer = async filename => calls.push(filename);
    const editor = new DesignerFaceplateEditor(designer);
    designer.faceplateEditor = editor;
    editor.definition = definition;
    assert.equal(await editor.disassociate(definition), false);
    assert.deepEqual(calls, []);
    replace = true;
    assert.equal(await editor.disassociate(definition), true);
    assert.deepEqual(calls, [['disjoncteur', { deleteSource: false }], 'source.json']);
    editor.definition = definition;
    assert.equal(await editor.remove(definition), true);
    assert.deepEqual(calls[2], ['disjoncteur', { deleteSource: true }]);
    assert.equal(calls.length, 3);
});

test('group lock property can be toggled from the properties panel', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const lockedInput = { listeners: {}, addEventListener(type, listener) { this.listeners[type] = listener; } };
    global.document = {
        getElementById: id => id === 'prop-locked' ? lockedInput : null,
        querySelectorAll: () => []
    };
    const group = { id: 'group', type: 'group', locked: true, shapes: [] };
    const calls = { saves: 0, renders: 0, panels: 0 };
    const designer = {
        selectedShape: group, selectedShapes: [group],
        refreshStylePreviews() {},
        saveState() { calls.saves++; },
        render() { calls.renders++; },
        updatePropertiesPanel() { calls.panels++; }
    };
    new DesignerPropertiesPanel(designer).setupPropertyListeners();
    lockedInput.listeners.change({ target: { checked: false } });
    assert.equal(group.locked, false);
    assert.deepEqual(calls, { saves: 1, renders: 1, panels: 1 });
});

test('rubber band release outside the canvas finishes and removes document listeners', context => {
    const { designer, handlers } = makeRubberBandDesigner(context);
    designer.startRubberBand({ x: 0, y: 0 });
    handlers.get('document:mouseup')({ clientX: 1500, clientY: 1000, button: 0 });
    assert.equal(designer.selectedShapes.length, 2);
    assert.equal(designer.isSelecting, false);
    assert.equal(designer.rubberBandGesture, null);
    assert.equal(handlers.size, 0);
});

test('rubber band does not follow a released mouse after a missed mouseup', context => {
    const { designer, handlers } = makeRubberBandDesigner(context);
    designer.startRubberBand({ x: 0, y: 0 });
    handlers.get('document:mousemove')({ clientX: 50, clientY: 50, buttons: 1 });
    handlers.get('document:mousemove')({ clientX: 500, clientY: 500, buttons: 0 });
    assert.deepEqual(designer.selectedShapes.map(shape => shape.id), ['inside']);
    assert.equal(designer.isSelecting, false);
    assert.equal(handlers.size, 0);
});

test('rubber band blur and Escape cancel without changing the selection or leaking listeners', context => {
    const { designer, handlers } = makeRubberBandDesigner(context);
    designer.selectedShapes = [designer.shapes[1]];
    for (const cancel of [() => handlers.get('window:blur')(),
        () => handlers.get('document:keydown')({ key: 'Escape' })]) {
        designer.startRubberBand({ x: 0, y: 0 });
        handlers.get('document:mousemove')({ clientX: 50, clientY: 50, buttons: 1 });
        cancel();
        assert.deepEqual(designer.selectedShapes.map(shape => shape.id), ['outside']);
        assert.equal(designer.isSelecting, false);
        assert.equal(designer.selectionRect, null);
        assert.equal(handlers.size, 0);
    }
});

test('state bar uses designer terminology while retaining accessible tab roles', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const element = () => ({ children: [], dataset: {}, attributes: {}, listeners: {},
        replaceChildren() { this.children = []; }, appendChild(child) { this.children.push(child); },
        setAttribute(name, value) { this.attributes[name] = value; },
        addEventListener(name, listener) { this.listeners[name] = listener; } });
    global.document = { createElement: element };
    const ViewTabs = require('../web/viewer/view-tabs.js');
    const ViewTabsBar = require('../web/viewer/view-tabs-bar.js');
    const container = element();
    const callbacks = { select() {}, add() {}, duplicate() {}, rename() {}, remove() {}, setDefault() {} };
    ViewTabsBar.render(container, new ViewTabs(), callbacks);
    assert.equal(container.children[0].attributes['aria-label'], 'États de la vue');
    assert.equal(container.children[0].attributes.role, 'tablist');
    assert.equal(container.children[0].children[0].attributes.role, 'tab');
    assert.deepEqual(container.children[1].children.map(button => button.title), [
        'Ajouter un état vide', 'Dupliquer cet état', 'Renommer cet état', 'Définir comme état par défaut', 'Supprimer cet état'
    ]);
    assert.equal(container.children[1].children.at(-1).disabled, true);
});

test('designer tabs preserve content, stable identifiers, default export and structural undo', async context => {
    const previousModal = global.modal;
    context.after(() => { global.modal = previousModal; });
    let name = 'Rouge';
    global.modal = { prompt: async () => name, confirm: async () => true, error: async message => { throw new Error(message); } };
    const designer = makeDesigner();
    Object.assign(designer, { shapes: [{ id: 'body', type: 'rectangle', fill: '#ffffff' }],
        selectedShape: null, selectedShapes: [], history: [], historyIndex: -1, maxHistory: 50,
        saveState: GraphicDesigner.prototype.saveState, selectTool() {}, updateGroupButtons() {} });
    designer.saveState();
    const controller = designer.getTabsController();
    assert.equal(await controller.command('duplicate'), true);
    const id = controller.model.activeTabId;
    designer.shapes[0].fill = '#ff0000';
    designer.saveState();
    const snapshot = designer.getViewSnapshot();
    assert.equal(controller.activate('main'), true);
    assert.equal(designer.shapes[0].fill, '#ffffff');
    assert.equal(designer.getViewSnapshot(), snapshot);
    controller.activate(id);
    name = 'Defaut';
    assert.equal(await controller.command('rename'), true);
    assert.equal(controller.model.activeTabId, id);
    assert.equal(await controller.command('setDefault'), true);
    assert.equal(designer.getViewData().shapes[0].fill, '#ff0000');
    assert.equal(await controller.command('remove'), true);
    assert.equal(controller.model.tabs.length, 1);
    designer.undo();
    assert.equal(controller.model.tabs.length, 2);
    assert.equal(controller.model.defaultTabId, id);
    assert.equal(controller.model.active.name, 'Defaut');
    assert.equal(designer.shapes[0].fill, '#ff0000');
    designer.redo();
    assert.equal(controller.model.tabs.length, 1);
});

test('cancelled tab commands and prompts from a previous document do not mutate tabs', async context => {
    const previousModal = global.modal;
    context.after(() => { global.modal = previousModal; });
    const designer = makeDesigner();
    const controller = designer.getTabsController();
    global.modal = { prompt: async () => null };
    assert.equal(await controller.command('add'), false);
    assert.equal(controller.model.tabs.length, 1);
    global.modal.prompt = async () => { controller.load({ shapes: [] }); return 'Obsolete'; };
    assert.equal(await controller.command('add'), false);
    assert.equal(controller.model.tabs.length, 1);
});

test('pasting symbols into another view loads definitions before rendering and preserves overrides', async () => {
    const designer = makeDesigner();
    const copied = { id: 'old', type: 'group', shapes: [{ id: 'symbol', type: 'symbol', viewName: 'Pump', x: 10, y: 20,
        width: 120, height: 80, rotation: 30, textOverrides: { tag: 'P-201' } }] };
    designer.clipboard = [copied];
    designer.shapes = [{ id: 'shape_0', type: 'rectangle', x: 0, y: 0, width: 10, height: 10 }];
    designer.symbolEngine = new ViewSymbolEngine(async () => ({ ok: true, json: async () => ({ name: 'Pump', width: 120, height: 80,
        shapes: [{ id: 'tag', type: 'text', text: 'P-101', x: 10, y: 20, fontSize: 12 }] }) }));
    let rendered = false;
    designer.render = () => { designer.symbolEngine.expandShapes(designer.shapes); rendered = true; };
    assert.equal(await designer.pasteShapes(), true);
    const pasted = designer.shapes[1];
    assert.notEqual(pasted.id, 'shape_0');
    assert.notEqual(pasted.id, pasted.shapes[0].id);
    assert.deepEqual([pasted.shapes[0].x, pasted.shapes[0].y], [30, 40]);
    assert.equal(pasted.shapes[0].rotation, 30);
    assert.deepEqual(pasted.shapes[0].textOverrides, { tag: 'P-201' });
    assert.equal(copied.shapes[0].x, 10);
    assert.equal(rendered, true);
});

test('failed symbol paste leaves shapes, selection and history unchanged', async () => {
    const designer = makeDesigner();
    designer.clipboard = [{ id: 'old', type: 'symbol', viewName: 'Missing', x: 0, y: 0 }];
    designer.selectedShapes = [];
    designer.symbolEngine = new ViewSymbolEngine(async () => { throw new Error('Missing definition'); });
    designer.saveState = () => assert.fail('failed paste must not save history');
    designer.render = () => assert.fail('failed paste must not render');
    assert.equal(await designer.pasteShapes(), false);
    assert.deepEqual(designer.shapes, []);
    assert.deepEqual(designer.selectedShapes, []);
    assert.equal(designer.shapeCounter, 0);
});

test('changing views while pasted symbols load cancels the pending insertion', async () => {
    const designer = makeDesigner();
    designer.clipboard = [{ id: 'old', type: 'symbol', viewName: 'Pump', x: 0, y: 0 }];
    let finish;
    designer.symbolEngine = { loadSymbols: () => new Promise(resolve => { finish = resolve; }) };
    const pending = designer.pasteShapes();
    designer.symbolEngine = new ViewSymbolEngine();
    designer.shapes = [];
    designer.viewName = 'Other';
    finish();
    assert.equal(await pending, false);
    assert.deepEqual(designer.shapes, []);
});

test('pasting a view reference into itself is rejected without modifying the destination', async () => {
    const designer = makeDesigner();
    designer.clipboard = [{ id: 'old', type: 'symbol', viewName: designer.viewName, x: 0, y: 0 }];
    assert.equal(await designer.pasteShapes(), false);
    assert.deepEqual(designer.shapes, []);
});

test('toolbar grid magnet toggles grid snapping and persists it without changing alignment guides', context => {
    const designer = makeDesigner();
    designer.snapGuidesEnabled = true;
    let pressed;
    let active;
    const oldDocument = global.document;
    global.document = { getElementById: id => id === 'btn-snap-grid' ? {
        classList: { toggle(name, value) { active = value; } },
        setAttribute(name, value) { if (name === 'aria-pressed') pressed = value; }
    } : null };
    context.after(() => { global.document = oldDocument; });
    let saved = 0;
    let panelUpdates = 0;
    designer.saveState = () => { saved++; };
    designer.updatePropertiesPanel = () => { panelUpdates++; };
    designer.toggleSnapToGrid();
    assert.equal(designer.snapToGrid, false);
    assert.equal(designer.snapGuidesEnabled, true);
    assert.deepEqual(designer.snapPointToGrid(13, 27), { x: 13, y: 27 });
    assert.equal(designer.getViewData().grid.snapToGrid, false);
    assert.equal(active, false);
    assert.equal(pressed, 'false');
    designer.toggleSnapToGrid();
    assert.deepEqual(designer.snapPointToGrid(13, 27), { x: 20, y: 20 });
    assert.equal(active, true);
    assert.equal(pressed, 'true');
    designer.snapToGrid = false;
    designer.updateSnapGridButton();
    assert.equal(pressed, 'false');
    assert.equal(saved, 2);
    assert.equal(panelUpdates, 2);
    const source = fs.readFileSync(require.resolve('../web/viewer/designer/designer.js'), 'utf8');
    assert.match(source, /getElementById\('btn-snap-grid'\)\.addEventListener\('click', \(\) => this\.toggleSnapToGrid\(\)\)/);
});

test('context menus close on outside pointer, Escape, blur and selection changes, releasing listeners', context => {
    const previous = { document: global.document, window: global.window };
    context.after(() => { global.document = previous.document; global.window = previous.window; });
    const handlers = new Map();
    const target = prefix => ({
        addEventListener(type, listener) { handlers.set(prefix + type, listener); },
        removeEventListener(type, listener) { assert.equal(handlers.get(prefix + type), listener); handlers.delete(prefix + type); }
    });
    global.document = { ...target('document:'), getElementById: () => null };
    global.window = target('window:');
    const designer = makeDesigner();
    designer.updateGroupButtons = () => {};
    for (const action of [
        () => handlers.get('document:pointerdown')({ target: 'outside' }),
        () => handlers.get('document:keydown')({ key: 'Escape' }),
        () => handlers.get('window:blur')(),
        () => designer.selectShape(null),
        () => designer.toggleShapeSelection({ id: 'new' }),
        () => { designer.startRubberBand({ x: 0, y: 0 }); designer.endRubberBand(false); }
    ]) {
        let removed = 0;
        designer.trackContextMenu({ contains: value => value === 'inside', remove: () => { removed++; } });
        handlers.get('document:pointerdown')({ target: 'inside' });
        assert.equal(removed, 0);
        action();
        assert.equal(removed, 1);
        assert.equal(handlers.size, 0);
        assert.equal(designer.contextMenuCleanup, null);
    }
});

test('renaming a graphic uses the application dialog before sending the request', async context => {
    const previous = { modal: global.modal, fetch: global.fetch };
    context.after(() => { global.modal = previous.modal; global.fetch = previous.fetch; });
    const designer = makeDesigner();
    const requests = [];
    global.modal = {
        async prompt(message, defaultValue) {
            assert.equal(defaultValue, 'Pump');
            return 'PumpUpdated';
        },
        async error(message) { assert.fail(message); }
    };
    global.fetch = async (url, options) => {
        requests.push({ url, method: options.method });
        return { ok: true, json: async () => ({ success: true }) };
    };
    await designer.renameView({ name: 'Pump', filename: 'Pump.json' });
    assert.deepEqual(requests, [{ url: '/api/views/Pump.json/PumpUpdated.json', method: 'PATCH' }]);
    global.modal.prompt = async () => null;
    await designer.renameView({ name: 'Pump', filename: 'Pump.json' });
    assert.equal(requests.length, 1);
});

test('renaming the open graphic updates its saved identity without discarding edits', async context => {
    const previous = { modal: global.modal, fetch: global.fetch };
    context.after(() => { global.modal = previous.modal; global.fetch = previous.fetch; });
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    global.modal = { prompt: async () => 'Renamed', error: async message => assert.fail(message) };
    const requests = [];
    global.fetch = async (url, options) => {
        requests.push({ url, method: options.method });
        return { ok: true, json: async () => ({ success: true }) };
    };
    await designer.renameView({ name: 'current', filename: 'current.json' });
    assert.equal(designer.loadedViewFilename, 'Renamed.json');
    assert.equal(designer.viewName, 'Renamed');
    assert.equal(JSON.parse(designer.savedViewSnapshot).name, 'Renamed');
    assert.equal(designer.viewTitle, 'Modified');
    assert.equal(designer.hasUnsavedChanges(), true);
    designer.createViewThumbnail = async () => null;
    assert.equal(await designer.saveView(), true);
    assert.deepEqual(requests.at(-1), { url: '/api/views/Renamed.json', method: 'POST' });
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('dirty detection includes view properties, shapes and undo to saved content', () => {
    const designer = makeDesigner();
    assert.equal(designer.hasUnsavedChanges(), false);
    designer.viewBackground = '#000000';
    assert.equal(designer.hasUnsavedChanges(), true);
    designer.viewBackground = '#ffffff';
    assert.equal(designer.hasUnsavedChanges(), false);
    designer.shapes.push({ id: 'shape_1', type: 'rectangle' });
    assert.equal(designer.hasUnsavedChanges(), true);
});

test('cancelled opening preserves the current view and releases the loading lock', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    designer.confirmViewReplacement = async () => false;
    global.fetch = async () => ({ ok: true, json: async () => ({ name: 'other' }) });
    assert.equal(await designer.loadViewFromServer('other.json'), false);
    assert.equal(designer.viewTitle, 'Modified');
    assert.equal(designer.loadedViewFilename, 'current.json');
    assert.equal(designer.hasUnsavedChanges(), true);
    assert.equal(designer.isReplacingView, false);
});

test('reference point uses fixed local coordinates and participates in dirty detection', () => {
    const designer = makeDesigner();
    assert.deepEqual(designer.getViewData().referencePoint, { x: 0, y: 0 });
    assert.equal(designer.setReferencePoint(-40, 80.5), true);
    assert.deepEqual(designer.getViewData().referencePoint, { x: -40, y: 80.5 });
    assert.equal(designer.hasUnsavedChanges(), true);
    designer.viewWidth = 2400;
    assert.deepEqual(designer.getViewData().referencePoint, { x: -40, y: 80.5 });
    assert.equal(designer.setReferencePoint(NaN, 10), false);
    assert.deepEqual(designer.referencePoint, { x: -40, y: 80.5 });
    assert.deepEqual(designer.normalizeReferencePoint({ x: Infinity, y: '80' }), { x: 0, y: 0 });
});

test('opening views restores their reference point with a legacy origin fallback', async () => {
    const designer = makeDesigner();
    designer.confirmViewReplacement = async () => true;
    global.fetch = async () => ({ ok: true, json: async () => ({ referencePoint: { x: 40, y: 80 } }) });
    assert.equal(await designer.loadViewFromServer('symbol.json'), true);
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    assert.equal(designer.hasUnsavedChanges(), false);
    global.fetch = async () => ({ ok: true, json: async () => ({}) });
    assert.equal(await designer.loadViewFromServer('legacy.json'), true);
    assert.deepEqual(designer.referencePoint, { x: 0, y: 0 });
});

test('reference point changes support undo and redo without moving shapes', () => {
    const designer = makeDesigner();
    designer.saveState = GraphicDesigner.prototype.saveState;
    Object.assign(designer, { history: [], historyIndex: -1, maxHistory: 50, selectedShape: null });
    designer.shapes = [{ id: 'shape_1', type: 'rectangle', x: 100, y: 120 }];
    designer.saveState();
    designer.setReferencePoint(40, 80);
    designer.undo();
    assert.deepEqual(designer.referencePoint, { x: 0, y: 0 });
    assert.equal(designer.shapes[0].x, 100);
    designer.redo();
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    assert.equal(designer.shapes[0].y, 120);
});

test('reference placement uses the canvas coordinates and grid without adding a shape', () => {
    const designer = makeDesigner();
    designer.currentTool = 'referencePoint';
    designer.canvas.getBoundingClientRect = () => ({ left: 100, top: 100, width: 600, height: 400 });
    designer.selectTool = tool => { designer.currentTool = tool; };
    designer.onMouseDown({ button: 0, clientX: 123, clientY: 143 });
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    assert.equal(designer.currentTool, 'referencePoint');
    assert.equal(designer.shapes.length, 0);
    designer.snapToGrid = false;
    designer.currentTool = 'referencePoint';
    designer.onMouseDown({ button: 0, clientX: 123, clientY: 143 });
    assert.deepEqual(designer.referencePoint, { x: 46, y: 86 });
});

test('opening the current view does not reload unsaved content', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    global.fetch = async () => { throw new Error('Unexpected reload'); };
    assert.equal(await designer.loadViewFromServer('current.json'), true);
    assert.equal(designer.viewTitle, 'Modified');
});

test('placing an unchanged reference clears selection without creating a history entry', () => {
    const designer = makeDesigner();
    designer.referencePoint = { x: 40, y: 80 };
    designer.currentTool = 'referencePoint';
    designer.selectedShape = { id: 'shape_1' };
    designer.selectedShapes = [designer.selectedShape];
    designer.getMousePoint = () => ({ x: 40, y: 80 });
    designer.selectTool = tool => { designer.currentTool = tool; };
    let rendered = false;
    let updated = false;
    designer.render = () => { rendered = true; };
    designer.updatePropertiesPanel = () => { updated = true; };
    designer.saveState = () => { throw new Error('Unchanged point must not add history'); };
    designer.onMouseDown({ button: 0 });
    assert.equal(designer.selectedShape, null);
    assert.deepEqual(designer.selectedShapes, []);
    assert.equal(rendered, true);
    assert.equal(updated, true);
});

test('saving includes the exact reference point in the REST payload', async () => {
    const designer = makeDesigner();
    designer.referencePoint = { x: -40, y: 80.5 };
    const thumbnail = 'data:image/png;base64,iVBORw0KGgo=';
    designer.createViewThumbnail = async () => thumbnail;
    let payload;
    global.fetch = async (url, options) => {
        payload = JSON.parse(options.body);
        return { json: async () => ({ success: true, exists: false }) };
    };
    assert.equal(await designer.saveView(), true);
    assert.deepEqual(payload.content.referencePoint, { x: -40, y: 80.5 });
    assert.equal(payload.content.thumbnail, thumbnail);
    assert.equal(designer.hasUnsavedChanges(), false);
});

function makeAnchorDesigner(context) {
    const designer = makeDesigner();
    Object.assign(designer, {
        currentTool: 'referencePoint', referencePoint: { x: 40, y: 80 },
        referenceDrag: null, selectedShape: null, selectedShapes: [], polygonPoints: [],
        history: [], historyIndex: -1, maxHistory: 50,
        saveState: GraphicDesigner.prototype.saveState,
        getMousePoint: event => ({ x: event.clientX, y: event.clientY }),
        updateCanvasCursor() {}, updateGroupButtons() {}
    });
    designer.saveState();
    const previousDocument = global.document;
    const listeners = new Map();
    const attributes = {};
    const button = {
        classList: { toggle() {} },
        getAttribute: () => 'referencePoint',
        setAttribute: (name, value) => { attributes[name] = value; }
    };
    global.document = {
        addEventListener: (name, handler) => listeners.set(name, handler),
        removeEventListener: (name, handler) => {
            assert.equal(listeners.get(name), handler);
            listeners.delete(name);
        },
        querySelectorAll: () => [],
        getElementById: id => id === 'btn-anchor' ? button : null
    };
    context.after(() => { global.document = previousDocument; });
    return { designer, listeners, attributes };
}

function makePolygonDesigner(context) {
    const result = makeAnchorDesigner(context);
    const previousWindow = global.window;
    global.window = {
        addEventListener: (name, handler) => result.listeners.set(`window:${name}`, handler),
        removeEventListener: (name, handler) => {
            assert.equal(result.listeners.get(`window:${name}`), handler);
            result.listeners.delete(`window:${name}`);
        }
    };
    context.after(() => { global.window = previousWindow; });
    const shape = { id: 'polygon_1', type: 'polygon', points: [
        { x: 40, y: 40 }, { x: 140, y: 40 }, { x: 140, y: 140 }, { x: 40, y: 140 }
    ] };
    Object.assign(result.designer, { currentTool: 'select', shapes: [shape], selectedShape: shape,
        selectedShapes: [shape], history: [], historyIndex: -1 });
    result.designer.saveState();
    return { ...result, shape };
}

test('polygon validation accepts concavity and rejects degeneracy, overlaps and intersections', () => {
    const designer = makeDesigner();
    const square = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 }, { x: 0, y: 100 }];
    const concave = [square[0], square[1], { x: 40, y: 40 }, square[2], square[3]];
    assert.equal(designer.isValidPolygon(square), true);
    assert.equal(designer.isValidPolygon(concave), true);
    assert.equal(designer.isValidPolygon(concave.toReversed()), true);
    for (const points of [
        square.slice(0, 2), [...square, square[0]],
        [square[0], square[2], square[1], square[3]],
        [{ x: 0, y: 0 }, { x: 50, y: 0 }, { x: 100, y: 0 }],
        [square[0], square[1], { x: 50, y: 0 }, square[2], square[3]],
        [square[0], square[1], { x: 50, y: 50 }, { x: 50, y: 0 }, square[3]],
        [square[0], square[1], { x: NaN, y: 100 }],
        [square[0], square[1], { x: 100, y: Infinity }]
    ]) assert.equal(designer.isValidPolygon(points), false);
});

test('polygon insertion covers the closing edge and deletion preserves at least three vertices with undo', context => {
    const { designer, shape } = makePolygonDesigner(context);
    const original = structuredClone(shape.points);
    assert.equal(designer.insertPolygonPoint(shape, 3), true);
    assert.deepEqual(shape.points[4], { x: 40, y: 90 });
    assert.equal(designer.history.length, 2);
    designer.undo();
    assert.deepEqual(designer.shapes[0].points, original);
    designer.redo();
    assert.equal(designer.shapes[0].points.length, 5);
    const current = designer.shapes[0];
    assert.equal(designer.deletePolygonPoint(current, 4), true);
    assert.equal(designer.deletePolygonPoint(current, 3), true);
    const before = structuredClone(current.points);
    const historyLength = designer.history.length;
    assert.equal(designer.deletePolygonPoint(current, 2), false);
    assert.equal(designer.insertPolygonPoint(current, -1), false);
    assert.equal(designer.deletePolygonPoint(current, 99), false);
    assert.deepEqual(current.points, before);
    assert.equal(designer.history.length, historyLength);
});

test('deleting a polygon vertex that would create a crossing does not alter the shape', context => {
    const { designer, shape } = makePolygonDesigner(context);
    shape.points = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 100 },
        { x: 50, y: 20 }, { x: 0, y: 100 }, { x: 20, y: 50 }];
    const original = structuredClone(shape.points);
    for (let index = 0; index < shape.points.length; index++) {
        const candidate = original.filter((point, pointIndex) => pointIndex !== index);
        if (!designer.isValidPolygon(candidate)) {
            assert.equal(designer.deletePolygonPoint(shape, index), false);
            assert.deepEqual(shape.points, original);
            return;
        }
    }
    assert.fail('fixture must contain a vertex whose removal makes the polygon invalid');
});

test('polygon vertex dragging uses grid snapping, preserves grab offset and saves one undo step', context => {
    const { designer, shape, listeners } = makePolygonDesigner(context);
    const original = structuredClone(shape.points);
    designer.startPolygonVertexDrag(0, { x: 43, y: 42 });
    designer.updatePolygonVertexDrag({ x: 58, y: 67 });
    assert.deepEqual(shape.points[0], { x: 60, y: 60 });
    assert.deepEqual(shape.points.slice(1), original.slice(1));
    assert.equal(designer.history.length, 1);
    listeners.get('mouseup')({ clientX: 58, clientY: 67 });
    assert.equal(designer.history.length, 2);
    assert.equal(listeners.size, 0);
    assert.equal(designer.polygonVertexDrag, null);
    designer.undo();
    assert.deepEqual(designer.shapes[0].points, original);
    designer.redo();
    assert.deepEqual(designer.shapes[0].points[0], { x: 60, y: 60 });
});

test('invalid polygon drags are rejected and blur or tool changes restore the original points', context => {
    const { designer, shape, listeners } = makePolygonDesigner(context);
    const original = structuredClone(shape.points);
    designer.startPolygonVertexDrag(0, shape.points[0]);
    designer.updatePolygonVertexDrag({ x: 140, y: 140 });
    assert.deepEqual(shape.points, original);
    designer.updatePolygonVertexDrag({ x: 60, y: 60 });
    listeners.get('window:blur')();
    assert.deepEqual(shape.points, original);
    assert.equal(designer.history.length, 1);
    assert.equal(listeners.size, 0);
    designer.startPolygonVertexDrag(0, shape.points[0]);
    designer.updatePolygonVertexDrag({ x: 60, y: 60 });
    designer.selectTool('rectangle');
    assert.deepEqual(shape.points, original);
    assert.equal(listeners.size, 0);
});

test('polygon click without movement preserves off-grid coordinates and creates no history entry', context => {
    const { designer, shape } = makePolygonDesigner(context);
    shape.points[0] = { x: 41, y: 43 };
    designer.startPolygonVertexDrag(0, { x: 43, y: 45 });
    designer.updatePolygonVertexDrag({ x: 43, y: 45 });
    designer.finishPolygonVertexDrag();
    assert.deepEqual(shape.points[0], { x: 41, y: 43 });
    assert.equal(designer.history.length, 1);
});

test('polygon keyboard deletion targets a vertex and Escape cancels its pending drag', context => {
    const { designer, shape, listeners } = makePolygonDesigner(context);
    designer.setupKeyboardShortcuts();
    const key = name => listeners.get('keydown')({ key: name, target: { tagName: 'BODY' }, preventDefault() {} });
    const original = structuredClone(shape.points);
    designer.startPolygonVertexDrag(0, shape.points[0]);
    designer.updatePolygonVertexDrag({ x: 60, y: 60 });
    key('Escape');
    assert.deepEqual(shape.points, original);
    assert.equal(designer.polygonVertexDrag, null);
    assert.equal(designer.history.length, 1);
    key('Delete');
    assert.equal(shape.points.length, 3);
    assert.equal(designer.shapes.length, 1);
    assert.equal(designer.polygonVertexIndex, null);
    designer.startPolygonVertexDrag(0, shape.points[0]);
    designer.finishPolygonVertexDrag();
    key('Delete');
    assert.equal(shape.points.length, 3);
    assert.equal(designer.shapes.length, 1);
    designer.undo();
    assert.equal(designer.polygonVertexIndex, null);
    assert.equal(designer.shapes[0].points.length, 4);
});

test('polygon selection separates resize, vertex and closing-edge handles with tooltips', context => {
    const { designer, shape } = makePolygonDesigner(context);
    const previousDocument = global.document;
    const previousNamespace = global.SVG_NS;
    const { document } = makeRenderer();
    const createElement = document.createElementNS.bind(document);
    document.createElementNS = (namespace, tagName) => {
        const element = createElement(namespace, tagName);
        element.classList = { add() {} };
        return element;
    };
    global.document = document;
    global.SVG_NS = 'http://www.w3.org/2000/svg';
    context.after(() => { global.document = previousDocument; global.SVG_NS = previousNamespace; });
    const elements = [];
    designer.canvas = { getBoundingClientRect: () => ({ width: 600 }), appendChild: handle => elements.push(handle) };
    designer.renderSelectionHandles();
    const handles = elements.filter(element => element.tagName === 'circle');
    const resizeHandles = elements.filter(element => element.attributes['data-handle']);
    assert.equal(resizeHandles.length, 8);
    assert.ok(resizeHandles.every(handle => {
        const centerX = Number(handle.attributes.x) + 4;
        const centerY = Number(handle.attributes.y) + 4;
        return centerX < 40 || centerX > 140 || centerY < 40 || centerY > 140;
    }));
    assert.equal(handles.length, 8);
    assert.deepEqual(handles.slice(0, 4).map(handle => handle.attributes['data-polygon-edge']), ['0', '1', '2', '3']);
    assert.equal(handles[3].attributes.cy, '90');
    assert.deepEqual(handles.slice(4).map(handle => handle.attributes['data-polygon-vertex']), ['0', '1', '2', '3']);
    assert.equal(handles[4].attributes.r, '12');
    assert.ok(handles.every(handle => handle.children[0].tagName === 'title'));
});

test('anchor mode toggles without changing the saved view', context => {
    const { designer, attributes } = makeAnchorDesigner(context);
    designer.currentTool = 'select';
    designer.savedViewSnapshot = designer.getViewSnapshot();
    designer.selectTool('referencePoint');
    assert.equal(designer.currentTool, 'referencePoint');
    assert.equal(attributes['aria-pressed'], 'true');
    designer.selectTool('referencePoint');
    assert.equal(designer.currentTool, 'select');
    assert.equal(attributes['aria-pressed'], 'false');
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('anchor command is in the toolbar next to magnetic guides, not in the drawing palette', () => {
    const html = fs.readFileSync(require.resolve('../web/viewer/designer.html'), 'utf8');
    const toolbar = html.slice(html.indexOf('<div id="toolbar">'), html.indexOf('<!-- Main content -->'));
    const palette = html.slice(html.indexOf('<div id="tool-palette">'), html.indexOf('<!-- Explorer panel -->'));
    assert.match(toolbar, /id="btn-anchor"/);
    assert.ok(toolbar.indexOf('id="btn-anchor"') > toolbar.indexOf('id="btn-snap-guides"'));
    assert.doesNotMatch(palette, /btn-anchor|referencePoint|anchor-icon/);
    const anchorButton = toolbar.match(/<button\s+id="btn-anchor"[^>]*>([\s\S]*?)<\/button>/)[1];
    assert.match(anchorButton, /<img src="icons\/anchor\.svg"/);
    assert.doesNotMatch(anchorButton, /<svg|<span|&#9875;/);
    assert.ok(fs.existsSync(require.resolve('../web/viewer/icons/anchor.svg')));
});

test('toolbar anchor click activates the anchor command', context => {
    const designer = makeDesigner();
    const previousDocument = global.document;
    const commands = new Map();
    global.document = {
        getElementById: id => ({ addEventListener: (event, handler) => commands.set(id, handler) })
    };
    context.after(() => { global.document = previousDocument; });
    let selectedTool;
    designer.selectTool = tool => { selectedTool = tool; };
    designer.setupToolbar();
    commands.get('btn-anchor')();
    assert.equal(selectedTool, 'referencePoint');
});

test('anchor is rendered and hit-testable only in anchor mode', context => {
    const designer = makeDesigner();
    const { document } = makeRenderer();
    const previousDocument = global.document;
    const previousNamespace = global.SVG_NS;
    global.document = document;
    global.SVG_NS = 'http://www.w3.org/2000/svg';
    context.after(() => { global.document = previousDocument; global.SVG_NS = previousNamespace; });
    const markers = [];
    designer.canvas.appendChild = element => markers.push(element);
    designer.currentTool = 'select';
    designer.renderReferencePoint();
    assert.equal(markers.length, 0);
    designer.currentTool = 'referencePoint';
    designer.referencePoint = { x: 40, y: 80 };
    designer.renderReferencePoint();
    assert.equal(markers.length, 1);
    assert.equal(markers[0].attributes.transform, 'translate(40 80)');
    assert.equal(markers[0].style.cursor, 'grab');
    const image = markers[0].children.find(child => child.tagName === 'image');
    assert.equal(image.attributes['pointer-events'], 'all');
    assert.equal(image.attributes.href, 'icons/reference-point.svg');
    assert.equal(image.attributes.x, '-14');
    assert.equal(image.attributes.y, '-14');
    assert.ok(fs.existsSync(require.resolve('../web/viewer/icons/reference-point.svg')));
    assert.equal(markers[0].children.some(child => child.tagName === 'path' || child.tagName === 'circle'), false);
});

test('dragging the anchor preserves the grab offset and commits a single undo step', context => {
    const { designer, listeners } = makeAnchorDesigner(context);
    designer.shapes = [{ id: 'shape_1', type: 'rectangle', x: 100, y: 120 }];
    designer.onMouseDown({ button: 0, clientX: 44, clientY: 82, target: { closest: () => ({}) }, preventDefault() {} });
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    listeners.get('mousemove')({ clientX: 84, clientY: 122, buttons: 1 });
    assert.deepEqual(designer.referencePoint, { x: 80, y: 120 });
    listeners.get('mousemove')({ clientX: 106, clientY: 142, buttons: 1 });
    assert.deepEqual(designer.referencePoint, { x: 100, y: 140 });
    assert.equal(designer.history.length, 1);
    listeners.get('mouseup')({ clientX: 106, clientY: 142 });
    assert.equal(designer.history.length, 2);
    assert.equal(listeners.size, 0);
    assert.equal(designer.referenceDrag, null);
    assert.equal(designer.shapes[0].x, 100);
    designer.undo();
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    designer.redo();
    assert.deepEqual(designer.referencePoint, { x: 100, y: 140 });
});

test('changing tools cancels an anchor drag and removes document listeners', context => {
    const { designer, listeners } = makeAnchorDesigner(context);
    designer.startReferenceDrag({ x: 40, y: 80 });
    designer.updateReferenceDrag({ x: 120, y: 160 });
    designer.selectTool('select');
    assert.deepEqual(designer.referencePoint, { x: 40, y: 80 });
    assert.equal(designer.history.length, 1);
    assert.equal(listeners.size, 0);
});

test('clicking an off-grid anchor without dragging preserves its exact coordinates', context => {
    const { designer, listeners } = makeAnchorDesigner(context);
    designer.referencePoint = { x: 40.5, y: 80.25 };
    designer.startReferenceDrag({ x: 42, y: 82 });
    listeners.get('mouseup')({ clientX: 42, clientY: 82 });
    assert.deepEqual(designer.referencePoint, { x: 40.5, y: 80.25 });
    assert.equal(designer.history.length, 1);
});

test('export uses the same model as REST saving, including the reference point', async () => {
    const designer = makeDesigner();
    designer.referencePoint = { x: 40, y: 80 };
    const previousDocument = global.document;
    const previousCreate = URL.createObjectURL;
    const previousRevoke = URL.revokeObjectURL;
    let exported;
    let clicked = false;
    let revoked;
    try {
        global.document = { createElement: () => ({ click() { clicked = true; } }) };
        URL.createObjectURL = blob => { exported = blob; return 'blob:test'; };
        URL.revokeObjectURL = url => { revoked = url; };
        designer.exportView();
        assert.deepEqual(JSON.parse(await exported.text()), designer.getViewData());
        assert.equal(clicked, true);
        assert.equal(revoked, 'blob:test');
    } finally {
        global.document = previousDocument;
        URL.createObjectURL = previousCreate;
        URL.revokeObjectURL = previousRevoke;
    }
});

test('concurrent openings cannot overwrite a view with a late response', async () => {
    const designer = makeDesigner();
    let resolveResponse;
    global.fetch = () => new Promise(resolve => { resolveResponse = resolve; });
    const opening = designer.loadViewFromServer('first.json');
    assert.equal(await designer.loadViewFromServer('second.json'), false);
    resolveResponse({ ok: true, json: async () => ({ name: 'first' }) });
    assert.equal(await opening, true);
    assert.equal(designer.loadedViewFilename, 'first.json');
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('edits made during saving remain dirty', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Saved title';
    global.fetch = async () => {
        designer.viewTitle = 'Later edit';
        return { json: async () => ({ success: true }) };
    };
    assert.equal(await designer.saveView(), true);
    assert.equal(designer.hasUnsavedChanges(), true);
});

test('new view cancellation preserves property-only modifications', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    designer.confirmViewReplacement = async () => false;
    await designer.newView();
    assert.equal(designer.viewTitle, 'Modified');
    assert.equal(designer.loadedViewFilename, 'current.json');
    assert.equal(designer.isReplacingView, false);
});

test('new view detaches the previously loaded filename', async () => {
    const designer = makeDesigner();
    designer.referencePoint = { x: 40, y: 80 };
    designer.confirmViewReplacement = async () => true;
    await designer.newView();
    assert.equal(designer.loadedViewFilename, null);
    assert.deepEqual(designer.referencePoint, { x: 0, y: 0 });
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('new view restores the canvas and grid defaults after opening a small symbol with multiple states', async () => {
    const designer = makeDesigner();
    const attributes = {};
    designer.canvas.setAttribute = (name, value) => { attributes[name] = String(value); };
    Object.assign(designer, { viewWidth: 240, viewHeight: 160, viewBackground: '#123456',
        showGrid: false, gridSize: 10, snapToGrid: false, fitWidth: true });
    const controller = designer.getTabsController();
    controller.load({ defaultTabId: 'red', tabs: [
        { id: 'main', name: 'Standard', shapes: [{ id: 'pump', type: 'rectangle' }] },
        { id: 'red', name: 'Rouge', shapes: [{ id: 'pump', type: 'rectangle', fill: '#ff0000' }] }
    ] });
    designer.confirmViewReplacement = async () => true;
    let rendered;
    designer.render = () => { rendered = { showGrid: designer.showGrid, gridSize: designer.gridSize,
        width: designer.viewWidth, height: designer.viewHeight, attributes: { ...attributes } }; };
    await designer.newView();
    assert.deepEqual(rendered, { showGrid: true, gridSize: 20, width: 1200, height: 800,
        attributes: { width: '1200', height: '800', viewBox: '0 0 1200 800' } });
    assert.equal(designer.snapToGrid, true);
    assert.equal(designer.fitWidth, false);
    assert.equal(designer.canvas.style.backgroundColor, '#ffffff');
    assert.equal(controller.model.tabs.length, 1);
    assert.equal(controller.model.activeTabId, 'main');
    assert.equal(controller.model.defaultTabId, 'main');
    assert.deepEqual(designer.shapes, []);
    assert.equal(designer.hasUnsavedChanges(), false);
});

function makeSplitterEnvironment(context, saved = {}, horizontalExplorer = false) {
    const elements = {};
    const storage = new Map(Object.entries(saved));
    const windowEvents = {};
    function element(width) {
        const events = {};
        const classes = new Set();
        return {
            style: {}, attributes: {}, captured: null, width,
            classList: { add: name => classes.add(name), remove: name => classes.delete(name), contains: name => classes.has(name) },
            getBoundingClientRect() {
                return {
                    width: parseFloat(this.style.width) || this.width,
                    height: parseFloat(this.style.flex?.split(' ')[2]) || this.height || 0
                };
            },
            setAttribute(name, value) { this.attributes[name] = value; },
            addEventListener(name, handler) { (events[name] ??= []).push(handler); },
            setPointerCapture(pointerId) { this.captured = pointerId; },
            hasPointerCapture(pointerId) { return this.captured === pointerId; },
            releasePointerCapture() { this.captured = null; },
            emit(name, values = {}) {
                for (const handler of events[name] || []) handler({ preventDefault() {}, button: 0, pointerId: 1, ...values });
            }
        };
    }
    for (const [id, width] of Object.entries({ 'main-content': 1100, 'tool-palette': 80, 'explorer-panel': 250, 'properties-panel': 300, 'explorer-splitter': 6, 'properties-splitter': 6 })) {
        elements[id] = element(width);
    }
    const body = element(0);
    const globals = { document: global.document, window: global.window, localStorage: global.localStorage, getComputedStyle: global.getComputedStyle };
    global.document = { getElementById: id => elements[id], body };
    global.window = { addEventListener: (name, handler) => { windowEvents[name] = handler; } };
    global.localStorage = { getItem: key => storage.get(key) ?? null, setItem: (key, value) => storage.set(key, value) };
    if (horizontalExplorer) {
        elements['explorer-panel'].clientHeight = 600;
        elements['explorer-shapes'] = element(250);
        elements['explorer-graphics'] = element(250);
        elements['explorer-height-splitter'] = element(250);
        elements['explorer-height-splitter'].height = 6;
        global.getComputedStyle = () => ({ paddingTop: '15px', paddingBottom: '15px', rowGap: '12px' });
    }
    context.after(() => {
        for (const [key, value] of Object.entries(globals)) {
            if (value === undefined) delete global[key];
            else global[key] = value;
        }
    });
    makeDesigner().setupPanelSplitters();
    if (horizontalExplorer) makeDesigner().setupExplorerHeightSplitter();
    return { elements, body, storage, resize: () => windowEvents.resize() };
}

test('both splitters resize in the correct direction, clamp and persist widths', context => {
    const { elements, body, storage } = makeSplitterEnvironment(context);
    const left = elements['explorer-splitter'];
    left.emit('pointerdown', { clientX: 330 });
    left.emit('pointermove', { clientX: 390 });
    assert.equal(elements['explorer-panel'].style.width, '310px');
    left.emit('pointerup');
    assert.equal(storage.get('designer.explorerWidth'), '310');
    assert.equal(body.classList.contains('panel-resizing'), false);
    const right = elements['properties-splitter'];
    right.emit('pointerdown', { clientX: 800 });
    right.emit('pointermove', { clientX: 750 });
    assert.equal(elements['properties-panel'].style.width, '350px');
    right.emit('pointermove', { clientX: -1000 });
    assert.equal(elements['properties-panel'].style.width, '458px');
    right.emit('pointercancel');
    assert.equal(body.classList.contains('panel-resizing'), false);
    assert.equal(right.captured, null);
});

test('splitters support keyboard resizing and double-click reset', context => {
    const { elements, storage } = makeSplitterEnvironment(context);
    const right = elements['properties-splitter'];
    right.emit('keydown', { key: 'ArrowLeft', shiftKey: true });
    assert.equal(elements['properties-panel'].style.width, '350px');
    right.emit('dblclick');
    assert.equal(elements['properties-panel'].style.width, '300px');
    assert.equal(storage.get('designer.propertiesWidth'), '300');
    const left = elements['explorer-splitter'];
    left.emit('keydown', { key: 'Home' });
    assert.equal(elements['explorer-panel'].style.width, '200px');
});

test('restored widths and narrow windows preserve space for the canvas', context => {
    const { elements, resize } = makeSplitterEnvironment(context, { 'designer.explorerWidth': '2000', 'designer.propertiesWidth': '300' });
    const width = id => elements[id].getBoundingClientRect().width;
    assert.equal(width('explorer-panel') + width('properties-panel'), 768);
    elements['main-content'].width = 390;
    resize();
    assert.ok(Math.abs(width('explorer-panel') + width('properties-panel') - 200.5) < 0.001);
    assert.ok(width('explorer-panel') > 0);
    assert.ok(width('properties-panel') > 0);
});

test('horizontal explorer splitter resizes, clamps and persists its height ratio', context => {
    const { elements, body, storage } = makeSplitterEnvironment(context, {}, true);
    const splitter = elements['explorer-height-splitter'];
    const height = id => elements[id].getBoundingClientRect().height;
    assert.equal(height('explorer-shapes'), 270);
    assert.equal(height('explorer-graphics'), 270);
    splitter.emit('pointerdown', { clientY: 300 });
    splitter.emit('pointermove', { clientY: 390 });
    assert.equal(height('explorer-shapes'), 360);
    assert.equal(height('explorer-graphics'), 180);
    splitter.emit('pointerup');
    assert.ok(Math.abs(Number(storage.get('designer.explorerShapesRatio')) - 2 / 3) < 1e-9);
    assert.equal(body.classList.contains('explorer-height-resizing'), false);
    assert.equal(splitter.captured, null);
    splitter.emit('pointerdown', { clientY: 300 });
    splitter.emit('pointermove', { clientY: 2000 });
    assert.equal(height('explorer-graphics'), 96);
    splitter.emit('pointercancel');
    assert.equal(body.classList.contains('explorer-height-resizing'), false);
});

test('horizontal explorer splitter supports keyboard steps, bounds and reset', context => {
    const { elements, storage } = makeSplitterEnvironment(context, {}, true);
    const splitter = elements['explorer-height-splitter'];
    splitter.emit('keydown', { key: 'ArrowDown', shiftKey: true });
    assert.equal(elements['explorer-shapes'].getBoundingClientRect().height, 324);
    assert.equal(splitter.attributes['aria-valuenow'], 60);
    splitter.emit('keydown', { key: 'Home' });
    assert.equal(elements['explorer-shapes'].getBoundingClientRect().height, 96);
    splitter.emit('keydown', { key: 'End' });
    assert.equal(elements['explorer-graphics'].getBoundingClientRect().height, 96);
    splitter.emit('dblclick');
    assert.equal(splitter.attributes['aria-valuenow'], 50);
    assert.equal(storage.get('designer.explorerShapesRatio'), '0.5');
});

test('horizontal explorer restores its ratio and keeps both sections in short windows', context => {
    const { elements, resize } = makeSplitterEnvironment(context, { 'designer.explorerShapesRatio': '0.7' }, true);
    assert.equal(elements['explorer-shapes'].getBoundingClientRect().height, 378);
    elements['explorer-panel'].clientHeight = 150;
    resize();
    assert.equal(elements['explorer-shapes'].getBoundingClientRect().height, 45);
    assert.equal(elements['explorer-graphics'].getBoundingClientRect().height, 45);
    elements['explorer-panel'].clientHeight = 600;
    resize();
    assert.equal(elements['explorer-shapes'].getBoundingClientRect().height, 378);
});

test('toolset location is saved and changes participate in dirty detection', async () => {
    const designer = makeDesigner();
    designer.viewToolset = 'Process/Pumps/Primary';
    assert.equal(designer.hasUnsavedChanges(), true);
    let payload;
    global.fetch = async (url, options) => {
        payload = JSON.parse(options.body);
        return { json: async () => ({ success: true }) };
    };
    assert.equal(await designer.saveView(), true);
    assert.equal(payload.toolset, 'Process/Pumps/Primary');
    assert.equal(payload.overwrite, true);
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('opening nested views restores the actual toolset with a root fallback', async () => {
    const designer = makeDesigner();
    designer.confirmViewReplacement = async () => true;
    global.fetch = async () => ({ ok: true, json: async () => ({ toolset: 'Process/Pumps' }) });
    assert.equal(await designer.loadViewFromServer('Pump.json'), true);
    assert.equal(designer.viewToolset, 'Process/Pumps');
    global.fetch = async () => ({ ok: true, json: async () => ({}) });
    assert.equal(await designer.loadViewFromServer('legacy.json'), true);
    assert.equal(designer.viewToolset, '');
});

test('cancelled duplicate creation does not submit an overwrite', async context => {
    const designer = makeDesigner();
    designer.loadedViewFilename = null;
    const previousModal = global.modal;
    global.modal = { confirm: async () => false };
    context.after(() => { global.modal = previousModal; });
    const requests = [];
    global.fetch = async (url, options) => {
        requests.push(JSON.parse(options.body));
        return { json: async () => ({ success: false, exists: true }) };
    };
    assert.equal(await designer.saveView(), false);
    assert.equal(requests.length, 1);
    assert.equal(requests[0].overwrite, false);
});

test('confirmed duplicate creation submits an explicit overwrite only after confirmation', async context => {
    const designer = makeDesigner();
    designer.loadedViewFilename = null;
    const previousModal = global.modal;
    let confirmed = false;
    global.modal = { confirm: async () => { confirmed = true; return true; } };
    context.after(() => { global.modal = previousModal; });
    const overwrites = [];
    global.fetch = async (url, options) => {
        const request = JSON.parse(options.body);
        if (request.overwrite) assert.equal(confirmed, true);
        overwrites.push(request.overwrite);
        return { json: async () => ({ success: request.overwrite, exists: true }) };
    };
    assert.equal(await designer.saveView(), true);
    assert.deepEqual(overwrites, [false, true]);
});

test('toolset tree includes empty folders, all ancestors and root views', () => {
    const designer = makeDesigner();
    const root = designer.buildToolsetTree([
        { filename: 'main.json' },
        { filename: 'Pump.json', toolset: 'Process/Pumps/Primary' }
    ], ['Library/Empty']);
    assert.equal(root.views[0].filename, 'main.json');
    assert.deepEqual(root.folders.map(folder => folder.name), ['Library', 'Process']);
    assert.equal(root.folders[0].folders[0].path, 'Library/Empty');
    assert.equal(root.folders[1].folders[0].folders[0].views[0].filename, 'Pump.json');
});

test('inserting a symbol stores one reference at the clicked anchor, not copied source shapes', async () => {
    const designer = makeDesigner();
    designer.chooseSymbolView = async () => ({ name: 'Pump', title: 'Pump', filename: 'Pump.json' });
    designer.symbolEngine = new ViewSymbolEngine(async () => ({
        ok: true,
        json: async () => ({
            name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 },
            shapes: [{ id: 'source_shape', type: 'rectangle', x: 10, y: 20, width: 30, height: 40 }]
        })
    }));
    designer.selectShape = shape => { designer.selectedShape = shape; designer.selectedShapes = [shape]; };
    let selectedTool;
    designer.selectTool = tool => { selectedTool = tool; };
    assert.equal(await designer.insertSymbolAt({ x: 123, y: 147 }), true);
    assert.equal(selectedTool, 'select');
    assert.equal(designer.shapes.length, 1);
    assert.deepEqual(designer.getViewData().shapes[0], {
        id: 'shape_0', type: 'symbol', name: 'symbol_1', viewName: 'Pump',
        x: 120, y: 140, width: 200, height: 100, rotation: 0, opacity: 1, bindings: {}, events: []
    });
    assert.equal(designer.shapes[0].shapes, undefined);
});

test('choosing a symbol prepares a cursor preview without inserting until placement', async () => {
    const designer = makeDesigner();
    designer.symbolPlacementGeneration = 0;
    designer.chooseSymbolView = async () => ({ name: 'Pump' });
    designer.symbolEngine = new ViewSymbolEngine(async () => ({ ok: true, json: async () => ({ name: 'Pump', width: 200, height: 100, shapes: [] }) }));
    designer.selectTool = tool => { designer.currentTool = tool; };
    designer.selectShape = shape => { designer.selectedShape = shape; designer.selectedShapes = [shape]; };
    assert.equal(await designer.beginSymbolPlacement(), true);
    assert.equal(designer.currentTool, 'symbol');
    assert.equal(designer.shapes.length, 0);
    assert.equal(designer.hasUnsavedChanges(), false);
    assert.equal(designer.pendingSymbol.viewName, 'Pump');
    assert.equal(await designer.placePendingSymbol({ x: 321, y: 199 }), true);
    assert.equal(designer.pendingSymbol, null);
    assert.equal(designer.shapes.length, 1);
    assert.deepEqual([designer.shapes[0].x, designer.shapes[0].y], [320, 200]);
});

async function makeSymbolPicker(context, views = null) {
    const designer = makeDesigner();
    designer.availableViews = views || [{ name: 'Pump', title: 'Pompe', filename: 'Pump.json' }, { name: 'Motor', title: 'Moteur', filename: 'Motor.json' }];
    const previous = { document: global.document, modal: global.modal };
    const elements = [];
    const keyHandlers = new Set();
    let closed = 0;
    function element(tagName) {
        const listeners = new Map();
        const selected = new Set();
        const node = {
            tagName, children: [], style: {}, attributes: {}, className: '', disabled: false,
            classList: { toggle(name, active) { if (active) selected.add(name); else selected.delete(name); }, contains: name => selected.has(name) },
            setAttribute(name, value) { this.attributes[name] = String(value); },
            appendChild(child) { this.children.push(child); },
            append(...children) { this.children.push(...children); },
            addEventListener(name, handler) { (listeners.get(name) || listeners.set(name, []).get(name)).push(handler); },
            emit(name, values = {}) { for (const handler of listeners.get(name) || []) handler({ target: this, preventDefault() {}, stopPropagation() {}, stopImmediatePropagation() {}, ...values }); },
            click() { if (!this.disabled) this.emit('click'); },
            focus() {},
            getBoundingClientRect() { return { width: 880, height: 620 }; },
            querySelectorAll(selector) {
                const children = this.children.flatMap(child => [child, ...child.querySelectorAll(selector)]);
                return children.filter(child => selector === 'button' ? child.tagName === 'button' : child.className.split(' ').includes(selector.slice(1)));
            },
            querySelector(selector) { return this.querySelectorAll(selector)[0] || null; }
        };
        elements.push(node);
        return node;
    }
    global.document = {
        createElement: element, body: element('body'),
        addEventListener: (name, handler) => { if (name === 'keydown') keyHandlers.add(handler); },
        removeEventListener: (name, handler) => { if (name === 'keydown') keyHandlers.delete(handler); }
    };
    global.modal = {
        createModal() {
            const dialog = element('div');
            dialog._escHandler = () => dialog.querySelector('button')?.click();
            keyHandlers.add(dialog._escHandler);
            return dialog;
        },
        createContent() {
            const content = element('div');
            content._bodyDiv = element('div');
            content.appendChild(content._bodyDiv);
            return content;
        },
        createButton(text) { const button = element('button'); button.textContent = text; return button; },
        closeModal() { closed++; }
    };
    context.after(() => { global.document = previous.document; global.modal = previous.modal; });
    const result = designer.chooseSymbolView();
    await Promise.resolve();
    return {
        designer, result,
        choices: elements.filter(node => node.className.split(' ').includes('symbol-choice')),
        confirm: elements.find(node => node.textContent === 'OK'),
        cancel: elements.find(node => node.textContent === 'Annuler'),
        filter: elements.find(node => node.id === 'symbol-toolset-filter'),
        search: elements.find(node => node.id === 'symbol-search'),
        empty: elements.find(node => node.className === 'symbol-picker-empty'),
        content: elements.find(node => node.className === 'symbol-picker-dialog'),
        dialog: document.body.children[0],
        escape() { for (const handler of [...keyHandlers]) handler({ key: 'Escape', preventDefault() {} }); },
        get closed() { return closed; }
    };
}

test('symbol picker single click only selects; OK confirms the selected symbol', async context => {
    const picker = await makeSymbolPicker(context);
    let resolved = false;
    picker.result.then(() => { resolved = true; });
    assert.equal(picker.confirm.disabled, true);
    picker.choices[0].click();
    await Promise.resolve();
    assert.equal(resolved, false);
    assert.equal(picker.closed, 0);
    assert.equal(picker.choices[0].attributes['aria-pressed'], 'true');
    assert.equal(picker.confirm.disabled, false);
    picker.choices[1].click();
    assert.equal(picker.choices[0].attributes['aria-pressed'], 'false');
    picker.confirm.click();
    assert.equal((await picker.result).name, 'Motor');
    assert.equal(picker.closed, 1);
});

test('symbol picker double click confirms once and Escape cancels a selection', async context => {
    const picker = await makeSymbolPicker(context);
    picker.choices[0].click();
    picker.choices[0].emit('dblclick');
    assert.equal((await picker.result).name, 'Pump');
    picker.choices[0].emit('dblclick');
    assert.equal(picker.closed, 1);
});

test('Escape in the symbol picker never accepts the first or selected symbol', async context => {
    const picker = await makeSymbolPicker(context);
    picker.choices[0].click();
    picker.escape();
    assert.equal(await picker.result, null);
    assert.equal(picker.closed, 1);
});

test('symbol picker backdrop cannot dismiss the modal or lose the selected symbol', async context => {
    const picker = await makeSymbolPicker(context);
    picker.choices[0].click();
    picker.dialog.emit('pointerdown', { button: 0, clientX: 20, clientY: 20 });
    picker.dialog.emit('click', { clientX: 20, clientY: 20 });
    assert.equal(picker.closed, 0);
    assert.equal(picker.choices[0].attributes['aria-pressed'], 'true');
    assert.equal(picker.confirm.disabled, false);
    assert.equal(picker.content.attributes.role, 'dialog');
    assert.equal(picker.content.attributes['aria-modal'], 'true');
    picker.cancel.click();
    assert.equal(await picker.result, null);
});

test('resizing the symbol picker cannot dismiss it when release produces a backdrop click', async context => {
    const picker = await makeSymbolPicker(context);
    picker.choices[0].click();
    picker.dialog.emit('pointerdown', { target: picker.content, button: 0, clientX: 880, clientY: 620 });
    picker.content.getBoundingClientRect = () => ({ width: 980, height: 720 });
    picker.dialog.emit('click', { target: picker.dialog, clientX: 980, clientY: 720 });
    assert.equal(picker.closed, 0);
    assert.equal(picker.confirm.disabled, false);
    assert.equal(picker.choices[0].attributes['aria-pressed'], 'true');
    picker.confirm.click();
    assert.equal((await picker.result).name, 'Pump');
});

test('dragging on the backdrop or receiving a click without pointer-down never dismisses the picker', async context => {
    const picker = await makeSymbolPicker(context);
    picker.dialog.emit('click', { clientX: 40, clientY: 40 });
    assert.equal(picker.closed, 0);
    picker.dialog.emit('pointerdown', { button: 0, clientX: 40, clientY: 40 });
    picker.dialog.emit('click', { clientX: 100, clientY: 100 });
    assert.equal(picker.closed, 0);
    picker.cancel.click();
    assert.equal(await picker.result, null);
});

test('symbol picker is resizable and filters shared toolsets without accepting hidden selection', async context => {
    const picker = await makeSymbolPicker(context, [
        { name: 'LocalPump', title: 'Pompe locale', library: 'project', toolset: 'SCADA/Pumps' },
        { name: 'SharedPump', title: 'Pompe partagee', library: 'shared', toolset: 'SCADA/Pumps' },
        { name: 'DeepPump', title: 'Pompe primaire', library: 'shared', toolset: 'SCADA/Pumps/Primary' },
        { name: 'Motor', title: 'Moteur', library: 'shared', toolset: 'SCADA/Motors' }
    ]);
    assert.equal(picker.content.style.resize, 'both');
    assert.equal(picker.content.style.overflow, 'hidden');
    assert.equal(picker.content._bodyDiv.style.minHeight, '0');
    picker.choices[0].click();
    assert.equal(picker.confirm.disabled, false);
    picker.filter.value = JSON.stringify({ library: 'shared', path: 'SCADA/Pumps' });
    picker.filter.emit('change');
    assert.deepEqual(picker.choices.map(choice => !!choice.hidden), [true, false, false, true]);
    assert.equal(picker.confirm.disabled, true);
    assert.equal(picker.choices[0].attributes['aria-pressed'], 'false');
    picker.choices[2].click();
    picker.confirm.click();
    assert.equal((await picker.result).name, 'DeepPump');
});

test('symbol search combines with toolsets and clears a hidden selection', async context => {
    const picker = await makeSymbolPicker(context, [
        { name: 'Pump', title: 'Pompe r\u00e9seau', library: 'project', toolset: 'Heating' },
        { name: 'SharedPump', title: 'Pompe r\u00e9seau', library: 'shared', toolset: 'Heating' },
        { name: 'Motor', title: 'Moteur', library: 'shared', toolset: 'Cooling' }
    ]);
    picker.choices[2].click();
    picker.search.value = 'RESEAU';
    picker.search.emit('input');
    assert.deepEqual(picker.choices.map(choice => choice.hidden), [false, false, true]);
    assert.equal(picker.confirm.disabled, true);
    picker.filter.value = JSON.stringify({ library: 'shared', path: 'Heating' });
    picker.filter.emit('change');
    assert.deepEqual(picker.choices.map(choice => choice.hidden), [true, false, true]);
    picker.search.value = 'absent';
    picker.search.emit('input');
    assert.equal(picker.empty.hidden, false);
    picker.search.value = '';
    picker.search.emit('input');
    assert.deepEqual(picker.choices.map(choice => choice.hidden), [true, false, true]);
    assert.equal(picker.empty.hidden, true);
    picker.filter.value = '';
    picker.filter.emit('change');
    assert.ok(picker.choices.every(choice => !choice.hidden));
    picker.cancel.click();
    assert.equal(await picker.result, null);
});

test('symbol toolset filters include ancestors and keep similarly prefixed folders distinct', () => {
    const designer = makeDesigner();
    const filters = designer.getSymbolToolsetFilters([
        { library: 'shared', toolset: 'SCADA/Pumps/Primary' },
        { library: 'project', toolset: 'SCADA/Pumps' }
    ]);
    assert.equal(filters[0].label, 'Tous les toolsets');
    assert.ok(filters.some(filter => filter.library === 'shared' && filter.path === 'SCADA'));
    assert.ok(filters.some(filter => filter.library === 'shared' && filter.path === 'SCADA/Pumps'));
    const filter = filters.find(item => item.library === 'shared' && item.path === 'SCADA/Pumps');
    assert.equal(designer.matchesSymbolToolset({ library: 'shared', toolset: 'SCADA/PumpsExtra' }, filter), false);
    assert.equal(designer.matchesSymbolToolset({ library: 'project', toolset: 'SCADA/Pumps' }, filter), false);
    assert.equal(designer.matchesSymbolToolset({ library: 'shared', toolset: 'SCADA/Pumps/Primary' }, filter), true);
});

test('symbol picker keyboard navigation cannot reach canvas shortcuts', async context => {
    const picker = await makeSymbolPicker(context);
    let stopped = false;
    picker.dialog.emit('keydown', { key: 'ArrowDown', stopPropagation() { stopped = true; } });
    assert.equal(stopped, true);
    assert.equal(picker.closed, 0);
    picker.cancel.click();
    assert.equal(await picker.result, null);
});

test('dragging a library view to the canvas inserts it at the drop coordinates', async () => {
    const designer = makeDesigner();
    const values = new Map();
    let prevented = false;
    let added;
    designer.viewName = 'Overview';
    designer.canvas.classList = { remove() {} };
    designer.getMousePoint = event => ({ x: event.clientX, y: event.clientY });
    designer.insertSymbolAt = (point, viewName) => { added = { point, viewName }; return Promise.resolve(true); };
    const draggable = { classList: { add() {} } };
    assert.equal(designer.startViewDrag({
        currentTarget: draggable,
        dataTransfer: { setData: (type, value) => values.set(type, value), effectAllowed: '' }
    }, { name: 'PompeTest' }), true);
    assert.equal(values.get('application/x-instant-service-view'), 'PompeTest');
    assert.equal(await designer.dropViewOnCanvas({
        dataTransfer: { getData: type => values.get(type) },
        clientX: 420, clientY: 275,
        preventDefault() { prevented = true; }
    }), true);
    assert.equal(prevented, true);
    assert.deepEqual(added, { point: { x: 420, y: 275 }, viewName: 'PompeTest' });
});

test('a view cannot be dragged into itself as a symbol', () => {
    const designer = makeDesigner();
    designer.viewName = 'Pump';
    let prevented = false;
    assert.equal(designer.startViewDrag({
        preventDefault() { prevented = true; },
        dataTransfer: { setData() { throw new Error('Self reference must not be draggable'); } }
    }, { name: 'Pump' }), false);
    assert.equal(prevented, true);
});

test('opening a view resolves its symbol definitions before displaying it', async () => {
    const designer = makeDesigner();
    designer.confirmViewReplacement = async () => true;
    const requests = [];
    global.fetch = async url => {
        requests.push(url);
        if (url === '/api/views/Overview.json') {
            return { ok: true, json: async () => ({
                name: 'Overview', title: 'Overview', width: 800, height: 600,
                shapes: [{ id: 'pump_instance', type: 'symbol', name: 'symbol_1', viewName: 'Pump', x: 300, y: 200, width: 200, height: 100 }]
            }) };
        }
        if (url === '/api/views/Pump.json') {
            return { ok: true, json: async () => ({
                name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 },
                shapes: [{ id: 'motor', type: 'ellipse', cx: 80, cy: 40, rx: 20, ry: 20 }]
            }) };
        }
        throw new Error(`Unexpected request: ${url}`);
    };
    assert.equal(await designer.loadViewFromServer('Overview.json'), true);
    assert.deepEqual(requests, ['/api/views/Overview.json', '/api/views/Pump.json']);
    assert.equal(designer.shapes.length, 1);
    assert.equal(designer.shapes[0].type, 'symbol');
    assert.equal(designer.shapes[0].shapes, undefined);
    const [expanded] = designer.symbolEngine.expandShapes(designer.shapes, { interactive: true });
    assert.equal(expanded.instanceTransform, 'translate(300 200) rotate(0) scale(1 1) translate(-40 -25)');
    assert.equal(expanded.shapes[0].id, 'pump_instance__motor');
});

test('opening a view with a deleted symbol succeeds, warns and preserves the saved reference', async context => {
    const previousFetch = global.fetch;
    context.after(() => { global.fetch = previousFetch; });
    const designer = makeDesigner();
    designer.confirmViewReplacement = async () => true;
    let status;
    designer.updateStatus = message => { status = message; };
    const instance = { id: 'missing', name: 'symbol_1', type: 'symbol', viewName: 'DeletedPump',
        x: 100, y: 80, width: 200, height: 100, rotation: 25, textOverrides: { tag: 'P-201' } };
    global.fetch = async url => url === '/api/views/Overview.json'
        ? new Response(JSON.stringify({ name: 'Overview', shapes: [instance] }), { status: 200 })
        : new Response(null, { status: 404 });
    assert.equal(await designer.loadViewFromServer('Overview.json'), true);
    assert.match(status, /Symboles introuvables : DeletedPump/);
    assert.deepEqual(designer.getViewData().shapes[0], designer.normalizeShape(structuredClone(instance)));
    assert.deepEqual(designer.getSymbolTextFields('DeletedPump'), []);
    assert.equal(designer.hasUnsavedChanges(), false);
    const [placeholder] = designer.symbolEngine.expandShapes(designer.shapes, { interactive: true });
    assert.equal(placeholder.symbolHitArea, true);
    assert.equal(placeholder.shapes.find(shape => shape.type === 'text').text, 'DeletedPump');
});

test('missing symbol properties display a status and an external-icon replacement command', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    const element = () => ({ children: [], listeners: {}, attributes: {},
        append(...children) { this.children.push(...children); },
        setAttribute(name, value) { this.attributes[name] = value; },
        addEventListener(name, listener) { this.listeners[name] = listener; } });
    global.document = { createElement: element };
    const designer = makeDesigner();
    designer.symbolEngine.views.set('Absent', designer.symbolEngine.createMissingView('Absent'));
    const properties = new DesignerPropertiesPanel(designer);
    const container = element();
    properties.renderSymbolSourceState({ querySelector: () => container }, { viewName: 'Absent' });
    assert.equal(container.children[0].textContent, 'Symbole introuvable');
    assert.equal(container.children[0].attributes.role, 'status');
    assert.equal(container.children[1].children[0].src, 'icons/symbol.svg');
    assert.equal(container.children[1].children[1].textContent, 'Remplacer le symbole');
    const healthy = element();
    properties.renderSymbolSourceState({ querySelector: () => healthy }, { viewName: 'Healthy' });
    assert.equal(healthy.children.length, 0);
});

test('replacing a missing symbol preserves its visible location and commits one undo step', async () => {
    const designer = makeDesigner();
    const instance = { id: 'missing', type: 'symbol', viewName: 'Absent', x: 30, y: 40,
        width: 240, height: 160, rotation: 25, textOverrides: { tag: 'P-101' }, opacity: 0.8 };
    designer.selectedShape = instance;
    designer.shapes = [instance];
    const original = structuredClone(instance);
    designer.symbolEngine = new ViewSymbolEngine(async () => new Response(JSON.stringify({
        name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 }, shapes: []
    }), { status: 200 }));
    designer.symbolEngine.views.set('Absent', designer.symbolEngine.createMissingView('Absent'));
    const before = designer.symbolEngine.getInstanceBounds(instance);
    designer.chooseSymbolView = async () => ({ name: 'Pump' });
    let saved = 0;
    designer.saveState = () => { saved++; };
    assert.equal(await new DesignerPropertiesPanel(designer).replaceMissingSymbol(instance), true);
    assert.deepEqual(instance, { ...original, viewName: 'Pump', x: instance.x, y: instance.y });
    const after = designer.symbolEngine.getInstanceBounds(instance);
    for (const key of ['left', 'top', 'right', 'bottom']) {
        assert.ok(Math.abs(before[key] - after[key]) < 1e-8, key);
    }
    assert.notEqual(instance.x, original.x);
    assert.notEqual(instance.y, original.y);
    assert.equal(saved, 1);
});

test('cancelled or stale symbol replacement does not modify the instance', async () => {
    const designer = makeDesigner();
    const instance = { id: 'missing', type: 'symbol', viewName: 'Absent' };
    designer.selectedShape = instance;
    designer.saveState = () => { throw new Error('Unexpected commit'); };
    const properties = new DesignerPropertiesPanel(designer);
    designer.chooseSymbolView = async () => null;
    assert.equal(await properties.replaceMissingSymbol(instance), false);
    designer.chooseSymbolView = async () => {
        designer.selectedShape = null;
        return { name: 'Pump' };
    };
    assert.equal(await properties.replaceMissingSymbol(instance), false);
    assert.equal(instance.viewName, 'Absent');
});

test('changing views while a replacement definition loads never changes the old instance', async () => {
    const designer = makeDesigner();
    const instance = { id: 'missing', type: 'symbol', viewName: 'Absent' };
    designer.selectedShape = instance;
    designer.chooseSymbolView = async () => ({ name: 'Pump' });
    let resolveDefinition;
    designer.symbolEngine = new ViewSymbolEngine(() => new Promise(resolve => { resolveDefinition = resolve; }));
    designer.saveState = () => { throw new Error('Unexpected commit'); };
    const replacing = new DesignerPropertiesPanel(designer).replaceMissingSymbol(instance);
    await Promise.resolve();
    designer.symbolEngine = new ViewSymbolEngine();
    resolveDefinition(new Response(JSON.stringify({ name: 'Pump', shapes: [] }), { status: 200 }));
    assert.equal(await replacing, false);
    assert.equal(instance.viewName, 'Absent');
});

test('a failed or missing replacement leaves the original symbol unchanged', async context => {
    const previousModal = global.modal;
    context.after(() => { global.modal = previousModal; });
    const errors = [];
    global.modal = { error: async message => { errors.push(message); } };
    for (const status of [404, 500]) {
        const designer = makeDesigner();
        const instance = { id: 'missing', type: 'symbol', viewName: 'Absent' };
        designer.selectedShape = instance;
        designer.symbolEngine = new ViewSymbolEngine(async () => new Response(JSON.stringify({ error: 'Unavailable' }), { status }));
        designer.chooseSymbolView = async () => ({ name: 'Pump' });
        designer.saveState = () => { throw new Error('Unexpected commit'); };
        assert.equal(await new DesignerPropertiesPanel(designer).replaceMissingSymbol(instance), false);
        assert.equal(instance.viewName, 'Absent');
    }
    assert.equal(errors.length, 2);
});

test('clicking an internal symbol element resolves only to its opaque parent instance', () => {
    const designer = makeDesigner();
    const instance = { id: 'symbol_instance', type: 'symbol', viewName: 'Pump', x: 100, y: 80, width: 200, height: 100 };
    designer.shapes = [instance];
    const parentElement = { parentElement: null, getAttribute: name => name === 'data-shape-id' ? 'symbol_instance' : null };
    const internalElement = { parentElement, getAttribute: () => null };
    assert.equal(designer.getShapeFromElement(internalElement), instance);
    assert.equal(designer.shapes.some(shape => shape.id === 'source_shape'), false);
});

test('resizing a symbol keeps its parent anchor fixed', async () => {
    const designer = makeDesigner();
    designer.symbolEngine = new ViewSymbolEngine(async () => ({
        ok: true,
        json: async () => ({ name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 }, shapes: [] })
    }));
    await designer.symbolEngine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]);
    const instance = { type: 'symbol', viewName: 'Pump', x: 300, y: 150, width: 400, height: 200 };
    const original = designer.getShapeBounds(instance);
    assert.deepEqual([original.left, original.top, original.width, original.height], [220, 100, 400, 200]);
    designer.applyBoundsToShape(instance, { x: 200, y: 80, width: 200, height: 100 });
    assert.deepEqual([instance.x, instance.y], [240, 105]);
    const resized = designer.getShapeBounds(instance);
    assert.deepEqual([resized.left, resized.top, resized.width, resized.height], [200, 80, 200, 100]);
});

test('mouse rotation keeps a symbol anchor fixed, snaps with Shift and saves once', () => {
    const designer = makeDesigner();
    const shape = { id: 'symbol_1', type: 'symbol', viewName: 'Pump', x: 100, y: 100, rotation: 0 };
    designer.selectedShape = shape;
    designer.render = () => {};
    let saved = 0;
    designer.saveState = () => { saved++; };
    designer.startResize('rotate', { x: 200, y: 100 });
    assert.equal(designer.isRotating, true);
    designer.updateRotation({ x: 100, y: 200 });
    assert.equal(shape.rotation, 90);
    assert.deepEqual([shape.x, shape.y], [100, 100]);
    designer.updateRotation({ x: 200 * Math.cos(Math.PI / 180 * 10), y: 100 + 100 * Math.sin(Math.PI / 180 * 10) }, true);
    assert.equal(shape.rotation, 15);
    designer.endRotation();
    assert.equal(designer.isRotating, false);
    assert.equal(saved, 1);
});

test('rendered source children are clones and cannot mutate the source definition', async () => {
    const designer = makeDesigner();
    designer.symbolEngine = new ViewSymbolEngine(async () => ({
        ok: true,
        json: async () => ({ name: 'Pump', shapes: [{ id: 'source_shape', type: 'rectangle', fill: '#00ff00' }] })
    }));
    await designer.symbolEngine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]);
    const [rendered] = designer.symbolEngine.expandShapes([
        { id: 'instance_a', type: 'symbol', viewName: 'Pump', x: 0, y: 0, width: 100, height: 100 },
        { id: 'instance_b', type: 'symbol', viewName: 'Pump', x: 100, y: 0, width: 100, height: 100 }
    ]);
    rendered.shapes[0].fill = '#ff0000';
    assert.equal(designer.symbolEngine.views.get('Pump').shapes[0].fill, '#00ff00');
});

test('la démo DXF relie les dix chambres aux sondes BACnet et tient compte de leur qualité', () => {
    const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
    const ExpressionEvaluator = require('../web/viewer/expression-evaluator.js');
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    const view = structuredClone(require('../examples/demo/views/Demo_DXF.json'));
    const home = require('../examples/demo/views/main.json');
    const points = require('../simul/bacnet/points.demo.json').points;
    const { mappings } = require('../examples/demo/config/acquisition_mappings.json');
    const opens = (source, name) => source.shapes.some(s => s.events?.some(e =>
        e.action?.type === 'open_view' && e.action.view === name));
    assert.ok(opens(home, 'Demo_DXF.json') && opens(view, 'main.json'));
    const rooms = view.shapes.filter(s => s.name.startsWith('Chambre '));
    assert.equal(rooms.length, 10);
    for (const room of rooms) {
        const code = room.name.slice(-5).replace('-', '');
        const t = 'temperatureChambre' + code, h = 'humiditeChambre' + code;
        for (const path of [t, h]) {
            const mapping = mappings.find(m => m.context_path === path);
            assert.equal(mapping.connection_id, 'automateCVC');
            const point = points.find(p => p.type + ':' + p.instance + '/present-value' === mapping.address);
            assert.ok(point.name.endsWith(room.name.slice(-5)));
            assert.equal(point.units, path === t ? 'degrees-celsius' : 'percent-relative-humidity');
        }
        const values = new Map([[h+'.data', 45], [h+'.quality', 0], [h+'.reception_time', 1]]);
        for (const [temp, quality, time, color, label] of [
            [0, 0, 0, '#64748b', '— °C'], [19.9, 0, 1, '#2164a5', '19,9 °C'],
            [20, 0, 2, '#007b73', '20,0 °C'], [24, 0, 3, '#007b73', '24,0 °C'],
            [24.1, 0, 4, '#bc3a30', '24,1 °C'], [24.1, 2, 4, '#64748b', '— °C']
        ]) {
            values.set(t+'.data', temp).set(t+'.quality', quality).set(t+'.reception_time', time);
            runtime.applyBindingsToShapes([room], values);
            const shape = name => room.shapes.find(s => s.name === name);
            assert.equal(shape('Zone').fill, color);
            assert.equal(shape('Température').text, label);
            assert.equal(shape('Humidité relative').text, '45 % HR');
        }
    }
});

test('runtime subscriptions include bindings from expanded symbol shapes', () => {
    const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
    const runtime = Object.create(RuntimeViewer.prototype);
    const source = [{ id: 'value', type: 'text', bindings: { text: { variable: 'plant.pump.value' } } }];
    const symbols = new ViewSymbolEngine(async () => ({ ok: true, json: async () => ({ name: 'Pump', shapes: source }) }));
    return symbols.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]).then(() => {
        const [expanded] = symbols.expandShapes([{ id: 'pump_a', type: 'symbol', viewName: 'Pump', x: 0, y: 0, width: 10, height: 10 }]);
        assert.deepEqual(runtime.collectVariablePaths([expanded]), ['plant.pump.value']);
    });
});

test('renaming a toolset remaps the view and saved snapshot without losing unsaved edits', () => {
    const designer = makeDesigner();
    designer.viewToolset = 'Process/Pumps/Primary';
    designer.savedViewSnapshot = designer.getViewSnapshot();
    designer.remapToolsetPaths('Process/Pumps', 'Process/Equipment');
    assert.equal(designer.viewToolset, 'Process/Equipment/Primary');
    assert.equal(designer.hasUnsavedChanges(), false);
    designer.viewTitle = 'Modified';
    designer.remapToolsetPaths('Process/Equipment', 'Library/Pumps');
    assert.equal(designer.viewToolset, 'Library/Pumps/Primary');
    assert.equal(designer.hasUnsavedChanges(), true);
    assert.equal(designer.viewTitle, 'Modified');
});

test('moving the open view updates its location without discarding unsaved edits', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    designer.chooseViewToolset = async () => 'Process/Pumps';
    let payload;
    global.fetch = async (url, options) => {
        assert.equal(url, '/api/view-toolsets/move-view');
        payload = JSON.parse(options.body);
        return new Response(JSON.stringify({ success: true }), { status: 200 });
    };
    assert.equal(await designer.moveView({ filename: 'current.json', toolset: '' }), true);
    assert.deepEqual(payload, { filename: 'current.json', toolset: 'Process/Pumps', library: 'project' });
    assert.equal(designer.viewToolset, 'Process/Pumps');
    assert.equal(designer.viewTitle, 'Modified');
    assert.equal(designer.hasUnsavedChanges(), true);
    assert.equal(JSON.parse(designer.savedViewSnapshot).toolset, 'Process/Pumps');
});

test('publishing the open graphic keeps edits and updates the shared location', async () => {
    const designer = makeDesigner();
    designer.viewTitle = 'Modified';
    let payload;
    global.fetch = async (url, options) => {
        payload = JSON.parse(options.body);
        return new Response(JSON.stringify({ success: true }), { status: 200 });
    };
    assert.equal(await designer.moveView({ filename: 'current.json', library: 'project', toolset: '' }, { library: 'shared', toolset: '' }), true);
    assert.equal(payload.library, 'shared');
    assert.equal(designer.viewLibrary, 'shared');
    assert.equal(JSON.parse(designer.savedViewSnapshot).library, 'shared');
    assert.equal(designer.hasUnsavedChanges(), true);
    assert.equal(designer.viewTitle, 'Modified');
});

test('renaming a shared toolset does not change an identically named project toolset', () => {
    const designer = makeDesigner();
    designer.viewLibrary = 'project';
    designer.viewToolset = 'Pumps';
    designer.remapToolsetPaths('Pumps', 'Motors', 'shared');
    assert.equal(designer.viewToolset, 'Pumps');
});

test('cancelling a move or choosing the same folder does not call the API', async () => {
    const designer = makeDesigner();
    global.fetch = async () => { throw new Error('Unexpected move'); };
    designer.chooseViewToolset = async () => null;
    assert.equal(await designer.moveView({ filename: 'current.json', toolset: '' }), false);
    designer.chooseViewToolset = async () => '';
    assert.equal(await designer.moveView({ filename: 'current.json', toolset: '' }), false);
});

test('empty 404 move responses explain that the server needs the new build', async context => {
    const designer = makeDesigner();
    designer.chooseViewToolset = async () => 'Process/Pumps';
    const previousModal = global.modal;
    let message;
    global.modal = { error: async value => { message = value; } };
    context.after(() => { global.modal = previousModal; });
    global.fetch = async () => new Response(null, { status: 404 });
    assert.equal(await designer.moveView({ filename: 'current.json', toolset: '' }), false);
    assert.match(message, /redémarrez le serveur/);
    assert.doesNotMatch(message, /Unexpected end|Failed to execute/);
    assert.equal(designer.viewToolset, undefined);
});

test('toolset responses preserve JSON errors and diagnose empty or invalid responses', async () => {
    const designer = makeDesigner();
    const response = new Response(JSON.stringify({ success: false, error: 'Toolset non trouvé' }), { status: 404 });
    assert.equal((await designer.readToolsetResponse(response)).error, 'Toolset non trouvé');
    await assert.rejects(() => designer.readToolsetResponse(new Response(null, { status: 500 })), /Réponse vide.*500/);
    await assert.rejects(() => designer.readToolsetResponse(new Response('not-json', { status: 502 })), /non JSON.*502/);
    await assert.rejects(() => designer.readToolsetResponse(new Response(null, { status: 401 })), /Session expirée/);
});

test('open-view picker displays stored thumbnails and safe view labels', async context => {
    const designer = makeDesigner();
    const previousDocument = global.document;
    const previousModal = global.modal;
    const elements = [];
    const makeElement = tagName => {
        const element = {
            tagName, children: [], style: {}, attributes: {},
            appendChild(child) { this.children.push(child); return child; },
            append(...children) { this.children.push(...children); },
            addEventListener() {},
            setAttribute(name, value) { this.attributes[name] = String(value); }
        };
        elements.push(element);
        return element;
    };
    global.document = {
        createElement: makeElement,
        body: { appendChild(element) { this.child = element; } }
    };
    global.modal = { error: async message => { throw new Error(message); } };
    context.after(() => { global.document = previousDocument; global.modal = previousModal; });
    const thumbnail = 'data:image/png;base64,iVBORw0KGgo=';
    global.fetch = async () => ({ ok: true, json: async () => [{
        filename: 'Pump.json', name: '<Pump>', title: 'Pompe <101>', toolset: 'Tests/Symboles', thumbnail
    }] });
    await designer.openView();
    const image = elements.find(element => element.tagName === 'img');
    const labels = elements.filter(element => element.tagName === 'div').map(element => element.textContent);
    assert.equal(image.src, thumbnail);
    assert.equal(image.loading, 'lazy');
    assert.ok(labels.includes('Pompe <101>'));
    assert.ok(labels.includes('<Pump> · Tests/Symboles'));
    assert.equal(elements.some(element => String(element.innerHTML || '').includes('Pompe <101>')), false);
});

test('symbol text substitution fields are listed without modifying the instance', async () => {
    const designer = makeDesigner();
    designer.symbolEngine = new ViewSymbolEngine(async url => ({
        ok: true,
        json: async () => decodeURIComponent(url).includes('Motor')
            ? { name: 'Motor', shapes: [] }
            : { name: 'Pump', shapes: [
                { id: 'tag', name: 'Equipment tag', type: 'text', text: 'P-XXX' },
                { id: 'symbol_nested', name: 'Nested', type: 'symbol', viewName: 'Motor' },
                { id: 'status', name: 'Status', type: 'text', text: 'Ready' }
            ] }
    }));
    await designer.symbolEngine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]);
    const instance = { type: 'symbol', viewName: 'Pump', x: 0, y: 0, width: 200, height: 100 };
    assert.deepEqual(designer.getSymbolTextFields('Pump'), [
        { id: 'tag', label: 'Equipment tag', text: 'P-XXX' },
        { id: 'status', label: 'Status', text: 'Ready' }
    ]);
    assert.equal(instance.textOverrides, undefined);
});

test('explorer shows Formes above Graphiques without exclusive view tabs', () => {
    const html = fs.readFileSync(require.resolve('../web/viewer/designer.html'), 'utf8');
    assert.ok(html.indexOf('id="shapes-heading"') < html.indexOf('id="graphics-heading"'));
    assert.match(html, /id="graphics-heading">Graphiques/);
    assert.match(html, /id="views-list" class="tab-content active"/);
    assert.doesNotMatch(html, /class="explorer-tab(?: |")/);
});

test('shared graphics reopen and save back to the shared library', async () => {
    const designer = makeDesigner();
    designer.confirmViewReplacement = async () => true;
    global.fetch = async () => ({ ok: true, json: async () => ({ name: 'Motor', library: 'shared', toolset: 'Equipment', shapes: [] }) });
    assert.equal(await designer.loadViewFromServer('Motor.json'), true);
    assert.equal(designer.viewLibrary, 'shared');
    let payload;
    global.fetch = async (url, options) => {
        payload = JSON.parse(options.body);
        return { json: async () => ({ success: true }) };
    };
    assert.equal(await designer.saveView(), true);
    assert.equal(payload.library, 'shared');
    assert.equal(payload.toolset, 'Equipment');
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('library tree keeps homonymous toolset containers distinct', context => {
    const designer = makeDesigner();
    const previousDocument = global.document;
    function element() {
        return {
            style: {}, dataset: {}, children: [], className: '',
            appendChild(child) { this.children.push(child); },
            replaceChildren() { this.children = []; },
            querySelectorAll() { return []; },
            setAttribute() {}, addEventListener() {}
        };
    }
    global.document = { createElement: () => element() };
    context.after(() => { global.document = previousDocument; });
    const projectTree = { ...designer.buildToolsetTree([], ['Equipment']), library: 'project', name: 'Projet' };
    const sharedTree = { ...designer.buildToolsetTree([], ['Equipment']), library: 'shared', name: 'Bibliothèque' };
    const host = element();
    const containers = designer.renderToolsetFolders(host, [projectTree, sharedTree]);
    assert.equal(host.children.length, 2);
    assert.notEqual(containers.get('project:Equipment'), containers.get('shared:Equipment'));
    assert.equal(containers.size, 4);
});

test('cursor placement commits only on mouse release at the final position', () => {
    const designer = makeDesigner();
    designer.currentTool = 'symbol';
    designer.pendingSymbol = { viewName: 'Pump' };
    designer.getMousePoint = event => ({ x: event.clientX, y: event.clientY });
    designer.updateSymbolPlacement = () => {};
    let placed;
    designer.placePendingSymbol = point => { placed = point; };
    designer.onMouseDown({ button: 0, clientX: 100, clientY: 120 });
    assert.equal(placed, undefined);
    designer.onMouseMove({ buttons: 1, clientX: 240, clientY: 280 });
    assert.equal(placed, undefined);
    designer.onMouseUp({ button: 0, clientX: 240, clientY: 280 });
    assert.deepEqual(placed, { x: 240, y: 280 });
});

test('relâcher la souris sur une palette ou quitter la fenêtre termine le geste du canevas', context => {
    const { designer, handlers } = makeRubberBandDesigner(context);
    const previousNamespace = global.SVG_NS;
    context.after(() => { global.SVG_NS = previousNamespace; });
    global.SVG_NS = 'http://www.w3.org/2000/svg';
    document.createElementNS = () => ({});
    Object.assign(designer.canvas, { appendChild() {}, addEventListener() {}, contains: () => false });
    designer.updateCanvasCursor = () => {};
    designer.setupCanvas();
    designer.selectShape(designer.shapes[0]);
    designer.startMove({ x: 10, y: 10 });
    handlers.get('document:mouseup')({ button: 0, target: {} });
    assert.equal(designer.isMoving, false);
    designer.startMove({ x: 10, y: 10 });
    handlers.get('window:blur')();
    assert.equal(designer.isMoving, false);
});

test('la sélection du plan verrouillé dans la liste ne reprend pas un déplacement interrompu', context => {
    const { designer } = makeRubberBandDesigner(context);
    const plan = { id: 'plan', type: 'image', locked: true, x: 30, y: 40 };
    designer.selectShape(designer.shapes[0]);
    designer.startMove({ x: 10, y: 10 });
    assert.equal(designer.isMoving, true);
    designer.selectShape(plan);
    assert.equal(designer.selectedShape, plan);
    assert.equal(designer.isMoving, false);
    designer.onMouseMove({ clientX: 800, clientY: 300, buttons: 0 });
    assert.deepEqual([plan.x, plan.y], [30, 40]);
});

test('un survol sans bouton gauche termine le déplacement sans modifier la position', context => {
    const { designer } = makeRubberBandDesigner(context);
    const shape = designer.shapes[0];
    designer.selectShape(shape);
    designer.startMove({ x: 10, y: 10 });
    designer.onMouseMove({ clientX: 800, clientY: 300, buttons: 0 });
    assert.equal(designer.isMoving, false);
    assert.deepEqual([shape.x, shape.y], [20, 20]);
});

test('verrouiller un membre pendant un déplacement immobilise toute la sélection', context => {
    const { designer } = makeRubberBandDesigner(context);
    designer.selectShape(designer.shapes[0]);
    designer.selectedShapes.push({ id: 'plan', type: 'image', x: 0, y: 0 });
    designer.startMove({ x: 10, y: 10 });
    designer.selectedShapes[1].locked = true;
    designer.onMouseMove({ clientX: 800, clientY: 300, buttons: 1 });
    assert.equal(designer.isMoving, false);
    assert.deepEqual(designer.selectedShapes.map(s => [s.x, s.y]), [[20, 20], [0, 0]]);
});

test('mouse dragging keeps the final shape position on the grid after guide snapping', () => {
    const designer = makeDesigner();
    const shape = { id: 'moving', type: 'rectangle', x: 20, y: 20, width: 30, height: 20 };
    designer.selectedShape = shape;
    designer.selectedShapes = [shape];
    designer.isMoving = true;
    designer.moveStartPoint = { x: 10, y: 10 };
    designer.originalPosition = { x: shape.x, y: shape.y };
    designer.snapToGrid = true;
    designer.snapGuidesEnabled = true;
    designer.getShapeBounds = current => ({
        left: current.x, top: current.y, right: current.x + current.width, bottom: current.y + current.height,
        centerX: current.x + current.width / 2, centerY: current.y + current.height / 2
    });
    designer.findSnapGuides = () => [{ type: 'vertical', position: 35, align: 'left' }];
    designer.snapToGuides = () => ({ dx: 15, dy: 0 });
    designer.moveShape = (current, x, y) => { current.x = x; current.y = y; };
    designer.moveShapeBy = (current, dx, dy) => { current.x += dx; current.y += dy; };

    designer.updateMove({ x: 10, y: 10 });

    assert.equal(shape.x % designer.gridSize, 0);
    assert.equal(shape.y % designer.gridSize, 0);
    assert.deepEqual({ x: shape.x, y: shape.y }, { x: 40, y: 20 });
});

test('dragging any already-selected shape moves the entire multi-selection', () => {
    for (const draggedIndex of [0, 1]) {
        const designer = makeDesigner();
        const shapes = [
            { id: 'first', type: 'rectangle', x: 20, y: 20, width: 30, height: 30 },
            { id: 'last', type: 'rectangle', x: 100, y: 80, width: 30, height: 30 }
        ];
        designer.currentTool = 'select';
        designer.selectedShapes = shapes.slice();
        designer.selectedShape = shapes[0];
        designer.snapToGrid = false;
        designer.snapGuidesEnabled = false;
        designer.closeContextMenus = () => {};
        designer.getMousePoint = event => ({ x: event.clientX, y: event.clientY });
        designer.getShapeFromElement = element => element.shape;
        designer.updateGroupButtons = () => {};
        designer.updatePropertiesPanel = () => {};

        designer.onMouseDown({
            button: 0, clientX: 10, clientY: 10, ctrlKey: false, metaKey: false,
            target: { shape: shapes[draggedIndex], classList: { contains: () => false } }
        });
        assert.equal(designer.selectedShapes.length, 2);
        designer.onMouseMove({ clientX: 25, clientY: 35, buttons: 1 });

        assert.deepEqual(shapes.map(({ x, y }) => ({ x, y })), [
            { x: 35, y: 45 }, { x: 115, y: 105 }
        ]);
        assert.deepEqual(designer.selectedShapes.map(shape => shape.id), ['first', 'last']);
        designer.endMove();
    }
});

test('mouse resizing snaps only dragged edges when grid magnet is enabled', () => {
    const designer = makeDesigner();
    const shape = { id: 'resizing', type: 'rectangle', x: 20, y: 20, width: 40, height: 40 };
    designer.selectedShape = shape;
    designer.isResizing = true;
    designer.resizeHandle = 'n';
    designer.resizeStartPoint = { x: 40, y: 20 };
    designer.originalBounds = { x: 20, y: 20, width: 40, height: 40 };
    designer.originalShapeState = { ...shape };
    designer.snapToGrid = true;

    designer.updateResize({ x: 40, y: 2 });
    assert.deepEqual({ x: shape.x, y: shape.y, width: shape.width, height: shape.height },
        { x: 20, y: 0, width: 40, height: 60 });

    Object.assign(shape, { x: 20, y: 20, width: 40, height: 40 });
    designer.resizeHandle = 'e';
    designer.resizeStartPoint = { x: 60, y: 40 };
    designer.originalBounds = { x: 20, y: 20, width: 40, height: 40 };
    designer.originalShapeState = { ...shape };
    designer.updateResize({ x: 74, y: 40 });
    assert.deepEqual({ x: shape.x, y: shape.y, width: shape.width, height: shape.height },
        { x: 20, y: 20, width: 60, height: 40 });
});

test('line endpoint resizing follows grid magnet and preserves the opposite endpoint', () => {
    const designer = makeDesigner();
    designer.updatePropertiesPanel = () => {};
    const shape = { type: 'line', x1: 3, y1: 7, x2: 83, y2: 47 };
    designer.selectedShape = shape;
    designer.isResizing = true;
    designer.gridSize = 20;
    designer.snapToGrid = true;
    designer.resizeHandle = 'line-end';
    designer.updateResize({ x: 74, y: 31 });
    assert.deepEqual(shape, { type: 'line', x1: 3, y1: 7, x2: 80, y2: 40 });
    designer.resizeHandle = 'line-start';
    designer.updateResize({ x: -13, y: 29 });
    assert.deepEqual(shape, { type: 'line', x1: -20, y1: 20, x2: 80, y2: 40 });
    designer.snapToGrid = false;
    designer.updateResize({ x: 13, y: 29 });
    assert.equal(shape.x1, 13);
    assert.equal(shape.y1, 29);
});

test('Shift constrains either line endpoint to horizontal, vertical and diagonal with optional grid', () => {
    const designer = makeDesigner();
    const shape = { type: 'line', x1: 20, y1: 20, x2: 100, y2: 100 };
    designer.selectedShape = shape;
    designer.isResizing = true;
    designer.resizeHandle = 'line-end';
    designer.updateResize({ x: 94, y: 29 }, true);
    assert.deepEqual([shape.x2, shape.y2], [100, 20]);
    designer.updateResize({ x: 29, y: 93 }, true);
    assert.deepEqual([shape.x2, shape.y2], [20, 100]);
    designer.updateResize({ x: 91, y: 85 }, true);
    assert.deepEqual([shape.x2, shape.y2], [80, 80]);
    designer.resizeHandle = 'line-start';
    designer.updateResize({ x: 9, y: 15 }, true);
    assert.deepEqual([shape.x1, shape.y1], [20, 20]);
    designer.snapToGrid = false;
    designer.updateResize({ x: 9, y: 15 }, true);
    assert.equal(shape.x1, shape.y1);
    assert.equal(shape.x1, 12);
    designer.updateResize({ x: 9, y: 15 }, false);
    assert.deepEqual([shape.x1, shape.y1], [9, 15]);
});

test('Shift constrains the line creation preview with the same grid behavior as resizing', () => {
    const designer = makeDesigner();
    designer.currentTool = 'line';
    designer.isDrawing = true;
    designer.startPoint = { x: 20, y: 20 };
    designer.tempShape = { type: 'line', x1: 20, y1: 20, x2: 20, y2: 20 };
    designer.renderTempShape = () => {};
    for (const [point, expected] of [
        [{ x: 94, y: 29 }, [100, 20]],
        [{ x: 29, y: 94 }, [20, 100]],
        [{ x: 91, y: 85 }, [80, 80]],
    ]) {
        designer.updateDrawing(point, true);
        assert.deepEqual([designer.tempShape.x2, designer.tempShape.y2], expected);
    }
    designer.snapToGrid = false;
    designer.updateDrawing({ x: 91, y: 85 }, true);
    assert.deepEqual([designer.tempShape.x2, designer.tempShape.y2], [88, 88]);
    designer.updateDrawing({ x: 91, y: 85 }, false);
    assert.deepEqual([designer.tempShape.x2, designer.tempShape.y2], [91, 85]);
});

test('mouse resizing remains free when grid magnet is disabled', () => {
    const designer = makeDesigner();
    const shape = { id: 'resizing', type: 'rectangle', x: 20, y: 20, width: 40, height: 40 };
    designer.selectedShape = shape;
    designer.isResizing = true;
    designer.resizeHandle = 'e';
    designer.resizeStartPoint = { x: 60, y: 40 };
    designer.originalBounds = { x: 20, y: 20, width: 40, height: 40 };
    designer.originalShapeState = { ...shape };
    designer.snapToGrid = false;

    designer.updateResize({ x: 74, y: 40 });

    assert.equal(shape.x, 20);
    assert.equal(shape.width, 54);
});

test('leaving symbol placement cancels its pending preview without creating a shape', context => {
    const { designer } = makeAnchorDesigner(context);
    designer.currentTool = 'symbol';
    designer.pendingSymbol = { viewName: 'Pump' };
    designer.savedViewSnapshot = designer.getViewSnapshot();
    designer.selectTool('select');
    assert.equal(designer.pendingSymbol, null);
    assert.equal(designer.shapes.length, 0);
    assert.equal(designer.hasUnsavedChanges(), false);
});

test('assistant opens a catalog view or faceplate with full editable data in the same turn', async () => {
    const view = { name: 'PumpSymbol', library: 'project', shapes: [{ id: 'label', type: 'text' }] };
    const definition = { id: 'pump', name: 'Pump', symbolName: view.name, symbolLibrary: 'project',
        template: 'Pump', mappings: [{ templateField: 'speed', shapeId: 'label', property: 'text' }],
        stateBinding: { expression: 'this.running' } };
    const overview = { name: 'Overview', library: 'project', shapes: [] };
    const documents = new Map([
        ['/api/views', [{ ...view, filename: 'PumpSymbol.json' }, { ...overview, filename: 'Overview.json' }]],
        ['/api/views/Overview.json', overview],
        ['/api/faceplates', [definition]],
        ['/api/views/PumpSymbol.json', view],
        ['/api/faceplates/pump', definition]
    ]);
    const window = {};
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-library.js'), 'utf8'), {
        window,
        fetch: async path => ({ ok: documents.has(path), json: async () => documents.get(path) })
    });

    let step = 0;
    const reply = await window.DesignerAssistantLibrary.request('/proposal', { instruction: 'Change the mapping' },
        new AbortController().signal, 1000, async (endpoint, payload) => {
            assert.equal(endpoint, '/proposal');
            assert.equal(payload.instruction, 'Change the mapping');
            if (step++ === 0) return { browse: ['view:PumpSymbol'] };
            if (step === 2) return { open: 'faceplate:pump' };
            assert.equal(payload.library.opened, 'faceplate:pump');
            assert.equal(payload.library.details[0].ref, 'view:PumpSymbol');
            assert.deepEqual(payload.library.activeFaceplate, definition);
            assert.equal(payload.active_faceplate, 'Pump');
            assert.deepEqual(payload.view, view);
            return { faceplate: { ...definition, mappings: [] } };
        });
    assert.equal(step, 3);
    assert.deepEqual(reply.target.before, view);
    assert.equal(reply.target.filename, 'PumpSymbol.json');
    assert.deepEqual(Array.from(reply.inspections), ['view:PumpSymbol', 'faceplate:pump']);

    const graphic = await window.DesignerAssistantLibrary.request('/proposal', { instruction: 'Edit Overview', view },
        new AbortController().signal, 1000, async (_, payload) => {
            if (!payload.library.opened) return { open: 'view:Overview' };
            assert.equal(payload.library.opened, 'view:Overview');
            assert.deepEqual(payload.view, overview);
            assert.equal(payload.library.activeFaceplate, null);
            return { code: JSON.stringify({ ...overview, title: 'Updated' }) };
        }, { filename: 'PumpSymbol.json', before: view, faceplateBefore: definition });
    assert.deepEqual(graphic.target.before, overview);
    assert.equal(graphic.target.filename, 'Overview.json');
});
