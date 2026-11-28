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
/* Affichage et filtres des occurrences dans l’explorateur de contexte. */
(function () {
    'use strict';

    function init(feed, tr) {
        const get = id => document.getElementById(id);
        const tabs = [get('contextTab'), get('alarmsTab')];
        const panels = [get('contextPanel'), get('alarmsPanel')];
        const search = get('alarmSearch');
        const state = get('alarmState');
        const severity = get('alarmSeverity');
        const status = get('alarmStatus');
        let rows = [];
        let canAcknowledge = false;
        const occurrence = window.AlarmOccurrence;
        let connection = 'connecting';
        let unsubscribe;
        let selectedSeverity = '';
        let historyRows = [];
        let historyState = 'historyLoading';
        const historyControls = get('alarmHistoryControls');
        const history = window.AlarmHistory.create(historyControls, () => ({
            search: search.value.trim(),
            severities: JSON.stringify(selectedSeverity ? [selectedSeverity.slice('severity:'.length)] : []),
        }), (nextState, alarms) => {
            historyState = nextState;
            historyRows = alarms;
            render();
        });

        function render() {
            if (panels[1].hidden) return;
            // Propose les gravités du flux entier, même si le filtre courant masque certaines lignes.
            const archived = state.value === 'closed';
            const shown = archived ? historyRows : rows;
            const shownState = archived ? historyState : connection;
            const levels = new Set([...rows, ...shown].map(alarm => alarm.severity));
            if (selectedSeverity) levels.add(selectedSeverity.slice('severity:'.length));
            severity.replaceChildren(new Option(tr('alarmAllSeverities'), ''));
            for (const level of [...levels].sort()) severity.add(new Option(level || '—', `severity:${level}`));
            severity.value = selectedSeverity;

            const query = search.value.trim().toLocaleLowerCase();
            const fragment = document.createDocumentFragment();
            let count = 0;
            for (const alarm of shown) {
                const path = window.ContextDebugPaths.displayPath(alarm.path);
                if (!occurrence.matches(alarm, state.value)) continue;
                if (severity.value && severity.value !== `severity:${alarm.severity}`) continue;
                if (query && ![path, alarm.label, alarm.display_label].some(
                    text => text.toLocaleLowerCase().includes(query)
                )) continue;

                const row = document.createElement('tr');
                row.classList.toggle('active-alarm', alarm.active);
                const time = window.ContextDebugValues.formatValue({
                    value: alarm.timestamp, value_format: 'unix_microseconds',
                }, tr, document.documentElement.lang);
                for (const value of [
                    tr(occurrence.stateKey(alarm)),
                    alarm.display_label, path, alarm.severity, alarm.priority, time.text,
                ]) {
                    row.insertCell().textContent = value;
                }
                occurrence.appendAction(row.insertCell(), alarm, feed, canAcknowledge && !archived, tr('alarmAcknowledge'));
                fragment.append(row);
                count++;
            }
            get('alarmRows').replaceChildren(fragment);
            if (shownState === 'ready') {
                status.textContent = tr(count ? 'alarmCount' : 'alarmEmpty', { count, total: shown.length });
            } else {
                status.textContent = tr(shownState === 'historyError' ? 'alarmHistoryError'
                    : shownState === 'disconnected' ? 'alarmError' : 'loading');
            }
        }

        function stop() {
            history.stop();
            unsubscribe?.();
            unsubscribe = undefined;
            connection = 'connecting';
            rows = [];
        }

        function updateSubscription() {
            if (panels[1].hidden || document.hidden) {
                stop();
                return;
            }
            if (!unsubscribe && state.value === 'closed') history.refresh();
            if (unsubscribe) return;
            unsubscribe = feed.subscribe((state, alarms, allowed) => {
                canAcknowledge = allowed;
                connection = state;
                rows = alarms.sort((a, b) => Number(b.active) - Number(a.active)
                    || b.priority - a.priority || b.timestamp - a.timestamp
                    || JSON.stringify(a.path).localeCompare(JSON.stringify(b.path)));
                render();
            });
        }

        function select(index) {
            tabs.forEach((tab, i) => {
                tab.setAttribute('aria-selected', String(i === index));
                tab.tabIndex = i === index ? 0 : -1;
                panels[i].hidden = i !== index;
            });
            render();
            updateSubscription();
        }

        tabs.forEach((tab, index) => {
            tab.addEventListener('click', () => select(index));
            tab.addEventListener('keydown', event => {
                const target = { ArrowLeft: 1 - index, ArrowRight: 1 - index, Home: 0, End: 1 }[event.key];
                if (target === undefined) return;
                event.preventDefault();
                select(target);
                tabs[target].focus();
            });
        });
        tabs[1].disabled = false;
        search.addEventListener('input', () => {
            if (state.value === 'closed') history.refresh(250);
            else render();
        });
        state.addEventListener('change', () => {
            historyControls.hidden = state.value !== 'closed';
            if (state.value === 'closed') history.refresh();
            else {
                history.stop();
                render();
            }
        });
        severity.addEventListener('change', () => {
            selectedSeverity = severity.value;
            if (state.value === 'closed') history.refresh();
            else render();
        });
        document.addEventListener('visibilitychange', updateSubscription);
        window.addEventListener('instantservice:languagechange', render);
        window.addEventListener('pagehide', stop);
        window.addEventListener('pageshow', event => {
            if (event.persisted) updateSubscription();
        });
    }

    window.ContextDebugAlarms = { init };
})();
