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
/* Transport des relevés : aucune logique d'affichage dans ce module. */
(function () {
    'use strict';
    async function request(url, options = {}) {
        const response = await fetch(url, { credentials: 'include', ...options });
        if (!response.ok) {
            const message = await response.clone().text();
            await window.InstantServiceErrorBanner.handleApiError(response);
            const error = new Error(message || `Requête refusée (${response.status})`);
            error.status = response.status;
            throw error;
        }
        return response.json();
    }
    const base = id => `/api/energy/meters/${encodeURIComponent(id)}/readings`;
    window.EnergyReadingsApi = {
        add: (id, payload) => request(`${base(id)}/add`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
        }),
        deletePeriod: (id, payload) => request(`${base(id)}/delete-period`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
        }),
        permissions: () => request('/api/energy/readings/permissions'),
        edit: (id, payload) => request(`${base(id)}/edit`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
        }),
        meters: () => request('/api/energy/meters'),
        list: (id, range) => request(`${base(id)}?${new URLSearchParams(range)}`),
        // Aucune limite ni page : le serveur exporte la période entière en flux.
        exportUrl: (id, period) => `${base(id)}/export?${new URLSearchParams({ from: period.from, to: period.to })}`,
        apply: (id, csv) => request(`${base(id)}/apply`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ csv }),
        }),
        preview: (id, csv) => request(`${base(id)}/preview`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ csv }),
        }),
    };
}());
