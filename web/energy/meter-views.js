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
/* Sélecteur de vue : une seule présentation occupe la largeur disponible.
 * Les données, filtres et sélections restent gérés par le contrôleur de la page. */
(function (root) {
    'use strict';
    function create({ onChange }) {
        const get = id => document.getElementById(id);
        let current = 'grid';
        try { if (root.localStorage.getItem('energy.meters.view') === 'tree') current = 'tree'; }
        catch (_) { /* La navigation reste disponible si le stockage est désactivé. */ }
        function show(view, notify = true) {
            current = view;
            get('meterGridPanel').hidden = view !== 'grid';
            get('meterTreePanel').hidden = view !== 'tree';
            get('meterViewGrid').setAttribute('aria-pressed', String(view === 'grid'));
            get('meterViewTree').setAttribute('aria-pressed', String(view === 'tree'));
            try { root.localStorage.setItem('energy.meters.view', view); }
            catch (_) { /* La préférence peut rester limitée à la page courante. */ }
            if (notify) onChange();
        }
        get('meterViewGrid').addEventListener('click', () => show('grid'));
        get('meterViewTree').addEventListener('click', () => show('tree'));
        show(current, false);
        return { current: () => current };
    }
    root.InstantServiceMeterViews = { create };
})(window);
