/* Unit conversion helpers. Factors come from the server catalogue. */
(function (global) {
    'use strict';
    function resolve(catalogue, input, output, custom) {
        const conversion = catalogue.find(row => row.input_unit === input && row.output_unit === output);
        if (conversion) {
            if (custom == null || Number.isNaN(custom)) return { factor: conversion.factor, automatic: true };
            return { factor: Number.isFinite(custom) && custom > 0 ? custom : null, automatic: false };
        }
        const knownInput = catalogue.some(row => row.input_unit === input);
        const knownOutput = catalogue.some(row => row.output_unit === output);
        if (knownInput && knownOutput) return { incompatible: true, automatic: false,
            factor: Number.isFinite(custom) && custom > 0 ? custom : null };
        return { automatic: false, factor: Number.isFinite(custom) && custom > 0 ? custom : null };
    }
    function defaultOutput(catalogue, input) {
        return catalogue.find(row => row.input_unit === input && row.default_output)?.output_unit;
    }
    const api = { resolve, defaultOutput };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.InstantServiceMeterUnits = api;
})(typeof window === 'undefined' ? null : window);
