const test = require('node:test');
const assert = require('node:assert/strict');
const Evaluator = require('../web/viewer/expression-evaluator.js');
const Properties = require('../web/viewer/symbol-properties.js');
const Runtime = require('../web/viewer/runtime-viewer.js');

test('special values are strings, preserve quoted literals and do not become server subscriptions', () => {
    const evaluator = new Evaluator();
    assert.equal(evaluator.evaluate('$faceplate + ":" + $instance + ":" + $state', new Map([
        ['$faceplate', 'Valve'], ['$instance', 'plant.valve'], ['$state', 'Open'],
    ])), 'Valve:plant.valve:Open');
    assert.equal(evaluator.evaluate('"$state"', new Map()), '$state');
    const viewer = Object.create(Runtime.prototype);
    viewer.expressionEvaluator = evaluator;
    viewer.symbolEngine = { views: new Map([['valve', { tabs: [{ id: 'open', name: 'Open' }] }]]) };
    viewer.applyBindingToProperty = (shape, property, value) => { shape[property] = value; };
    const child = { bindings: { text: { expression: '$instance + ":" + $state' } } };
    const instance = { type: 'group', instanceType: 'symbol', sourceViewName: 'valve', sourceTabId: 'open',
        expressionContext: { $faceplate: 'Valve', $instance: 'plant.valve' }, shapes: [child] };
    viewer.applyBindingsToShapes([instance], new Map());
    assert.equal(child.text, 'plant.valve:Open');
    assert.deepEqual(viewer.collectVariablePaths([instance]), []);
    const warnings = [];
    const rules = Properties.bindings({ tabId: { type: 'stateRules', rules: [
        { state: 'open', expression: '$state == "Open"' },
    ] } }, new Map(), warning => warnings.push(warning));
    assert.equal(rules.tabId, undefined);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /\$state/);
});

test('Designer proposal accepts this paths only in a faceplate source', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const sandbox = {
        window: { InstantServiceI18n: { tr: key => key } },
        SymbolProperties: Properties,
        ViewSymbolEngine: require('../web/viewer/symbol-engine.js'),
        ViewTabs: require('../web/viewer/view-tabs.js')
    };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-view.js'), 'utf8'), sandbox);
    const { prepare } = sandbox.window.DesignerAssistantView;
    const view = { name: 'disjoncteur', width: 300, height: 220, shapes: [
        { id: 'contact', type: 'line', x1: 0, y1: 0, x2: 1, y2: 1, bindings: {
            visibility: { type: 'expression', expression: 'this.Ferme == false' }
        } }
    ] };
    await assert.rejects(prepare(JSON.stringify(view), {}, shape => shape), /faceplateRelativeContext/);
    const { data } = await prepare(JSON.stringify(view), { faceplateTemplate: 'Disjoncteur' }, shape => shape);
    assert.equal(data.shapes[0].bindings.visibility.expression, 'this.Ferme == false');
    view.shapes[0].bindings.visibility = { type: 'direct', variable: 'this.Ferme' };
    await assert.rejects(prepare(JSON.stringify(view), {}, shape => shape), /faceplateRelativeContext/);
});
