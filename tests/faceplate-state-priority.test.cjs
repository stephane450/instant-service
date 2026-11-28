const test = require('node:test');
const assert = require('node:assert/strict');
const Faceplates = require('../web/viewer/faceplates.js');
const RuntimeViewer = require('../web/viewer/runtime-viewer.js');
const ExpressionEvaluator = require('../web/viewer/expression-evaluator.js');

test('ordered state rules choose the first true result, then reset to the default', () => {
    const viewer = Object.create(RuntimeViewer.prototype);
    viewer.expressionEvaluator = new ExpressionEvaluator();
    const states = [];
    viewer.symbolEngine = { setInstanceState: (_, state) => { states.push(state); return true; } };
    const shape = { instanceType: 'symbol', bindings: { tabId: { type: 'stateRules', rules: [
        { state: 'fault', expression: 'plant.fault' },
        { state: 'open', expression: 'plant.open' },
    ] } } };
    viewer.applyBindingsToShapes([shape], new Map([['plant.fault', true], ['plant.open', true]]));
    viewer.applyBindingsToShapes([shape], new Map([['plant.fault', false], ['plant.open', true]]));
    viewer.applyBindingsToShapes([shape], new Map([['plant.fault', false], ['plant.open', false]]));
    assert.deepEqual(states, ['fault', 'open', '']);
    assert.deepEqual(viewer.collectVariablePaths([shape]), ['plant.fault', 'plant.open']);
    const instance = { faceplateInstancePath: 'plant.valve', bindings: { tabId: shape.bindings.tabId } };
    const resolved = Faceplates.effectiveStateBinding({ stateBinding: { type: 'stateRules', rules: [
        { state: 'closed', expression: 'this.closed' },
    ] } }, instance);
    assert.equal(resolved.rules[0].expression, 'plant.valve.closed');
    assert.equal(resolved.rules[0].state, 'closed');
});

test('faceplate state takes priority and resolves each instance context without mutating overrides', () => {
    const definition = { stateBinding: { variable: 'this.open', type: 'direct', stateWhenTrue: 'open' } };
    const override = { variable: 'manual.state' };
    const instance = { faceplateInstancePath: 'plant.valve', bindings: { tabId: override } };
    assert.deepEqual(Faceplates.effectiveStateBinding(definition, instance), {
        variable: 'plant.valve.open', type: 'direct', stateWhenTrue: 'open',
    });
    assert.equal(instance.bindings.tabId, override);
    assert.equal(definition.stateBinding.variable, 'this.open');
    assert.equal(Faceplates.effectiveStateBinding({}, instance), override);
    assert.equal(Faceplates.effectiveStateBinding({ stateBinding: { expression: '  ' } }, instance), override);
    assert.equal(Faceplates.effectiveStateBinding({}, {}), undefined);
});
