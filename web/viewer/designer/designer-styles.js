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

class DesignerStyles {
    static propertyStyleChoices(label, prop, value, options) {
        return `<div class="style-choice-row"><label>${label}</label>
            <div class="style-choices" role="group" aria-label="${label}">${options.map(option =>
                `<button type="button" class="style-choice" data-style-prop="${prop}" data-style-value="${option.value}"
                    aria-label="${option.label}" title="${option.label}" aria-pressed="${String(option.value) === String(value)}">
                    <img src="${option.src || `icons/style-presets.svg#${option.icon}`}" alt="">
                </button>`).join('')}</div></div>`;
    }

    static getFillStyleOptions() {
        return [
            { value: 'solid', label: 'Couleur unie', icon: 'fill-solid' },
            { value: 'linear', label: 'Dégradé linéaire', icon: 'fill-linear' },
            { value: 'radial', label: 'Dégradé radial', icon: 'fill-radial' }
        ];
    }

    static normalizeGradientAngle(angle) {
        return ((Number(angle) || 0) % 360 + 360) % 360;
    }

    static propertyGradientControls(shape, prefix, propertyRow) {
        const fillType = (shape.fillType || 'solid').replace('-gradient', '');
        let html = `<div class="gradient-preview-row"><div class="gradient-preview" data-style-preview role="img" aria-label="Aperçu du dégradé"></div>
            <button type="button" class="style-choice gradient-reverse" data-style-prop="reverseGradient" title="Inverser les couleurs" aria-label="Inverser les couleurs">
                <img src="icons/style-presets.svg#reverse" alt="">
            </button></div>`;
        if (fillType === 'linear') {
            const angle = this.normalizeGradientAngle(shape.gradientAngle);
            html += this.propertyStyleChoices('Orientation', 'gradientAngle', angle, [
                { value: 90, label: 'Horizontal', icon: 'direction-horizontal' },
                { value: 0, label: 'Vertical', icon: 'direction-vertical' },
                { value: 45, label: 'Diagonale montante', icon: 'direction-up' },
                { value: 135, label: 'Diagonale descendante', icon: 'direction-down' }
            ]);
            html += `<details class="style-advanced"><summary>Angle précis</summary>${propertyRow('Angle', `${prefix}gradientAngle`, shape.gradientAngle || 0, 'number', 0, 360, 1)}</details>`;
        }
        return html;
    }

    static propertyStrokeStyleControls(value, prefix, propertyRow, strokeWidth) {
        const selected = strokeWidth === 0 ? 'no-stroke' : value;
        return this.propertyStyleChoices('Style trait', 'strokeDasharray', selected, this.getStrokeStyleOptions('strokeDasharray')) +
            `<details class="style-advanced"><summary>Motif personnalisé</summary>${propertyRow('Tirets', `${prefix}strokeDasharray`, value, 'text')}</details>`;
    }

    static getGradientPreview(shape) {
        const first = shape.gradientColor1 || '#3498db';
        const second = shape.gradientColor2 || '#e74c3c';
        return ['radial', 'radial-gradient'].includes(shape.fillType)
            ? `radial-gradient(ellipse closest-side, ${first}, ${second})`
            : `linear-gradient(${Number(shape.gradientAngle) || 0}deg, ${first}, ${second})`;
    }

    static getStrokeStyleOptions(prop) {
        if (prop === 'strokeLinecap') return [
            { value: 'butt', label: 'Droites', icon: 'cap-butt' },
            { value: 'round', label: 'Arrondies', icon: 'cap-round' },
            { value: 'square', label: 'Carrées étendues', icon: 'cap-square' }
        ];
        if (prop === 'strokeLinejoin') return [
            { value: 'miter', label: 'Angulaires', icon: 'join-miter' },
            { value: 'round', label: 'Arrondies', icon: 'join-round' },
            { value: 'bevel', label: 'Biseautées', icon: 'join-bevel' }
        ];
        return [
            { value: 'no-stroke', label: 'Sans trait', src: 'icons/stroke-none.svg' },
            { value: 'none', label: 'Continu', icon: 'dash-solid' },
            { value: '5,5', label: 'Tirets', icon: 'dash-short' },
            { value: '2,2', label: 'Pointillés', icon: 'dash-dots' },
            { value: '10,5', label: 'Tirets longs', icon: 'dash-long' },
            { value: '10,5,2,5', label: 'Tiret-point', icon: 'dash-dot' }
        ];
    }

    static getPresetPatch(shape, prop, value) {
        const allowed = {
            fillType: ['solid', 'linear', 'radial'],
            gradientAngle: [0, 45, 90, 135],
            strokeDasharray: this.getStrokeStyleOptions('strokeDasharray').map(option => option.value),
            strokeLinecap: this.getStrokeStyleOptions('strokeLinecap').map(option => option.value),
            strokeLinejoin: this.getStrokeStyleOptions('strokeLinejoin').map(option => option.value)
        };
        if (prop === 'gradientAngle') value = Number(value);
        if (prop !== 'reverseGradient' && !allowed[prop]?.includes(value)) return null;
        const fillSupported = ['rectangle', 'ellipse', 'polygon'].includes(shape.type) && shape.componentType !== 'historianChart';
        const strokeSupported = ['rectangle', 'ellipse', 'polygon', 'line', 'arc'].includes(shape.type) && shape.componentType !== 'historianChart';
        if (['fillType', 'gradientAngle', 'reverseGradient'].includes(prop) && !fillSupported) return null;
        if (prop.startsWith('stroke') && !strokeSupported) return null;
        if (prop === 'strokeLinecap' && !['line', 'arc'].includes(shape.type)) return null;
        if (prop === 'strokeLinejoin' && !['rectangle', 'polygon'].includes(shape.type)) return null;
        if (prop === 'reverseGradient') {
            if (!['linear', 'linear-gradient', 'radial', 'radial-gradient'].includes(shape.fillType)) return null;
            const first = shape.gradientColor1 || '#3498db';
            const second = shape.gradientColor2 || '#e74c3c';
            return first === second ? null : { gradientColor1: second, gradientColor2: first };
        }
        if (prop === 'gradientAngle' && !['linear', 'linear-gradient'].includes(shape.fillType)) return null;
        if (prop === 'strokeDasharray') {
            if (value === 'no-stroke') return shape.strokeWidth === 0 ? null : { strokeWidth: 0 };
            const patch = {};
            if (shape.strokeDasharray !== value) patch.strokeDasharray = value;
            if (shape.strokeWidth === 0) patch.strokeWidth = 2;
            return Object.keys(patch).length ? patch : null;
        }
        if (shape[prop] === value) return null;
        const patch = { [prop]: value };
        if (prop === 'fillType' && value !== 'solid') {
            patch.gradientColor1 = shape.gradientColor1 || '#3498db';
            patch.gradientColor2 = shape.gradientColor2 || '#e74c3c';
            patch.gradientAngle = shape.gradientAngle ?? 0;
        }
        return patch;
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerStyles;
if (typeof window !== 'undefined') window.DesignerStyles = DesignerStyles;