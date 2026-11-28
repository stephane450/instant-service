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

    function historyQuery({ view = 'active', meterId = '', from = '', to = '', offset = 0, limit = 50 } = {}) {
        const query = new URLSearchParams({ limit: String(limit), offset: String(offset) });
        if (view === 'active') query.set('active', 'true');
        if (view === 'unacknowledged') query.set('acknowledged', 'false');
        if (meterId) query.set('meter_id', meterId);
        const start = from ? new Date(from).getTime() : null;
        const end = to ? new Date(to).getTime() : null;
        if ((from && !Number.isFinite(start)) || (to && !Number.isFinite(end)) || (start !== null && end !== null && start > end)) throw new Error('Période invalide');
        if (start !== null) query.set('from_ms', String(start));
        if (end !== null) query.set('to_ms', String(end));
        return query.toString();
    }

    if (typeof module !== 'undefined' && module.exports) module.exports = { historyQuery };
    if (typeof document === 'undefined' || !document.getElementById('tab-alerts')) return;

    const element = (id) => document.getElementById(id);
    const text = (key, fallback) => window.InstantServiceI18n?.tr(key, {}, fallback) || fallback;
    const locale = () => window.InstantServiceI18n?.language || 'fr';
    const date = (value) => value == null ? '' : new Date(value).toLocaleString(locale());
    const icons = () => window.lucide?.createIcons();
    const pageSize = 50;
    let offset = 0;
    let rows = [];
    let meters = [];
    let canAcknowledge = false;
    let selected = null;
    let requestVersion = 0;
    let writing = false;

    async function request(url, method = 'GET', payload) {
        const response = await fetch(url, {
            method, credentials: 'include',
            ...(payload === undefined ? {} : { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(payload) }),
        });
        if (!response.ok) throw new Error(await response.text() || String(response.status));
        return response.json();
    }

    function status(id, message, error = false) {
        element(id).textContent = message;
        element(id).classList.toggle('error', error);
    }

    function cell(row, value, detail) {
        const node = document.createElement('td');
        node.textContent = value;
        if (detail) {
            const small = document.createElement('small');
            small.textContent = detail;
            node.append(small);
        }
        row.append(node);
        return node;
    }

    function button(icon, label, action) {
        const node = document.createElement('button');
        node.type = 'button';
        node.className = 'btn btn-secondary';
        node.title = label;
        node.setAttribute('aria-label', label);
        const image = document.createElement('i');
        image.dataset.lucide = icon;
        node.append(image);
        node.addEventListener('click', action);
        return node;
    }

    function reason(value) {
        const labels = {
            triggered: text('energy.alerts.triggered', 'Déclenchement'),
            returned_to_normal: text('energy.alerts.returned', 'Retour à la normale'),
            rule_changed: text('energy.alerts.changed', 'Règle modifiée'),
            meter_changed: text('energy.alerts.meterChanged', 'Source de mesure modifiée'),
            rule_disabled_or_removed: text('energy.alerts.removed', 'Règle désactivée ou supprimée'),
            acknowledged: text('energy.alerts.acknowledged', 'Acquittée'),
            period_ended: text('energy.alerts.periodEnded', 'Période terminée'),
            index_validated: text('energy.alerts.indexValidated', 'Nouvel index validé'),
        };
        return labels[value] || value || '';
    }

    function render() {
        element('energyAlertRows').replaceChildren();
        for (const occurrence of rows) {
            const row = document.createElement('tr');
            cell(row, date(occurrence.triggered_at_ms));
            cell(row, occurrence.meter_name);
            cell(row, occurrence.rule_name);
            cell(row, `${occurrence.trigger_value.toLocaleString(locale(), { maximumFractionDigits: 3 })} ${occurrence.unit}`, `${text('energy.alerts.threshold', 'Seuil')} : ${occurrence.threshold} ${occurrence.unit}`);
            cell(row, occurrence.active ? text('energy.alerts.active', 'En cours') : reason(occurrence.resolution_reason), date(occurrence.resolved_at_ms));
            cell(row, occurrence.acknowledged_at_ms == null ? text('energy.alerts.unacknowledged', 'À acquitter') : occurrence.acknowledged_by, date(occurrence.acknowledged_at_ms));
            const actions = cell(row, '');
            const commands = document.createElement('div');
            commands.className = 'energy-alert-actions';
            commands.append(button('history', text('energy.alerts.journal', 'Journal'), () => openOccurrence(occurrence)));
            if (canAcknowledge && occurrence.acknowledged_at_ms == null) commands.append(button('check', text('energy.alerts.acknowledge', 'Acquitter'), () => openOccurrence(occurrence)));
            if (canAcknowledge && occurrence.active && occurrence.metric === 'index_decrease') commands.append(button('list-checks', text('energy.alerts.validateIndex', 'Valider le nouvel index'), () => openOccurrence(occurrence)));
            actions.append(commands);
            element('energyAlertRows').append(row);
        }
        if (!rows.length) {
            const row = document.createElement('tr');
            cell(row, text('energy.alerts.empty', 'Aucune alerte')).colSpan = 7;
            element('energyAlertRows').append(row);
        }
        element('energyAlertsPrevious').disabled = offset === 0;
        element('energyAlertsNext').disabled = rows.length < pageSize;
        element('energyAlertsPage').textContent = `${text('energy.alerts.page', 'Page')} ${offset / pageSize + 1}`;
        icons();
    }

    async function load() {
        const version = ++requestVersion;
        status('energyAlertStatus', text('energy.alerts.loading', 'Chargement…'));
        try {
            const meterValue = element('energyAlertMeter').value.trim();
            const meter = meters.find((item) => item.id === meterValue || `${item.name} [${item.id}]` === meterValue);
            const query = historyQuery({ view: element('energyAlertView').value, meterId: meter?.id || meterValue, from: element('energyAlertFrom').value, to: element('energyAlertTo').value, offset, limit: pageSize });
            const [result, health] = await Promise.all([
                request(`/api/energy/alerts/history?${query}`), request('/api/energy/alerts/health'),
            ]);
            if (version !== requestVersion) return;
            rows = result;
            render();
            const warning = health.last_error
                ? text('energy.alerts.evaluationError', 'Évaluation interrompue : les résultats affichés peuvent être anciens.')
                : health.evaluation_enabled === false ? text('energy.alerts.evaluationDisabled', 'Évaluation désactivée : historique uniquement.')
                    : health.last_evaluated_at_ms == null ? text('energy.alerts.evaluationPending', 'Première évaluation en attente.')
                        : health.unavailable_rules?.length ? text('energy.alerts.dataMissing', 'Certaines règles manquent de données pour être évaluées.') : '';
            status('energyAlertStatus', warning, !!health.last_error);
        } catch (error) {
            if (version === requestVersion) status('energyAlertStatus', error.message, true);
        }
    }

    async function openOccurrence(occurrence) {
        selected = occurrence;
        element('energyAlertDialogTitle').textContent = `${occurrence.meter_name} · ${occurrence.rule_name}`;
        element('energyAlertJournal').replaceChildren();
        element('energyAlertComment').value = '';
        element('energyAlertAcknowledgement').hidden = !canAcknowledge || occurrence.acknowledged_at_ms != null;
        if (!element('energyAlertDialog').open) element('energyAlertDialog').showModal();
        status('energyAlertDialogStatus', text('energy.alerts.loading', 'Chargement…'));
        try {
            const journal = await request(`/api/energy/alerts/${encodeURIComponent(occurrence.id)}/journal`);
            if (selected?.id !== occurrence.id) return;
            const details = document.createElement('dl');
            const add = (label, value) => {
                const term = document.createElement('dt');
                const description = document.createElement('dd');
                term.textContent = label;
                description.textContent = value;
                details.append(term, description);
            };
            add(text('energy.alerts.triggered', 'Déclenchement'), date(occurrence.triggered_at_ms));
            add(text('energy.alerts.detected', 'Détection'), date(occurrence.detected_at_ms));
            add(text('energy.alerts.threshold', 'Seuil'), `${occurrence.threshold} ${occurrence.unit}`);
            add(text('energy.alerts.value', 'Valeur déclenchante'), `${occurrence.trigger_value} ${occurrence.unit}`);
            const list = document.createElement('ol');
            journal.forEach((transition) => {
                const item = document.createElement('li');
                item.textContent = [date(transition.timestamp_ms), reason(transition.kind), transition.actor, transition.comment].filter(Boolean).join(' · ');
                list.append(item);
            });
            element('energyAlertJournal').append(details, list);
            if (canAcknowledge && occurrence.active && occurrence.metric === 'index_decrease') {
                const validate = button('list-checks', text('energy.alerts.validateIndex', 'Valider le nouvel index'), async () => {
                    if (writing) return;
                    writing = true;
                    validate.disabled = true;
                    try {
                        const updated = await request(`/api/energy/alerts/${encodeURIComponent(occurrence.id)}/validate-index`, 'POST', { comment: element('energyAlertComment').value });
                        await openOccurrence(updated);
                        await load();
                        window.dispatchEvent(new Event('energy:alerts-changed'));
                    } catch (error) { status('energyAlertDialogStatus', error.message, true); }
                    finally { writing = false; validate.disabled = false; }
                });
                element('energyAlertJournal').append(validate);
                icons();
            }
            status('energyAlertDialogStatus', '');
        } catch (error) { status('energyAlertDialogStatus', error.message, true); }
    }

    element('energyAlertAcknowledgement').addEventListener('submit', async (event) => {
        event.preventDefault();
        if (!selected || writing) return;
        writing = true;
        const submit = event.currentTarget.querySelector('button');
        submit.disabled = true;
        try {
            const occurrence = await request(`/api/energy/alerts/${encodeURIComponent(selected.id)}/acknowledge`, 'POST', { comment: element('energyAlertComment').value });
            await openOccurrence(occurrence);
            await load();
            window.dispatchEvent(new Event('energy:alerts-changed'));
        } catch (error) { status('energyAlertDialogStatus', error.message, true); }
        finally { writing = false; submit.disabled = false; }
    });
    element('energyAlertDialogClose').addEventListener('click', () => element('energyAlertDialog').close());
    element('energyAlertDialog').addEventListener('close', () => { selected = null; });
    element('energyAlertFilters').addEventListener('submit', (event) => { event.preventDefault(); offset = 0; load(); });
    element('energyAlertView').addEventListener('change', () => { offset = 0; load(); });
    element('energyAlertsPrevious').addEventListener('click', () => { offset = Math.max(0, offset - pageSize); load(); });
    element('energyAlertsNext').addEventListener('click', () => { offset += pageSize; load(); });
    document.querySelector('[data-tab="alerts"]').addEventListener('click', load);
    window.addEventListener('instantservice:languagechange', () => { render(); if (selected) openOccurrence(selected); });
    setInterval(() => { if (element('tab-alerts').classList.contains('active')) load(); }, 30_000);
    Promise.all([request('/api/auth/me'), request('/api/energy/meters')]).then(([user, configured]) => {
        canAcknowledge = !user.must_change_password && (user.builtin_rights || []).includes('energy.acknowledge_alerts');
        meters = configured;
        meters.forEach((meter) => {
            const option = document.createElement('option');
            option.value = `${meter.name} [${meter.id}]`;
            element('energyAlertMeterOptions').append(option);
        });
        render();
    }).catch((error) => status('energyAlertStatus', error.message, true));
})();