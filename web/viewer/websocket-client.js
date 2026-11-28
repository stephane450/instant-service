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
 * Client WebSocket avec reconnexion automatique et backoff exponentiel
 * 
 * Gère :
 * - Connexion/reconnexion automatique
 * - Backoff exponentiel avec jitter
 * - Heartbeat (ping/pong)
 * - Replay d'événements manqués
 * - Polling de secours en cas de coupure prolongée
 */
class WebSocketClient {
    constructor(url) {
        this.url = url;
        this.ws = null;
        this.connected = false;
        this.clientId = this.generateClientId();
        
        // Reconnexion
        this.reconnectAttempts = 0;
        this.maxReconnectAttempts = Infinity; // Toujours réessayer
        this.reconnectDelay = 1000; // Base: 1 seconde
        this.maxReconnectDelay = 30000; // Max: 30 secondes
        this.reconnectTimer = null;
        
        // Heartbeat
        this.heartbeatInterval = 5000; // 5 secondes
        this.heartbeatTimeout = 10000; // 10 secondes (2x interval)
        this.heartbeatTimer = null;
        this.heartbeatTimeoutTimer = null;
        this.lastPongTime = null;
        
        // Événements
        this.lastEventId = 0;
        this.eventHandlers = new Map(); // type -> callback
        
        // Polling de secours
        this.pollingFallbackActive = false;
        this.pollingFallbackInterval = 3000; // 3 secondes (plus agressif)
        this.pollingFallbackTimer = null;
        
        // Callbacks
        this.onConnectCallback = null;
        this.onDisconnectCallback = null;
        this.onErrorCallback = null;
    }
    
    generateClientId() {
        return `client-${Date.now()}-${Math.random().toString(36).substr(2, 9)}`;
    }
    
    // ========== Connexion/Déconnexion ==========
    
    connect() {
        if (this.ws && (this.ws.readyState === WebSocket.CONNECTING || this.ws.readyState === WebSocket.OPEN)) {
            console.log('WebSocket déjà connecté ou en cours de connexion');
            return;
        }
        
        console.log(`🔌 Connexion WebSocket à ${this.url}...`);
        
        try {
            this.ws = new WebSocket(this.url);
            
            this.ws.onopen = () => this.onOpen();
            this.ws.onmessage = (event) => this.onMessage(event);
            this.ws.onclose = (event) => this.onClose(event);
            this.ws.onerror = (error) => this.onError(error);
        } catch (error) {
            console.error('Erreur création WebSocket:', error);
            this.scheduleReconnect();
        }
    }
    
    disconnect() {
        console.log('🔌 Déconnexion WebSocket demandée');
        
        this.stopHeartbeat();
        this.stopPollingFallback();
        
        if (this.reconnectTimer) {
            clearTimeout(this.reconnectTimer);
            this.reconnectTimer = null;
        }
        
        if (this.ws) {
            this.ws.close();
            this.ws = null;
        }
        
        this.connected = false;
    }
    
    // ========== Gestion des événements WebSocket ==========
    
    onOpen() {
        console.log('✅ WebSocket connecté');
        this.connected = true;
        this.reconnectAttempts = 0;
        
        // Démarrer le heartbeat
        this.startHeartbeat();
        
        // Désactiver le polling de secours
        this.stopPollingFallback();
        
        // Demander replay des événements manqués
        if (this.lastEventId > 0) {
            this.send({
                type: 'replay_request',
                client_id: this.clientId,
                last_event_id: this.lastEventId
            });
        }
        
        if (this.onConnectCallback) {
            this.onConnectCallback();
        }
    }
    
    onMessage(event) {
        try {
            const message = JSON.parse(event.data);
            this.handleServerMessage(message);
        } catch (error) {
            console.error('Erreur parsing message WebSocket:', error);
        }
    }
    
    onClose(event) {
        console.log(`🔌 WebSocket déconnecté (code: ${event.code}, reason: ${event.reason})`);
        this.connected = false;
        
        this.stopHeartbeat();
        
        if (this.onDisconnectCallback) {
            this.onDisconnectCallback(event);
        }
        
        // Activer le polling de secours
        this.startPollingFallback();
        
        // Reconnecter (sauf si déconnexion volontaire)
        if (event.code !== 1000) { // 1000 = fermeture normale
            this.scheduleReconnect();
        }
    }
    
    onError(error) {
        console.error('❌ Erreur WebSocket:', error);
        
        if (this.onErrorCallback) {
            this.onErrorCallback(error);
        }
    }
    
    // ========== Reconnexion avec backoff ==========
    
    calculateBackoff() {
        // Backoff exponentiel: 1s, 2s, 4s, 8s, 16s, 30s (max)
        const exponential = Math.min(
            this.reconnectDelay * Math.pow(2, this.reconnectAttempts),
            this.maxReconnectDelay
        );
        
        // Ajoute un jitter aléatoire (±20%) pour éviter les reconnexions simultanées
        const jitter = exponential * 0.2 * (Math.random() - 0.5);
        
        return exponential + jitter;
    }
    
    scheduleReconnect() {
        if (this.reconnectTimer) {
            return; // Déjà programmé
        }
        
        this.reconnectAttempts++;
        const delay = this.calculateBackoff();
        
        console.log(`🔄 Reconnexion dans ${(delay/1000).toFixed(1)}s (tentative ${this.reconnectAttempts})...`);
        
        this.reconnectTimer = setTimeout(() => {
            this.reconnectTimer = null;
            this.connect();
        }, delay);
    }
    
    // ========== Heartbeat ==========
    
    startHeartbeat() {
        this.stopHeartbeat();
        
        this.heartbeatTimer = setInterval(() => {
            this.sendPing();
        }, this.heartbeatInterval);
        
        // Envoyer le premier ping immédiatement
        this.sendPing();
    }
    
    stopHeartbeat() {
        if (this.heartbeatTimer) {
            clearInterval(this.heartbeatTimer);
            this.heartbeatTimer = null;
        }
        
        if (this.heartbeatTimeoutTimer) {
            clearTimeout(this.heartbeatTimeoutTimer);
            this.heartbeatTimeoutTimer = null;
        }
    }
    
    sendPing() {
        if (!this.connected) return;
        
        const timestamp = Date.now();
        
        this.send({
            type: 'ping',
            timestamp,
            last_event_id: this.lastEventId
        });
        
        // Timeout de heartbeat
        this.heartbeatTimeoutTimer = setTimeout(() => {
            console.warn('⏱️ Heartbeat timeout - connexion perdue');
            this.onHeartbeatTimeout();
        }, this.heartbeatTimeout);
    }
    
    onHeartbeatTimeout() {
        // Activer le polling de secours
        this.startPollingFallback();
        
        // Forcer la reconnexion
        if (this.ws) {
            this.ws.close();
        }
    }
    
    // ========== Polling de secours ==========
    
    startPollingFallback() {
        if (this.pollingFallbackActive) return;
        
        console.warn('🔄 Activation du polling de secours');
        this.pollingFallbackActive = true;
        
        this.pollingFallbackTimer = setInterval(() => {
            this.checkServerStatus();
        }, this.pollingFallbackInterval);
        
        // Vérifier immédiatement
        this.checkServerStatus();
    }
    
    stopPollingFallback() {
        if (!this.pollingFallbackActive) return;
        
        console.log('✅ Désactivation du polling de secours');
        this.pollingFallbackActive = false;
        
        if (this.pollingFallbackTimer) {
            clearInterval(this.pollingFallbackTimer);
            this.pollingFallbackTimer = null;
        }
    }
    
    async checkServerStatus() {
        // Vérifier si le serveur est disponible via REST
        try {
            // Route publique : le monitoring admin exige désormais admin.view
            const response = await fetch('/api/modules', {
                method: 'GET',
                headers: { 'Accept': 'application/json' }
            });
            
            if (response.ok) {
                const data = await response.json();
                console.log('📊 Serveur disponible, tentative de reconnexion WebSocket');
                
                // Tenter de se reconnecter
                if (!this.connected) {
                    this.connect();
                }
            }
        } catch (error) {
            console.warn('❌ Serveur REST non disponible:', error.message);
        }
    }
    
    // ========== Gestion des messages ==========
    
    handleServerMessage(message) {
        switch (message.type) {
            case 'pong':
                this.handlePong(message);
                break;
                
            case 'variable_change':
                this.handleVariableChange(message);
                break;
                
            case 'snapshot':
                this.handleSnapshot(message);
                break;
                
            case 'replay':
                this.handleReplay(message);
                break;
                
            case 'subscribe_ack':
                this.handleSubscribeAck(message);
                break;
                
            case 'write_ack':
                this.handleWriteAck(message);
                break;
                
            case 'error':
                this.handleError(message);
                break;
                
            default:
                console.warn('Message inconnu:', message.type);
        }
    }
    
    handlePong(message) {
        // Annuler le timeout
        if (this.heartbeatTimeoutTimer) {
            clearTimeout(this.heartbeatTimeoutTimer);
            this.heartbeatTimeoutTimer = null;
        }
        
        // Calculer la latence
        const latency = Date.now() - message.timestamp;
        this.lastPongTime = Date.now();
        
        // Émettre l'événement latency
        this.emit('latency', latency);
    }
    
    handleVariableChange(message) {
        this.lastEventId = message.event_id;
        this.emit('variable_change', message);
    }
    
    handleSnapshot(message) {
        this.lastEventId = message.event_id;
        this.emit('snapshot', message);
    }
    
    handleReplay(message) {
        this.emit('replay', message);
        
        // Mettre à jour le last_event_id
        if (message.events.length > 0) {
            const lastEvent = message.events[message.events.length - 1];
            this.lastEventId = lastEvent.event_id;
        }
    }
    
    handleSubscribeAck(message) {
        this.emit('subscribe_ack', message);
    }
    
    handleWriteAck(message) {
        if (message.success) {
            console.log(`✅ Variable écrite avec succès: ${message.path}`);
        } else {
            console.error(`❌ Erreur écriture variable ${message.path}:`, message.error);
            if (window.InstantServiceErrorBanner) {
                window.InstantServiceErrorBanner.show(`Écriture de ${message.path} refusée : ${message.error || 'erreur inconnue'}`);
            }
        }
        this.emit('write_ack', message);
    }
    
    handleError(message) {
        console.error('Erreur serveur:', message.message);
        // Même traitement qu'un 403 REST (cf. /common/error-banner.js)
        if (message.code === 'FORBIDDEN' && window.InstantServiceErrorBanner) {
            window.InstantServiceErrorBanner.handleForbidden(message.message);
        }
        this.emit('error', message);
    }
    
    // ========== API publique ==========
    
    send(message) {
        if (!this.connected || !this.ws || this.ws.readyState !== WebSocket.OPEN) {
            console.warn('WebSocket non connecté, impossible d\'envoyer:', message);
            return false;
        }
        
        try {
            this.ws.send(JSON.stringify(message));
            return true;
        } catch (error) {
            console.error('Erreur envoi message:', error);
            return false;
        }
    }
    
    subscribe(paths) {
        return this.send({
            type: 'subscribe',
            paths,
            client_id: this.clientId
        });
    }
    
    unsubscribe(paths) {
        return this.send({
            type: 'unsubscribe',
            paths,
            client_id: this.clientId
        });
    }
    
    requestSnapshot() {
        return this.send({
            type: 'request_snapshot',
            client_id: this.clientId
        });
    }
    
    writeVariable(path, value) {
        return this.send({
            type: 'write_variable',
            client_id: this.clientId,
            path,
            value
        });
    }
    
    // Event emitter pattern
    on(eventType, callback) {
        if (!this.eventHandlers.has(eventType)) {
            this.eventHandlers.set(eventType, []);
        }
        this.eventHandlers.get(eventType).push(callback);
    }
    
    off(eventType, callback) {
        if (this.eventHandlers.has(eventType)) {
            const handlers = this.eventHandlers.get(eventType);
            const index = handlers.indexOf(callback);
            if (index > -1) {
                handlers.splice(index, 1);
            }
        }
    }
    
    emit(eventType, data) {
        if (this.eventHandlers.has(eventType)) {
            for (const handler of this.eventHandlers.get(eventType)) {
                try {
                    handler(data);
                } catch (error) {
                    console.error(`Erreur dans le handler ${eventType}:`, error);
                }
            }
        }
    }
    
    // Getters
    isConnected() {
        return this.connected;
    }
    
    isPollingFallback() {
        return this.pollingFallbackActive;
    }
    
    getLastEventId() {
        return this.lastEventId;
    }
    
    getClientId() {
        return this.clientId;
    }
}
