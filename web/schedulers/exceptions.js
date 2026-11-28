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
(() => {
    'use strict';

    const section = document.getElementById('scheduleExceptions');
    const dialog = document.getElementById('exceptionsDialog');
    const list = document.getElementById('exceptionsList');
    const editor = document.getElementById('exceptionFields');
    const form = document.getElementById('exceptionsForm');
    const manage = document.getElementById('manageExceptions');
    const save = document.getElementById('saveExceptions');
    const cancel = document.getElementById('cancelExceptions');
    const add = document.getElementById('addException');
    const error = document.getElementById('exceptionFormError');
    const labels = {
        "title": "Exceptions horaires",
        "hint": "Lorsqu’elles se chevauchent, la priorité 1 est la plus forte. À priorité égale, la première exception active l’emporte.",
        "manage": "Modifier les exceptions",
        "empty": "Aucune exception configurée.",
        "add": "Ajouter une exception",
        "save": "Enregistrer",
        "saved": "Exceptions enregistrées.",
        "period": "Période datée",
        "holidays": "Jours du calendrier Holidays associé",
        "calendar": "Calendrier",
        "start": "Du",
        "end": "Au",
        "priority": "Priorité",
        "exception": "Exception",
        "time": "Heure",
        "state": "État",
        "release": "Rendre la main",
        "addTransition": "Ajouter une transition",
        "remove": "Retirer",
        "removeTransition": "Retirer cette transition",
        "removeException": "Retirer cette exception",
        "sameTime": "Deux transitions ont la même heure.",
        "invalidRange": "La date de fin précède la date de début.",
        "invalidTransitions": "Ajoutez au moins une transition.",
        "up": "Monter",
        "down": "Descendre",
        "effectivePeriod": "Période de validité",
        "calendarEntries": "Calendrier local ({count} règles)",
        "calendarId": "Instance Calendar distante",
        "calendarNote": "Laissez vide pour intégrer les dates aux exceptions. Une instance cible un Calendar existant.",
        "comparisonMatch": "Concordance au {time} · état {local}",
        "comparisonMismatch": "Divergence au {time} · local {local} / automate {remote}",
        "clockReport": "Serveur {server} · automate {device} · écart {difference} s (lecture {duration} ms). Un autre fuseau horaire peut expliquer cet écart.",
        "priorityLabel": "Priorité {priority}"
    };
    const text = (key, vars) => schedulerText('scheduler.exceptions.' + key, labels[key], vars);
    const effectiveStart = document.getElementById('exceptionEffectiveStart');
    const effectiveEnd = document.getElementById('exceptionEffectiveEnd');
    const periodSummary = document.getElementById('exceptionsEffectivePeriod');
    const comparison = document.getElementById('bacnetComparison');
    const compareClock = document.getElementById('compareBacnetClock');
    const clockReport = document.getElementById('bacnetClockReport');
    let clockScheduler;
    let source;
    let opened;
    let busy = false;

    function element(tag, value = '', className = '') {
        const node = document.createElement(tag);
        node.textContent = value;
        node.className = className;
        return node;
    }

    function button(label, action, accessibleLabel = label) {
        const node = element('button', label, 'btn btn-secondary');
        node.type = 'button';
        node.setAttribute('aria-label', accessibleLabel);
        node.addEventListener('click', action);
        return node;
    }

    function label(name, control) {
        const node = element('label');
        node.append(element('span', name), control);
        return node;
    }

    function input(type, value = '') {
        const node = element('input');
        node.type = type;
        node.value = value;
        node.required = true;
        return node;
    }

    function select(options, value) {
        const node = element('select');
        for (const [key, caption] of options) {
            const option = element('option', caption);
            option.value = key;
            node.append(option);
        }
        node.value = value;
        return node;
    }

    function render(name, schedule, editable) {
        source = name ? { name, schedule } : null;
        section.hidden = !source;
        manage.hidden = !editable;
        list.replaceChildren();
        const exceptions = schedule?.exceptions || [];
        document.getElementById('exceptionsEmpty').hidden = exceptions.length !== 0;

        const period = schedule?.effective_period;
        periodSummary.hidden = !period?.start && !period?.end;
        periodSummary.textContent = periodSummary.hidden ? '' :
            text('effectivePeriod') + ' · ' + (period.start || '…') + ' → ' + (period.end || '…');
        for (const { calendar, priority, transitions } of exceptions) {
            const card = element('li');
            const dates = calendar.type === 'holidays'
                ? text('holidays')
                : calendar.type === 'calendar'
                    ? calendar.calendar.name || text('calendarEntries', { count: calendar.calendar.entries.length })
                    : calendar.start === calendar.end ? calendar.start : calendar.start + ' → ' + calendar.end;
            const heading = element('div', '', 'exception-summary');
            heading.append(element('strong', dates), element('span', text('priorityLabel', { priority }), 'exception-priority'));
            const timeline = element('ul', '', 'exception-timeline');
            for (const { time, state } of transitions) {
                const stateName = state === null
                    ? text('release')
                    : schedule.states?.find(item => item.value === state)?.name ?? String(state);
                const row = element('li');
                row.append(element('time', time), element('span', stateName));
                timeline.append(row);
            }
            card.append(heading, timeline);
            list.append(card);
        }
    }

    function updateRuleOrder() {
        Array.from(editor.children).forEach((field, index, rules) => {
            field.querySelector('legend').textContent = text('exception') + ' ' + (index + 1);
            field.querySelector('.exception-up').disabled = index === 0;
            field.querySelector('.exception-down').disabled = index === rules.length - 1;
        });
    }

    function appendException(exception = {}) {
        const field = element('fieldset', '', 'exception-rule');
        const legend = element('legend', text('exception'));
        const imported = exception.calendar?.type === 'calendar' ? exception.calendar.calendar : null;
        const calendars = [['date_range', text('period')], ['holidays', text('holidays')]];
        if (imported) calendars.push(['calendar', text('calendarEntries', { count: imported.entries.length })]);
        const calendar = select(calendars, exception.calendar?.type || 'date_range');
        const instance = input('number', imported?.name.match(/^calendar:(\d+)$/)?.[1] || '');
        instance.required = false;
        instance.min = 0;
        instance.max = 4194302;
        const calendarDetails = element('div', '', 'exception-calendar');
        calendarDetails.append(label(text('calendarId'), instance), element('p', text('calendarNote')));
        const priority = input('number', exception.priority ?? 8);
        priority.min = 1;
        priority.max = 16;
        const start = input('date', exception.calendar?.start);
        const end = input('date', exception.calendar?.end);
        const dates = element('div', '', 'exception-grid');
        dates.append(label(text('start'), start), label(text('end'), end));
        const updateDates = () => {
            calendarDetails.hidden = calendar.value !== 'calendar';
            instance.disabled = calendarDetails.hidden;
            dates.hidden = calendar.value !== 'date_range';
            start.disabled = end.disabled = dates.hidden;
        };
        calendar.addEventListener('change', updateDates);
        updateDates();
        const header = element('div', '', 'exception-grid');
        header.append(label(text('calendar'), calendar), label(text('priority'), priority));
        const rows = element('div', '', 'exception-transition-list');
        function appendTransition(transition = { time: '', state: null }) {
            const row = element('div', '', 'exception-transition');
            const time = input('time', transition.time);
            time.step = '0.01';
            const options = [['', text('release')], ...(opened.schedule.states || []).map(state => [String(state.value), state.name])];
            if (transition.state !== null && !options.some(([value]) => value === String(transition.state))) {
                options.push([String(transition.state), String(transition.state)]);
            }
            const value = select(options, transition.state === null ? '' : String(transition.state));
            row.append(label(text('time'), time), label(text('state'), value),
                button(text('remove'), () => row.remove(), text('removeTransition')));
            rows.append(row);
            return time;
        }
        for (const transition of exception.transitions || [{ time: '00:00:00', state: null }]) {
            appendTransition(transition);
        }
        const actions = element('div', '', 'exceptions-actions');
        const up = button(text('up'), () => {
            editor.insertBefore(field, field.previousElementSibling);
            updateRuleOrder();
            calendar.focus();
        });
        up.classList.add('exception-up');
        const down = button(text('down'), () => {
            editor.insertBefore(field.nextElementSibling, field);
            updateRuleOrder();
            calendar.focus();
        });
        down.classList.add('exception-down');
        actions.append(
            button(text('addTransition'), () => appendTransition().focus()),
            up,
            down,
            button(text('remove'), () => {
                field.remove();
                updateRuleOrder();
                add.focus();
            }, text('removeException'))
        );
        field.append(legend, header, dates, calendarDetails, rows, actions);
        editor.append(field);
        updateRuleOrder();

        // Le formulaire ne manipule que les exceptions. L'enregistrement ne réécrit pas le planning.
        field.readRule = () => {
            if (calendar.value === 'date_range' && start.value > end.value) throw Error(text('invalidRange'));
            const transitions = Array.from(rows.children, row => {
                const time = row.querySelector('input').value;
                const state = row.querySelector('select').value;
                return { time: time.length === 5 ? time + ':00' : time, state: state === '' ? null : Number(state) };
            }).sort((left, right) => left.time.localeCompare(right.time));
            if (!transitions.length) throw Error(text('invalidTransitions'));
            if (transitions.some((entry, index) => index > 0 && entry.time === transitions[index - 1].time)) {
                throw Error(text('sameTime'));
            }
            return {
                calendar: calendar.value === 'holidays'
                    ? { type: 'holidays' }
                    : calendar.value === 'calendar'
                        ? { type: 'calendar', calendar: { ...imported, name: instance.value === '' ? '' : 'calendar:' + Number(instance.value) } }
                        : { type: 'date_range', start: start.value, end: end.value },
                priority: Number(priority.value),
                transitions
            };
        };
        return calendar;
    }

    manage.addEventListener('click', () => {
        if (!source) return;
        opened = source;
        effectiveStart.value = opened.schedule.effective_period?.start || '';
        effectiveEnd.value = opened.schedule.effective_period?.end || '';
        error.textContent = '';
        editor.replaceChildren();
        for (const exception of opened.schedule.exceptions || []) appendException(exception);
        dialog.showModal();
    });

    add.addEventListener('click', () => appendException().focus());
    cancel.addEventListener('click', () => dialog.close());
    dialog.addEventListener('cancel', event => { if (busy) event.preventDefault(); });

    form.addEventListener('submit', async event => {
        event.preventDefault();
        if (busy || !opened) return;
        error.textContent = '';
        busy = true;
        save.disabled = cancel.disabled = add.disabled = true;
        editor.inert = true;
        try {
            const exceptions = Array.from(editor.children, field => field.readRule());
            const start = effectiveStart.value || null;
            const end = effectiveEnd.value || null;
            if (start && end && start > end) throw Error(text('invalidRange'));
            const configuration = { exceptions, effective_period: start || end ? { start, end } : null };
            await callSchedulerMethod(opened.name, 'configure_exceptions_json', [JSON.stringify(configuration)], true);
            dialog.close();
            if (opened.name === currentSchedulerName) {
                await loadSchedule();
                await refreshCurrentState();
            }
            showNotification(text('saved'));
        } catch (failure) {
            error.textContent = failure.message;
        } finally {
            busy = false;
            save.disabled = cancel.disabled = add.disabled = false;
            editor.inert = false;
        }
    });

    function bacnet(snapshot) {
        if (!comparison) return;
        if (!snapshot || clockScheduler !== currentSchedulerName) clockReport.hidden = true;
        const report = snapshot?.comparison;
        comparison.hidden = !report;
        if (report) {
            comparison.classList.toggle('schedule-divergence', report.diverged);
            comparison.textContent = text(report.diverged ? 'comparisonMismatch' : 'comparisonMatch', {
                time: new Date(report.observed_at).toLocaleString(document.documentElement.lang || undefined),
                local: report.local ?? 'NULL',
                remote: snapshot.active ?? 'NULL',
            });
        }
    }

    compareClock?.addEventListener('click', async () => {
        const name = currentSchedulerName;
        if (!name) return;
        compareClock.disabled = true;
        clockReport.hidden = true;
        try {
            const report = JSON.parse(await callSchedulerMethod(name, 'diagnose_bacnet_clock'));
            if (name !== currentSchedulerName) return;
            clockScheduler = name;
            clockReport.textContent = text('clockReport', {
                server: report.server.replace('T', ' '),
                device: report.device.replace('T', ' '),
                difference: new Intl.NumberFormat(document.documentElement.lang || undefined, { maximumFractionDigits: 2 }).format(report.difference_seconds),
                duration: report.read_duration_ms,
            });
            clockReport.hidden = false;
        } catch (failure) {
            console.error('BACnet Device:', failure);
        } finally {
            compareClock.disabled = false;
        }
    });
    window.schedulerExceptions = { render, bacnet };
})();
