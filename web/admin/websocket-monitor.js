/**
 * WebSocket Monitor - Interface d'administration
 * Surveillance et contrôle des connexions WebSocket en temps réel
 */

class WebSocketMonitor {
    constructor() {
        this.refreshInterval = 2000; // Rafraîchir toutes les 2 secondes
        this.refreshTimer = null;
        
        this.init();
    }
    
    init() {
        document.querySelectorAll('.tab-btn').forEach(btn => {
            btn.addEventListener('click', () => {
                document.querySelectorAll('.tab-btn').forEach(b => b.classList.remove('active'));
                document.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
                btn.classList.add('active');
                document.getElementById('tab-' + btn.dataset.tab).classList.add('active');
            });
        });

        this.loadConfig();
        this.loadMetrics();
        this.loadClients();
        this.loadBufferStats();
        
        // Démarrer le rafraîchissement automatique
        this.startAutoRefresh();
        
        // Event listeners
        document.getElementById('refresh-clients').addEventListener('click', () => this.loadClients());
        document.getElementById('apply-config').addEventListener('click', () => this.applyConfig());
        document.getElementById('force-resync').addEventListener('click', () => this.executeAction('force_resync_all'));
        document.getElementById('clear-buffer').addEventListener('click', () => this.executeAction('clear_buffer'));
        document.getElementById('export-logs').addEventListener('click', () => this.exportLogs());
    }
    
    // ========== Chargement des données ==========
    
    async loadMetrics() {
        try {
            const response = await fetch('/api/admin/websocket/metrics');
            if (!response.ok) {
                throw new Error('Erreur chargement métriques');
            }
            
            const metrics = await response.json();
            this.updateMetricsDisplay(metrics);
        } catch (error) {
            console.error('Erreur loadMetrics:', error);
        }
    }
    
    async loadClients() {
        try {
            const response = await fetch('/api/admin/websocket/clients');
            if (!response.ok) {
                throw new Error('Erreur chargement clients');
            }
            
            const clients = await response.json();
            this.updateClientsDisplay(clients);
        } catch (error) {
            console.error('Erreur loadClients:', error);
        }
    }
    
    async loadConfig() {
        try {
            const response = await fetch('/api/admin/websocket/config');
            if (!response.ok) {
                throw new Error('Erreur chargement config');
            }
            
            const config = await response.json();
            this.updateConfigForm(config);
        } catch (error) {
            console.error('Erreur loadConfig:', error);
        }
    }
    
    async loadBufferStats() {
        try {
            const response = await fetch('/api/admin/websocket/buffer');
            if (!response.ok) {
                throw new Error('Erreur chargement buffer stats');
            }
            
            const stats = await response.json();
            this.updateBufferDisplay(stats);
        } catch (error) {
            console.error('Erreur loadBufferStats:', error);
        }
    }
    
    // ========== Mise à jour de l'affichage ==========
    
    updateMetricsDisplay(metrics) {
        document.getElementById('active-connections').textContent = metrics.active_connections;
        document.getElementById('events-per-sec').textContent = metrics.events_per_sec.toFixed(1);
        document.getElementById('bandwidth-kbps').textContent = metrics.bandwidth_kbps.toFixed(2) + ' KB/s';
        document.getElementById('avg-latency').textContent = metrics.avg_latency_ms.toFixed(1) + ' ms';
        document.getElementById('buffer-usage').textContent = `${metrics.event_buffer_size} / ${metrics.event_buffer_size > 0 ? 1000 : '-'}`;
        document.getElementById('reconnections').textContent = metrics.reconnections_last_hour;
        
        // Couleurs conditionnelles
        const latencyEl = document.getElementById('avg-latency');
        latencyEl.classList.remove('warning', 'danger');
        if (metrics.avg_latency_ms > 100) {
            latencyEl.classList.add('warning');
        }
        if (metrics.avg_latency_ms > 200) {
            latencyEl.classList.add('danger');
        }
    }
    
    updateClientsDisplay(clients) {
        const tbody = document.getElementById('clients-tbody');
        
        if (clients.length === 0) {
            tbody.innerHTML = `
                <tr class="empty-state">
                    <td colspan="7">Aucun client connecté</td>
                </tr>
            `;
            return;
        }
        
        tbody.innerHTML = clients.map(client => {
            const connectedAt = new Date(client.connected_at.secs_since_epoch * 1000);
            const duration = this.formatDuration(Date.now() - connectedAt.getTime());
            const latency = client.avg_latency_ms || 0;
            const latencyClass = latency > 100 ? 'warning' : (latency > 200 ? 'danger' : '');
            
            return `
                <tr>
                    <td class="client-id">${client.id.substring(0, 16)}...</td>
                    <td>${connectedAt.toLocaleString('fr-FR')}</td>
                    <td class="client-duration">${duration}</td>
                    <td class="client-subscriptions">${client.subscriptions.length} paths</td>
                    <td>${client.events_received}</td>
                    <td class="client-latency ${latencyClass}">${latency.toFixed(1)} ms</td>
                    <td>
                        <button class="btn-disconnect" onclick="monitor.disconnectClient('${client.id}')">
                            Déconnecter
                        </button>
                    </td>
                </tr>
            `;
        }).join('');
    }
    
    updateConfigForm(config) {
        document.getElementById('heartbeat-interval').value = config.heartbeat_interval_sec;
        document.getElementById('buffer-size').value = config.event_buffer_size;
        document.getElementById('max-connections').value = config.max_connections;
        document.getElementById('debug-mode').checked = config.debug_mode;
    }
    
    updateBufferDisplay(stats) {
        document.getElementById('buffer-current').textContent = stats.current_size;
        document.getElementById('buffer-capacity').textContent = stats.capacity;
        document.getElementById('buffer-last-id').textContent = stats.last_event_id;
        
        // Barre de progression
        const percentage = (stats.current_size / stats.capacity) * 100;
        const progressFill = document.getElementById('buffer-progress-fill');
        const progressLabel = document.getElementById('buffer-progress-label');
        
        progressFill.style.width = percentage + '%';
        progressLabel.textContent = percentage.toFixed(1) + '%';
        
        // Couleurs conditionnelles
        progressFill.classList.remove('warning', 'danger');
        if (percentage > 70) {
            progressFill.classList.add('warning');
        }
        if (percentage > 90) {
            progressFill.classList.add('danger');
        }
    }
    
    // ========== Actions ==========
    
    async applyConfig() {
        const config = {
            heartbeat_interval_sec: parseInt(document.getElementById('heartbeat-interval').value),
            event_buffer_size: parseInt(document.getElementById('buffer-size').value),
            max_connections: parseInt(document.getElementById('max-connections').value),
            debug_mode: document.getElementById('debug-mode').checked
        };
        
        try {
            const response = await fetch('/api/admin/websocket/config', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify(config)
            });
            
            if (!response.ok) {
                await InstantServiceErrorBanner.handleApiError(response);
                throw new Error('Erreur mise à jour config');
            }
            
            const result = await response.json();
            this.showConfigStatus(result.message, result.success);
        } catch (error) {
            this.showConfigStatus('Erreur: ' + error.message, false);
        }
    }
    
    async executeAction(action, clientId = null) {
        const payload = {
            action: action,
            ...(clientId && { client_id: clientId })
        };
        
        try {
            const response = await fetch('/api/admin/websocket/actions', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify(payload)
            });
            
            if (!response.ok) {
                await InstantServiceErrorBanner.handleApiError(response);
                throw new Error('Erreur exécution action');
            }
            
            const result = await response.json();
            this.showActionResult(result.message, result.success);
            
            // Rafraîchir les données
            this.loadClients();
            this.loadBufferStats();
        } catch (error) {
            this.showActionResult('Erreur: ' + error.message, false);
        }
    }
    
    disconnectClient(clientId) {
        if (confirm('Êtes-vous sûr de vouloir déconnecter ce client ?')) {
            this.executeAction('disconnect_client', clientId);
        }
    }
    
    async exportLogs() {
        try {
            const metrics = await (await fetch('/api/admin/websocket/metrics')).json();
            const clients = await (await fetch('/api/admin/websocket/clients')).json();
            const buffer = await (await fetch('/api/admin/websocket/buffer')).json();
            
            const data = {
                timestamp: new Date().toISOString(),
                metrics,
                clients,
                buffer
            };
            
            const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = `websocket-logs-${Date.now()}.json`;
            a.click();
            URL.revokeObjectURL(url);
            
            this.showActionResult('Logs exportés avec succès', true);
        } catch (error) {
            this.showActionResult('Erreur export: ' + error.message, false);
        }
    }
    
    // ========== Utilitaires ==========
    
    formatDuration(ms) {
        const seconds = Math.floor(ms / 1000);
        const minutes = Math.floor(seconds / 60);
        const hours = Math.floor(minutes / 60);
        
        if (hours > 0) {
            return `${hours}h ${minutes % 60}min`;
        } else if (minutes > 0) {
            return `${minutes}min ${seconds % 60}s`;
        } else {
            return `${seconds}s`;
        }
    }
    
    showConfigStatus(message, success) {
        const statusEl = document.getElementById('config-status');
        statusEl.textContent = message;
        statusEl.className = 'config-status ' + (success ? 'success' : 'error');
        
        setTimeout(() => {
            statusEl.textContent = '';
            statusEl.className = 'config-status';
        }, 5000);
    }
    
    showActionResult(message, success) {
        const resultEl = document.getElementById('action-result');
        resultEl.textContent = message;
        resultEl.className = 'action-result visible ' + (success ? 'success' : 'error');
        
        setTimeout(() => {
            resultEl.className = 'action-result';
        }, 5000);
    }
    
    startAutoRefresh() {
        this.refreshTimer = setInterval(() => {
            this.loadMetrics();
            this.loadClients();
            this.loadBufferStats();
        }, this.refreshInterval);
    }
    
    stopAutoRefresh() {
        if (this.refreshTimer) {
            clearInterval(this.refreshTimer);
            this.refreshTimer = null;
        }
    }
}

// Initialisation
const monitor = new WebSocketMonitor();

// Cleanup au déchargement de la page
window.addEventListener('beforeunload', () => {
    monitor.stopAutoRefresh();
});
