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

    window.InstantServiceKpiDashboard = function (ui, actions = null) {
        const { element, text, escapeHtml, iconButton, formatValue, icons } = ui;

        function render(config, evaluation) {
            const results = element('kpiResults');
            results.replaceChildren();
            const filter = element('kpiCategoryFilter').value;
            const visible = config.indicators.filter((indicator) => !filter || indicator.category_id === filter);
            if (!visible.length) {
                const empty = document.createElement('p');
                empty.className = 'kpi-status';
                empty.textContent = text('kpi.empty', 'Aucun KPI');
                results.appendChild(empty);
            }
            visible.forEach((indicator) => {
                const result = evaluation?.results.find((item) => item.id === indicator.id);
                const card = document.createElement('article');
                card.className = 'kpi-card';
                const category = config.categories.find((item) => item.id === indicator.category_id)?.name || text('kpi.noCategory', 'Sans catégorie');
                const curve = ui.curveUrl ? `<a href="${escapeHtml(ui.curveUrl(indicator))}" data-trend-link title="${escapeHtml(text('kpi.curve', 'Courbe'))}" aria-label="${escapeHtml(text('kpi.curve', 'Courbe'))}"><i data-lucide="chart-no-axes-combined"></i></a>` : '';
                const controls = `<div class="kpi-card-actions">${curve}${actions ? iconButton('pencil', text('energy.action.edit', 'Modifier'), 'edit') + iconButton('trash-2', text('energy.action.delete', 'Supprimer'), 'delete') : ''}</div>`;
                const message = result?.error || (actions ? indicator.formula : '');
                const warnings = result?.warnings?.length ? `<details class="kpi-warnings"><summary>${escapeHtml(text('kpi.warning', 'Attention'))}</summary><ul>${result.warnings.map(message => `<li>${escapeHtml(message)}</li>`).join('')}</ul></details>` : '';
                const objective = window.InstantServiceKpiObjectives.description(result?.objective, ui, indicator.unit);
                card.innerHTML = `<div class="kpi-card-heading"><h3>${escapeHtml(indicator.name)}</h3>${controls}</div>
                    <p class="kpi-meta">${escapeHtml(category)}</p>
                    <div class="kpi-value">${result?.value != null ? escapeHtml(formatValue(result.value)) : '--'}<span class="kpi-unit">${escapeHtml(indicator.unit)}</span></div>
                    ${objective ? `<p class="kpi-objective" data-objective-status="${escapeHtml(result.objective.status)}">${escapeHtml(objective)}</p>` : ''}
                    ${message ? `<p class="${result?.error ? 'kpi-error' : 'kpi-meta'}">${escapeHtml(message)}</p>` : ''}${warnings}`;
                if (actions) {
                    card.querySelector('[data-action="edit"]').addEventListener('click', () => actions.edit(indicator));
                    card.querySelector('[data-action="delete"]').addEventListener('click', () => actions.remove(indicator.id));
                }
                results.appendChild(card);
            });
            icons();
        }

        function coverage(evaluation) {
            const date = (timestamp) => timestamp == null ? '--' : new Date(timestamp).toLocaleString(window.InstantServiceI18n?.language || 'fr');
            element('kpiCoverage').hidden = !evaluation?.coverage.length;
            element('kpiCoverageBody').innerHTML = (evaluation?.coverage || []).map((source) => {
                const partial = source.from > evaluation.from || source.to < evaluation.to;
                const label = source.error || (source.samples === 0 ? text('kpi.noData', 'Aucune donnée') : partial ? text('kpi.partial', 'Période partiellement couverte') : text('kpi.available', 'Disponible'));
                return `<tr><td>${escapeHtml(source.path)}</td><td>${escapeHtml(formatValue(source.samples))}</td><td>${escapeHtml(date(source.from))}</td><td>${escapeHtml(date(source.to))}</td><td>${escapeHtml(label)}</td></tr>`;
            }).join('');
        }

        return { render, coverage };
    };
})();
