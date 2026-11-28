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
 * Gestionnaire de pub/sub pour les bindings de variables
 * 
 * Utilise WebSocketClient pour la communication temps réel
 * Maintient un cache local des valeurs pour résilience
 */
class PubSubManager {
    constructor(wsClient) {
        this.wsClient = wsClient;
        this.subscriptions = new Map(); // path -> Set<callback>
        this.valueCache = new Map(); // path -> value
        this.pendingSubscriptions = new Set(); // paths en attente de confirmation
        
        // Écouter les événements du WebSocket
        this.wsClient.on('variable_change', (message) => this.onVariableChange(message));
        this.wsClient.on('snapshot', (message) => this.onSnapshot(message));
        this.wsClient.on('replay', (message) => this.onReplay(message));
        this.wsClient.on('subscribe_ack', (message) => this.onSubscribeAck(message));
    }
    
    // ========== Subscriptions ==========
    
    /**
     * S'abonne à un path de variable
     * @param {string} path - Path de la variable (ex: "lighting.main.brightness")
     * @param {Function} callback - Fonction appelée lors des changements
     * @returns {Function} Fonction pour se désabonner
     */
    subscribe(path, callback) {
        // Ajouter le callback à la liste
        if (!this.subscriptions.has(path)) {
            this.subscriptions.set(path, new Set());
        }
        this.subscriptions.get(path).add(callback);
        
        // Si c'est la première subscription pour ce path, s'abonner sur le serveur
        if (this.subscriptions.get(path).size === 1) {
            this.subscribeOnServer([path]);
        }
        
        // Retourner immédiatement la valeur cachée si disponible
        if (this.valueCache.has(path)) {
            try {
                callback(this.valueCache.get(path), path);
            } catch (error) {
                console.error(`Erreur callback pour ${path}:`, error);
            }
        }
        
        // Retourner une fonction de désabonnement
        return () => this.unsubscribe(path, callback);
    }
    
    /**
     * Se désabonne d'un path
     */
    unsubscribe(path, callback) {
        if (this.subscriptions.has(path)) {
            this.subscriptions.get(path).delete(callback);
            
            // Si plus de callbacks, se désabonner du serveur
            if (this.subscriptions.get(path).size === 0) {
                this.subscriptions.delete(path);
                this.unsubscribeOnServer([path]);
            }
        }
    }
    
    /**
     * S'abonne à plusieurs paths d'un coup
     */
    subscribeMultiple(paths, callback) {
        const unsubscribeFns = paths.map(path => this.subscribe(path, callback));
        
        // Retourner une fonction qui désabonne tous
        return () => {
            for (const fn of unsubscribeFns) {
                fn();
            }
        };
    }
    
    /**
     * Se désabonne de tout
     */
    unsubscribeAll() {
        const paths = Array.from(this.subscriptions.keys());
        if (paths.length > 0) {
            this.unsubscribeOnServer(paths);
        }
        this.subscriptions.clear();
    }
    
    // ========== Communication avec le serveur ==========
    
    subscribeOnServer(paths) {
        if (!this.wsClient.isConnected()) {
            // Mettre en attente si pas connecté
            paths.forEach(p => this.pendingSubscriptions.add(p));
            return;
        }
        
        console.log(`📡 Subscription serveur: ${paths.join(', ')}`);
        this.wsClient.subscribe(paths);
        
        paths.forEach(p => this.pendingSubscriptions.add(p));
    }
    
    unsubscribeOnServer(paths) {
        if (!this.wsClient.isConnected()) {
            return;
        }
        
        console.log(`📡 Unsubscribe serveur: ${paths.join(', ')}`);
        this.wsClient.unsubscribe(paths);
    }
    
    /**
     * Resynchronise toutes les subscriptions (après reconnexion)
     */
    resyncSubscriptions() {
        const paths = Array.from(this.subscriptions.keys());
        if (paths.length > 0) {
            console.log(`🔄 Resynchronisation de ${paths.length} subscriptions`);
            this.subscribeOnServer(paths);
        }
    }
    
    // ========== Gestion des événements serveur ==========
    
    onVariableChange(message) {
        // Traiter chaque changement
        for (const change of message.changes) {
            this.updateValue(change.path, change.value);
        }
    }
    
    onSnapshot(message) {
        console.log(`📸 Snapshot reçu: ${message.variables.length} variables`);
        
        // Mettre à jour le cache avec le snapshot
        for (const variable of message.variables) {
            this.updateValue(variable.path, variable.value);
        }
    }
    
    onReplay(message) {
        console.log(`🔄 Replay de ${message.events.length} événements`);
        
        // Rejouer tous les événements manqués
        for (const event of message.events) {
            for (const change of event.changes) {
                this.updateValue(change.path, change.value);
            }
        }
    }
    
    onSubscribeAck(message) {
        if (message.success) {
            console.log(`✅ Subscription confirmée: ${message.paths.join(', ')}`);
            
            // Retirer des pending
            message.paths.forEach(p => this.pendingSubscriptions.delete(p));
        } else {
            console.error(`❌ Erreur subscription: ${message.error}`);
        }
    }
    
    // ========== Gestion des valeurs ==========
    
    updateValue(path, newValue) {
        const oldValue = this.valueCache.get(path);
        
        // Mettre à jour le cache
        this.valueCache.set(path, newValue);
        
        // Notifier tous les callbacks abonnés
        if (this.subscriptions.has(path)) {
            for (const callback of this.subscriptions.get(path)) {
                try {
                    callback(newValue, path, oldValue);
                } catch (error) {
                    console.error(`Erreur callback pour ${path}:`, error);
                }
            }
        }
    }
    
    /**
     * Récupère la valeur actuelle du cache (peut être undefined si pas encore reçue)
     */
    getValue(path) {
        return this.valueCache.get(path);
    }
    
    /**
     * Vérifie si une valeur existe dans le cache
     */
    hasValue(path) {
        return this.valueCache.has(path);
    }
    
    /**
     * Récupère toutes les valeurs du cache
     */
    getAllValues() {
        return new Map(this.valueCache);
    }
    
    /**
     * Vide le cache (utile pour débuggage)
     */
    clearCache() {
        this.valueCache.clear();
    }
    
    // ========== Utilitaires ==========
    
    /**
     * Récupère les statistiques
     */
    getStats() {
        return {
            subscriptions: this.subscriptions.size,
            pending_subscriptions: this.pendingSubscriptions.size,
            cached_values: this.valueCache.size,
            total_callbacks: Array.from(this.subscriptions.values())
                .reduce((sum, set) => sum + set.size, 0)
        };
    }
    
    /**
     * Demande un snapshot complet au serveur
     */
    requestSnapshot() {
        console.log('📸 Demande de snapshot complet...');
        this.wsClient.requestSnapshot();
    }
    
    /**
     * Connecte les callbacks de reconnexion
     */
    setupReconnectionHandlers() {
        this.wsClient.onConnectCallback = () => {
            console.log('✅ WebSocket reconnecté, resynchronisation...');
            this.resyncSubscriptions();
        };
        
        this.wsClient.onDisconnectCallback = () => {
            console.warn('❌ WebSocket déconnecté');
        };
    }
}
