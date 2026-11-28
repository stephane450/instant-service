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

class ColorBindings {
    static isColorProperty(property) {
        return ['fill', 'stroke', 'textColor', 'gradientColor1', 'gradientColor2'].includes(property);
    }

    static validate(binding) {
        if (!binding || binding.type !== 'colorSteps') throw new Error('Binding de paliers invalide');
        const source = binding.expression || binding.variable;
        if (typeof source !== 'string' || !source.trim()) throw new Error('Une expression numérique est requise');
        if (!/^#[0-9a-f]{6}$/i.test(binding.baseColor)) throw new Error('Couleur de base invalide');
        if (!Array.isArray(binding.steps)) throw new Error('Liste de paliers invalide');
        let previous = -Infinity;
        for (const step of binding.steps) {
            if (!step || !Number.isFinite(step.threshold) || step.threshold <= previous) {
                throw new Error('Les seuils doivent être des nombres finis strictement croissants');
            }
            if (!/^#[0-9a-f]{6}$/i.test(step.color)) throw new Error('Couleur de palier invalide');
            previous = step.threshold;
        }
        return binding;
    }

    static create(expression, baseColor, steps) {
        return this.validate({ type: 'colorSteps', expression: expression.trim(), baseColor,
            steps: steps.map(step => ({ threshold: step.threshold, color: step.color })) });
    }

    static resolve(binding, value) {
        if (typeof value !== 'number' || !Number.isFinite(value)) return null;
        try { this.validate(binding); } catch { return null; }
        let color = binding.baseColor;
        for (const step of binding.steps) {
            if (value < step.threshold) break;
            color = step.color;
        }
        return color;
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = ColorBindings;
else window.ColorBindings = ColorBindings;