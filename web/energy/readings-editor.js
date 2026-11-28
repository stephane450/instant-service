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
/* Dialogue de correction d'un relevé : date/type fixes, motif obligatoire.
 * Aucune écriture automatique ni relance après une réponse incertaine. */
(function (root) {
    'use strict';
    function create(api, onResult) {
        const get = id => document.getElementById(id);
        const dialog = get('readingsEditDialog');
        let selected = null, writing = false;
        function close() { if (!writing) { dialog.close(); selected = null; } }
        get('readingsEditCancel').addEventListener('click', close);
        dialog.addEventListener('cancel', event => { if (writing) event.preventDefault(); else selected = null; });
        get('readingsEditForm').addEventListener('submit', async event => {
            event.preventDefault();
            if (!selected || writing || get('readingsEditSave').disabled) return;
            const reason = get('readingsEditReason').value.trim();
            if (!reason) { get('readingsEditStatus').textContent = 'Indiquez le motif de la correction.'; return; }
            writing = true;
            get('readingsEditSave').disabled = true;
            get('readingsEditCancel').disabled = true;
            get('readingsEditValue').disabled = true;
            get('readingsEditReason').disabled = true;
            get('readingsEditStatus').textContent = 'Enregistrement…';
            try {
                const result = await api.edit(selected.meterId, {
                    timestamp_us: selected.point.timestamp_us,
                    expected: selected.point.value, quality: selected.point.quality,
                    value: get('readingsEditValue').value, reason,
                });
                get('readingsEditStatus').textContent = result.message;
                onResult(result);
                if (['committed', 'unchanged'].includes(result.state)) dialog.close();
            } catch (error) {
                get('readingsEditStatus').textContent = error.status ? error.message
                    : 'Réponse non reçue. Vérifiez le relevé avant toute nouvelle tentative.';
                onResult({ state: 'unknown', message: get('readingsEditStatus').textContent });
            } finally {
                writing = false;
                get('readingsEditCancel').disabled = false;
                // Une nouvelle ouverture depuis des données actualisées est nécessaire.
                selected = null;
            }
        });
        return {
            open(meterId, label, point) {
                if (writing) return;
                selected = { meterId, point };
                get('readingsEditMeter').textContent = label;
                const iso = new Date(Math.floor(point.timestamp_us / 1000)).toISOString();
                get('readingsEditDate').textContent = iso.replace(/\.\d{3}Z$/, `.${String(point.timestamp_us % 1000000).padStart(6, '0')}Z`);
                get('readingsEditType').textContent = `${Object.keys(point.value)[0]} · ${point.quality}`;
                get('readingsEditBefore').textContent = String(Object.values(point.value)[0]);
                get('readingsEditValue').value = String(Object.values(point.value)[0]);
                get('readingsEditReason').value = '';
                get('readingsEditStatus').textContent = '';
                ['readingsEditValue', 'readingsEditReason', 'readingsEditSave', 'readingsEditCancel'].forEach(id => { get(id).disabled = false; });
                dialog.showModal(); get('readingsEditValue').focus();
            },
        };
    }
    root.EnergyReadingsEditor = { create };
}(window));
