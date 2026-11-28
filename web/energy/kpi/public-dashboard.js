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
(function () {
    'use strict';

    const element = id => document.getElementById(id);
    const filter = element('publicKpiCategoryFilter');
    const status = element('publicKpiStatus');
    const text = (key, fallback) => window.InstantServiceI18n?.tr(key, {}, fallback) || fallback;
    let config = { categories: [], indicators: [] };
    let evaluation = null;
    let period = null;
    let revision = 0;
    const dashboard = window.InstantServiceKpiDashboard({
        element: id => element(id === 'kpiResults' ? 'publicKpiResults' : 'publicKpiCategoryFilter'),
        text,
        escapeHtml: value => String(value ?? '').replace(/[&<>"']/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[character]),
        formatValue: value => new Intl.NumberFormat(window.InstantServiceI18n?.language || 'fr', { maximumFractionDigits: 4 }).format(value),
        icons: () => window.lucide?.createIcons(),
        curveUrl: indicator => `/trends/?${new URLSearchParams({ ...period, energy: '1', public: '1', kpi: indicator.id })}`,
    });

    async function refresh(bounds) {
        period = bounds;
        const current = ++revision;
        evaluation = null;
        dashboard.render(config, evaluation);
        status.textContent = text('kpi.calculating', 'Calcul en cours…');
        status.classList.remove('error');
        element('publicKpiResults').setAttribute('aria-busy', 'true');
        try {
            const response = await fetch(`/api/kpi/public?${new URLSearchParams(bounds)}`, { credentials: 'include' });
            if (current !== revision) return;
            if (!response.ok) throw new Error(text('kpi.loadError', 'Impossible de charger les KPI'));
            const data = await response.json();
            if (current !== revision) return;
            config = { categories: data.categories, indicators: data.indicators };
            evaluation = { results: data.indicators.map(indicator => ({
                id: indicator.id, value: indicator.value,
                objective: indicator.objective,
                error: indicator.value == null ? text('kpi.unavailable', 'Indisponible pour cette période') : null,
            })) };
            const selected = filter.value;
            filter.replaceChildren();
            for (const category of [{ id: '', name: text('kpi.allCategories', 'Toutes les catégories') }, ...config.categories]) {
                const option = document.createElement('option');
                option.value = category.id;
                option.textContent = category.name;
                filter.appendChild(option);
            }
            if (config.categories.some(category => category.id === selected)) filter.value = selected;
            dashboard.render(config, evaluation);
            status.textContent = data.partial ? text('kpi.partial', 'Période partiellement couverte') : text('kpi.updated', 'Calcul terminé');
        } catch (error) {
            if (current !== revision) return;
            status.textContent = text('kpi.loadError', 'Impossible de charger les KPI');
            status.classList.add('error');
        } finally {
            if (current === revision) element('publicKpiResults').setAttribute('aria-busy', 'false');
        }
    }

    filter.addEventListener('change', () => dashboard.render(config, evaluation));
    element('publicKpiRefresh').addEventListener('click', () => { if (period) refresh(period); });
    window.addEventListener('instantservice:energy-periodchange', event => refresh(event.detail));
})();