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
const ViewSymbolEngine = require('../web/viewer/symbol-engine.js');
const ViewTabs = require('../web/viewer/view-tabs.js');
const SymbolProperties = require('../web/viewer/symbol-properties.js');
const ExpressionEvaluator = require('../web/viewer/expression-evaluator.js');
const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
const ColorBindings = require('../web/viewer/color-bindings.js');
const fs = require('node:fs');
const vm = require('node:vm');

test('color steps choose inclusive thresholds and reject invalid or unordered values', () => {
    const binding = ColorBindings.create('plant.value', '#0000ff', [
        { threshold: -10, color: '#00ff00' }, { threshold: 20, color: '#ff8800' }, { threshold: 80, color: '#ff0000' }
    ]);
    for (const [value, expected] of [[-11, '#0000ff'], [-10, '#00ff00'], [19.9, '#00ff00'],
        [20, '#ff8800'], [79.9, '#ff8800'], [80, '#ff0000'], [100, '#ff0000']]) {
        assert.equal(ColorBindings.resolve(binding, value), expected);
    }
    for (const value of [null, undefined, NaN, Infinity, '20', true]) assert.equal(ColorBindings.resolve(binding, value), null);
    assert.throws(() => ColorBindings.create('x', '#000000', [{ threshold: 1, color: '#ff0000' }, { threshold: 1, color: '#00ff00' }]), /croissants/);
    assert.throws(() => ColorBindings.create('x', '#000000', [{ threshold: Infinity, color: '#ff0000' }]), /finis/);
    assert.throws(() => ColorBindings.create('x', 'invalid', []), /Couleur/);
    assert.equal(ColorBindings.resolve(ColorBindings.create('x', '#123456', []), 5), '#123456');
});

test('runtime color steps react to expressions and preserve the previous color on invalid data', () => {
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    const shape = { type: 'rectangle', fill: '#000000', fillType: 'linear', stroke: '#123456', bindings: {
        fill: ColorBindings.create('plant.value * 2', '#0000ff', [{ threshold: 20, color: '#ff0000' }]),
        stroke: { expression: '"#abcdef"' }
    } };
    assert.deepEqual(runtime.collectVariablePaths([shape]), ['plant.value']);
    runtime.applyBindingsToShapes([shape], new Map([['plant.value', 9]]));
    assert.equal(shape.fill, '#0000ff');
    assert.equal(shape.fillType, 'solid');
    assert.equal(shape.stroke, '#abcdef');
    runtime.applyBindingsToShapes([shape], new Map([['plant.value', 10]]));
    assert.equal(shape.fill, '#ff0000');
    runtime.applyBindingsToShapes([shape], new Map([['plant.value', NaN]]));
    assert.equal(shape.fill, '#ff0000');
});

test('symbol properties preserve color steps and resolve the numeric source per instance', async () => {
    const source = { name: 'Indicator', propertyDefinitions: [{ name: 'value', type: 'number', defaultExpression: '0' }], shapes: [
        { id: 'body', type: 'rectangle', fill: '#123456', bindings: {
            fill: ColorBindings.create('props.value', '#0000ff', [{ threshold: 20, color: '#ff0000' }])
        } }
    ] };
    const engine = new ViewSymbolEngine(async () => response(source));
    await engine.loadView('Indicator');
    const instances = engine.expandShapes([
        { id: 'first', type: 'symbol', viewName: 'Indicator', propertyExpressions: { value: 'plant.value' } },
        { id: 'second', type: 'symbol', viewName: 'Indicator', propertyExpressions: { value: '50' } }
    ]);
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    runtime.applyBindingsToShapes(instances, new Map([['plant.value', 10]]));
    assert.equal(instances[0].shapes[0].fill, '#0000ff');
    assert.equal(instances[1].shapes[0].fill, '#ff0000');
    assert.deepEqual(instances[0].shapes[0].bindings.fill.steps, source.shapes[0].bindings.fill.steps);
    assert.equal(source.shapes[0].fill, '#123456');
    assert.equal(source.shapes[0].bindings.fill.expression, 'props.value');
});

test('live pubsub notifications update a plain text SVG without reloading the view', () => {
    function element(tagName) {
        return { tagName, children: [], attributes: {}, style: {}, parentNode: null,
            setAttribute(name, value) { this.attributes[name] = String(value); },
            appendChild(child) { this.insertBefore(child, null); },
            insertBefore(child, reference) {
                child.remove();
                const index = reference ? this.children.indexOf(reference) : this.children.length;
                this.children.splice(index, 0, child);
                child.parentNode = this;
            },
            remove() {
                if (this.parentNode) this.parentNode.children.splice(this.parentNode.children.indexOf(this), 1);
                this.parentNode = null;
            },
            get nextSibling() { return this.parentNode?.children[this.parentNode.children.indexOf(this) + 1] || null; },
            querySelectorAll() { return []; }
        };
    }
    const context = vm.createContext({ window: {}, console, document: { createElementNS: (_, tagName) => element(tagName) } });
    vm.runInContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    vm.runInContext(fs.readFileSync(require.resolve('../web/viewer/pubsub-manager.js'), 'utf8') + '\nwindow.PubSubManager = PubSubManager;', context);
    const handlers = new Map();
    const ws = { on: (type, callback) => handlers.set(type, callback), connect() {}, isConnected: () => true, subscribe() {} };
    const runtime = Object.create(RuntimeViewer.prototype);
    Object.assign(runtime, { wsClient: ws, pubSubManager: new context.window.PubSubManager(ws),
        expressionEvaluator: new ExpressionEvaluator(), renderer: new context.window.ShapeRenderer(),
        canvas: element('svg'), defs: element('defs'), renderedShapes: new Map(), historianChartWidgets: [], drilldownWidgets: [],
        attachInteractivity() {}, shapes: [{ id: 'text', type: 'text', text: 'Initial', x: 0, y: 20,
            bindings: { text: { variable: 'blinker.counter' } } }] });
    runtime.startBindings();
    handlers.get('snapshot')({ variables: [{ path: 'blinker.counter', value: 1 }] });
    assert.equal(runtime.shapes[0].text, '1');
    const initialElement = runtime.renderedShapes.get('text').element;
    handlers.get('variable_change')({ changes: [{ path: 'blinker.counter', value: 2 }] });
    assert.equal(runtime.shapes[0].text, '2');
    assert.notEqual(runtime.renderedShapes.get('text').element, initialElement);
    assert.equal(runtime.renderedShapes.get('text').element.textContent, '2');
    handlers.get('variable_change')({ changes: [{ path: 'blinker.counter', value: 3 }] });
    assert.equal(runtime.canvas.children.length, 1);
    assert.equal(runtime.renderedShapes.get('text').element.textContent, '3');
});

test('view tabs preserve legacy documents and independently duplicate graphical content', () => {
    const source = { shapes: [{ id: 'part', type: 'rectangle', x: 10 }] };
    const tabs = new ViewTabs(source);
    assert.deepEqual(tabs.serialize(), source);
    const copy = tabs.add('Rouge', 'main');
    copy.shapes[0].x = 20;
    assert.equal(tabs.resolve('main').shapes[0].x, 10);
    assert.equal(source.shapes[0].x, 10);
    const id = copy.id;
    tabs.rename(id, 'Defaut');
    assert.equal(tabs.resolve(id).name, 'Defaut');
    assert.equal(tabs.activeTabId, id);
    tabs.setDefault(id);
    assert.equal(tabs.serialize().shapes[0].x, 20);
    const restored = new ViewTabs(JSON.parse(JSON.stringify(tabs.serialize())));
    assert.equal(restored.defaultTabId, id);
    assert.equal(restored.resolve(id).name, 'Defaut');
});

test('view tabs always retain one page and fall back to the default after deletion', () => {
    const tabs = new ViewTabs();
    assert.throws(() => tabs.remove('main'), /dernier/);
    const copy = tabs.add('Rouge');
    tabs.setDefault(copy.id);
    tabs.remove(copy.id);
    assert.equal(tabs.defaultTabId, 'main');
    assert.equal(tabs.activeTabId, 'main');
    assert.equal(tabs.resolve(copy.id).id, 'main');
    assert.equal(tabs.activate('absent'), false);
    assert.throws(() => tabs.rename('main', ''), /unique/);
});

test('view tabs reject malformed tab collections and duplicate identifiers', () => {
    assert.throws(() => new ViewTabs({ tabs: [] }), /invalide/);
    assert.throws(() => new ViewTabs({ tabs: [{ id: 'main', name: 'Standard', shapes: [] }], defaultTabId: 'absent' }), /defaut/);
    assert.throws(() => new ViewTabs({ tabs: [{ id: 'main', name: 'A', shapes: [] }, { id: 'main', name: 'B', shapes: [] }] }), /duplique/);
});

function response(data, status = 200) {
    return { ok: status >= 200 && status < 300, status, json: async () => data };
}

test('symbol bounds wrap components and the anchor without changing instance scale', async () => {
    const source = { name: 'Compact', width: 1200, height: 800, referencePoint: { x: 100, y: 120 },
        shapes: [{ type: 'rectangle', x: 200, y: 160, width: 60, height: 40 }] };
    const engine = new ViewSymbolEngine(async () => response(source));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Compact' }]);
    const instance = { type: 'symbol', viewName: 'Compact', x: 500, y: 300, width: 1200, height: 800 };
    const bounds = engine.getInstanceBounds(instance);
    assert.deepEqual([bounds.left, bounds.top, bounds.width, bounds.height], [500, 300, 160, 80]);
    assert.equal(engine.getInstanceTransform(instance, source).scaleX, 1);
    source.shapes[0].width = 100;
    engine.clear();
    await engine.loadSymbols([instance]);
    const reopened = engine.getInstanceBounds(instance);
    assert.deepEqual([reopened.left, reopened.top, reopened.width, reopened.height], [500, 300, 200, 80]);
    assert.deepEqual([instance.x, instance.y, instance.width, instance.height], [500, 300, 1200, 800]);
});

test('compact faceplate bounds include negative components, nested symbols and the selected state', async () => {
    const source = { name: 'Panel', width: 1200, height: 800, referencePoint: { x: 100, y: 120 },
        defaultTabId: 'main', tabs: [
            { id: 'main', name: 'Standard', shapes: [{ type: 'group', shapes: [
                { type: 'rectangle', x: -40, y: -20, width: 60, height: 30 },
                { type: 'symbol', viewName: 'Child', x: 200, y: 160, width: 100, height: 100 }
            ] }] },
            { id: 'fault', name: 'Defaut', shapes: [{ type: 'ellipse', cx: 10, cy: 10, rx: 20, ry: 30 }] }
        ] };
    const engine = new ViewSymbolEngine(async url => response(url === '/api/faceplates'
        ? [{ id: 'panel', mappings: [] }] : url.includes('Child')
            ? { name: 'Child', width: 100, height: 100, shapes: [{ type: 'rectangle', x: 10, y: 10, width: 20, height: 30 }] }
            : source));
    const instance = { type: 'symbol', viewName: 'Panel', faceplateId: 'panel', x: 500, y: 300 };
    await engine.loadSymbols([instance]);
    const bounds = engine.getInstanceBounds(instance);
    assert.deepEqual([bounds.left, bounds.top, bounds.right, bounds.bottom], [360, 160, 630, 380]);
    instance.tabId = 'fault';
    const fault = engine.getInstanceBounds(instance);
    assert.deepEqual([fault.left, fault.top, fault.right, fault.bottom], [390, 160, 500, 300]);
});

test('compact symbols resize their visual bounds at oblique and diagonal rotations', async () => {
    const source = { name: 'Compact', width: 1200, height: 800, referencePoint: { x: 100, y: 120 },
        shapes: [{ type: 'rectangle', x: 200, y: 160, width: 60, height: 40 }] };
    const engine = new ViewSymbolEngine(async () => response(source));
    await engine.loadView('Compact');
    for (const rotation of [0, 30, 45, 90]) {
        const target = { type: 'symbol', viewName: 'Compact', x: 500, y: 300, width: 2400, height: 1600, rotation };
        const expected = engine.getInstanceBounds(target);
        const instance = { ...target, width: 1200, height: 800 };
        engine.resizeInstanceToBounds(instance, expected);
        const actual = engine.getInstanceBounds(instance);
        for (const key of ['left', 'top', 'width', 'height']) {
            assert.ok(Math.abs(actual[key] - expected[key]) < 1e-8, `${rotation}/${key}`);
        }
        assert.ok(Math.abs(instance.x - 500) < 1e-8);
        assert.ok(Math.abs(instance.y - 300) < 1e-8);
    }
});

test('symbol properties compose expressions per instance without mutating the source', async () => {
    const definition = { name: 'Gauge', propertyDefinitions: [
        { name: 'value', type: 'number', defaultExpression: '10' },
        { name: 'label', type: 'string', defaultExpression: '"Default"' }
    ], shapes: [{ id: 'text', type: 'text', bindings: {
        text: { variable: 'props.label' }, x: { expression: 'props.value * 2' }
    } }] };
    const engine = new ViewSymbolEngine(async () => response(definition));
    await engine.loadView('Gauge');
    const instances = engine.expandShapes([
        { id: 'first', type: 'symbol', viewName: 'Gauge', propertyExpressions: { value: 'a.value + b.value', label: '"Pump"' } },
        { id: 'second', type: 'symbol', viewName: 'Gauge' }
    ]);
    assert.equal(instances[0].shapes[0].bindings.x.expression, '(a.value + b.value) * 2');
    assert.equal(instances[1].shapes[0].bindings.x.expression, '(10) * 2');
    assert.equal(instances[0].shapes[0].bindings.text.expression, '("Pump")');
    assert.equal(definition.shapes[0].bindings.text.variable, 'props.label');
});

test('faceplate expressions and actions resolve relative fields per instance without changing the source', async () => {
    const faceplate = { id: 'pump', mappings: [{ shapeId: 'lamp', property: 'fill', templateField: 'color' }] };
    const source = { name: 'Pump', propertyDefinitions: [
        { name: 'level', type: 'number', defaultExpression: 'this.level' }
    ], shapes: [{ id: 'lamp', type: 'rectangle', bindings: {
        opacity: { expression: 'props.level / 100' },
        visibility: { expression: 'this.enabled && plant.available' },
        fill: { variable: 'plant.color' }
    }, events: [{ event: 'click', action: { type: 'set_variable', variable: 'this.command', value: true } },
        { event: 'dblclick', action: { type: 'toggle_variable', variable: 'this.enabled' } }] },
        { id: 'label', type: 'text', bindings: { text: { expression: '"this.level" + this.level + mythis.level' } } },
        { id: 'nested', type: 'symbol', viewName: 'Inner', propertyExpressions: { value: 'this.level' } }
    ] };
    const snapshot = JSON.stringify(source);
    const engine = new ViewSymbolEngine(async url => response(url === '/api/faceplates' ? [faceplate]
        : url.includes('Inner') ? { name: 'Inner', propertyDefinitions: [{ name: 'value', type: 'number' }],
            shapes: [{ id: 'text', type: 'text', bindings: { text: { expression: 'props.value * 2' } } }] } : source));
    const instances = ['pump1', 'pump2'].map(path => ({ id: path, type: 'symbol', viewName: 'Pump',
        faceplateId: faceplate.id, faceplateInstancePath: path }));
    await engine.loadSymbols(instances);
    const expanded = engine.expandShapes(instances);
    for (const [index, path] of ['pump1', 'pump2'].entries()) {
        const [lamp, label, nested] = expanded[index].shapes;
        assert.equal(lamp.bindings.visibility.expression, `${path}.enabled && plant.available`);
        assert.equal(lamp.bindings.fill.variable, `${path}.color`);
        assert.equal(lamp.events[0].action.variable, `${path}.command`);
        assert.equal(lamp.events[1].action.variable, `${path}.enabled`);
        assert.equal(label.bindings.text.expression, `"this.level" + ${path}.level + mythis.level`);
        assert.equal(nested.shapes[0].bindings.text.expression, `(${path}.level) * 2`);
    }
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    runtime.applyBindingsToShapes(expanded, new Map([['pump1.level', 25], ['pump2.level', 75],
        ['pump1.enabled', true], ['pump2.enabled', false], ['plant.available', true]]));
    assert.equal(expanded[0].shapes[0].opacity, 0.25);
    assert.equal(expanded[1].shapes[0].opacity, 0.75);
    assert.equal(expanded[0].shapes[0].visibility, 'visible');
    assert.equal(expanded[1].shapes[0].visibility, 'hidden');
    instances[0].faceplateInstancePath = 'pump3';
    assert.equal(engine.expandShapes(instances)[0].shapes[0].events[0].action.variable, 'pump3.command');
    assert.equal(JSON.stringify(source), snapshot);
});

test('property substitution preserves quoted text, exact identifiers and all input characters', () => {
    const scope = SymbolProperties.scope([{ name: 'value', type: 'number', defaultExpression: 'a.value + 1' }]);
    assert.equal(SymbolProperties.substitute('props.value * 2 + "props.value"', scope), '(a.value + 1) * 2 + "props.value"');
    assert.equal(SymbolProperties.substitute('myprops.value', scope), 'myprops.value');
    assert.throws(() => SymbolProperties.substitute('props.value2', scope), /inconnue/);
    for (const expression of ['"unterminated', "'escaped\\'text'", '1e-3 + props.value']) {
        assert.equal(SymbolProperties.tokens(expression).join(''), expression);
    }
    assert.throws(() => SymbolProperties.definitions([{ name: 'x', type: 'number' }, { name: 'x', type: 'string' }]), /dupliqué/);
    assert.throws(() => SymbolProperties.definitions([{ name: 'x.y', type: 'number' }]), /invalide/);
    assert.throws(() => SymbolProperties.definitions([{ name: 'x', type: 'object' }]), /Type/);
});

test('property expressions evaluate strings, functions, scientific numbers and overlapping variable paths', () => {
    const evaluator = new ExpressionEvaluator();
    assert.deepEqual(evaluator.extractVariables('max(a.value, 1e3) + "pump.label"'), ['a.value']);
    assert.equal(evaluator.evaluate('"Pump \\"A\\""', new Map()), 'Pump "A"');
    assert.equal(evaluator.evaluate('max(a.value, 1e-3)', new Map([['a.value', 2]])), 2);
    assert.equal(evaluator.evaluate('a.b + a_b + a.b.c', new Map([['a.b', 1], ['a_b', 2], ['a.b.c', 3]])), 6);
    assert.equal(evaluator.evaluate('"a.b" + a.b', new Map([['a.b', 2]])), 'a.b2');
});

test('nested properties and group bindings preserve scope, types and reactive subscriptions', async () => {
    const definitions = {
        Outer: { name: 'Outer', propertyDefinitions: [{ name: 'value', type: 'number' }], shapes: [
            { id: 'group', type: 'group', bindings: { opacity: { expression: 'props.value / 100' } }, shapes: [
                { id: 'inner', type: 'symbol', viewName: 'Inner', propertyExpressions: { value: 'props.value + 5' } }
            ] }
        ] },
        Inner: { name: 'Inner', propertyDefinitions: [{ name: 'value', type: 'number' }], shapes: [
            { id: 'text', type: 'text', text: 'Unchanged', bindings: { text: { expression: 'props.value * 2' } } }
        ] }
    };
    const engine = new ViewSymbolEngine(async url => response(definitions[url.split('/').at(-1).replace('.json', '')]));
    await engine.loadView('Outer');
    const [instance] = engine.expandShapes([{ id: 'outer', type: 'symbol', viewName: 'Outer', propertyExpressions: { value: 'plant.value' } }]);
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    assert.deepEqual(runtime.collectVariablePaths([instance]), ['plant.value']);
    const text = instance.shapes[0].shapes[0].shapes[0];
    assert.equal(text.bindings.text.expression, '((plant.value) + 5) * 2');
    runtime.applyBindingsToShapes([instance], new Map([['plant.value', 10]]));
    assert.equal(text.text, '30');
    assert.equal(instance.shapes[0].opacity, 0.1);
    runtime.applyBindingsToShapes([instance], new Map([['plant.value', 20]]));
    assert.equal(text.text, '50');
    runtime.applyBindingsToShapes([instance], new Map([['plant.value', 'bad type']]));
    assert.equal(text.text, '50');
    assert.equal(definitions.Inner.shapes[0].text, 'Unchanged');
});

test('missing properties skip only affected bindings, warn and retain the original instance', async () => {
    const source = { name: 'Pump', propertyDefinitions: [{ name: 'value', type: 'number' }], shapes: [
        { id: 'text', type: 'text', bindings: { text: { variable: 'props.value' }, fill: { variable: 'plant.color' } } }
    ] };
    const engine = new ViewSymbolEngine(async () => response(source));
    await engine.loadView('Pump');
    const instance = { id: 'pump', type: 'symbol', viewName: 'Pump' };
    const expanded = engine.expandShapes([instance])[0];
    assert.equal(expanded.shapes[0].bindings.text, undefined);
    assert.equal(expanded.shapes[0].bindings.fill.variable, 'plant.color');
    assert.match(engine.getLoadStatus('Loaded'), /pump__text.*non renseignée/);
    assert.equal(instance.propertyExpressions, undefined);
    engine.expandShapes([{ ...instance, textOverrides: { text: 'Fixed' } }]);
    assert.equal(engine.propertyWarnings.size, 0);
    engine.expandShapes([{ ...instance, propertyExpressions: { value: '5' } }]);
    assert.equal(engine.propertyWarnings.size, 0);
});

test('constant root properties apply without opening a websocket or subscribing to literal text', () => {
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.symbolEngine = new ViewSymbolEngine();
    runtime.expressionEvaluator = new ExpressionEvaluator();
    runtime.render = () => {};
    runtime.pubSubManager = { getAllValues: () => new Map(), subscribeMultiple: () => assert.fail('no subscriptions') };
    runtime.wsClient = { connect: () => assert.fail('no websocket for constants') };
    const RuntimeViewTabs = require('../web/viewer/runtime-view-tabs.js');
    new RuntimeViewTabs(runtime).load({ propertyDefinitions: [{ name: 'label', type: 'string', defaultExpression: '"Pump"' }],
        shapes: [{ id: 'text', type: 'text', text: 'Original', bindings: { text: { variable: 'props.label' } } }] });
    runtime.startBindings();
    assert.equal(runtime.shapes[0].text, 'Pump');
    assert.deepEqual(runtime.collectVariablePaths(runtime.shapes), []);
});

function readScadaLibrary(folder) {
    return fs.readdirSync(folder, { withFileTypes: true }).flatMap(entry => {
        const filename = require('node:path').join(folder, entry.name);
        if (entry.isDirectory()) return readScadaLibrary(filename);
        return entry.name.endsWith('.json') ? [{ filename, view: JSON.parse(fs.readFileSync(filename, 'utf8')) }] : [];
    });
}

test('SCADA library graphics are native editable definitions with anchors and unique tags', async () => {
    const path = require('node:path');
    const catalogue = readScadaLibrary(path.resolve(__dirname, '../lib/graphics/SCADA'));
    assert.ok(catalogue.length >= 8);
    const names = new Set();
    const document = { createElementNS(namespace, tagName) { return {
        tagName, attributes: {}, children: [], style: {},
        setAttribute(name, value) { this.attributes[name] = String(value); },
        appendChild(child) { this.children.push(child); }
    }; } };
    const context = { window: {}, document };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    const renderer = new context.window.ShapeRenderer();
    for (const { filename, view } of catalogue) {
        assert.equal(path.basename(filename), `${view.name}.json`);
        assert.equal(names.has(view.name.toLowerCase()), false, view.name);
        names.add(view.name.toLowerCase());
        assert.ok(view.width > 0 && view.height > 0, view.name);
        assert.ok(Number.isFinite(view.referencePoint.x) && Number.isFinite(view.referencePoint.y), view.name);
        assert.ok(view.shapes.some(shape => shape.id === 'tag' && shape.type === 'text'), view.name);
        assert.equal(new Set(view.shapes.map(shape => shape.id)).size, view.shapes.length, view.name);
        for (const shape of view.shapes) {
            assert.ok(['rectangle', 'ellipse', 'line', 'polygon', 'text', 'group'].includes(shape.type), `${view.name}/${shape.id}`);
            if (!view.propertyDefinitions) assert.equal(shape.bindings, undefined);
            assert.ok(renderer.createShapeElement(shape), `${view.name}/${shape.id}`);
        }
        const engine = new ViewSymbolEngine(async () => response(view));
        await engine.loadSymbols([{ type: 'symbol', viewName: view.name }]);
        const [instance] = engine.expandShapes([{ id: 'test', type: 'symbol', viewName: view.name, x: 300, y: 200, width: view.width, height: view.height, textOverrides: { tag: 'TEST-001' } }]);
        assert.equal(instance.shapes.find(shape => shape.id === 'test__tag').text, 'TEST-001');
        assert.notEqual(view.shapes.find(shape => shape.id === 'tag').text, 'TEST-001');
    }
});

test('all eight measurement displays expose working properties with their original labels and units', async () => {
    const path = require('node:path');
    const displays = readScadaLibrary(path.resolve(__dirname, '../lib/graphics/SCADA/Instrumentation/Afficheurs'));
    assert.equal(displays.length, 8);
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    for (const { view } of displays) {
        assert.deepEqual(view.propertyDefinitions.map(property => [property.name, property.type]), [
            ['valeur', 'number'], ['libelle', 'string'], ['unite', 'string'], ['repere', 'string']
        ]);
        const engine = new ViewSymbolEngine(async () => response(view));
        await engine.loadView(view.name);
        const [defaultInstance, customInstance] = engine.expandShapes([
            { id: 'default', type: 'symbol', viewName: view.name },
            { id: 'custom', type: 'symbol', viewName: view.name, propertyExpressions: {
                valeur: 'plant.value * 2', libelle: '"Essai"', unite: '"MW"', repere: '"TEST-001"'
            } }
        ]);
        runtime.applyBindingsToShapes([defaultInstance, customInstance], new Map([['plant.value', 12.5]]));
        for (const [shapeId, propertyName] of [['label', 'libelle'], ['unit', 'unite'], ['tag', 'repere']]) {
            const original = view.shapes.find(shape => shape.id === shapeId);
            assert.equal(original.bindings.text.variable, `props.${propertyName}`);
            assert.equal(defaultInstance.shapes.find(shape => shape.id.endsWith(`__${shapeId}`)).text, original.text);
        }
        assert.equal(defaultInstance.shapes.find(shape => shape.id.endsWith('__value')).text, '0');
        for (const [shapeId, expected] of [['label', 'Essai'], ['value', '25'], ['unit', 'MW'], ['tag', 'TEST-001']]) {
            assert.equal(customInstance.shapes.find(shape => shape.id.endsWith(`__${shapeId}`)).text, expected);
        }
        assert.deepEqual(runtime.collectVariablePaths([customInstance]), ['plant.value']);
        assert.equal(view.shapes.find(shape => shape.id === 'value').text, '—');
        assert.equal(engine.propertyWarnings.size, 0);
    }
});

// Les pales gardent leur géométrie lorsqu'elles sont regroupées pour tourner.
function withoutRotationGroups(shapes) {
    return shapes.flatMap(shape => shape.type === 'group' && shape.bindings?.rotationRpm ? shape.shapes : [shape]);
}

test('drive and valve color states preserve geometry, anchors, labels and metal details', async () => {
    const path = require('node:path');
    const folders = ['Equipements/Entrainements', 'Vannes'];
    const colorFields = new Set(['fill', 'stroke', 'gradientColor1', 'gradientColor2']);
    const catalogue = folders.flatMap(folder => readScadaLibrary(path.resolve(__dirname, '../lib/graphics/SCADA', folder)));
    assert.equal(catalogue.length, 6);
    for (const { view } of catalogue) {
        assert.equal(view.defaultTabId, 'main', view.name);
        assert.deepEqual(view.tabs.map(tab => tab.id), ['main', 'blue', 'green', 'red'], view.name);
        assert.deepEqual(view.tabs.map(tab => tab.name), ['Standard', 'Bleue', 'Verte', 'Rouge'], view.name);
        assert.deepEqual(view.tabs[0].shapes, view.shapes);
        for (const tab of view.tabs.slice(1)) {
            assert.match(tab.thumbnail, /^data:image\/png;base64,/);
            assert.notEqual(tab.thumbnail, view.thumbnail);
            const sources = withoutRotationGroups(view.shapes);
            const shapes = withoutRotationGroups(tab.shapes);
            assert.equal(shapes.length, sources.length);
            for (let index = 0; index < sources.length; index++) {
                const source = sources[index];
                const variant = shapes[index];
                const geometry = shape => Object.fromEntries(Object.entries(shape).filter(([key]) => !colorFields.has(key)));
                assert.deepEqual(geometry(variant), geometry(source), `${view.name}/${tab.id}/${source.id}`);
                if (source.type === 'text' || /^(shadow|inlet|outlet|flange|shaft|stem|bearing|blade|seat|flap|hinge|axis|hub)|bolt|slot/.test(source.id)) {
                    assert.deepEqual(variant, source, `${view.name}/${tab.id}/${source.id}`);
                }
            }
            const body = tab.shapes.find(shape => shape.id === 'body');
            assert.notEqual(body.fill, view.shapes.find(shape => shape.id === 'body').fill);
            assert.notEqual(body.gradientColor1, body.gradientColor2);
        }
        const engine = new ViewSymbolEngine(async () => response(view));
        const instances = view.tabs.map(tab => ({ id: 'instance', type: 'symbol', viewName: view.name, tabId: tab.id,
            x: 200, y: 100, width: view.width, height: view.height, rotation: 25 }));
        await engine.loadSymbols(instances);
        const expanded = engine.expandShapes(instances);
        assert.equal(new Set(expanded.map(instance => instance.instanceTransform)).size, 1);
        assert.equal(new Set(expanded.map(instance => instance.shapes.find(shape => shape.id.endsWith('__body')).fill)).size, 4);
    }
});

test('air treatment filters and duct fan expose color states without changing geometry or internal details', async () => {
    const path = require('node:path');
    const models = [
        ['Filtres/CVC_FiltrePanneau.json', new Set(['frame', 'media', 'rail-left', 'rail-right'])],
        ['Filtres/CVC_FiltrePoches.json', new Set(['frame', 'rail', 'pocket-0', 'pocket-1', 'pocket-2', 'pocket-3'])],
        ['Ventilation/CVC_VentilateurGaine.json', new Set(['body', 'rim'])]
    ];
    const colorFields = new Set(['fill', 'stroke', 'gradientColor1', 'gradientColor2']);
    for (const [filename, painted] of models) {
        const view = JSON.parse(fs.readFileSync(path.resolve(__dirname, '../lib/graphics/SCADA/CVC/TraitementAir', filename), 'utf8'));
        assert.equal(view.defaultTabId, 'main', view.name);
        assert.deepEqual(view.tabs.map(tab => tab.id), ['main', 'blue', 'green', 'red']);
        assert.deepEqual(view.tabs.map(tab => tab.name), ['Standard', 'Bleue', 'Verte', 'Rouge']);
        assert.deepEqual(view.tabs[0].shapes, view.shapes);
        for (const tab of view.tabs.slice(1)) {
            assert.match(tab.thumbnail, /^data:image\/png;base64,/);
            assert.notEqual(tab.thumbnail, view.thumbnail);
            const sources = withoutRotationGroups(view.shapes);
            const shapes = withoutRotationGroups(tab.shapes);
            assert.equal(shapes.length, sources.length);
            for (let index = 0; index < sources.length; index++) {
                const source = sources[index];
                const variant = shapes[index];
                if (!painted.has(source.id)) assert.deepEqual(variant, source, source.id);
                else {
                    const geometry = shape => Object.fromEntries(Object.entries(shape).filter(([key]) => !colorFields.has(key)));
                    assert.deepEqual(geometry(variant), geometry(source), source.id);
                    assert.notEqual(variant.fill, source.fill, source.id);
                }
            }
        }
        const engine = new ViewSymbolEngine(async () => response(view));
        const instances = view.tabs.map(tab => ({ id: 'instance', type: 'symbol', viewName: view.name, tabId: tab.id,
            x: 200, y: 100, width: view.width, height: view.height, rotation: 25 }));
        await engine.loadSymbols(instances);
        assert.equal(new Set(engine.expandShapes(instances).map(instance => instance.instanceTransform)).size, 1);
    }
});

test("la vitesse publique pilote les rotors dans tous les états graphiques", () => {
    const path = require('node:path');
    const catalogue = readScadaLibrary(path.resolve(__dirname, '../lib/graphics/SCADA'));
    const motors = catalogue.filter(({ view }) => view.propertyDefinitions?.some(property => property.name === 'vitesse')
        && view.tabs?.some(tab => tab.shapes.some(shape => shape.bindings?.rotationRpm)));
    assert.equal(motors.length, 4);
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.expressionEvaluator = new ExpressionEvaluator();
    for (const { view } of motors) {
        const engine = new ViewSymbolEngine();
        engine.views.set(view.name, view);
        runtime.symbolEngine = engine;
        for (const tab of view.tabs) {
            const [instance] = engine.expandShapes([{ id: 'moteur', type: 'symbol', viewName: view.name,
                tabId: tab.id, x: 0, y: 0, propertyExpressions: { vitesse: 'moteur.vitesse' } }]);
            const rotors = instance.shapes.filter(shape => shape.bindings?.rotationRpm);
            assert.equal(rotors.length, view.name === 'SCADA_PompeVolumetrique' ? 2 : 1);
            for (const rpm of [0, 60, 84, 0]) {
                runtime.applyBindingsToShapes([instance], new Map([['moteur.vitesse', rpm]]));
                assert.equal(instance.sourceTabId, tab.id);
                assert.equal(rotors[0].rotationRpm, rpm);
                if (rotors.length === 2) assert.equal(rotors[1].rotationRpm, -rpm);
            }
        }
    }
});

test('symbol instances select stable tab identifiers and fall back with a warning after deletion', async () => {
    const definition = { name: 'Pump', width: 100, height: 80, referencePoint: { x: 10, y: 20 },
        defaultTabId: 'normal', shapes: [{ id: 'body', type: 'rectangle', fill: '#ffffff' }],
        tabs: [{ id: 'normal', name: 'Standard', shapes: [{ id: 'body', type: 'rectangle', fill: '#ffffff' }] },
            { id: 'fault', name: 'Rouge', shapes: [{ id: 'body', type: 'rectangle', fill: '#ff0000' }] }] };
    const engine = new ViewSymbolEngine(async () => response(definition));
    const instance = { id: 'pump', type: 'symbol', viewName: 'Pump', tabId: 'fault', x: 30, y: 40, width: 100, height: 80 };
    await engine.loadSymbols([instance]);
    const selected = engine.expandShapes([instance])[0];
    assert.equal(selected.shapes[0].fill, '#ff0000');
    assert.equal(selected.sourceTabId, 'fault');
    definition.tabs[1].name = 'Defaut';
    assert.equal(engine.expandShapes([instance])[0].shapes[0].fill, '#ff0000');
    definition.tabs.pop();
    const fallback = engine.expandShapes([instance])[0];
    assert.equal(fallback.shapes[0].fill, '#ffffff');
    assert.equal(fallback.instanceTransform, selected.instanceTransform);
    assert.equal(instance.tabId, 'fault');
    assert.match(engine.getLoadStatus('Charge'), /États introuvables.*Pump \/ fault/);
    engine.clear();
    assert.equal(engine.getLoadStatus('Charge'), 'Charge');
});

test('symbols in all source tabs load recursively before selecting an alternate tab', async () => {
    const engine = new ViewSymbolEngine(async url => response(url.endsWith('Outer.json')
        ? { name: 'Outer', shapes: [], tabs: [{ id: 'main', name: 'Standard', shapes: [] },
            { id: 'other', name: 'Autre', shapes: [{ id: 'inner', type: 'symbol', viewName: 'Inner' }] }] }
        : { name: 'Inner', shapes: [{ id: 'text', type: 'text', text: 'Inner' }] }));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Outer' }]);
    assert.equal(engine.expandShapes([{ type: 'symbol', viewName: 'Outer', tabId: 'other' }])[0].shapes[0].shapes[0].text, 'Inner');
});

test('runtime always opens the default state without creating navigation UI', context => {
    const previousDocument = global.document;
    context.after(() => { global.document = previousDocument; });
    global.document = {
        getElementById() { throw new Error('Runtime state resolution must not access navigation DOM'); },
        createElement() { throw new Error('Runtime state resolution must not create navigation UI'); }
    };
    const RuntimeViewTabs = require('../web/viewer/runtime-view-tabs.js');
    let unsubscribed = 0;
    let subscribed = 0;
    let rendered = 0;
    const viewer = { symbolEngine: new ViewSymbolEngine(), canvas: {}, bindingsActive: true,
        pubSubManager: { unsubscribeAll() { unsubscribed++; } },
        render() { rendered++; }, startBindings() { subscribed++; } };
    const data = { defaultTabId: 'fault', activeTabId: 'standard', tabs: [
        { id: 'standard', name: 'Standard', shapes: [{ id: 'body', type: 'rectangle', fill: '#ffffff' }] },
        { id: 'fault', name: 'Defaut', shapes: [{ id: 'body', type: 'rectangle', fill: '#ff0000' }] }
    ] };
    const controller = new RuntimeViewTabs(viewer);
    controller.load(data);
    assert.equal(viewer.shapes[0].fill, '#ff0000');
    assert.equal(controller.model.activeTabId, 'fault');
    assert.equal(controller.activate('standard'), true);
    assert.equal(viewer.shapes[0].fill, '#ffffff');
    assert.equal(unsubscribed, 1);
    assert.equal(subscribed, 1);
    assert.equal(rendered, 1);
    assert.equal(controller.activate('standard'), false);
    assert.equal(controller.activate('absent'), false);
    assert.equal(unsubscribed, 1);
    assert.equal(data.tabs[0].shapes[0].fill, '#ffffff');
    controller.load(data);
    assert.equal(viewer.shapes[0].fill, '#ff0000');
    assert.equal(controller.model.activeTabId, 'fault');
});

test('storage graphics resize at multiple scales and rotations without changing their definitions', async () => {
    const path = require('node:path');
    const catalogue = readScadaLibrary(path.resolve(__dirname, '../lib/graphics/SCADA/Stockage'));
    assert.equal(catalogue.length, 4);
    for (const { view } of catalogue) {
        const snapshot = JSON.stringify(view);
        const engine = new ViewSymbolEngine(async () => response(view));
        await engine.loadSymbols([{ type: 'symbol', viewName: view.name }]);
        for (const [scaleX, scaleY, rotation] of [[0.5, 0.5, 0], [2, 2, 30], [1.5, 0.75, 90]]) {
            const target = { type: 'symbol', viewName: view.name, x: 300, y: 250,
                width: view.width * scaleX, height: view.height * scaleY, rotation };
            const expected = engine.getInstanceBounds(target);
            const instance = { ...target, width: view.width, height: view.height };
            engine.resizeInstanceToBounds(instance, expected);
            for (const key of ['x', 'y', 'width', 'height']) {
                assert.ok(Math.abs(instance[key] - target[key]) < 1e-8, `${view.name}/${key}/${rotation}`);
            }
            const [rendered] = engine.expandShapes([instance]);
            assert.equal(rendered.shapes.length, view.shapes.length);
            assert.ok(rendered.instanceTransform.includes(`translate(${-view.referencePoint.x} ${-view.referencePoint.y})`));
            assert.equal(rendered.shapes.find(shape => shape.id.endsWith('__tag')).text,
                view.shapes.find(shape => shape.id === 'tag').text);
        }
        assert.equal(JSON.stringify(view), snapshot);
    }
});

test('symbol tool icon depicts a connected process component, not duplicated cards', () => {
    const icon = fs.readFileSync(require.resolve('../web/viewer/icons/symbol.svg'), 'utf8');
    assert.match(icon, /<circle/);
    assert.match(icon, /M1\.5 12H4m16 0h2\.5/);
    assert.doesNotMatch(icon, /M8 8h13v13H8z/);
});

test('symbol instances place the source reference point at their parent coordinates', async () => {
    const calls = [];
    const engine = new ViewSymbolEngine(async url => {
        calls.push(url);
        return response({
            name: 'Pump', width: 200, height: 100,
            referencePoint: { x: 40, y: 25 },
            shapes: [{ id: 'valve', type: 'rectangle', x: 40, y: 20, width: 30, height: 20 }]
        });
    });
    const definitions = [
        { id: 'symbol_a', type: 'symbol', viewName: 'Pump', x: 300, y: 150, width: 400, height: 200 },
        { id: 'symbol_b', type: 'symbol', viewName: 'Pump', x: 600, y: 350, width: 200, height: 100 }
    ];
    await engine.loadSymbols(definitions);
    const instances = engine.expandShapes(definitions, { interactive: true });
    assert.equal(calls.length, 1);
    assert.equal(instances[0].type, 'group');
    assert.equal(instances[0].instanceType, 'symbol');
    assert.equal(instances[0].instanceTransform, 'translate(300 150) rotate(0) scale(2 2) translate(-40 -25)');
    assert.equal(instances[0].symbolHitArea, true);
    assert.notEqual(instances[0].shapes[0].id, instances[1].shapes[0].id);
    assert.deepEqual(engine.getInstanceBounds(definitions[0]), {
        x: 300, y: 140, left: 300, top: 140, right: 360, bottom: 180,
        width: 60, height: 40, centerX: 330, centerY: 160
    });
});

test('symbol renderer applies one opaque parent transform and a single selection target', async () => {
    const document = {
        createElementNS(namespace, tagName) {
            return {
                tagName, attributes: {}, children: [], style: {},
                setAttribute(name, value) { this.attributes[name] = String(value); },
                appendChild(child) { this.children.push(child); }
            };
        }
    };
    const context = { window: {}, document };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    const renderer = new context.window.ShapeRenderer();
    const engine = new ViewSymbolEngine(async () => response({
        name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 },
        shapes: [{ id: 'source', type: 'rectangle', x: 10, y: 10, width: 20, height: 20, fill: '#00ff00' }]
    }));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]);
    const [shape] = engine.expandShapes([{ id: 'instance', type: 'symbol', viewName: 'Pump', x: 300, y: 150, width: 400, height: 200 }], { interactive: true });
    const element = renderer.createShapeElement(shape);
    element.setAttribute('data-shape-id', 'instance');
    assert.equal(element.tagName, 'g');
    assert.equal(element.attributes.transform, 'translate(300 150) rotate(0) scale(2 2) translate(-40 -25)');
    assert.equal(element.attributes['data-shape-id'], 'instance');
    assert.equal(element.children[0].tagName, 'rect');
    assert.equal(element.children[0].attributes['pointer-events'], 'all');
    assert.deepEqual(['x', 'y', 'width', 'height'].map(key => element.children[0].attributes[key]),
        ['10', '10', '30', '20']);
    assert.equal(element.children[1].attributes['data-shape-id'], undefined);
});

test('runtime executes symbol actions from its frame and lets child actions bubble to the symbol', async () => {
    const engine = new ViewSymbolEngine(async () => response({ name: 'Pump', width: 100, height: 60,
        shapes: [{ id: 'body', type: 'rectangle', x: 10, y: 10, width: 20, height: 20,
            events: [{ event: 'click', action: { type: 'set_variable', variable: 'plant.child', value: 1 } }] }] }));
    const instance = { id: 'pump', type: 'symbol', viewName: 'Pump',
        events: [{ event: 'click', action: { type: 'set_variable', variable: 'plant.parent', value: 2 } }] };
    await engine.loadSymbols([instance]);
    const [expanded] = engine.expandShapes([instance]);
    const element = tagName => ({ tagName, children: [], attributes: {}, listeners: new Map(), style: {},
        setAttribute(name, value) { this.attributes[name] = String(value); },
        appendChild(child) { this.children.push(child); child.parentElement = this; },
        addEventListener(name, handler) {
            if (!this.listeners.has(name)) this.listeners.set(name, []);
            this.listeners.get(name).push(handler);
        },
        dispatch(name, event = { stopped: false, preventDefault() {}, stopPropagation() { this.stopped = true; } }) {
            for (const handler of this.listeners.get(name) || []) handler(event);
            if (!event.stopped) this.parentElement?.dispatch(name, event);
        }
    });
    const context = { window: {}, document: { createElementNS: (_, tagName) => element(tagName) } };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    const renderer = new context.window.ShapeRenderer();
    renderer.runtimeMode = true;
    const rendered = renderer.createShapeElement(expanded);
    const runtime = Object.create(RuntimeViewer.prototype);
    const actions = [];
    runtime.executeAction = action => actions.push(action.variable);
    runtime.attachInteractivity(rendered, expanded);
    const body = rendered.children.find(child => child.__shape?.id === 'pump__body');
    body.dispatch('click');
    assert.deepEqual(actions, ['plant.child', 'plant.parent']);
    assert.equal(expanded.symbolHitArea, true);
    const frame = rendered.children.find(child => child.attributes['pointer-events'] === 'all');
    assert.ok(frame);
    actions.length = 0;
    frame.dispatch('click');
    assert.deepEqual(actions, ['plant.parent']);
    engine.views.get('Pump').shapes[0].events = [];
    const [parentOnly] = engine.expandShapes([instance]);
    const parentOnlyElement = renderer.createShapeElement(parentOnly);
    runtime.attachInteractivity(parentOnlyElement, parentOnly);
    actions.length = 0;
    parentOnlyElement.children.find(child => child.__shape).dispatch('click');
    assert.deepEqual(actions, ['plant.parent']);
    instance.events.push({ event: 'contextmenu', action: { type: 'set_variable', variable: 'plant.parentMenu', value: true } });
    engine.views.get('Pump').shapes[0].events = [{ event: 'contextmenu',
        action: { type: 'set_variable', variable: 'plant.childMenu', value: true } }];
    const [contextMenu] = engine.expandShapes([instance]);
    const contextMenuElement = renderer.createShapeElement(contextMenu);
    runtime.attachInteractivity(contextMenuElement, contextMenu);
    const rightClick = { stopped: false, defaultPrevented: false,
        preventDefault() { this.defaultPrevented = true; }, stopPropagation() { this.stopped = true; } };
    actions.length = 0;
    contextMenuElement.children.find(child => child.__shape).dispatch('contextmenu', rightClick);
    assert.deepEqual(actions, ['plant.childMenu', 'plant.parentMenu']);
    assert.equal(rightClick.defaultPrevented, true);
    assert.equal(rightClick.stopped, false);
});

test('nested symbols resolve recursively and give every instance a distinct shape id', async () => {
    const definitions = {
        Outer: { name: 'Outer', width: 100, height: 100, shapes: [{ id: 'inner', type: 'symbol', viewName: 'Inner', x: 20, y: 30, width: 40, height: 50 }] },
        Inner: { name: 'Inner', width: 80, height: 60, shapes: [{ id: 'part', type: 'rectangle', x: 1, y: 2, width: 3, height: 4 }] }
    };
    const engine = new ViewSymbolEngine(async url => response(definitions[decodeURIComponent(url.split('/').at(-1)).replace('.json', '')]));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Outer' }]);
    const [outer] = engine.expandShapes([{ id: 'outer_1', type: 'symbol', viewName: 'Outer', x: 5, y: 7 }]);
    const [inner] = outer.shapes;
    assert.equal(inner.instanceType, 'symbol');
    assert.equal(inner.instanceTransform, 'translate(20 30) rotate(0) scale(0.5 0.8333333333333334) translate(0 0)');
    assert.equal(inner.shapes[0].id, 'outer_1__inner__part');
    assert.notEqual(inner.shapes[0].id, 'part');
});

test('literal instance text overrides replace source text and disable only its text binding', async () => {
    const sourceText = {
        id: 'equipment_tag', name: 'equipment_tag', type: 'text', text: 'P-XXX',
        bindings: {
            text: { variable: 'plant.pump.tag' },
            fill: { variable: 'plant.pump.alarmColor' }
        }
    };
    const engine = new ViewSymbolEngine(async () => response({ name: 'Pump', shapes: [sourceText] }));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]);
    const [instance] = engine.expandShapes([{
        id: 'pump_101', type: 'symbol', viewName: 'Pump', x: 0, y: 0, width: 100, height: 100,
        textOverrides: { equipment_tag: 'P-101' }
    }]);
    const renderedText = instance.shapes[0];
    assert.equal(renderedText.text, 'P-101');
    assert.equal(renderedText.bindings.text, undefined);
    assert.deepEqual(renderedText.bindings.fill, { variable: 'plant.pump.alarmColor' });
    assert.equal(sourceText.text, 'P-XXX');
    assert.deepEqual(sourceText.bindings.text, { variable: 'plant.pump.tag' });
    const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
    const runtime = Object.create(RuntimeViewer.prototype);
    assert.deepEqual(runtime.collectVariablePaths([instance]), ['plant.pump.alarmColor']);
});

test('a text state binding switches a symbol by state name or id and applies the new state bindings', async () => {
    const source = { name: 'Indicator', width: 100, height: 100, defaultTabId: 'normal', tabs: [
        { id: 'normal', name: 'Normal', shapes: [{ id: 'label', type: 'text', text: 'Normal', x: 0, y: 20, fontSize: 12,
            bindings: { text: { variable: 'plant.normalLabel' } } }] },
        { id: 'fault', name: 'Alarme', shapes: [{ id: 'alarm', type: 'rectangle', x: 10, y: 10, width: 20, height: 30,
            bindings: { opacity: { variable: 'plant.alarmOpacity' } } }] }
    ] };
    const snapshot = JSON.stringify(source);
    const engine = new ViewSymbolEngine(async () => response(source));
    const definition = { id: 'indicator', type: 'symbol', viewName: 'Indicator', x: 200, y: 100,
        bindings: { tabId: { variable: 'plant.state' } } };
    await engine.loadSymbols([definition]);
    const runtime = Object.create(RuntimeViewer.prototype);
    runtime.symbolEngine = engine;
    runtime.expressionEvaluator = new ExpressionEvaluator();
    runtime.shapes = engine.expandShapes([definition]);
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['plant.state', 'Alarme'], ['plant.alarmOpacity', 0.5]]));
    const [instance] = runtime.shapes;
    assert.equal(instance.sourceTabId, 'fault');
    assert.equal(instance.shapes[0].id, 'indicator__alarm');
    assert.equal(instance.shapes[0].opacity, 0.5);
    assert.deepEqual(runtime.collectVariablePaths(runtime.shapes).sort(), ['plant.alarmOpacity', 'plant.state']);
    const alarm = instance.shapes[0];
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['plant.state', 'fault']]));
    assert.equal(instance.shapes[0], alarm);
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['plant.state', 123]]));
    assert.equal(instance.sourceTabId, 'fault');
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['plant.state', 'normal'], ['plant.normalLabel', 'OK']]));
    assert.equal(instance.sourceTabId, 'normal');
    assert.equal(instance.shapes[0].text, 'OK');
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['plant.state', 'absent']]));
    assert.equal(instance.sourceTabId, 'normal');
    assert.ok(engine.missingTabs.has('Indicator / absent'));
    assert.equal(definition.tabId, undefined);
    assert.equal(JSON.stringify(source), snapshot);
});

test('live symbol state changes renew subscriptions for the new state without reopening the view', async () => {
    const engine = new ViewSymbolEngine(async () => response({ name: 'Indicator', defaultTabId: 'normal', tabs: [
        { id: 'normal', name: 'Normal', shapes: [{ id: 'normal', type: 'text', bindings: { text: { variable: 'plant.normal' } } }] },
        { id: 'fault', name: 'Alarme', shapes: [{ id: 'fault', type: 'text', bindings: { text: { variable: 'plant.fault' } } }] }
    ] }));
    const instance = { id: 'indicator', type: 'symbol', viewName: 'Indicator', bindings: { tabId: { variable: 'plant.state' } } };
    await engine.loadSymbols([instance]);
    const runtime = Object.create(RuntimeViewer.prototype);
    const values = new Map([['plant.state', 'Normal'], ['plant.normal', 'OK'], ['plant.fault', 'ALARME']]);
    const subscriptions = new Map();
    let unsubscribed = 0;
    let connections = 0;
    Object.assign(runtime, { symbolEngine: engine, expressionEvaluator: new ExpressionEvaluator(),
        shapes: engine.expandShapes([instance]), render() {},
        wsClient: { connect() { connections++; } }, pubSubManager: {
            getAllValues: () => values,
            unsubscribeAll() { subscriptions.clear(); unsubscribed++; },
            subscribeMultiple(paths, callback) {
                for (const path of paths) {
                    subscriptions.set(path, callback);
                    if (values.has(path)) callback(values.get(path), path);
                }
            }
        } });
    runtime.startBindings();
    assert.deepEqual([...subscriptions.keys()].sort(), ['plant.normal', 'plant.state']);
    values.set('plant.state', 'Alarme');
    subscriptions.get('plant.state')('Alarme', 'plant.state');
    assert.deepEqual([...subscriptions.keys()].sort(), ['plant.fault', 'plant.state']);
    assert.equal(runtime.shapes[0].shapes[0].text, 'ALARME');
    values.set('plant.fault', 'NOUVELLE ALARME');
    subscriptions.get('plant.fault')('NOUVELLE ALARME', 'plant.fault');
    assert.equal(runtime.shapes[0].shapes[0].text, 'NOUVELLE ALARME');
    values.set('plant.state', 'normal');
    subscriptions.get('plant.state')('normal', 'plant.state');
    assert.equal(runtime.shapes[0].shapes[0].text, 'OK');
    assert.equal(unsubscribed, 2);
    assert.equal(connections, 1);
});

test('nested state bindings retain faceplate-relative property scopes and instance overrides', async () => {
    const faceplate = { id: 'panel', mappings: [] };
    const definitions = {
        Panel: { name: 'Panel', propertyDefinitions: [{ name: 'state', type: 'string', defaultExpression: 'this.state' }], shapes: [
            { id: 'indicator', type: 'symbol', viewName: 'Indicator', textOverrides: { label: 'PERSONNALISE' },
                propertyExpressions: { value: 'this.level' }, bindings: { tabId: { variable: 'props.state' } } }
        ] },
        Indicator: { name: 'Indicator', propertyDefinitions: [{ name: 'value', type: 'number' }], defaultTabId: 'normal', tabs: [
            { id: 'normal', name: 'Normal', shapes: [] },
            { id: 'fault', name: 'Alarme', shapes: [
                { id: 'label', type: 'text', text: 'DEFAULT' },
                { id: 'value', type: 'text', bindings: { text: { expression: 'props.value * 2' } } }
            ] }
        ] }
    };
    const snapshot = JSON.stringify(definitions);
    const engine = new ViewSymbolEngine(async url => response(url === '/api/faceplates' ? [faceplate]
        : definitions[url.split('/').at(-1).replace('.json', '')]));
    const instances = ['pump1', 'pump2'].map(path => ({ id: path, type: 'symbol', viewName: 'Panel',
        faceplateId: 'panel', faceplateInstancePath: path }));
    await engine.loadSymbols(instances);
    const runtime = Object.create(RuntimeViewer.prototype);
    Object.assign(runtime, { symbolEngine: engine, expressionEvaluator: new ExpressionEvaluator(), shapes: engine.expandShapes(instances) });
    runtime.applyBindingsToShapes(runtime.shapes, new Map([['pump1.state', 'Alarme'], ['pump2.state', 'Normal'], ['pump1.level', 20]]));
    const indicator = runtime.shapes[0].shapes[0];
    assert.equal(indicator.sourceTabId, 'fault');
    assert.equal(indicator.shapes[0].id, 'pump1__indicator__label');
    assert.equal(indicator.shapes[0].text, 'PERSONNALISE');
    assert.equal(indicator.shapes[1].text, '40');
    assert.equal(runtime.shapes[1].shapes[0].sourceTabId, 'normal');
    assert.equal(JSON.stringify(definitions), snapshot);
});

test('symbol rotation is applied around its insertion reference point', async () => {
    const engine = new ViewSymbolEngine(async () => response({
        name: 'Motor', width: 100, height: 40,
        referencePoint: { x: 20, y: 10 }, shapes: []
    }));
    await engine.loadSymbols([{ type: 'symbol', viewName: 'Motor' }]);
    const shape = { type: 'symbol', viewName: 'Motor', x: 200, y: 100, width: 100, height: 40, rotation: 90 };
    const [instance] = engine.expandShapes([shape]);
    assert.equal(instance.instanceTransform, 'translate(200 100) rotate(90) scale(1 1) translate(-20 -10)');
    const bounds = engine.getInstanceBounds(shape);
    assert.ok(bounds.left <= 200 && bounds.right >= 200);
    assert.ok(bounds.top <= 100 && bounds.bottom >= 100);
});

    test('resizing a rotated symbol preserves its requested bounds and its anchor', async () => {
        const engine = new ViewSymbolEngine(async () => response({
            name: 'Motor', width: 100, height: 40,
            referencePoint: { x: 20, y: 10 }, shapes: []
        }));
        await engine.loadSymbols([{ type: 'symbol', viewName: 'Motor' }]);
        const shape = { type: 'symbol', viewName: 'Motor', x: 200, y: 100, width: 100, height: 40, rotation: 90 };
        engine.resizeInstanceToBounds(shape, { x: 170, y: 80, width: 40, height: 100 });
        assert.ok(Math.abs(shape.width - 100) < 1e-9);
        assert.ok(Math.abs(shape.height - 40) < 1e-9);
        assert.deepEqual([shape.x, shape.y], [200, 100]);
        const bounds = engine.getInstanceBounds(shape);
        for (const [actual, expected] of [[bounds.left, 170], [bounds.top, 80], [bounds.width, 40], [bounds.height, 100]]) {
            assert.ok(Math.abs(actual - expected) < 1e-9);
        }
    });

test('recursive references are rejected instead of causing an infinite render', async () => {
    const definitions = {
        A: { name: 'A', shapes: [{ id: 'to-b', type: 'symbol', viewName: 'B' }] },
        B: { name: 'B', shapes: [{ id: 'to-a', type: 'symbol', viewName: 'A' }] }
    };
    const engine = new ViewSymbolEngine(async url => response(definitions[decodeURIComponent(url.split('/').at(-1)).replace('.json', '')]));
    await assert.rejects(() => engine.loadSymbols([{ type: 'symbol', viewName: 'A' }]), /circulaire/);
});

test('missing symbols render a placeholder without modifying saved instances', async () => {
    let calls = 0;
    const missing = new ViewSymbolEngine(async () => {
        calls++;
        return { status: 404, json: async () => { throw new Error('Empty 404 body'); } };
    });
    const instance = Object.freeze({ id: 'absent', type: 'symbol', viewName: 'Absent', x: 30, y: 40,
        width: 240, height: 160, rotation: 90, textOverrides: Object.freeze({ tag: 'P-101' }) });
    const snapshot = JSON.stringify(instance);
    await missing.loadSymbols([instance, { ...instance, id: 'other' }]);
    assert.equal(calls, 1);
    assert.deepEqual(missing.getMissingSymbols(), ['Absent']);
    const [placeholder] = missing.expandShapes([instance], { interactive: true });
    assert.equal(placeholder.instanceType, 'symbol');
    assert.equal(placeholder.symbolHitArea, true);
    assert.equal(placeholder.instanceWidth, 240);
    assert.equal(placeholder.instanceHeight, 160);
    assert.equal(placeholder.instanceTransform, 'translate(30 40) rotate(90) scale(2 2) translate(0 0)');
    assert.equal(placeholder.shapes[0].fill, '#ffffff');
    assert.equal(placeholder.shapes.filter(shape => shape.type === 'line' && shape.stroke === '#d32f2f').length, 2);
    assert.equal(placeholder.shapes.find(shape => shape.type === 'text').text, 'Absent');
    assert.equal(JSON.stringify(instance), snapshot);
    assert.ok(missing.getInstanceBounds(instance));
    const document = { createElementNS(namespace, tagName) { return {
        tagName, attributes: {}, children: [], style: {},
        setAttribute(name, value) { this.attributes[name] = String(value); },
        appendChild(child) { this.children.push(child); }
    }; } };
    const context = { window: {}, document };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/shape-renderer.js'), 'utf8'), context);
    const element = new context.window.ShapeRenderer().createShapeElement(placeholder);
    assert.equal(element.tagName, 'g');
    assert.equal(element.children[0].attributes['pointer-events'], 'all');
    assert.equal(element.children.filter(child => child.tagName === 'line').length, 2);
    assert.equal(element.children.find(child => child.tagName === 'text').textContent, 'Absent');
    assert.match(missing.getLoadStatus('Vue chargee'), /Symboles introuvables : Absent/);
    const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
    assert.deepEqual(Object.create(RuntimeViewer.prototype).collectVariablePaths([placeholder]), []);
});

test('missing nested symbols do not block healthy definitions and can recover after clearing the cache', async () => {
    let restored = false;
    const engine = new ViewSymbolEngine(async url => {
        if (url.endsWith('Outer.json')) return response({ name: 'Outer', shapes: [{ id: 'inner', type: 'symbol', viewName: 'Absent' }] });
        return restored ? response({ name: 'Absent', shapes: [{ id: 'part', type: 'rectangle' }] }) : response({}, 404);
    });
    const instances = [{ id: 'outer', type: 'symbol', viewName: 'Outer' }];
    await engine.loadSymbols(instances);
    assert.deepEqual(engine.getMissingSymbols(), ['Absent']);
    assert.equal(engine.expandShapes(instances)[0].shapes[0].shapes[0].fill, '#ffffff');
    restored = true;
    engine.clear();
    await engine.loadSymbols(instances);
    assert.deepEqual(engine.getMissingSymbols(), []);
    assert.equal(engine.expandShapes(instances)[0].shapes[0].shapes[0].id, 'outer__inner__part');
});

test('network, permission, server and malformed definition errors are not treated as missing symbols', async () => {
    for (const status of [401, 403, 500]) {
        const engine = new ViewSymbolEngine(async () => response({ error: `HTTP ${status}` }, status));
        await assert.rejects(() => engine.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]), new RegExp(`HTTP ${status}`));
        assert.deepEqual(engine.getMissingSymbols(), []);
    }
    const network = new ViewSymbolEngine(async () => { throw new Error('Network failure'); });
    await assert.rejects(() => network.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]), /Network failure/);
    const invalid = new ViewSymbolEngine(async () => response({ name: 'Pump' }));
    await assert.rejects(() => invalid.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]), /invalide/);
    const badJson = new ViewSymbolEngine(async () => ({ status: 200, ok: true, json: async () => { throw new SyntaxError('Bad JSON'); } }));
    await assert.rejects(() => badJson.loadSymbols([{ type: 'symbol', viewName: 'Pump' }]), /Bad JSON/);
});

test('replacing a missing symbol preserves visible bounds across different anchors, sizes and rotations', () => {
    const engine = new ViewSymbolEngine();
    engine.views.set('Absent', engine.createMissingView('Absent'));
    engine.views.set('Pump', { name: 'Pump', width: 200, height: 100, referencePoint: { x: 40, y: 25 }, shapes: [] });
    for (const rotation of [0, 25, 45, 90, 135, -30]) {
        const instance = Object.freeze({ type: 'symbol', viewName: 'Absent', x: 300, y: 150,
            width: 240, height: 160, rotation, textOverrides: Object.freeze({ tag: 'P-101' }) });
        const before = engine.getInstanceBounds(instance);
        const replacement = engine.getReplacementInstance(instance, 'Pump');
        const after = engine.getInstanceBounds(replacement);
        for (const key of ['left', 'top', 'right', 'bottom', 'width', 'height']) {
            assert.ok(Math.abs(before[key] - after[key]) < 1e-8, `${rotation}/${key}`);
        }
        assert.equal(replacement.width, instance.width);
        assert.equal(replacement.height, instance.height);
        assert.equal(replacement.rotation, instance.rotation);
        assert.equal(replacement.textOverrides, instance.textOverrides);
        assert.equal(instance.viewName, 'Absent');
        assert.equal(instance.x, 300);
        assert.equal(instance.y, 150);
    }
});

test('replacement preserves effective dimensions when the instance omitted width and height', () => {
    const engine = new ViewSymbolEngine();
    engine.views.set('Absent', engine.createMissingView('Absent'));
    engine.views.set('Pump', { name: 'Pump', width: 200, height: 100, referencePoint: { x: 100, y: 50 }, shapes: [] });
    const instance = { type: 'symbol', viewName: 'Absent', x: 30, y: 40 };
    const replacement = engine.getReplacementInstance(instance, 'Pump');
    assert.equal(replacement.width, 120);
    assert.equal(replacement.height, 80);
    assert.deepEqual(engine.getInstanceBounds(replacement), engine.getInstanceBounds(instance));
});

test('excessive nesting fails with useful diagnostics', async () => {
    const nested = new ViewSymbolEngine(async url => {
        const name = decodeURIComponent(url.split('/').at(-1)).replace('.json', '');
        return response({ name, shapes: [{ id: 'next', type: 'symbol', viewName: `depth_${Number(name.split('_')[1] || 0) + 1}` }] });
    }, 2);
    await assert.rejects(() => nested.loadSymbols([{ type: 'symbol', viewName: 'depth_0' }]), /Profondeur maximale/);
});
