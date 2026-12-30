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

/**
 * Évaluateur d'expressions pour les bindings
 * Supporte les opérateurs arithmétiques, booléens et de comparaison
 */
const ExpressionTokensApi = typeof module !== 'undefined' && module.exports ? require('./symbol-properties.js') : window.SymbolProperties;

const bindingConstants = new Map(Object.entries({ true: true, false: false, null: null, undefined, NaN, Infinity }));
const bindingFunctions = new Map(
    ['abs', 'ceil', 'floor', 'round', 'min', 'max', 'sqrt', 'pow', 'sin', 'cos', 'tan']
        .map(name => [name, Math[name]])
);
const bindingPath = /^(?:\$(?:faceplate|instance|state)|[a-zA-Z_]\w*(?:\.[a-zA-Z_]\w*)*)$/;

// Priorité croissante. Les valeurs sont des données, jamais du code JavaScript.
const bindingOperators = new Map([
    ['||', [1, (a, b) => a || b]], ['&&', [2, (a, b) => a && b]],
    ['==', [3, (a, b) => a == b]], ['!=', [3, (a, b) => a != b]],
    ['===', [3, (a, b) => a === b]], ['!==', [3, (a, b) => a !== b]],
    ['<', [4, (a, b) => a < b]], ['<=', [4, (a, b) => a <= b]],
    ['>', [4, (a, b) => a > b]], ['>=', [4, (a, b) => a >= b]],
    ['+', [5, (a, b) => a + b]], ['-', [5, (a, b) => a - b]],
    ['*', [6, (a, b) => a * b]], ['/', [6, (a, b) => a / b]], ['%', [6, (a, b) => a % b]],
    ['**', [7, (a, b) => a ** b]]
]);

const maxBindingLength = 16384;
const maxBindingTokens = 2048;

function bindingTokens(expression) {
    if (typeof expression !== 'string' || expression.length > maxBindingLength) return [];
    const tokens = ExpressionTokensApi.tokens(expression, true).filter(token => token.trim());
    return tokens.length <= maxBindingTokens ? tokens : [];
}

class BindingParser {
    constructor(expression, values) {
        this.tokens = bindingTokens(expression);
        this.index = 0;
        this.values = values;
    }

    take(token) {
        if (this.tokens[this.index] !== token) return false;
        this.index++;
        return true;
    }

    expect(token) {
        if (!this.take(token)) throw new SyntaxError(token);
    }

    primary(depth, active) {
        if (this.take('(')) {
            const value = this.parse(0, depth, active);
            this.expect(')');
            return value;
        }
        const token = this.tokens[this.index++];
        if (!token) throw new SyntaxError();
        if (['!', '-', '+'].includes(token)) {
            const operand = this.parse(8, depth, active);
            if (!active) return;
            if (token === '!') return !operand;
            return token === '-' ? -operand : +operand;
        }
        if (bindingConstants.has(token)) return bindingConstants.get(token);
        if (bindingFunctions.has(token)) {
            this.expect('(');
            const args = [];
            if (!this.take(')')) {
                do {
                    args.push(this.parse(0, depth, active));
                } while (this.take(','));
                this.expect(')');
            }
            if (active) return bindingFunctions.get(token)(...args);
            return;
        }
        if (/^[\d.]/.test(token) && !Number.isNaN(Number(token))) return Number(token);
        if (token.startsWith('"')) return JSON.parse(token);
        if (token.startsWith("'") && token.length >= 2) {
            const body = token.slice(1, -1).replace(/\\.|"/g, part =>
                part === "\\'" ? "'" : part === '"' ? '\\"' : part);
            return JSON.parse('"' + body + '"');
        }
        if (!bindingPath.test(token)) throw new SyntaxError();
        if (!active) return;
        if (!this.values.has(token)) throw new SyntaxError();
        const value = this.values.get(token);
        if (value != null && !['number', 'string', 'boolean'].includes(typeof value)) throw new TypeError();
        return value;
    }

    // Vérifier aussi la syntaxe des branches ignorées, sans lire leurs variables ni appeler de fonction.
    parse(minPriority = 0, depth = 0, active = true) {
        if (depth > 100) throw new SyntaxError();
        let value = this.primary(depth + 1, active);
        while (bindingOperators.has(this.tokens[this.index])) {
            const operator = this.tokens[this.index];
            const [priority, apply] = bindingOperators.get(operator);
            if (priority < minPriority) break;
            this.index++;
            const skip = (operator === '&&' && !value) || (operator === '||' && Boolean(value));
            const right = this.parse(operator === '**' ? priority : priority + 1, depth + 1, active && !skip);
            if (active && !skip) value = apply(value, right);
        }
        if (minPriority === 0 && this.take('?')) {
            const yes = this.parse(0, depth + 1, active && Boolean(value));
            this.expect(':');
            const no = this.parse(0, depth + 1, active && !value);
            return value ? yes : no;
        }
        return value;
    }
}

class ExpressionEvaluator {
    extractVariables(expression) {
        return [...new Set(bindingTokens(expression).filter(token =>
            bindingPath.test(token) && !this.isKeyword(token)))];
    }

    isKeyword(word) {
        return bindingConstants.has(word) || bindingFunctions.has(word);
    }

    evaluate(expression, valueMap) {
        try {
            const parser = new BindingParser(expression, valueMap);
            const result = parser.parse();
            return parser.index === parser.tokens.length ? result : null;
        } catch {
            return null;
        }
    }

    /**
     * Vérifie si une chaîne est une expression (contient des opérateurs)
     * ou juste un chemin de variable simple
     * @param {string} str - Chaîne à vérifier
     * @returns {boolean} - true si c'est une expression
     */
    isExpression(str) {
        if (!str) return false;
        
        // Si contient des opérateurs, c'est une expression
        const operators = /[+\-*\/%<>=!&|()]/;
        return operators.test(str);
    }
}

// Exporter pour utilisation globale
if (typeof module !== 'undefined' && module.exports) module.exports = ExpressionEvaluator;
if (typeof window !== 'undefined') {
    window.ExpressionEvaluator = ExpressionEvaluator;
}
