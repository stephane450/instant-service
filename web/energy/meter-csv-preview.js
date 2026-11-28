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
/* Rendu de l’aperçu CSV en lecture seule. Les valeurs importées passent par textContent. */
(function (root) {
    'use strict';
    function render(container, preview, text, createUsages = preview.valid) {
        container.replaceChildren();
        const counts = { created: 0, updated: 0, unchanged: 0 };
        preview.changes.forEach(change => counts[change.action]++);
        const summary = document.createElement('p');
        summary.textContent = text('energy.csv.summary', '{created} créations · {updated} modifications · {unchanged} inchangés', counts);
        container.appendChild(summary);
        for (const usage of preview.proposed_usages || []) {
            const item = document.createElement('p');
            item.textContent = text(createUsages ? 'energy.csv.usageToCreate' : 'energy.csv.proposedUsage', createUsages ? 'Usage à créer : {name} (couleur {color}). Création lors de l’application de l’import.' : 'Usage proposé : {name} (couleur {color}). Cochez la création des usages pour les inclure dans l’import.', usage);
            container.appendChild(item);
        }
        const diagnostics = document.createElement('ul');
        diagnostics.className = 'meter-csv-diagnostics';
        for (const diagnostic of preview.diagnostics) {
            const item = document.createElement('li');
            item.className = `is-${diagnostic.level}`;
            item.textContent = `${diagnostic.level === 'error' ? '⛔' : '⚠'} ${diagnostic.code} · ${text('energy.csv.line', 'Ligne')} ${diagnostic.line} · ${diagnostic.column} : ${diagnostic.message}`;
            diagnostics.appendChild(item);
        }
        container.appendChild(diagnostics);
        // Les détails sont construits à l’ouverture pour limiter le DOM des imports volumineux.
        const limit = 100;
        for (const change of preview.changes.slice(0, limit)) {
            const details = document.createElement('details');
            const title = document.createElement('summary');
            title.textContent = `${text(`energy.csv.${change.action}`, change.action)} · ${change.after.name} · ${change.after.id}`;
            details.appendChild(title);
            details.addEventListener('toggle', () => {
                if (!details.open || details.childElementCount > 1) return;
                const before = change.before;
                const changed = Object.keys(change.after).filter(key => JSON.stringify(before?.[key]) !== JSON.stringify(change.after[key]));
                const pre = document.createElement('pre');
                pre.textContent = changed.map(key => `${key}\n  ${JSON.stringify(before?.[key] ?? null)} → ${JSON.stringify(change.after[key])}`).join('\n');
                details.appendChild(pre);
            });
            container.appendChild(details);
        }
        if (preview.changes.length > limit) {
            const more = document.createElement('p');
            more.textContent = text('energy.csv.limit', 'Les détails affichent les {count} premières lignes ; toutes les lignes sont validées.', { count: limit });
            container.appendChild(more);
        }
    }
    root.InstantServiceMeterCsvPreview = { render };
})(window);
