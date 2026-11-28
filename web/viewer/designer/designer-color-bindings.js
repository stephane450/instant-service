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

const DesignerColorBindingsModel = typeof module !== 'undefined' && module.exports
    ? require('../color-bindings.js') : window.ColorBindings;

class DesignerColorBindings {
    mount(panel, shape) {
        this.container = panel.querySelector('#color-binding-editor');
        if (!this.container) return;
        this.property = panel.querySelector('#binding-property');
        this.shape = shape;
        this.mode = 'expression';
        this.steps = [];
        const modes = document.createElement('fieldset');
        modes.className = 'color-binding-modes';
        const legend = document.createElement('legend');
        legend.textContent = 'Couleur';
        modes.appendChild(legend);
        this.radios = [];
        for (const [value, text] of [['expression', 'Expression'], ['steps', 'Paliers']]) {
            const label = document.createElement('label');
            const radio = document.createElement('input');
            radio.type = 'radio';
            radio.name = 'color-binding-mode';
            radio.value = value;
            radio.addEventListener('change', () => { this.mode = value; this.refresh(); });
            const caption = document.createElement('span');
            caption.textContent = text;
            label.append(radio, caption);
            modes.appendChild(label);
            this.radios.push(radio);
        }
        this.form = document.createElement('div');
        this.form.className = 'color-binding-steps';
        const baseRow = document.createElement('div');
        baseRow.className = 'color-binding-base';
        const baseLabel = document.createElement('label');
        baseLabel.textContent = 'Couleur de base';
        baseLabel.htmlFor = 'color-binding-base';
        this.base = document.createElement('input');
        this.base.type = 'color';
        this.base.id = 'color-binding-base';
        this.base.value = this.baseColor();
        baseRow.append(baseLabel, this.base);
        this.rows = document.createElement('div');
        this.rows.className = 'color-binding-step-list';
        const add = this.command('new', 'Ajouter un palier', () => {
            const previous = this.steps.at(-1)?.threshold;
            const threshold = previous !== undefined && previous !== '' && Number.isFinite(Number(previous)) ? Number(previous) + 1 : 0;
            this.steps.push({ threshold, color: '#e74c3c' });
            this.renderSteps();
        });
        add.classList.add('color-binding-add');
        const addText = document.createElement('span');
        addText.textContent = 'Ajouter un palier';
        add.appendChild(addText);
        this.form.append(baseRow, this.rows, add);
        this.status = document.createElement('p');
        this.status.className = 'color-binding-error';
        this.status.setAttribute('role', 'alert');
        this.container.append(modes, this.form, this.status);
        this.property.addEventListener('change', () => { this.base.value = this.baseColor(); this.refresh(); });
        this.refresh();
    }

    baseColor() {
        const color = this.shape[this.property.value];
        if (/^#[0-9a-f]{6}$/i.test(color)) return color;
        if (/^#[0-9a-f]{3}$/i.test(color)) return `#${[...color.slice(1)].map(digit => digit + digit).join('')}`;
        return '#3498db';
    }

    command(iconName, title, action) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'color-binding-command';
        button.title = title;
        button.setAttribute('aria-label', title);
        const icon = document.createElement('img');
        icon.src = `icons/${iconName}.svg`;
        icon.alt = '';
        button.appendChild(icon);
        button.addEventListener('click', action);
        return button;
    }

    get active() {
        return this.container && DesignerColorBindingsModel.isColorProperty(this.property.value) && this.mode === 'steps';
    }

    refresh() {
        this.container.hidden = !DesignerColorBindingsModel.isColorProperty(this.property.value);
        for (const radio of this.radios) radio.checked = radio.value === this.mode;
        this.form.hidden = !this.active;
        this.status.textContent = '';
    }

    renderSteps() {
        this.rows.replaceChildren();
        this.steps.forEach((step, index) => {
            const row = document.createElement('div');
            row.className = 'color-binding-step-row';
            const label = document.createElement('label');
            label.textContent = 'À partir de';
            label.htmlFor = `color-binding-threshold-${index}`;
            const threshold = document.createElement('input');
            threshold.type = 'number';
            threshold.step = 'any';
            threshold.id = label.htmlFor;
            threshold.value = step.threshold;
            threshold.setAttribute('aria-label', `Seuil du palier ${index + 1}`);
            threshold.addEventListener('input', () => { step.threshold = threshold.value; this.status.textContent = ''; });
            const color = document.createElement('input');
            color.type = 'color';
            color.value = step.color;
            color.setAttribute('aria-label', `Couleur du palier ${index + 1}`);
            color.addEventListener('input', () => { step.color = color.value; this.status.textContent = ''; });
            const remove = this.command('delete', `Supprimer le palier ${index + 1}`, () => {
                this.steps.splice(index, 1);
                this.renderSteps();
            });
            row.append(label, threshold, color, remove);
            this.rows.appendChild(row);
        });
    }

    read(expression) {
        if (!this.active) return null;
        return DesignerColorBindingsModel.create(expression, this.base.value,
            this.steps.map(step => ({ threshold: String(step.threshold).trim() === '' ? NaN : Number(step.threshold), color: step.color })));
    }

    load(binding) {
        if (!this.container) return;
        this.mode = binding.type === 'colorSteps' ? 'steps' : 'expression';
        this.base.value = binding.type === 'colorSteps' ? binding.baseColor : this.baseColor();
        this.steps = binding.type === 'colorSteps' ? structuredClone(binding.steps || []) : [];
        this.renderSteps();
        this.refresh();
    }

    reset() {
        this.load({ type: 'expression' });
    }

    error(message) {
        if (this.status) this.status.textContent = message;
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerColorBindings;
else window.DesignerColorBindings = DesignerColorBindings;