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
(function (global) {
    'use strict';

    function buildObjective(mode, direction, rawValue) {
        if (mode === 'none') return null;
        if (!['fixed', 'previous_year'].includes(mode) || !['at_most', 'at_least'].includes(direction)) {
            throw new Error('Objectif invalide');
        }
        const value = Number(rawValue);
        if (String(rawValue).trim() === '' || !Number.isFinite(value) || (mode === 'previous_year' && value < -100)) {
            throw new Error('Valeur d’objectif invalide');
        }
        return { mode, direction, [mode === 'fixed' ? 'value' : 'change_percent']: value };
    }

    function editor(element) {
        const mode = element('kpiObjectiveMode');
        const value = element('kpiObjectiveValue');
        function update() {
            const enabled = mode.value !== 'none';
            element('kpiObjectiveSettings').hidden = !enabled;
            value.required = enabled;
            value.disabled = !enabled;
            value.min = mode.value === 'previous_year' ? '-100' : '';
            element('kpiObjectiveFixedLabel').hidden = mode.value !== 'fixed';
            element('kpiObjectiveChangeLabel').hidden = mode.value !== 'previous_year';
        }
        mode.addEventListener('change', update);
        return {
            reset(objective) {
                mode.value = objective?.mode || 'none';
                element('kpiObjectiveDirection').value = objective?.direction || 'at_most';
                value.value = objective ? objective.value ?? objective.change_percent : '';
                update();
            },
            value() {
                return buildObjective(mode.value, element('kpiObjectiveDirection').value, value.value);
            },
        };
    }

    function description(comparison, { text, formatValue }, unit) {
        if (!comparison) return '';
        const labels = {
            met: text('kpi.objective.met', 'Objectif atteint'),
            missed: text('kpi.objective.missed', 'Objectif non atteint'),
            partial: text('kpi.objective.partial', 'Période incomplète : objectif non évalué'),
            unavailable: text('kpi.objective.unavailable', 'Objectif indisponible : données ou référence manquantes'),
            incompatible_period: text('kpi.objective.incompatible', 'Sélectionner une seule période du KPI pour comparer l’objectif'),
        };
        const parts = [labels[comparison.status] || labels.unavailable];
        if (comparison.target != null && !['partial', 'incompatible_period'].includes(comparison.status)) {
            parts.push(`${text('kpi.objective.target', 'Cible')} : ${formatValue(comparison.target)} ${unit}`);
            if (comparison.reference != null) parts.push(`${text('kpi.objective.reference', 'Référence N−1')} : ${formatValue(comparison.reference)} ${unit}`);
            if (comparison.deviation != null) {
                const percent = comparison.deviation_percent == null ? '' : ` (${formatValue(comparison.deviation_percent)} %)`;
                parts.push(`${text('kpi.objective.deviation', 'Écart')} : ${formatValue(comparison.deviation)} ${unit}${percent}`);
            }
        }
        return parts.join(' · ');
    }

    const api = { buildObjective, editor, description };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    if (global) global.InstantServiceKpiObjectives = api;
})(typeof window === 'undefined' ? null : window);
