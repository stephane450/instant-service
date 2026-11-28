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
 * Système de bindings pour lier les symboles aux données du contexte
 */
class BindingEngine {
    constructor(api) {
        this.api = api;
        this.bindings = new Map(); // symbolId -> binding config
        this.updateCallbacks = new Map(); // symbolId -> callback function
        this.pollingInterval = 1000; // 1 seconde par défaut
        this.pollingTimer = null;
    }

    /**
     * Enregistre un binding pour un symbole
     * @param {string} symbolId - ID unique du symbole dans la vue
     * @param {Object} binding - Configuration du binding
     * @param {Function} callback - Fonction appelée quand la valeur change
     */
    registerBinding(symbolId, binding, callback) {
        this.bindings.set(symbolId, binding);
        this.updateCallbacks.set(symbolId, callback);
    }

    /**
     * Supprime un binding
     */
    unregisterBinding(symbolId) {
        this.bindings.delete(symbolId);
        this.updateCallbacks.delete(symbolId);
    }

    /**
     * Démarre la mise à jour automatique des bindings
     */
    startPolling() {
        if (this.pollingTimer) return;
        
        this.pollingTimer = setInterval(() => {
            this.updateAllBindings();
        }, this.pollingInterval);
        
        // Première mise à jour immédiate
        this.updateAllBindings();
    }

    /**
     * Arrête la mise à jour automatique
     */
    stopPolling() {
        if (this.pollingTimer) {
            clearInterval(this.pollingTimer);
            this.pollingTimer = null;
        }
    }

    /**
     * Change l'intervalle de polling
     */
    setPollingInterval(interval) {
        this.pollingInterval = interval;
        if (this.pollingTimer) {
            this.stopPolling();
            this.startPolling();
        }
    }

    /**
     * Met à jour tous les bindings
     */
    async updateAllBindings() {
        try {
            const response = await fetch('/api/context/variable_values');
            if (!response.ok) {
                console.warn('Impossible de récupérer les valeurs des variables');
                return;
            }
            
            const variableValues = await response.json();
            
            // Créer un map pour un accès rapide : path -> value
            const valueMap = new Map();
            variableValues.forEach(v => {
                valueMap.set(v.path, v.value);
            });
            
            // Appliquer chaque binding
            for (const [symbolId, binding] of this.bindings.entries()) {
                const callback = this.updateCallbacks.get(symbolId);
                if (!callback) continue;

                const values = {};
                
                // Résoudre chaque binding
                for (const [key, path] of Object.entries(binding)) {
                    if (typeof path === 'string' && valueMap.has(path)) {
                        // C'est un path vers une valeur du contexte
                        values[key] = valueMap.get(path);
                    } else {
                        // Valeur statique ou path non trouvé
                        values[key] = path;
                    }
                }
                
                // Appeler le callback avec les nouvelles valeurs
                callback(values);
            }
        } catch (error) {
            console.error('Erreur lors de la mise à jour des bindings:', error);
        }
    }

    /**
     * Résout un chemin vers une valeur dans le snapshot
     * @param {Object} snapshot - Snapshot du contexte
     * @param {string} path - Chemin (ex: "MainScheduler.temperature")
     */
    resolveValue(snapshot, path) {
        const parts = path.split('.');
        
        if (parts.length < 2) return null;
        
        const instanceName = parts[0];
        const fieldPath = parts.slice(1);
        
        // Chercher l'instance globale
        const instance = snapshot.global_instances.find(inst => inst.name === instanceName);
        if (!instance) return null;
        
        // Naviguer dans les champs
        let value = instance.fields;
        for (const field of fieldPath) {
            if (value && typeof value === 'object' && field in value) {
                value = value[field];
            } else {
                return null;
            }
        }
        
        return value;
    }

    /**
     * Exécute une action (pour onClick, etc.)
     * @param {string} action - Action à exécuter (ex: "MainScheduler.toggle()")
     */
    async executeAction(action) {
        if (!action) return;
        
        // Parser l'action
        const match = action.match(/^([^.]+)\.([^(]+)\((.*)\)$/);
        if (!match) {
            console.error('Invalid action format:', action);
            return;
        }
        
        const [, targetName, methodName, argsStr] = match;
        
        // Parser les arguments (simple, pourrait être amélioré)
        let args = [];
        if (argsStr.trim()) {
            args = argsStr.split(',').map(arg => {
                arg = arg.trim();
                // Évaluer les nombres, booléens, strings
                if (arg === 'true') return true;
                if (arg === 'false') return false;
                if (!isNaN(arg)) return Number(arg);
                if (arg.startsWith('"') && arg.endsWith('"')) return arg.slice(1, -1);
                if (arg.startsWith("'") && arg.endsWith("'")) return arg.slice(1, -1);
                return arg;
            });
        }
        
        try {
            // Tenter d'appeler comme méthode de scheduler
            await this.api.callSchedulerMethod(targetName, methodName, args);
            
            // Forcer une mise à jour immédiate après l'action
            await this.updateAllBindings();
        } catch (error) {
            console.error('Error executing action:', error);
        }
    }

    /**
     * Obtient toutes les instances globales disponibles pour l'autocomplétion
     */
    async getAvailablePaths() {
        const snapshot = await this.api.getSnapshot();
        const paths = [];
        
        for (const instance of snapshot.global_instances) {
            const instancePaths = this.extractPaths(instance.fields, instance.name);
            paths.push(...instancePaths);
        }
        
        return paths;
    }

    /**
     * Extrait récursivement tous les chemins depuis un objet
     */
    extractPaths(obj, prefix = '') {
        const paths = [];
        
        for (const [key, value] of Object.entries(obj)) {
            const path = prefix ? `${prefix}.${key}` : key;
            
            if (value && typeof value === 'object' && !Array.isArray(value)) {
                // Sous-objet, explorer récursivement
                paths.push(...this.extractPaths(value, path));
            } else {
                // Valeur simple
                paths.push(path);
            }
        }
        
        return paths;
    }
}

// Export
if (typeof module !== 'undefined' && module.exports) {
    module.exports = BindingEngine;
}
