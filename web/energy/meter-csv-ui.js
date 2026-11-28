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
/* Contrôleur de l’atelier CSV. Le texte édité constitue le brouillon ; toute modification
 * invalide l’aperçu. L’application renvoie le texte validé avec sa révision. */
(function (root) {
    'use strict';
    function create({ text, getVisible, getSelected, getUsages, getLocations, locationPath, reload }) {
        const get = id => document.getElementById(id);
        const csv = root.InstantServiceMeterCsv;
        const dialog = get('meterCsvDialog');
        const input = get('meterCsvText');
        const status = get('meterCsvStatus');
        const review = get('meterCsvPreview');
        const apply = get('meterCsvApply');
        const report = get('meterCsvReport');
        let preview = null;
        let validatedText = '';
        let generation = 0;
        let busy = false;
        function invalidate() {
            generation++;
            preview = null; validatedText = '';
            apply.disabled = true; report.disabled = true;
            review.replaceChildren(); status.textContent = '';
            status.className = '';
        }
        function setBusy(value) {
            busy = value;
            dialog.setAttribute('aria-busy', String(value));
            dialog.querySelectorAll('button, textarea, input').forEach(control => { control.disabled = value; });
            if (!value) { apply.disabled = !preview?.valid; report.disabled = !preview?.diagnostics.length; }
        }
        async function request(action, payload) {
            const response = await fetch(`/api/energy/meters/csv/${action}`, {
                method: 'POST', credentials: 'include',
                headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload),
            });
            if (!response.ok) throw new Error(await response.text());
            return response.json();
        }
        get('meterCsvOpen').addEventListener('click', () => {
            dialog.showModal(); input.focus();
        });
        get('meterCsvClose').addEventListener('click', () => dialog.close());
        dialog.addEventListener('cancel', event => { if (busy) event.preventDefault(); });
        input.addEventListener('input', invalidate);
        const createUsages = get('meterCsvCreateUsages');
        createUsages.addEventListener('change', () => {
            if (input.value.trim()) return validate();
            invalidate();
        });
        get('meterCsvFile').addEventListener('change', async event => {
            invalidate();
            const file = event.target.files[0];
            if (!file) return;
            const current = generation;
            try {
                // Le décodage strict refuse les encodages invalides sans remplacer silencieusement les octets.
                const value = new TextDecoder('utf-8', { fatal: true }).decode(await file.arrayBuffer());
                if (current !== generation) return;
                input.value = value;
            } catch (error) {
                if (current === generation) status.textContent = `CSV_ENCODING: ${error.message}`;
            }
        });
        async function validate() {
            if (busy) return;
            invalidate();
            const current = generation;
            const value = input.value;
            setBusy(true);
            try {
                const result = await request('preview', { csv: value, create_missing_usages: createUsages.checked });
                if (current !== generation) return;
                preview = result; validatedText = value;
                root.InstantServiceMeterCsvPreview.render(review, result, text, createUsages.checked);
                const errors = result.diagnostics.filter(d => d.level === 'error');
                status.className = result.valid ? 'is-success' : '';
                status.textContent = result.valid
                    ? text('energy.csv.ready', 'Tout est OK, vous pouvez appliquer l’import. Rien n’a encore été enregistré.')
                    : text('energy.csv.blocked', 'Import bloqué : {count} erreur(s). Première erreur : ligne {line}, {column} — {message}.', {
                        count: errors.length, line: errors[0]?.line ?? '', column: errors[0]?.column ?? '', message: errors[0]?.message ?? '',
                    });
            } catch (error) { status.textContent = error.message; }
            finally { setBusy(false); }
        }
        get('meterCsvValidate').addEventListener('click', validate);
        apply.addEventListener('click', async () => {
            if (busy || !preview?.valid || input.value !== validatedText) return;
            status.className = '';
            setBusy(true);
            try {
                const result = await request('apply', { csv: validatedText, expected_revision: preview.revision, create_missing_usages: createUsages.checked });
                preview = null; // Un échec de validation impose également de recalculer explicitement l’aperçu.
                if (!result.valid) {
                    preview = result;
                    root.InstantServiceMeterCsvPreview.render(review, result, text, createUsages.checked);
                    status.textContent = text('energy.csv.invalid', 'Import refusé : corrigez les erreurs et recalculez l’aperçu.');
                } else {
                    await reload();
                    dialog.close(); invalidate();
                    get('meterCsvTransferStatus').textContent = text('energy.csv.applied', 'Import appliqué.');
                }
            } catch (error) { preview = null; status.textContent = error.message; }
            finally { setBusy(false); }
        });
        report.addEventListener('click', () => { if (preview) csv.download('energy-erreurs.csv', csv.report(preview.diagnostics)); });
        get('meterCsvTemplate').addEventListener('click', () => csv.download('energy-modele.csv', csv.template()));
        async function exportMeters(clipboard) {
            const output = get('meterCsvTransferStatus');
            output.textContent = '';
            try {
                const scope = get('meterCsvScope').value;
                const ids = scope === 'all' ? undefined : scope === 'filtered' ? getVisible().map(m => m.id) : getSelected();
                if (ids && !ids.length) throw new Error(text('energy.csv.emptySelection', 'Aucun compteur dans ce périmètre.'));
                const result = await request('export', { ids, include_ancestors: get('meterCsvAncestors').checked, clipboard });
                if (clipboard) await navigator.clipboard.writeText(result.csv);
                else csv.download('energy-compteurs.csv', result.csv);
                output.textContent = text('energy.csv.exported', 'Export terminé. Parents extérieurs au périmètre : {count}.', { count: result.external_parents });
            } catch (error) { output.textContent = error.message; }
        }
        get('meterCsvExport').addEventListener('click', () => exportMeters(false));
        get('meterCsvCopy').addEventListener('click', () => exportMeters(true));
        get('meterCsvReferences').addEventListener('click', () => {
            csv.download('energy-usages.csv', csv.stringify([['id', 'name'], ...getUsages().map(u => [u.id, u.name])]));
            csv.download('energy-localisations.csv', csv.stringify([['id', 'name', 'path'], ...getLocations().map(l => [l.id, l.name, locationPath(l.id)])]));
        });
        // Une édition locale invalide l’aperçu ; les révisions serveur couvrent aussi les autres clients.
        return { invalidate };
    }
    root.InstantServiceMeterCsvUi = { create };
})(window);
