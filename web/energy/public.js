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
/*
 * Vue occupant Energy Manager : lecture seule, filtrée par localisation, droit allégé
 * `energy.view_public` (pas d'accès à la configuration des compteurs/connexions).
 */
(function () {
    'use strict';

    function energyText(key, fallback, params = {}) {
        return window.InstantServiceI18n
            ? window.InstantServiceI18n.tr(key, params, fallback)
            : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
                Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    }

    function energyLocale() {
        return window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
    }

    const locationSelect = document.getElementById('publicLocationSelect');
    const alertPanel = window.InstantServicePublicAlerts({ text: energyText, locale: energyLocale });
    const periodButtons = document.querySelectorAll('[data-period]');
    const customRange = document.getElementById('publicCustomRange');
    const customFromDay = document.getElementById('publicCustomFromDay');
    const customFromMonth = document.getElementById('publicCustomFromMonth');
    const customFromYear = document.getElementById('publicCustomFromYear');
    const customToDay = document.getElementById('publicCustomToDay');
    const customToMonth = document.getElementById('publicCustomToMonth');
    const customToYear = document.getElementById('publicCustomToYear');
    const customFromDate = document.getElementById('publicCustomFrom');
    const customToDate = document.getElementById('publicCustomTo');
    const customApply = document.getElementById('publicCustomApply');

    let locations = [];
    let currentPeriod = 'month';
    let locationsLoaded = false;
    let contextPending = true;
    let recoveryRunning = false;
    const filterStorageKey = 'energy.public.filters';
    const dateFields = [customFromDay, customFromMonth, customFromYear, customToDay, customToMonth, customToYear, customFromDate, customToDate];
    let savedLocation = '';
    try {
        const saved = JSON.parse(localStorage.getItem(filterStorageKey) || 'null');
        if (saved && [...periodButtons].some(button => button.dataset.period === saved.period)) {
            currentPeriod = saved.period;
            savedLocation = typeof saved.location === 'string' ? saved.location : '';
            dateFields.forEach((field, index) => {
                if (field && typeof saved.dates?.[index] === 'string') field.value = saved.dates[index];
            });
        }
    } catch (error) {
        // Storage may be unavailable; the dashboard still works with default filters.
    }

    function saveFilters() {
        try {
            localStorage.setItem(filterStorageKey, JSON.stringify({
                period: currentPeriod, location: locationSelect.value,
                dates: dateFields.map(field => field?.value || ''),
            }));
        } catch (error) {
            // Saving filters must not prevent the dashboard from loading.
        }
    }

    window.addEventListener('instantservice:languagechange', async () => {
        try {
            await loadLocations();
            await publishContext();
            await alertPanel.refresh();
        } catch (error) {
            // Keep the last rendered public data if a refresh fails during a locale switch.
        }
    });

    async function checkResponse(response) {
        if (!response.ok) {
            await window.InstantServiceErrorBanner.handleApiError(response);
            throw new Error('Requête échouée');
        }
        return response;
    }

    async function apiGet(url) {
        const response = await fetch(url, { credentials: 'include' });
        await checkResponse(response);
        return response.json();
    }

    function renderLocationOptions() {
        const byParent = new Map();
        locations.forEach((loc) => {
            const key = loc.parent_id || '';
            if (!byParent.has(key)) byParent.set(key, []);
            byParent.get(key).push(loc);
        });
        const options = [];
        function appendChildren(parentKey, depth) {
            (byParent.get(parentKey) || []).forEach((loc) => {
                options.push(`<option value="${loc.id}">${'　'.repeat(depth)}${loc.name}</option>`);
                appendChildren(loc.id, depth + 1);
            });
        }
        appendChildren('', 0);
        const selectedValue = locationSelect.value;
        locationSelect.innerHTML = `<option value="">${energyText('energy.public.allLocations', 'Tous les sites')}</option>` + options.join('');
        if (locations.some((location) => location.id === selectedValue)) locationSelect.value = selectedValue;
    }

    async function loadLocations() {
        locations = await apiGet('/api/energy/locations');
        renderLocationOptions();
        if (!locationsLoaded && locations.some(location => location.id === savedLocation)) {
            locationSelect.value = savedLocation;
        }
        locationsLoaded = true;
    }

    /// Construit un timestamp Unix (secondes) à partir de champs JJ/MM/AAAA séparés —
    /// volontairement PAS un `<input type="date">` natif : son format d'affichage dépend de
    /// la langue du NAVIGATEUR (pas de la page), et reste mm/dd/yyyy même avec `lang="fr"`
    /// sur l'élément dans beaucoup de configurations — ici l'ordre jour/mois/année est fixe,
    /// quel que soit le navigateur.
    function dateFromParts(dayInput, monthInput, yearInput, endOfDay) {
        const day = parseInt(dayInput.value, 10);
        const month = parseInt(monthInput.value, 10);
        const year = parseInt(yearInput.value, 10);
        if (!day || !month || !year) return null;
        const date = endOfDay ? new Date(year, month - 1, day, 23, 59, 59) : new Date(year, month - 1, day, 0, 0, 0);
        return Math.floor(date.getTime() / 1000);
    }

    function periodRange(period) {
        if (period === 'custom') {
            const from = (customFromDay ? dateFromParts(customFromDay, customFromMonth, customFromYear, false)
                : Math.floor(new Date(`${customFromDate.value}T00:00:00`).getTime() / 1000)) || 0;
            const to = (customToDay ? dateFromParts(customToDay, customToMonth, customToYear, true)
                : Math.floor(new Date(`${customToDate.value}T23:59:59`).getTime() / 1000)) || Math.floor(Date.now() / 1000);
            return { from, to };
        }
        const now = new Date();
        let from;
        const to = Math.floor(now.getTime() / 1000);
        if (period === '30d') {
            from = Math.floor((now.getTime() - 30 * 24 * 3600 * 1000) / 1000);
        } else if (period === 'year') {
            from = Math.floor(new Date(now.getFullYear(), 0, 1).getTime() / 1000);
        } else {
            from = Math.floor(new Date(now.getFullYear(), now.getMonth(), 1).getTime() / 1000);
        }
        return { from, to };
    }

    async function publishContext() {
        saveFilters();
        const { from, to } = periodRange(currentPeriod);
        const comparison = document.getElementById('publicCompareMeters');
        if (comparison) comparison.href = '/trends/?' + new URLSearchParams({ energy: '1', public: '1', from: from * 1000, to: to * 1000 });
        window.EnergyPublicContext = {
            period: { mode: currentPeriod, from: '', to: '' },
            location_id: locationSelect.value || '',
        };
        // Use local calendar dates independently of the browser's date formatting locale.
        const calendarDay = seconds => { const d = new Date(seconds * 1000); return [d.getFullYear(), String(d.getMonth()+1).padStart(2,'0'), String(d.getDate()).padStart(2,'0')].join('-'); };
        window.EnergyPublicContext.period.from = calendarDay(from);
        window.EnergyPublicContext.period.to = calendarDay(to);
        window.dispatchEvent(new CustomEvent('instantservice:energy-contextchange', { detail: window.EnergyPublicContext }));
        contextPending = false;
    }

    async function recoverContext() {
        if (recoveryRunning) return;
        recoveryRunning = true;
        try {
            if (!locationsLoaded) await loadLocations();
            await publishContext();
        } catch (error) {
            contextPending = true;
        } finally {
            recoveryRunning = false;
        }
    }

    periodButtons.forEach((btn) => {
        btn.addEventListener('click', () => {
            periodButtons.forEach((b) => b.classList.remove('active'));
            btn.classList.add('active');
            currentPeriod = btn.dataset.period;
            customRange.style.display = currentPeriod === 'custom' ? 'flex' : 'none';
            if (currentPeriod !== 'custom') publishContext().catch(() => {});
        });
    });
    customApply.addEventListener('click', () => publishContext().catch(() => {}));
    locationSelect.addEventListener('change', () => publishContext().catch(() => {}));

    periodButtons.forEach(button => button.classList.toggle('active', button.dataset.period === currentPeriod));
    customRange.style.display = currentPeriod === 'custom' ? 'flex' : 'none';
    setInterval(() => {
        if (contextPending) recoverContext();
        alertPanel.refresh().catch(() => {});
    }, 30_000);
    recoverContext();
    alertPanel.refresh().catch(() => {});
})();
