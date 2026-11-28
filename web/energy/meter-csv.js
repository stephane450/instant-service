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
/* Utilitaires CSV Energy v1. La validation et la préparation de l’import sont côté serveur.
 * Ce module sérialise les tableaux annexes et prépare les fichiers à télécharger. */
(function (root) {
    'use strict';
    const columns = ['id', 'name', 'description', 'parent_meter_id', 'usage_names', 'location_name', 'kind', 'unit', 'input_unit', 'integration_factor', 'source',
        'context_path', 'unit_per_count', 'formula', 'enabled', 'sampling_interval_ms', 'alert_rules_json', 'period', 'timezone'];
    function stringify(rows) {
        return rows.map(row => row.map(value => {
            const text = String(value ?? '');
            return /["\r\n;,\t]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
        }).join(';')).join('\r\n') + '\r\n';
    }
    function download(name, csv) {
        const url = URL.createObjectURL(new Blob(['\uFEFF', csv], { type: 'text/csv;charset=utf-8' }));
        const link = document.createElement('a');
        link.href = url; link.download = name;
        document.body.appendChild(link); link.click(); link.remove();
        setTimeout(() => URL.revokeObjectURL(url), 1000);
    }
    function template() {
        // Un modèle limité aux en-têtes évite de créer un compteur d’exemple par accident.
        return stringify([columns]);
    }
    function report(diagnostics) {
        return stringify([['level', 'code', 'line', 'column', 'meter_id', 'message'],
            ...diagnostics.map(d => [d.level, d.code, d.line, d.column, d.meter_id, d.message])]);
    }
    const api = { columns, stringify, download, template, report };
    if (typeof module !== 'undefined') module.exports = api;
    else root.InstantServiceMeterCsv = api;
})(typeof window === 'undefined' ? globalThis : window);
