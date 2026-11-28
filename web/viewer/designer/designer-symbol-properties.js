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

const DesignerSymbolPropertiesModel = typeof module !== 'undefined' && module.exports
    ? require('../symbol-properties.js') : window.SymbolProperties;
const DesignerSymbolVariablePicker = typeof module !== 'undefined' && module.exports
    ? require('./designer-variable-picker.js') : window.DesignerVariablePicker;

class DesignerSymbolProperties {
    constructor(designer) {
        this.designer = designer;
    }

    static tr(key, fallback, params = {}) {
        return globalThis.InstantServiceI18n?.tr('designer.states.' + key, params, fallback) || fallback.replace(/\{(\w+)\}/g, (_, name) => params[name] ?? '{' + name + '}');
    }

    group(panel, title) {
        const group = document.createElement('div');
        group.className = 'property-group symbol-property-controls';
        const heading = document.createElement('h4');
        heading.textContent = title;
        group.appendChild(heading);
        panel.appendChild(group);
        return group;
    }

    row(group, labelText, input, id) {
        const row = document.createElement('div');
        row.className = 'property-row';
        const label = document.createElement('label');
        label.textContent = labelText;
        label.htmlFor = id;
        input.id = id;
        row.append(label, input);
        group.appendChild(row);
        return row;
    }

    input(value = '') {
        const input = document.createElement('input');
        input.type = 'text';
        input.value = value;
        return input;
    }

    command(iconName, title, callback) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'symbol-property-command';
        button.title = title;
        button.setAttribute('aria-label', title);
        const icon = document.createElement('img');
        icon.src = `icons/${iconName}.svg`;
        icon.alt = '';
        button.appendChild(icon);
        button.addEventListener('click', callback);
        return button;
    }

    commit() {
        this.designer.saveState();
        this.designer.render();
        this.designer.updatePropertiesPanel();
    }

    updateDefinition(index, field, value, input) {
        const definitions = structuredClone(this.designer.propertyDefinitions || []);
        definitions[index][field] = value;
        try {
            DesignerSymbolPropertiesModel.definitions(definitions);
            this.designer.propertyDefinitions = definitions;
            this.commit();
        } catch (error) {
            input.setCustomValidity(error.message);
            input.reportValidity();
        }
    }

    browseButton(input, definition, apply, isCurrent, includeProperties = true) {
        const help = document.createElement('button');
        help.type = 'button';
        help.className = 'expression-help-command';
        help.textContent = '?';
        help.title = DesignerSymbolProperties.tr('expressionHelp', 'Aide sur les expressions');
        help.setAttribute('aria-label', help.title);
        help.setAttribute('data-help-guide', 'designer.expressions');
        if (input.id?.startsWith('symbol-state-expression-')) help.setAttribute('data-help-anchor', 'pilotage-des-états-par-règles');
        help.setAttribute('aria-controls', 'contextHelpPanel');
        help.setAttribute('aria-expanded', 'false');
        input.parentElement?.appendChild(help);
        const model = this.designer.getTabsController().model;
        return DesignerSymbolVariablePicker.browseButton(input, () => this.variables(includeProperties), {
            title: `Parcourir les variables pour ${definition.name}`, apply,
            isCurrent: () => this.designer.getTabsController().model === model && isCurrent()
        });
    }

    renderDefinitions(panel) {
        const definitions = this.designer.propertyDefinitions || [];
        const group = this.group(panel, 'Propriétés du symbole');
        definitions.forEach((definition, index) => {
            const section = document.createElement('div');
            section.className = 'symbol-property-definition';
            group.appendChild(section);
            const name = this.input(definition.name);
            const row = this.row(section, 'Nom', name, `symbol-property-name-${index}`);
            name.addEventListener('input', () => name.setCustomValidity(''));
            name.addEventListener('change', () => this.updateDefinition(index, 'name', name.value.trim(), name));
            row.appendChild(this.command('delete', `Supprimer ${definition.name}`, () => {
                this.designer.propertyDefinitions = definitions.filter((_, position) => position !== index);
                this.commit();
            }));
            const type = document.createElement('select');
            for (const [value, label] of [['number', 'Nombre'], ['boolean', 'Booléen'], ['string', 'Texte']]) {
                const option = document.createElement('option');
                option.value = value;
                option.textContent = label;
                type.appendChild(option);
            }
            type.value = definition.type;
            this.row(section, 'Type', type, `symbol-property-type-${index}`);
            type.addEventListener('change', () => this.updateDefinition(index, 'type', type.value, type));
            const expression = this.input(definition.defaultExpression || '');
            const expressionRow = this.row(section, 'Par défaut', expression, `symbol-property-default-${index}`);
            expressionRow.appendChild(this.browseButton(expression, definition,
                value => this.updateDefinition(index, 'defaultExpression', value, expression),
                () => !this.designer.selectedShape && this.designer.propertyDefinitions[index]?.name === definition.name, false));
            expression.addEventListener('change', () => this.updateDefinition(index, 'defaultExpression', expression.value, expression));
        });
        group.appendChild(this.command('new', 'Ajouter une propriété', () => {
            let index = 1;
            while (definitions.some(definition => definition.name === `propriete${index}`)) index++;
            this.designer.propertyDefinitions = [...definitions, { name: `propriete${index}`, type: 'number', defaultExpression: '0' }];
            this.commit();
        }));
    }

    renderStateBinding(container, instance, onChange = null, sourceView = null) {
        container.classList.add('state-rules-editor');
        const view = sourceView || this.designer.symbolEngine.views.get(instance.viewName);
        const tabs = view?.tabs || [];
        const binding = instance.bindings?.tabId;
        const rules = (binding?.rules || []).map(rule => ({ ...rule }));
        const commit = () => {
            const next = rules.length ? { type: 'stateRules', rules } : undefined;
            instance.bindings = { ...instance.bindings };
            if (next) instance.bindings.tabId = next;
            else delete instance.bindings.tabId;
            if (onChange) onChange(next);
            else this.commit();
        };
        const help = document.createElement('p');
        help.className = 'state-rules-help';
        help.textContent = DesignerSymbolProperties.tr('help', 'La première expression vraie active son état. Si aucune ne correspond, état par défaut. Sans règle, le pilotage reste disponible à l’incorporation, sinon l’état manuel est utilisé.');
        container.appendChild(help);
        rules.forEach((rule, index) => {
            const select = document.createElement('select');
            for (const tab of tabs) {
                const option = document.createElement('option');
                option.value = tab.id;
                option.textContent = tab.name;
                select.appendChild(option);
            }
            select.value = rule.state;
            this.row(container, DesignerSymbolProperties.tr('rule', 'État {index}', { index: index + 1 }), select, `symbol-state-rule-${index}`);
            select.addEventListener('change', () => { rule.state = select.value; commit(); });
            const input = this.input(rule.expression || '');
            input.placeholder = 'this.champ == true';
            const row = this.row(container, DesignerSymbolProperties.tr('expression', 'Expression'), input, `symbol-state-expression-${index}`);
            row.classList.add('state-rule-expression');
            const apply = value => {
                if (DesignerSymbolPropertiesModel.tokens(value).includes('$state')) {
                    input.setCustomValidity(DesignerSymbolProperties.tr('stateForbidden', '$state est interdit dans les règles d’activation d’état.'));
                    input.reportValidity();
                    return;
                }
                input.setCustomValidity?.('');
                rule.expression = value; commit();
            };
            input.addEventListener('change', () => apply(input.value));
            row.appendChild(this.browseButton(input, { name: 'Expression' }, apply,
                () => onChange || this.designer.selectedShape === instance));
            for (const [icon, label, offset] of [['arrow-up', DesignerSymbolProperties.tr('up', 'Monter'), -1], ['arrow-down', DesignerSymbolProperties.tr('down', 'Descendre'), 1]]) {
                const button = document.createElement('button');
                button.type = 'button'; button.textContent = offset < 0 ? '↑' : '↓';
                button.className = 'state-rule-command';
                button.title = label;
                button.setAttribute('aria-label', label);
                button.disabled = index + offset < 0 || index + offset >= rules.length;
                button.addEventListener('click', () => {
                    [rules[index], rules[index + offset]] = [rules[index + offset], rules[index]];
                    commit();
                    if (onChange) { container.replaceChildren(); this.renderStateBinding(container, instance, onChange, sourceView); }
                });
                row.appendChild(button);
            }
            const remove = document.createElement('button');
            remove.type = 'button'; remove.textContent = '×';
            remove.className = 'state-rule-command state-rule-remove';
            remove.title = DesignerSymbolProperties.tr('remove', 'Supprimer');
            remove.setAttribute('aria-label', remove.title);
            remove.addEventListener('click', () => {
                rules.splice(index, 1); commit();
                if (onChange) { container.replaceChildren(); this.renderStateBinding(container, instance, onChange, sourceView); }
            });
            row.appendChild(remove);
        });
        const add = document.createElement('button');
        add.className = 'state-rule-add';
        add.type = 'button'; add.textContent = DesignerSymbolProperties.tr('add', 'Ajouter une règle d’état');
        add.disabled = !tabs.length;
        add.addEventListener('click', () => {
            rules.push({ state: tabs[0].id, expression: '' }); commit();
            if (onChange) { container.replaceChildren(); this.renderStateBinding(container, instance, onChange, sourceView); }
        });
        container.appendChild(add);
    }
    renderInstance(panel, instance) {
        const view = this.designer.symbolEngine.views.get(instance.viewName);
        const definitions = view?.propertyDefinitions || [];
        if (!definitions.length) return;
        const group = this.group(panel, 'Propriétés du symbole');
        definitions.forEach((definition, index) => {
            const expressions = instance.propertyExpressions || {};
            const hasOverride = Object.prototype.hasOwnProperty.call(expressions, definition.name);
            const input = this.input(hasOverride ? expressions[definition.name] : '');
            input.autocomplete = 'off';
            input.placeholder = definition.defaultExpression || 'Expression requise';
            input.title = definition.type;
            const row = this.row(group, definition.name, input, `symbol-property-expression-${index}`);
            const applyExpression = value => {
                instance.propertyExpressions = { ...instance.propertyExpressions, [definition.name]: value };
                this.commit();
            };
            input.addEventListener('change', () => {
                applyExpression(input.value);
            });
            row.appendChild(this.browseButton(input, definition, applyExpression,
                () => this.designer.selectedShape === instance));
            const reset = this.command('undo', `Rétablir ${definition.name}`, () => {
                delete instance.propertyExpressions[definition.name];
                if (!Object.keys(instance.propertyExpressions).length) delete instance.propertyExpressions;
                this.commit();
            });
            reset.disabled = !hasOverride;
            row.appendChild(reset);
        });
        const warnings = [...this.designer.symbolEngine.propertyWarnings].filter(message => message.startsWith(`${instance.id}`));
        if (warnings.length) {
            const status = document.createElement('p');
            status.className = 'symbol-missing-status';
            status.setAttribute('role', 'status');
            status.textContent = warnings.join(' ; ');
            group.appendChild(status);
        }
    }

    variables(includeProperties = true) {
        const faceplate = this.designer.activeFaceplate ? this.designer.getFaceplateEditor() : null;
        return [
            ...(includeProperties ? ['faceplate', 'instance', 'state'] : []).map(name => ({ path: `$${name}`, field_type: 'string',
                description: DesignerSymbolProperties.tr(`special${name}`, name) })),
            ...(faceplate?.fields || []).map(field => ({ path: `this.${field.path}`, field_type: field.fieldType })),
            ...(this.designer.bindableVariables || []),
            ...(includeProperties ? this.designer.propertyDefinitions || [] : [])
                .map(definition => ({ path: `props.${definition.name}`, field_type: definition.type }))];
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerSymbolProperties;
else window.DesignerSymbolProperties = DesignerSymbolProperties;
