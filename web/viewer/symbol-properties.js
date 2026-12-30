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

class SymbolProperties {
    static tokens(expression, groupOperators = false) {
        const tokens = String(expression).match(/"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?|\$(?:faceplate|instance|state)\b|[a-zA-Z_][a-zA-Z0-9_]*(?:\.[a-zA-Z_][a-zA-Z0-9_]*)*|[\s\S]/g) || [];
        if (!groupOperators) return tokens;
        const grouped = [];
        for (let i = 0; i < tokens.length; i++) {
            const pair = tokens[i] + tokens[i + 1];
            if (['==', '!=', '<=', '>=', '&&', '||', '**'].includes(pair)) {
                i++;
                if ((pair === '==' || pair === '!=') && tokens[i + 1] === '=') {
                    grouped.push(pair + tokens[++i]);
                } else {
                    grouped.push(pair);
                }
            } else {
                grouped.push(tokens[i]);
            }
        }
        return grouped;
    }

    static definitions(definitions = []) {
        if (!Array.isArray(definitions)) throw new Error('Les propriétés doivent être une liste');
        const names = new Set();
        for (const definition of definitions) {
            if (!definition || !/^[a-zA-Z_][a-zA-Z0-9_]*$/.test(definition.name)
                || names.has(definition.name)) throw new Error('Nom de propriété invalide ou dupliqué');
            if (!['number', 'boolean', 'string'].includes(definition.type)) throw new Error('Type de propriété invalide');
            if (definition.defaultExpression !== undefined && typeof definition.defaultExpression !== 'string') {
                throw new Error('La valeur par défaut doit être une expression');
            }
            names.add(definition.name);
        }
        return definitions;
    }

    static substitute(expression, scope) {
        return this.tokens(expression).map(token => {
            if (!token.startsWith('props.')) return token;
            if (!scope || !scope.has(token.slice(6))) throw new Error(`Propriété inconnue : ${token}`);
            const value = scope.get(token.slice(6)).expression;
            if (!value?.trim()) throw new Error(`Propriété non renseignée : ${token}`);
            return `(${value})`;
        }).join('');
    }

    static checks(expression, scope) {
        return this.tokens(expression).filter(token => token.startsWith('props.')).flatMap(token => {
            const input = scope.get(token.slice(6));
            return input ? [...input.checks, { name: token, expression: input.expression, type: input.type }] : [];
        });
    }

    static scope(definitions, expressions = {}, parentScope, report = () => {}) {
        return new Map(this.definitions(definitions).map(definition => {
            const expression = Object.prototype.hasOwnProperty.call(expressions, definition.name)
                ? expressions[definition.name] : definition.defaultExpression || '';
            if (typeof expression !== 'string') throw new Error(`Expression invalide : ${definition.name}`);
            try {
                return [definition.name, { expression: parentScope ? this.substitute(expression, parentScope) : expression,
                    type: definition.type, checks: parentScope ? this.checks(expression, parentScope) : [] }];
            } catch (error) {
                report(`${definition.name} : ${error.message}`);
                return [definition.name, { expression: '', type: definition.type, checks: [] }];
            }
        }));
    }

    static bindings(bindings, scope, report = () => {}) {
        if (!bindings || !scope) return bindings;
        const resolved = {};
        for (const [property, binding] of Object.entries(bindings)) {
            try {
                if (binding.type === 'stateRules') {
                    resolved[property] = { ...binding, rules: (binding.rules || []).map(rule => ({
                        ...rule, expression: (() => {
                            const expression = this.substitute(rule.expression || '', scope);
                            if (this.tokens(expression).includes('$state')) throw new Error(globalThis.InstantServiceI18n?.tr('designer.states.stateForbidden', {}, '$state est interdit dans les règles d’activation d’état.') || '$state cannot be used in state activation rules.');
                            return expression;
                        })(),
                    })) };
                    continue;
                }
                const source = binding.expression || binding.variable;
                if (!source) { resolved[property] = { ...binding }; continue; }
                const expression = this.substitute(source, scope);
                resolved[property] = { ...binding };
                if (expression !== source) {
                    delete resolved[property].variable;
                    resolved[property].expression = expression;
                    resolved[property].symbolPropertyChecks = this.checks(source, scope);
                }
            } catch (error) {
                report(`${property} : ${error.message}`);
            }
        }
        return resolved;
    }

    static evaluate(binding, evaluator, values) {
        for (const check of binding.symbolPropertyChecks || []) {
            const value = evaluator.evaluate(check.expression, values);
            if (typeof value !== check.type || (check.type === 'number' && !Number.isFinite(value))) return null;
        }
        return evaluator.evaluate(binding.expression, values);
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = SymbolProperties;
else window.SymbolProperties = SymbolProperties;
