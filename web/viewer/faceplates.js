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

const FaceplateSymbolProperties = typeof module !== 'undefined' && module.exports
    ? require('./symbol-properties.js') : window.SymbolProperties;

class Faceplates {
    constructor(fetcher = (...args) => fetch(...args)) {
        this.fetcher = fetcher;
    }

    async list() {
        const response = await this.fetcher('/api/faceplates');
        const result = await response.json();
        if (!response.ok || !Array.isArray(result)) {
            throw new Error(result.error || 'Catalogue de faceplates indisponible');
        }
        return result;
    }

    async get(id) {
        const response = await this.fetcher(`/api/faceplates/${encodeURIComponent(id)}`);
        const result = await response.json();
        if (!response.ok || !result?.id) throw new Error(result.error || 'Faceplate introuvable');
        return result;
    }

    async snapshot() {
        const response = await this.fetcher('/api/context/snapshot');
        const result = await response.json();
        if (!response.ok || !Array.isArray(result.global_instances)) {
            throw new Error(result.error || 'Instances IS indisponibles');
        }
        return result;
    }

    async metadata() {
        const response = await this.fetcher('/api/context/metadata');
        const result = await response.json();
        if (!response.ok || !Array.isArray(result.templates)) {
            throw new Error(result.error || 'Métadonnées des templates indisponibles');
        }
        return result.templates;
    }

    async saveSymbol(id, content) {
        const response = await this.fetcher(`/api/faceplates/${encodeURIComponent(id)}/symbol`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                content,
                toolset: content.toolset,
                library: content.library,
                overwrite: true
            })
        });
        const result = await response.json();
        if (!response.ok || !result.success) throw new Error(result.error || result.message || 'Enregistrement du graphique impossible');
        return result;
    }

    async save(definition, expected, view, expectedView) {
        const response = await this.fetcher(`/api/faceplates/${encodeURIComponent(definition.id)}`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(expected ? { definition, expected, view, expectedView } : definition)
        });
        const result = await response.json();
        if (!response.ok || !result.success) throw new Error(result.error || 'Enregistrement du faceplate impossible');
        return result;
    }

    async remove(id, { deleteSource = false } = {}) {
        const query = deleteSource ? '?delete_source=true' : '';
        const response = await this.fetcher('/api/faceplates/' + encodeURIComponent(id) + query, { method: 'DELETE' });
        const result = await response.json();
        if (!response.ok || !result.success) throw new Error(result.error || 'Suppression du faceplate impossible');
        return result;
    }

    static label(definition) {
        return `${definition.name} : ${definition.template}`;
    }

    static forView(view, definitions) {
        return definitions.find(definition => definition.symbolName === view.name
            && (!view.library || definition.symbolLibrary === view.library)) || null;
    }

    static decorateViews(views, definitions) {
        return views.map(view => {
            const definition = this.forView(view, definitions);
            return definition ? { ...view, faceplate: definition, faceplateLabel: this.label(definition) } : view;
        });
    }

    static fieldsForTemplate(templates, templateName) {
        const byName = new Map((templates || []).map(template => [template.name, template]));
        const nativeTypes = new Set(['bool', 'int', 'float', 'string']);
        const fields = [];
        const visit = (name, prefix, ancestry) => {
            if (ancestry.includes(name)) return;
            const template = byName.get(name);
            if (!template) return;
            for (const field of template.fields || []) {
                const path = prefix ? `${prefix}.${field.name}` : field.name;
                if (nativeTypes.has(field.field_type)) {
                    fields.push({ path, fieldType: field.field_type });
                } else if (byName.has(field.field_type) && !byName.get(field.field_type).is_builtin) {
                    visit(field.field_type, path, [...ancestry, name]);
                }
            }
        };
        visit(templateName, '', []);
        return fields;
    }

    static compatibleProperties(fieldType, properties) {
        const numeric = new Set(['x', 'y', 'width', 'height', 'opacity', 'fontSize', 'strokeWidth',
            'rx', 'ry', 'r', 'x1', 'y1', 'x2', 'y2', 'startAngle', 'endAngle', 'text']);
        const compatible = fieldType === 'bool' ? new Set(['checked'])
            : fieldType === 'string' ? new Set(['fill', 'stroke', 'text', 'label', 'tabId'])
                : ['int', 'float'].includes(fieldType) ? numeric : new Set();
        return (properties || []).filter(property => compatible.has(property));
    }

    static templateInstances(snapshot, templateName) {
        const instances = new Map();
        const add = (path, template) => {
            if (template === templateName && path) instances.set(path, { path, template });
        };
        for (const instance of snapshot?.global_instances || []) {
            add(instance.name.split('.').pop(), instance.template);
        }
        for (const section of snapshot?.global_sections || []) {
            for (const instance of section.instances || []) {
                add(instance.name, instance.template);
            }
        }
        return [...instances.values()].sort((left, right) => left.path.localeCompare(right.path));
    }

    static resolveExpression(expression, instancePath) {
        if (typeof expression !== 'string' || !instancePath) return expression;
        return FaceplateSymbolProperties.tokens(expression).map(token =>
            token.startsWith('this.') ? `${instancePath}.${token.slice(5)}` : token).join('');
    }

    static effectiveStateBinding(definition, instance) {
        const binding = definition?.stateBinding;
        if (!binding || !(binding.rules?.length || (binding.expression || binding.variable)?.trim())) return instance.bindings?.tabId;
        return { ...binding,
            ...(binding.rules ? { rules: binding.rules.map(rule => ({ ...rule, expression: this.resolveExpression(rule.expression, instance.faceplateInstancePath) })) } : {}),
            ...(binding.expression ? { expression: this.resolveExpression(binding.expression, instance.faceplateInstancePath) } : {}),
            ...(binding.variable ? { variable: this.resolveExpression(binding.variable, instance.faceplateInstancePath) } : {}) };
    }

    static applyMappings(shapes, mappings, instancePath) {
        const targets = new Map();
        for (const mapping of mappings || []) {
            if (!mapping?.shapeId || !mapping.property || !mapping.templateField) continue;
            const entries = targets.get(mapping.shapeId) || [];
            entries.push(mapping);
            targets.set(mapping.shapeId, entries);
        }

        const apply = shape => {
            const copy = { ...shape };
            if (shape.type === 'group') copy.shapes = (shape.shapes || []).map(apply);
            if (shape.bindings) {
                copy.bindings = Object.fromEntries(Object.entries(shape.bindings).map(([property, binding]) => {
                    const resolved = { ...binding };
                    for (const field of ['variable', 'expression']) {
                        if (typeof binding[field] === 'string') resolved[field] = this.resolveExpression(binding[field], instancePath);
                    }
                    return [property, resolved];
                }));
            }
            if (shape.propertyExpressions) {
                copy.propertyExpressions = Object.fromEntries(Object.entries(shape.propertyExpressions)
                    .map(([name, expression]) => [name, this.resolveExpression(expression, instancePath)]));
            }
            if (shape.events) {
                copy.events = shape.events.map(event => ({ ...event, ...(event.action ? { action: {
                    ...event.action,
                    ...(['set_variable', 'toggle_variable'].includes(event.action.type)
                        ? { variable: this.resolveExpression(event.action.variable, instancePath) } : {})
                } } : {}) }));
            }
            const shapeMappings = targets.get(shape.id) || [];
            if (shapeMappings.length && instancePath) {
                copy.bindings = { ...copy.bindings };
                for (const mapping of shapeMappings) {
                    copy.bindings[mapping.property] = {
                        type: 'direct', variable: `${instancePath}.${mapping.templateField}`
                    };
                }
            }
            return copy;
        };
        return (shapes || []).map(apply);
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = Faceplates;
if (typeof window !== 'undefined') window.Faceplates = Faceplates;
