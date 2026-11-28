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
/* Adaptateur REST des dashboards. Aucun état d'interface ni calcul métier ici. */
(function () {
    'use strict';
    async function request(path, method = 'GET', body, signal) {
        const response = await fetch(path, { method, credentials: 'include', signal,
            headers: body === undefined ? {} : { 'Content-Type': 'application/json' },
            body: body === undefined ? undefined : JSON.stringify(body) });
        if (!response.ok) {
            const error = new Error((await response.text()) || `HTTP ${response.status}`);
            error.status = response.status;
            throw error;
        }
        return response.status === 204 ? null : response.json();
    }
    const base = '/api/energy/dashboards';
    window.EnergyDashboardApi = {
        list: () => request(base),
        create: (definition) => request(base, 'POST', definition),
        update: (dashboard, definition) => request(`${base}/${encodeURIComponent(dashboard.id)}`, 'PUT', { revision: dashboard.revision, definition }),
        remove: (dashboard) => request(`${base}/${encodeURIComponent(dashboard.id)}?revision=${dashboard.revision}`, 'DELETE'),
        evaluate: (settings, widget, signal) => request(`${base}/evaluate`, 'POST', { settings, widget }, signal),
        // Le catalogue KPI de tendances ne révèle ni formule ni chemin de variable.
        catalog: async () => {
            const [meters, locations, usages, kpis] = await Promise.all([
                request('/api/energy/meters'), request('/api/energy/locations'),
                request('/api/energy/usages'), request('/api/kpi/trend-tags')]);
            return { meters, locations, usages, kpis };
        },
    };
})();
