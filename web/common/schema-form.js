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
/*
 * Rendu générique d'un formulaire HTML à partir d'un sous-ensemble de JSON Schema
 * (type/title/description/properties/items/enum/default/required). Utilisé pour
 * générer dynamiquement le formulaire de configuration d'une connexion
 * d'acquisition terrain, sans aucun code spécifique à un protocole côté UI
 * (le schéma vient de GET /api/acquisition/protocols).
 *
 * Usage :
 *   const form = InstantServiceSchemaForm.build(container, schema, initialValue);
 *   const value = form.getValue();
 */
(function () {
    'use strict';

    function localizedText(element, text, key) {
        if (key) {
            element.setAttribute('data-i18n', key);
            element.setAttribute('data-i18n-fallback', text);
        }
        const i18n = window.InstantServiceI18n;
        element.textContent = i18n && key ? i18n.tr(key, {}, text) : text;
    }

    function defaultForSchema(schema) {
        if (schema.default !== undefined) return schema.default;
        switch (schema.type) {
            case 'object': {
                const obj = {};
                const props = schema.properties || {};
                Object.keys(props).forEach((key) => { obj[key] = defaultForSchema(props[key]); });
                return obj;
            }
            case 'array': return [];
            case 'boolean': return false;
            case 'integer':
            case 'number': return 0;
            default: return '';
        }
    }

    function labelWrap(labelText, description, inputEl, schema) {
        const wrapper = document.createElement('div');
        wrapper.className = 'schema-form-field';
        if (labelText) {
            const lbl = document.createElement('label');
            localizedText(lbl, labelText, schema.title_i18n);
            wrapper.appendChild(lbl);
        }
        wrapper.appendChild(inputEl);
        if (description) {
            const small = document.createElement('div');
            small.className = 'schema-form-description';
            localizedText(small, description, schema.description_i18n);
            wrapper.appendChild(small);
        }
        return wrapper;
    }

    function buildPrimitiveField(schema, value, label) {
        let input;
        if (Array.isArray(schema.enum)) {
            input = document.createElement('select');
            schema.enum.forEach((opt) => {
                const option = document.createElement('option');
                option.value = opt;
                option.textContent = opt;
                input.appendChild(option);
            });
            input.value = value !== undefined ? value : schema.enum[0];
        } else if (schema.type === 'boolean') {
            input = document.createElement('input');
            input.type = 'checkbox';
            input.checked = !!value;
        } else if (schema.type === 'integer' || schema.type === 'number') {
            input = document.createElement('input');
            input.type = 'number';
            input.value = value !== undefined && value !== null ? value : (schema.default !== undefined ? schema.default : '');
        } else {
            input = document.createElement('input');
            input.type = schema.format === 'password' ? 'password' : 'text';
            input.value = value !== undefined && value !== null ? value : (schema.default !== undefined ? schema.default : '');
        }
        const element = labelWrap(schema.title || label, schema.description, input, schema);
        return {
            element,
            getValue() {
                if (schema.type === 'boolean') return input.checked;
                if (schema.type === 'integer') return parseInt(input.value, 10) || 0;
                if (schema.type === 'number') return parseFloat(input.value) || 0;
                return input.value;
            },
        };
    }

    function buildObjectField(schema, value, label) {
        const container = document.createElement('fieldset');
        container.className = 'schema-form-object';
        if (label) {
            const legend = document.createElement('legend');
            localizedText(legend, schema.title || label, schema.title_i18n);
            container.appendChild(legend);
        }
        const properties = schema.properties || {};
        const children = {};
        // L'ordre métier est explicite : la sérialisation JSON du serveur peut trier les clés.
        const preferredOrder = Array.isArray(schema.propertyOrder) ? schema.propertyOrder : [];
        const keys = [...new Set([...preferredOrder.filter(key => Object.hasOwn(properties, key)), ...Object.keys(properties)])];
        keys.forEach((key) => {
            const field = buildField(properties[key], value ? value[key] : undefined, key);
            children[key] = field;
            container.appendChild(field.element);
        });
        return {
            element: container,
            getValue() {
                const result = {};
                Object.keys(children).forEach((key) => { result[key] = children[key].getValue(); });
                return result;
            },
        };
    }

    function buildTupleField(schema, value, label) {
        // Mode "tuple" de JSON Schema (`items` = tableau de schémas, une position =
        // un sens fixe, ex: range [début, fin]) : pas d'ajout/suppression, un champ
        // par position avec son propre titre.
        const container = document.createElement('div');
        container.className = 'schema-form-array schema-form-tuple';
        const titleEl = document.createElement('div');
        titleEl.className = 'schema-form-array-title';
        localizedText(titleEl, schema.title || label, schema.title_i18n);
        container.appendChild(titleEl);

        const row = document.createElement('div');
        row.className = 'schema-form-tuple-row';
        const fields = schema.items.map((itemSchema, i) => {
            const itemValue = Array.isArray(value) ? value[i] : undefined;
            const field = buildField(itemSchema, itemValue, itemSchema.title || `#${i + 1}`);
            row.appendChild(field.element);
            return field;
        });
        container.appendChild(row);

        return {
            element: container,
            getValue() {
                return fields.map((f) => f.getValue());
            },
        };
    }

    function buildArrayField(schema, value, label) {
        if (Array.isArray(schema.items)) {
            return buildTupleField(schema, value, label);
        }
        const container = document.createElement('div');
        container.className = 'schema-form-array';
        const titleEl = document.createElement('div');
        titleEl.className = 'schema-form-array-title';
        localizedText(titleEl, schema.title || label, schema.title_i18n);
        container.appendChild(titleEl);

        const rowsContainer = document.createElement('div');
        container.appendChild(rowsContainer);

        const itemSchema = schema.items || { type: 'string' };
        let rows = [];

        function addRow(itemValue) {
            const rowWrapper = document.createElement('div');
            rowWrapper.className = 'schema-form-array-row';
            const field = buildField(itemSchema, itemValue, '');
            rowWrapper.appendChild(field.element);
            const removeBtn = document.createElement('button');
            removeBtn.type = 'button';
            removeBtn.className = 'schema-form-array-remove';
            localizedText(removeBtn, 'Supprimer', 'schemaForm.remove');
            const entry = { field, rowWrapper };
            removeBtn.addEventListener('click', () => {
                rows = rows.filter((r) => r !== entry);
                rowWrapper.remove();
            });
            rowWrapper.appendChild(removeBtn);
            rowsContainer.appendChild(rowWrapper);
            rows.push(entry);
        }

        (Array.isArray(value) ? value : []).forEach((v) => addRow(v));

        const addBtn = document.createElement('button');
        addBtn.type = 'button';
        addBtn.className = 'schema-form-array-add';
        localizedText(addBtn, '+ Ajouter', 'schemaForm.add');
        addBtn.addEventListener('click', () => addRow(defaultForSchema(itemSchema)));
        container.appendChild(addBtn);

        return {
            element: container,
            getValue() {
                return rows.map((r) => r.field.getValue());
            },
        };
    }

    function buildField(schema, value, label) {
        if (!schema || typeof schema !== 'object') {
            return buildPrimitiveField({ type: 'string' }, value, label);
        }
        if (schema.type === 'object') {
            return buildObjectField(schema, value !== undefined ? value : defaultForSchema(schema), label);
        }
        if (schema.type === 'array') {
            return buildArrayField(schema, value !== undefined ? value : [], label);
        }
        return buildPrimitiveField(schema, value, label);
    }

    window.InstantServiceSchemaForm = {
        build(container, schema, initialValue) {
            container.innerHTML = '';
            const field = buildField(schema, initialValue !== undefined ? initialValue : defaultForSchema(schema), '');
            container.appendChild(field.element);
            return field;
        },
    };
})();
