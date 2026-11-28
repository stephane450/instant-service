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
/* Pagination par curseur et période de l’historique des alarmes. */
(function (root) {
    'use strict';

    function create(container, filters, publish) {
        const doc = container.ownerDocument;
        const cursors = [''];
        let next;
        let controller;
        let debounce;

        function date(label) {
            const wrapper = doc.createElement('label');
            const input = doc.createElement('input');
            input.type = 'date';
            wrapper.append(label, input);
            input.addEventListener('change', () => refresh());
            container.append(wrapper);
            return input;
        }

        function button(label, action) {
            const element = doc.createElement('button');
            element.type = 'button';
            element.textContent = label;
            element.addEventListener('click', action);
            container.append(element);
            return element;
        }

        const from = date('Du');
        const to = date('Au');
        const previous = button('Précédent', () => {
            cursors.pop();
            load();
        });
        const following = button('Suivant', () => {
            cursors.push(next);
            load();
        });
        button('Actualiser', () => refresh());
        previous.disabled = true;
        following.disabled = true;

        function stop() {
            root.clearTimeout(debounce);
            controller?.abort();
        }

        async function load() {
            stop();
            const request = new AbortController();
            controller = request;
            following.disabled = true;
            previous.disabled = true;
            publish('historyLoading', []);
            try {
                const query = new URLSearchParams(filters());
                if (from.value) query.set('from', String(new Date(from.value + 'T00:00:00').getTime() * 1000));
                if (to.value) {
                    const end = new Date(to.value + 'T00:00:00');
                    end.setDate(end.getDate() + 1);
                    query.set('to', String(end.getTime() * 1000));
                }
                if (cursors.at(-1)) query.set('cursor', cursors.at(-1));
                const response = await root.fetch('/api/alarms/history?' + query, {
                    credentials: 'include', cache: 'no-store', signal: request.signal,
                });
                if (!response.ok) throw new Error('Lecture impossible');
                const page = await response.json();
                if (request.signal.aborted) return;
                next = page.next_cursor;
                following.disabled = !next;
                publish('ready', page.rows);
            } catch {
                if (!request.signal.aborted) publish('historyError', []);
            } finally {
                if (!request.signal.aborted) previous.disabled = cursors.length === 1;
            }
        }

        function refresh(delay = 0) {
            stop();
            cursors.length = 1;
            if (delay) debounce = root.setTimeout(load, delay);
            else load();
        }

        return { refresh, stop };
    }

    root.AlarmHistory = { create };
})(window);
