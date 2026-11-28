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

class ExpressionEvaluator {

    /**
     * Extrait toutes les variables d'une expression
     * @param {string} expression - Expression à analyser
     * @returns {Array<string>} - Liste des chemins de variables
     */
    extractVariables(expression) {
        const variables = new Set();
        for (const token of ExpressionTokensApi.tokens(expression)) {
            if (/^\$(faceplate|instance|state)$/.test(token)) variables.add(token);
            if (/^\$/.test(token)) variables.add(token);
            if (/^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)*$/.test(token) && !this.isKeyword(token)) variables.add(token);
        }
        
        return Array.from(variables);
    }

    /**
     * Vérifie si un mot est un mot-clé JavaScript à éviter
     */
    isKeyword(word) {
        const keywords = ['true', 'false', 'null', 'undefined', 'NaN', 'Infinity',
            'abs', 'ceil', 'floor', 'round', 'min', 'max', 'sqrt', 'pow', 'sin', 'cos', 'tan'];
        return keywords.includes(word);
    }

    /**
     * Évalue une expression avec les valeurs des variables fournies
     * @param {string} expression - Expression à évaluer
     * @param {Map<string, any>} valueMap - Map des chemins vers leurs valeurs
     * @returns {any} - Résultat de l'évaluation
     */
    evaluate(expression, valueMap) {
        try {
            // Extraire les variables
            const variables = this.extractVariables(expression);
            const replacements = new Map();
            
            // Créer un contexte avec les valeurs des variables
            const context = {};
            for (const varPath of variables) {
                if (valueMap.has(varPath)) {
                    // Remplacer les points par des underscores pour créer des identifiants valides
                    const safeName = `bindingValue${replacements.size}`;
                    context[safeName] = valueMap.get(varPath);
                    replacements.set(varPath, safeName);
                } else {
                    console.warn(`Variable non trouvée dans le contexte: ${varPath}`);
                    return null;
                }
            }
            expression = ExpressionTokensApi.tokens(expression).map(token => replacements.get(token) || token).join('');
            
            // Créer une fonction qui évalue l'expression de manière sécurisée
            // Utiliser Function() plutôt que eval() pour un peu plus de sécurité
            const args = Object.keys(context);
            const values = Object.values(context);
            
            // Ajouter des fonctions utilitaires
            const mathFuncs = {
                abs: Math.abs,
                ceil: Math.ceil,
                floor: Math.floor,
                round: Math.round,
                min: Math.min,
                max: Math.max,
                sqrt: Math.sqrt,
                pow: Math.pow,
                sin: Math.sin,
                cos: Math.cos,
                tan: Math.tan
            };
            
            const func = new Function(...args, ...Object.keys(mathFuncs), `return ${expression}`);
            const result = func(...values, ...Object.values(mathFuncs));
            
            return result;
        } catch (error) {
            console.error('Erreur lors de l\'évaluation de l\'expression:', expression, error);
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
