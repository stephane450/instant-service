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

    const directory = document.getElementById('schedulerDirectory');
    if (!directory) return;
    const search = document.getElementById('schedulerSearch');
    const all = document.getElementById('schedulerScopeAll');
    const mismatches = document.getElementById('schedulerScopeMismatches');
    const open = document.getElementById('openSchedulerDirectory');
    const openMismatches = document.getElementById('openSchedulerMismatches');
    const current = document.getElementById('schedulerDirectoryCurrent');
    const list = document.getElementById('schedulerDirectoryList');
    const viewport = document.getElementById('schedulerDirectoryViewport');
    const empty = document.getElementById('schedulerDirectoryEmpty');

    const rowHeight = 48;
    const overscan = 4;
    let entries = [];
    let results = [];
    let selected = null;
    let scope = 'all';
    let selectScheduler;
    const label = (key, fallback, params) => schedulerText('scheduler.directory.' + key, fallback, params);
    const normalize = value => value.normalize('NFD').replace(/\p{Diacritic}/gu, '').toLocaleLowerCase();

    function drawRows(focusIndex) {
        const firstVisible = Math.floor(viewport.scrollTop / rowHeight);
        const first = Math.max(0, firstVisible - overscan);
        const last = firstVisible + Math.ceil(viewport.clientHeight / rowHeight) + overscan;
        const focusedIndex = viewport.contains(document.activeElement)
            ? Number(document.activeElement.dataset.index) : -1;
        list.replaceChildren();
        for (const [offset, entry] of results.slice(first, last).entries()) {
            const index = first + offset;
            const item = document.createElement('li');
            item.style.top = index * rowHeight + 'px';
            item.setAttribute('aria-posinset', index + 1);
            item.setAttribute('aria-setsize', results.length);
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'scheduler-directory-item';
            button.dataset.index = index;
            button.setAttribute('aria-current', entry.name === selected ? 'true' : 'false');
            const name = document.createElement('span');
            name.textContent = entry.label;
            button.append(name);
            if (entry.bacnet_linked || entry.bacnet_schedule_mismatch === true) {
                const state = document.createElement('span');
                const divergent = entry.bacnet_schedule_mismatch === true;
                state.className = 'scheduler-directory-status';
                if (divergent) state.classList.add('is-divergent');
                state.textContent = divergent ? label('divergent', 'Divergence BACnet') : 'BACnet';
                button.append(state);
            }
            button.addEventListener('click', () => {
                directory.close();
                selectScheduler(entry.name);
            });
            item.append(button);
            list.append(item);
            if (index === (focusIndex ?? focusedIndex)) button.focus({ preventScroll: true });
        }
    }

    function draw() {
        const divergent = entries.filter(entry => entry.bacnet_schedule_mismatch === true);
        const opened = entries.find(entry => entry.name === selected);
        current.textContent = opened?.label || label('choose', 'Choisir un planning');
        const action = opened
            ? label('change', 'Changer de planning : {name}', { name: opened.label })
            : current.textContent;
        open.title = action;
        open.setAttribute('aria-label', action);
        openMismatches.textContent = label('mismatchCount', 'Divergences ({count})', { count: divergent.length });
        openMismatches.classList.toggle('has-mismatches', divergent.length > 0);
        if (!directory.open) return;

        const query = normalize(search.value.trim());
        results = (scope === 'mismatches' ? divergent : entries).filter(entry =>
            normalize(entry.label + ' ' + entry.name).includes(query)
        );
        all.textContent = label('allCount', 'Tous ({count})', { count: entries.length });
        mismatches.textContent = openMismatches.textContent;
        all.setAttribute('aria-pressed', String(scope === 'all'));
        mismatches.setAttribute('aria-pressed', String(scope === 'mismatches'));
        empty.hidden = results.length !== 0;
        empty.textContent = query
            ? label('noResults', 'Aucun planning ne correspond à la recherche.')
            : scope === 'mismatches'
                ? label('noMismatches', 'Aucune divergence signalée.')
                : label('empty', 'Aucun planning disponible.');
        viewport.hidden = results.length === 0;
        list.style.height = results.length * rowHeight + 'px';
        drawRows();
    }

    function chooseScope(nextScope) {
        scope = nextScope;
        viewport.scrollTop = 0;
        draw();
    }

    function show(nextScope) {
        search.value = '';
        directory.showModal();
        chooseScope(nextScope);
        search.focus();
    }

    function focusResult(index) {
        if (!results.length) return;
        index = Math.max(0, Math.min(index, results.length - 1));
        const top = index * rowHeight;
        if (top < viewport.scrollTop) viewport.scrollTop = top;
        if (top + rowHeight > viewport.scrollTop + viewport.clientHeight) {
            viewport.scrollTop = top + rowHeight - viewport.clientHeight;
        }
        drawRows(index);
    }

    open.addEventListener('click', () => show('all'));
    openMismatches.addEventListener('click', () => show('mismatches'));
    document.getElementById('closeSchedulerDirectory').addEventListener('click', () => directory.close());
    all.addEventListener('click', () => chooseScope('all'));
    mismatches.addEventListener('click', () => chooseScope('mismatches'));
    search.addEventListener('input', () => { viewport.scrollTop = 0; draw(); });
    search.addEventListener('keydown', event => {
        if (event.key !== 'ArrowDown') return;
        event.preventDefault();
        focusResult(0);
    });
    viewport.addEventListener('scroll', () => drawRows());
    viewport.addEventListener('keydown', event => {
        const index = Number(event.target.dataset.index);
        if (!Number.isInteger(index)) return;
        const targets = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: results.length - 1 };
        if (!Object.hasOwn(targets, event.key)) return;
        event.preventDefault();
        focusResult(targets[event.key]);
    });

    window.schedulerDirectory = {
        render(items, selection, onSelect) {
            entries = items;
            selected = selection;
            selectScheduler = onSelect;
            draw();
        },
    };
})();
