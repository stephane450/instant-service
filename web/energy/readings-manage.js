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
/* Contrôleur de saisie et suppression : état des actions, droits et concurrence.
 * L'API gère HTTP, la vue gère l'aperçu et le contrôleur principal recharge la liste.
 * Les droits affichés ne remplacent jamais les contrôles d'autorisation du serveur. */
(function () {
    'use strict';
    window.EnergyReadingsManage = {
        create(api, context) {
            const el = id => document.getElementById(id);
            const previewView = window.EnergyReadingsDeletePreview.create();
            let rights = {};
            let busy = false;
            let preview = null;
            let generation = 0;
            const fields = ['readingsAddDate', 'readingsAddValue', 'readingsAddType', 'readingsAddQuality',
                'readingsAddSave', 'readingsDeleteReason', 'readingsDeletePreview'];
            function invalidate() {
                // Invalider aussi les réponses d'aperçus encore en vol.
                generation++;
                preview = null;
                el('readingsDeleteConfirm').disabled = true;
                previewView.clear();
            }
            function setBusy(value) {
                busy = value;
                fields.forEach(id => { el(id).disabled = value; });
                updateDeleteConfirm();
            }
            function updateDeleteConfirm() {
                el('readingsDeleteConfirm').disabled = busy || !rights.can_edit || !preview
                    || !el('readingsDeleteReason').value.trim();
            }
            function selection() {
                const meter = context.meter();
                const from = new Date(el('readingsFrom').value).getTime();
                const to = new Date(el('readingsTo').value).getTime();
                if (!meter) throw new Error('Sélectionnez un compteur.');
                if (!Number.isFinite(from) || !Number.isFinite(to) || from < 0 || from >= to) throw new Error('Période invalide : la fin doit être après le début.');
                return { meter, from, to };
            }
            el('readingsDeleteReason').addEventListener('input', invalidate);
            el('readingsAddForm').addEventListener('submit', async event => {
                event.preventDefault();
                if (busy || !rights.can_import) return;
                const meter = context.meter();
                const date = new Date(el('readingsAddDate').value);
                if (!meter || !Number.isFinite(date.getTime())) { context.message('Sélectionnez un compteur et une date valide.'); return; }
                const payload = { timestamp: date.toISOString(), value: el('readingsAddValue').value,
                    value_type: el('readingsAddType').value, quality: el('readingsAddQuality').value };
                invalidate();
                context.busy(true);
                try {
                    const result = await api.add(meter, payload);
                    const refreshed = result.state === 'committed' ? await context.refresh?.() : true;
                    context.message(result.message + (result.diagnostics?.length ? ' ' + result.diagnostics.map(d => d.message).join(' ') : '')
                        + (refreshed === false ? ' Le tableau n’a pas pu être actualisé ; cliquez sur Consulter.' : ''));
                } catch (error) {
                    invalidate();
                    context.message(error.status ? error.message : 'Réponse non reçue. Vérifiez les relevés avant toute nouvelle tentative.');
                } finally { context.busy(false); }
            });
            el('readingsDeletePreview').addEventListener('click', async () => {
                if (busy || !rights.can_edit) return;
                invalidate();
                const token = generation;
                try {
                    const snapshot = selection();
                    const result = await api.deletePeriod(snapshot.meter, { from: snapshot.from, to: snapshot.to });
                    if (token !== generation) return;
                    if (result.state === 'preview' && result.count > 0) preview = { ...snapshot, token: result.token, reason: el('readingsDeleteReason').value };
                    previewView.render(result, snapshot, context.meterLabel?.());
                    updateDeleteConfirm();
                } catch (error) { if (token === generation) context.message(error.message); }
            });
            el('readingsDeleteConfirm').addEventListener('click', async () => {
                if (busy || !rights.can_edit || !preview) return;
                let current;
                try { current = selection(); } catch (error) { invalidate(); context.message(error.message); return; }
                const snapshot = preview;
                const reason = el('readingsDeleteReason').value.trim();
                // Vérifier les valeurs réelles, même si un changement programmé
                // n'a pas déclenché l'événement input qui invalide l'aperçu.
                if (current.meter !== snapshot.meter || current.from !== snapshot.from || current.to !== snapshot.to || el('readingsDeleteReason').value !== snapshot.reason) {
                    invalidate(); context.message('Prévisualisez à nouveau la suppression.'); return;
                }
                if (!reason) { context.message('Saisissez un motif puis prévisualisez à nouveau.'); return; }
                invalidate();
                context.busy(true);
                try {
                    const result = await api.deletePeriod(snapshot.meter, { from: snapshot.from, to: snapshot.to, token: snapshot.token, reason });
                    const refreshed = result.state === 'committed' ? await context.refresh?.() : true;
                    context.message(result.message + (refreshed === false ? ' Le tableau n’a pas pu être actualisé ; cliquez sur Consulter.' : ''));
                } catch (error) {
                    invalidate(); context.message(error.status ? error.message : 'Résultat non confirmé. Vérifiez les relevés avant toute nouvelle tentative.');
                } finally { context.busy(false); }
            });
            return {
                invalidate, setBusy,
                setPermissions(value) {
                    rights = value;
                    el('readingsAdd').hidden = !rights.can_import;
                    el('readingsDelete').hidden = !rights.can_edit;
                    invalidate();
                },
            };
        },
    };
}());
