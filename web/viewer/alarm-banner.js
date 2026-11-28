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
(function (root) {
    'use strict';

    const commonJs = typeof module !== 'undefined' && module.exports;
    const occurrence = commonJs ? require('../common/alarm-occurrence.js') : root.AlarmOccurrence;
    const columnSettings = commonJs ? require('./alarm-banner-columns.js') : root.AlarmBannerColumns;

    const defaults = {
        alarmState: 'follow', alarmSeverities: '', alarmPath: '', alarmQuery: '',
        alarmSortBy: 'priority', alarmSortDirection: 'desc', alarmScroll: true,
    };
    const sortOptions = [
        { value: 'priority', label: 'Priorité' },
        { value: 'activated_at', label: 'Déclenchement' },
        { value: 'timestamp', label: 'Dernier changement' },
        { value: 'severity', label: 'Gravité' },
        { value: 'label', label: 'Libellé' },
        { value: 'path', label: 'Chemin' },
    ];
    const textOrder = new Intl.Collator(undefined, { numeric: true, sensitivity: 'base' });

    function displayPath(path) {
        return path.map((part, index) => {
            if (part.startsWith('s:')) return `[${JSON.stringify(part.slice(2))}]`;
            if (part.startsWith('i:')) return `[${part.slice(2)}]`;
            if (/^\d+$/.test(part)) return `[${part}]`;
            return `${index ? '.' : ''}${part}`;
        }).join('');
    }

    function filterRows(rows, shape) {
        const state = shape.alarmState === 'normal' ? 'closed' : shape.alarmState ?? defaults.alarmState;
        const severities = new Set(String(shape.alarmSeverities ?? '').split(/\r?\n/)
            .map(value => value.trim()).filter(Boolean));
        const prefix = String(shape.alarmPath ?? '').trim();
        const query = String(shape.alarmQuery ?? '').trim().toLocaleLowerCase();
        const sortBy = sortOptions.some(option => option.value === shape.alarmSortBy)
            ? shape.alarmSortBy : defaults.alarmSortBy;
        const direction = shape.alarmSortDirection === 'asc' ? 1 : -1;
        const value = entry => {
            if (sortBy === 'path') return entry.path;
            if (sortBy === 'label') return entry.alarm.display_label ?? '';
            return entry.alarm[sortBy] ?? 0;
        };
        const compare = (a, b) => {
            const left = value(a);
            const right = value(b);
            const difference = typeof left === 'number' && typeof right === 'number'
                ? left - right : textOrder.compare(left, right);
            return direction * difference || b.alarm.timestamp - a.alarm.timestamp
                || textOrder.compare(a.path, b.path) || textOrder.compare(a.alarm.id ?? '', b.alarm.id ?? '');
        };
        return rows.map(alarm => ({ alarm, path: displayPath(alarm.path) }))
            .filter(({ alarm, path }) =>
                occurrence.matches(alarm, state)
                && (!severities.size || severities.has(alarm.severity))
                && (!prefix || path === prefix || path.startsWith(prefix + '.') || path.startsWith(prefix + '['))
                && (!query || [alarm.label, alarm.display_label, path].some(
                    value => String(value ?? '').toLocaleLowerCase().includes(query))))
            // En historique, garder l’ordre du serveur pour rester cohérent avec le curseur.
            .sort(state === 'closed' ? () => 0 : compare);
    }

    const stateLabels = {
        activePending: 'Active · non acquittée',
        activeAcknowledged: 'Active · acquittée',
        clearedPending: 'Disparue · non acquittée',
        closed: 'Clôturée',
    };

    function render(element, shape, state, rows, feed, allowed) {
        const doc = element.ownerDocument;
        const title = doc.createElement('div');
        title.className = 'alarm-banner-title';
        title.textContent = 'Alarmes';
        const visible = state === 'ready' ? filterRows(rows, shape) : [];
        if (!visible.length && state !== 'preview') {
            const status = doc.createElement('div');
            status.className = 'alarm-banner-status';
            status.setAttribute('role', 'status');
            status.textContent = {
                connecting: 'Connexion au flux d’alarmes…',
                historyLoading: 'Chargement de l’historique…',
                historyError: 'Historique des alarmes indisponible',
                disconnected: 'Flux d’alarmes déconnecté',
                ready: 'Aucune alarme pour ces filtres',
            }[state];
            element.replaceChildren(title, status);
            return;
        }

        const body = doc.createElement('div');
        const canScroll = shape.alarmScroll !== false;
        body.className = canScroll ? 'alarm-banner-body' : 'alarm-banner-body alarm-banner-body-static';
        if (canScroll) body.tabIndex = 0;
        body.setAttribute('aria-label', 'Liste des alarmes');
        const table = doc.createElement('table');
        const columns = columnSettings.normalize(shape.alarmColumns).filter(column => column.visible);
        // Les colonnes automatiques se partagent l’espace disponible après les largeurs fixées.
        if (columns.some(column => column.widthPx)) {
            const group = doc.createElement('colgroup');
            let fixedWidth = 0;
            let automatic = 0;
            for (const column of columns) {
                const col = doc.createElement('col');
                if (column.widthPx) {
                    col.style.width = column.widthPx + 'px';
                    fixedWidth += column.widthPx;
                } else {
                    automatic++;
                }
                group.append(col);
            }
            table.className = 'alarm-banner-fixed-columns';
            if (automatic) table.style.minWidth = fixedWidth + automatic * 80 + 'px';
            else table.style.width = fixedWidth + 'px';
            table.append(group);
        }
        const header = table.createTHead().insertRow();
        const locale = doc.documentElement?.lang || undefined;
        const formatters = columns.map(column => columnSettings.createFormatter(column, locale));
        for (const { id, title } of columns) {
            const cell = doc.createElement('th');
            cell.scope = 'col';
            cell.textContent = title || columnSettings.definitions.get(id).label;
            header.append(cell);
        }
        const tbody = table.createTBody();
        for (const entry of visible) {
            const row = tbody.insertRow();
            row.classList.toggle('alarm-banner-active', entry.alarm.active);
            columns.forEach(({ id }, index) => {
                const cell = row.insertCell();
                cell.setAttribute('data-alarm-column', id);
                if (id === 'acknowledge') {
                    occurrence.appendAction(cell, entry.alarm, feed, allowed, 'Acquitter');
                } else {
                    cell.textContent = id === 'state'
                        ? stateLabels[occurrence.stateKey(entry.alarm)] : formatters[index](entry);
                }
            });
        }
        body.append(table);
        // Conserve le défilement et le focus lorsqu’une mise à jour remplace le tableau.
        const previousBody = element.querySelector('.alarm-banner-body');
        const focused = previousBody && doc.activeElement === previousBody;
        element.replaceChildren(title, body);
        if (previousBody && canScroll) {
            body.scrollTop = previousBody.scrollTop;
            body.scrollLeft = previousBody.scrollLeft;
        }
        if (focused && canScroll) body.focus({ preventScroll: true });
    }

    // Une vue peut contenir plusieurs bandeaux qui partagent le même abonnement.
    function createLayer(feed) {
        let roots = new Set();
        const histories = new Map();
        let state = 'connecting';
        let rows = [];
        let allowed = false;
        let unsubscribe;

        function paint(element) {
            const shape = element.parentElement.__shape;
            render(element, shape, state, rows, feed, allowed);
        }

        // Un bandeau d’historique possède son propre curseur, indépendamment du flux direct.
        function mountHistory(element, shape) {
            const controls = element.ownerDocument.createElement('div');
            controls.className = 'alarm-history-controls';
            const history = root.AlarmHistory.create(controls, () => ({
                path: String(shape.alarmPath ?? '').trim(),
                search: String(shape.alarmQuery ?? '').trim(),
                severities: JSON.stringify(String(shape.alarmSeverities ?? '').split(/\r?\n/)
                    .map(value => value.trim()).filter(Boolean)),
            }), (state, rows) => {
                render(element, shape, state, rows, feed, false);
                element.append(controls);
            });
            histories.set(element, history);
            history.refresh();
        }

        return {
            setRoots(elements) {
                const previous = roots;
                const current = new Set(elements);
                for (const [element, history] of histories) {
                    if (!current.has(element)) {
                        history.stop();
                        histories.delete(element);
                    }
                }
                roots = new Set();
                for (const element of current) {
                    const shape = element.parentElement.__shape;
                    if (!['closed', 'normal'].includes(shape.alarmState)) roots.add(element);
                    else if (!histories.has(element)) mountHistory(element, shape);
                }
                if (!roots.size) {
                    unsubscribe?.();
                    unsubscribe = undefined;
                    state = 'connecting';
                    rows = [];
                } else if (!unsubscribe) {
                    unsubscribe = feed.subscribe((nextState, nextRows, canAcknowledge) => {
                        allowed = canAcknowledge;
                        state = nextState;
                        rows = nextRows;
                        roots.forEach(paint);
                    });
                } else {
                    for (const element of roots) {
                        if (!previous.has(element)) paint(element);
                    }
                }
            },
        };
    }

    const api = { defaults, sortOptions, filterRows, render, createLayer };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    else root.AlarmBanner = api;
})(typeof window !== 'undefined' ? window : globalThis);
