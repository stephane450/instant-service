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
/* Vue de l'aperçu : reçoit les relevés éligibles du serveur, sans requête ni mutation.
 * textContent préserve les valeurs saisies sans les interpréter comme du HTML. */
(function () {
    'use strict';
    window.EnergyReadingsDeletePreview = {
        create() {
            const el = id => document.getElementById(id);
            return {
                clear() {
                    el('readingsDeleteReport').hidden = true;
                    el('readingsDeleteBody').replaceChildren();
                },
                render(result, snapshot, label) {
                    el('readingsDeleteCount').textContent = `${result.count} relevé(s) à supprimer`;
                    el('readingsDeleteMeter').textContent = label || snapshot.meter;
                    const date = ms => new Date(ms).toLocaleString('fr-FR', { timeZone: 'UTC' }) + ' UTC';
                    el('readingsDeleteFrom').textContent = date(snapshot.from);
                    el('readingsDeleteTo').textContent = date(snapshot.to);
                    for (const point of result.readings || []) {
                        const row = document.createElement('tr');
                        const iso = new Date(Math.floor(point.timestamp_us / 1000)).toISOString()
                            .replace(/\.\d{3}Z$/, `.${String(point.timestamp_us % 1000000).padStart(6, '0')}Z`);
                        for (const text of [iso.replace('T', ' ').replace('Z', ' UTC'), String(Object.values(point.value)[0]), point.quality]) {
                            const cell = document.createElement('td'); cell.textContent = text; row.append(cell);
                        }
                        el('readingsDeleteBody').append(row);
                    }
                    const shown = result.readings?.length || 0;
                    el('readingsDeleteNote').textContent = (shown < result.count ? `Aperçu : ${shown} sur ${result.count} relevés. ` : '')
                        + 'Les relevés seront retirés de la série par archivage logique. ' + result.message;
                    el('readingsDeleteReport').hidden = false;
                },
            };
        },
    };
}());
