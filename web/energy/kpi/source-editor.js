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

    window.InstantServiceKpiSourceEditor = function (container, state, ui) {
        const { text, escapeHtml, option, iconButton, icons } = ui;

        function fields(row) {
            return Object.fromEntries([...row.querySelectorAll('[data-field]')].map((field) => [field.dataset.field, field.value]));
        }

        function add(input = { name: '', type: 'constant', value: 1 }) {
            if (container.children.length >= 32) return;
            const row = document.createElement('fieldset');
            row.className = 'kpi-source';
            function render(source) {
                const label = (name, title, type = 'text', value = '', extra = '') => `<label><span>${escapeHtml(title)}</span><input data-field="${name}" type="${type}" value="${escapeHtml(value)}" ${extra}></label>`;
                let details = '';
                if (source.type === 'constant') details = label('value', text('kpi.value', 'Valeur'), 'number', source.value ?? 1, 'step="any" required');
                if (source.type === 'context') {
                    details = label('path', text('kpi.path', 'Chemin'), 'text', source.path || '', 'required')
                        + `<label><span>${text('kpi.aggregation', 'Agrégation')}</span><select data-field="aggregation">${[
                            ['last', 'Dernière valeur'], ['delta', 'Delta d’index'], ['sum', 'Somme des relevés'], ['mean', 'Moyenne temporelle'], ['min', 'Minimum'], ['max', 'Maximum'], ['integral_hours', 'Intégrale (heures)'],
                        ].map(([value, title]) => option(value, text(`kpi.aggregation.${value}`, title), source.aggregation || 'last')).join('')}</select></label>`
                        + '<div class="kpi-wide"><p data-aggregation-hint class="kpi-expression-hint"></p><button type="button" class="btn btn-secondary" data-help-guide="energy.dialog.kpi" data-help-anchor="choisir-lagrégation-dune-source-historian" aria-controls="contextHelpPanel" aria-expanded="false"><i data-lucide="book-open" aria-hidden="true"></i><span>Aide agrégation</span></button></div>'
                        + label('factor', text('kpi.factor', 'Facteur multiplicatif'), 'number', source.factor ?? 1, 'step="any" required')
                        + label('sample_formula', text('kpi.transform', 'Transformation des relevés (value)'), 'text', source.sample_formula || '', 'maxlength="2048" aria-describedby="kpiFormulaHelp"')
                        + `<p class="kpi-expression-hint kpi-wide">${escapeHtml(text('kpi.help.sampleHint', 'value = valeur du relevé. Exemple DJU : max(18 - value, 0). Fonctions et exemples sont détaillés plus haut.'))}</p>`;
                }
                if (source.type === 'meter' || source.type === 'kpi') {
                    const list = source.type === 'meter' ? state.meters().filter((meter) => meter.enabled && !meter.kind.Estimated) : state.config().indicators.filter((indicator) => indicator.id !== state.editingId());
                    const key = source.type === 'meter' ? 'meter_id' : 'kpi_id';
                    const current = source[key];
                    const missing = current && !list.some((item) => item.id === current);
                    const selected = list.find(item => item.id === current);
                    const caption = selected ? `${selected.name}${selected.unit ? ` (${selected.unit})` : ''}` : missing ? `${current} (${text('kpi.missing', 'absent')})` : '';
                    const chooseLabel = escapeHtml(text('kpi.chooseSource', 'Choisir une source…'));
                    details = `<div class="kpi-source-reference"><label><span>${escapeHtml(text('kpi.reference', 'Référence'))}</span><input type="text" readonly required value="${escapeHtml(caption)}" title="${escapeHtml(caption)}"></label><input type="hidden" data-field="${key}" value="${escapeHtml(current || '')}"><button type="button" class="btn btn-secondary kpi-source-browse" data-action="choose" aria-haspopup="dialog" aria-label="${chooseLabel}" title="${chooseLabel}">…</button></div>`;
                }
                row.innerHTML = `<div class="kpi-fields">${label('name', text('kpi.variable', 'Variable'), 'text', source.name, 'required pattern="[a-zA-Z][a-zA-Z0-9_]*" maxlength="80"')}
                    <label><span>${text('kpi.sourceType', 'Type de source')}</span><select data-field="type">${[['constant', 'Constante'], ['context', 'Historian'], ['meter', 'Compteur'], ['kpi', 'Autre KPI']].map(([value, title]) => option(value, text(`kpi.type.${value}`, title), source.type)).join('')}</select></label>${details}</div>
                    <div class="kpi-source-controls">${iconButton('trash-2', text('kpi.removeSource', 'Supprimer la source'), 'remove')}</div>`;
                row.querySelector('[data-field="type"]').addEventListener('change', () => { render(fields(row)); icons(); });
                const aggregation = row.querySelector('[data-field="aggregation"]');
                if (aggregation) {
                    const hints = {
                        last: 'Dernier relevé de l’intervalle : un état, pas une consommation.',
                        delta: 'Valeur de fin moins valeur de début : consommation d’un index sans remise à zéro. Ce n’est pas la somme des index.',
                        sum: 'Addition des quantités de chaque relevé, sans durée. À utiliser pour des quantités distinctes, pas des index ou des puissances.',
                        mean: 'Moyenne pondérée par le temps, avec interpolation linéaire. L’unité reste celle de la mesure ; ce n’est pas une énergie.',
                        min: 'Plus petit relevé de l’intervalle, dans l’unité de la mesure.',
                        max: 'Plus grand relevé de l’intervalle, dans l’unité de la mesure. Les pics entre relevés ne sont pas connus.',
                        integral_hours: 'Valeur cumulée selon la durée en heures, avec interpolation linéaire : une puissance en kW donne des kWh.',
                    };
                    const updateHint = () => { row.querySelector('[data-aggregation-hint]').textContent = text(`kpi.help.aggregation.${aggregation.value}`, hints[aggregation.value]); };
                    aggregation.addEventListener('change', updateHint);
                    updateHint();
                }
                row.querySelector('[data-action="remove"]').addEventListener('click', () => row.remove());
                row.querySelector('[data-action="choose"]')?.addEventListener('click', () => {
                    const key = source.type === 'meter' ? 'meter_id' : 'kpi_id';
                    window.InstantServiceKpiSourcePicker.open({ type: source.type, state, text, current: fields(row)[key],
                        onSelect: item => { render({ ...fields(row), [key]: item.id }); icons(); row.querySelector('[data-action="choose"]').focus(); },
                    });
                });
            }
            render(input);
            container.appendChild(row);
            icons();
        }

        function reset(inputs = []) {
            container.replaceChildren();
            inputs.forEach(add);
        }

        return { add, reset, values: () => [...container.children].map(fields) };
    };
})();
