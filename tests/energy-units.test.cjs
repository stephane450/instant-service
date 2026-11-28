const test = require('node:test');
const assert = require('node:assert/strict');
const units = require('../web/energy/meter-units.js');

const catalogue = [
    { input_unit: 'W', output_unit: 'kWh', factor: 0.001, default_output: true },
    { input_unit: 'W', output_unit: 'Wh', factor: 1, default_output: false },
    { input_unit: 'L/min', output_unit: 'm³', factor: 0.06, default_output: false },
    { input_unit: 'L/min', output_unit: 'L', factor: 60, default_output: true },
];
test('editor uses the server catalogue for defaults and automatic factors', () => {
    assert.equal(units.defaultOutput(catalogue, 'W'), 'kWh');
    assert.equal(units.defaultOutput(catalogue, 'L/min'), 'L');
    assert.deepEqual(units.resolve(catalogue, 'L/min', 'm³', NaN), { automatic: true, factor: 0.06 });
    assert.deepEqual(units.resolve(catalogue, 'L/min', 'm³', 100), { automatic: false, factor: 100 });
    assert.deepEqual(units.resolve(catalogue, 'W', 'L', 1), { automatic: false, incompatible: true, factor: 1 });
    assert.deepEqual(units.resolve(catalogue, 'W', 'L', NaN), { automatic: false, incompatible: true, factor: null });
});
test('custom factors must be positive and finite, with no silent unit fallback', () => {
    for (const invalid of [NaN, Infinity, 0, -1]) {
        assert.deepEqual(units.resolve(catalogue, 'items/min', 'items', invalid), { automatic: false, factor: null });
    }
    for (const invalid of [Infinity, 0, -1]) {
        assert.deepEqual(units.resolve(catalogue, 'W', 'kWh', invalid), { automatic: false, factor: null });
    }
    assert.deepEqual(units.resolve(catalogue, 'items/min', 'items', 60), { automatic: false, factor: 60 });
    assert.equal(units.defaultOutput(catalogue, 'w'), undefined);
});
