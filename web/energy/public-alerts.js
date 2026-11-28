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

    function formatAlert(event, text, locale) {
        return text('energy.public.alert', '{meter} — {rule} : {rate} {unit} (seuil de déclenchement : {threshold} {unit})', {
            meter: event.meter_name, rule: event.rule_name,
            rate: (event.trigger_value ?? event.current_rate).toLocaleString(locale, { maximumFractionDigits: 1 }),
            unit: event.unit_per_hour, threshold: event.threshold.toLocaleString(locale, { maximumFractionDigits: 1 }),
        });
    }

    function formatSummary(activeCount, warning, text, locale) {
        const summary = activeCount === 0 ? text('energy.public.alerts.none', 'Aucune alerte en cours')
            : activeCount === 1 ? text('energy.public.alerts.one', '1 alerte en cours')
                : text('energy.public.alerts.many', '{count} alertes en cours', { count: activeCount.toLocaleString(locale) });
        return warning && activeCount > 0 ? `${summary} · ${warning}` : warning || summary;
    }

    if (typeof module !== 'undefined' && module.exports) module.exports = { formatAlert, formatSummary };
    if (typeof window === 'undefined') return;

    window.InstantServicePublicAlerts = function ({ text, locale }) {
        const element = (id) => document.getElementById(id);
        const dialog = element('publicAlertsDialog');
        const tabs = Array.from(dialog.querySelectorAll('[data-alert-view]'));
        const pageSize = 30;
        const date = (timestamp) => timestamp == null ? '' : new Date(timestamp).toLocaleString(locale());
        let view = 'active';
        let offset = 0;
        let events = [];
        let total = 0;
        let activeCount = 0;
        let bannerVersion = 0;
        let panelVersion = 0;

        async function request(query) {
            const response = await fetch(`/api/energy/alerts/public?${query}`, { credentials: 'include' });
            if (!response.ok) throw new Error(text('energy.public.alerts.unavailable', 'Alertes indisponibles'));
            const data = await response.json();
            if (!Array.isArray(data.events) || !Number.isFinite(data.active_count) || !Number.isFinite(data.total)) throw new Error(text('energy.public.alerts.unavailable', 'Alertes indisponibles'));
            return data;
        }

        function healthWarning(health) {
            if (!health?.available) return text('energy.alerts.evaluationError', 'Évaluation interrompue : les résultats affichés peuvent être anciens.');
            if (!health.evaluation_enabled) return text('energy.alerts.evaluationDisabled', 'Évaluation désactivée : historique uniquement.');
            if (health.last_evaluated_at_ms == null) return text('energy.alerts.evaluationPending', 'Première évaluation en attente.');
            if (health.unavailable_rule_count) return text('energy.alerts.dataMissing', 'Certaines règles manquent de données pour être évaluées.');
            return '';
        }

        function renderBanner(health, unavailable = false) {
            const warning = unavailable ? text('energy.public.alerts.unavailable', 'Alertes indisponibles') : healthWarning(health);
            element('publicAlertSummary').textContent = formatSummary(unavailable ? 0 : activeCount, warning, text, locale());
            element('publicAlerts').classList.toggle('is-warning', activeCount > 0);
            element('publicAlerts').classList.toggle('is-unavailable', unavailable || !health?.available);
        }

        function resolution(reason) {
            const labels = {
                returned_to_normal: text('energy.alerts.returned', 'Retour à la normale'),
                rule_changed: text('energy.alerts.changed', 'Règle modifiée'),
                period_ended: text('energy.alerts.periodEnded', 'Période terminée'),
                index_validated: text('energy.alerts.indexValidated', 'Nouvel index validé'),
                meter_changed: text('energy.alerts.meterChanged', 'Source de mesure modifiée'),
                rule_disabled_or_removed: text('energy.alerts.removed', 'Règle désactivée ou supprimée'),
            };
            return labels[reason] || text('energy.public.alerts.ended', 'Terminée');
        }

        function renderEvents() {
            const results = element('publicAlertResults');
            results.replaceChildren();
            if (!events.length) {
                const empty = document.createElement('p');
                empty.textContent = text('energy.alerts.empty', 'Aucune alerte');
                results.append(empty);
            }
            for (const event of events) {
                const entry = document.createElement('details');
                entry.className = 'public-alert-entry';
                const heading = document.createElement('summary');
                const name = document.createElement('span');
                const subtitle = document.createElement('small');
                name.textContent = `${event.meter_name} · ${event.rule_name}`;
                subtitle.textContent = `${date(event.triggered_at_ms)} · ${event.active ? text('energy.alerts.active', 'En cours') : resolution(event.resolution_reason)}`;
                const disclosure = document.createElement('i');
                disclosure.dataset.lucide = 'chevron-down';
                disclosure.setAttribute('aria-hidden', 'true');
                heading.append(name, subtitle, disclosure);
                const explanation = document.createElement('p');
                explanation.textContent = formatAlert(event, text, locale());
                const details = document.createElement('dl');
                const add = (label, value) => {
                    const term = document.createElement('dt');
                    const description = document.createElement('dd');
                    term.textContent = label;
                    description.textContent = value;
                    details.append(term, description);
                };
                add(text('energy.alerts.triggered', 'Déclenchement'), date(event.triggered_at_ms));
                if (event.detected_at_ms != null) add(text('energy.alerts.detected', 'Détection'), date(event.detected_at_ms));
                if (event.resolved_at_ms != null) add(text('energy.public.alerts.end', 'Fin'), date(event.resolved_at_ms));
                add(text('energy.alerts.acknowledgement', 'Acquittement'), event.acknowledged ? text('energy.alerts.acknowledged', 'Acquittée') : text('energy.alerts.unacknowledged', 'À acquitter'));
                entry.append(heading, explanation, details);
                results.append(entry);
            }
            element('publicAlertsPrevious').disabled = offset === 0;
            element('publicAlertsNext').disabled = offset + pageSize >= total;
            element('publicAlertsPage').textContent = `${text('energy.alerts.page', 'Page')} ${offset / pageSize + 1}`;
            window.lucide?.createIcons();
        }

        async function loadPanel() {
            const version = ++panelVersion;
            const query = new URLSearchParams({ limit: String(pageSize), offset: String(offset) });
            if (view === 'active') query.set('active', 'true');
            else if (element('publicAlertsHistoryPeriod').value !== 'all') query.set('from_ms', String(Date.now() - Number(element('publicAlertsHistoryPeriod').value) * 86400000));
            element('publicAlertResults').setAttribute('aria-busy', 'true');
            element('publicAlertPanelStatus').textContent = text('energy.alerts.loading', 'Chargement…');
            try {
                const data = await request(query);
                if (version !== panelVersion) return;
                events = data.events;
                total = data.total;
                activeCount = data.active_count;
                renderEvents();
                renderBanner(data.health);
                element('publicAlertPanelStatus').textContent = healthWarning(data.health);
                element('publicAlertPanelStatus').classList.toggle('error', !data.health?.available);
            } catch (error) {
                if (version !== panelVersion) return;
                renderBanner(null, true);
                element('publicAlertPanelStatus').textContent = error.message;
                element('publicAlertPanelStatus').classList.add('error');
            } finally {
                if (version === panelVersion) element('publicAlertResults').setAttribute('aria-busy', 'false');
            }
        }

        async function refresh() {
            const version = ++bannerVersion;
            try {
                const data = await request(new URLSearchParams({ active: 'true', limit: '1' }));
                if (version !== bannerVersion) return;
                activeCount = data.active_count;
                renderBanner(data.health);
                if (dialog.open) await loadPanel();
            } catch (error) { if (version === bannerVersion) renderBanner(null, true); }
        }

        function selectView(tab) {
            view = tab.dataset.alertView;
            offset = 0;
            events = [];
            element('publicAlertResults').replaceChildren();
            tabs.forEach((item) => { item.setAttribute('aria-selected', String(item === tab)); item.tabIndex = item === tab ? 0 : -1; });
            element('publicAlertResults').setAttribute('aria-labelledby', tab.id);
            element('publicAlertsPeriodField').hidden = view !== 'history';
            loadPanel();
        }

        tabs.forEach((tab, index) => {
            tab.addEventListener('click', () => selectView(tab));
            tab.addEventListener('keydown', (event) => {
                const next = event.key === 'ArrowRight' ? tabs[(index + 1) % tabs.length]
                    : event.key === 'ArrowLeft' ? tabs[(index + tabs.length - 1) % tabs.length]
                        : event.key === 'Home' ? tabs[0] : event.key === 'End' ? tabs[tabs.length - 1] : null;
                if (next) { event.preventDefault(); next.focus(); selectView(next); }
            });
        });
        element('publicAlertsOpen').addEventListener('click', () => { dialog.showModal(); loadPanel(); });
        element('publicAlertsClose').addEventListener('click', () => dialog.close());
        dialog.addEventListener('close', () => { panelVersion += 1; });
        element('publicAlertsHistoryPeriod').addEventListener('change', () => { offset = 0; loadPanel(); });
        element('publicAlertsPrevious').addEventListener('click', () => { offset = Math.max(0, offset - pageSize); loadPanel(); });
        element('publicAlertsNext').addEventListener('click', () => { offset += pageSize; loadPanel(); });
        window.lucide?.createIcons();
        return { refresh };
    };
})();