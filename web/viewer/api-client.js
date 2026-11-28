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
 * Client API pour communiquer avec le serveur InstantService
 */
class InstantServiceAPI {
    constructor(baseUrl = window.location.origin) {
        this.baseUrl = baseUrl;
        this.cache = {
            snapshot: null,
            metadata: null,
            lastUpdate: 0
        };
    }

    /**
     * Récupère un snapshot du contexte global
     */
    async getSnapshot() {
        try {
            const response = await fetch(`${this.baseUrl}/api/context/snapshot`);
            if (!response.ok) throw new Error('Failed to fetch snapshot');
            const data = await response.json();
            this.cache.snapshot = data;
            this.cache.lastUpdate = Date.now();
            return data;
        } catch (error) {
            console.error('Error fetching snapshot:', error);
            return this.cache.snapshot || { templates: [], global_instances: [], functions: [] };
        }
    }

    /**
     * Récupère les métadonnées du contexte (builtins, templates)
     */
    async getMetadata() {
        try {
            const response = await fetch(`${this.baseUrl}/api/context/metadata`);
            if (!response.ok) throw new Error('Failed to fetch metadata');
            const data = await response.json();
            this.cache.metadata = data;
            return data;
        } catch (error) {
            console.error('Error fetching metadata:', error);
            return this.cache.metadata || { builtins: [], templates: [] };
        }
    }

    /**
     * Récupère la valeur d'un champ depuis une instance globale
     * @param {string} path - Chemin du champ (ex: "MainScheduler.temperature")
     */
    async getValue(path) {
        const snapshot = await this.getSnapshot();
        const parts = path.split('.');
        
        if (parts.length < 2) return null;
        
        const instanceName = parts[0];
        const fieldPath = parts.slice(1);
        
        // Chercher l'instance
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
     * Appelle une fonction
     */
    async callFunction(functionName, args = []) {
        try {
            const response = await fetch(`${this.baseUrl}/api/call`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ function: functionName, args })
            });
            const data = await response.json();
            if (!data.success) {
                throw new Error(data.error || 'Function call failed');
            }
            return data.result;
        } catch (error) {
            console.error('Error calling function:', error);
            throw error;
        }
    }

    /**
     * Appelle une méthode sur un scheduler
     */
    async callSchedulerMethod(schedulerName, methodName, args = []) {
        try {
            const response = await fetch(`${this.baseUrl}/api/schedulers/${schedulerName}/${methodName}`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ args })
            });
            const data = await response.json();
            if (!data.success) {
                throw new Error(data.error || 'Method call failed');
            }
            return data.result;
        } catch (error) {
            console.error('Error calling scheduler method:', error);
            throw error;
        }
    }

    /**
     * Liste tous les schedulers disponibles
     */
    async listSchedulers() {
        try {
            const response = await fetch(`${this.baseUrl}/api/schedulers`);
            return await response.json();
        } catch (error) {
            console.error('Error listing schedulers:', error);
            return [];
        }
    }

    /**
     * Exécute du code InstantService
     */
    async executeCode(code, allowRedefinitions = false) {
        try {
            const response = await fetch(`${this.baseUrl}/api/execute`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ code, allow_redefinitions: allowRedefinitions })
            });
            return await response.json();
        } catch (error) {
            console.error('Error executing code:', error);
            throw error;
        }
    }
}

// Export pour utilisation dans d'autres modules
if (typeof module !== 'undefined' && module.exports) {
    module.exports = InstantServiceAPI;
}
