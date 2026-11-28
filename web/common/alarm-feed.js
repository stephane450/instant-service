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
/* Abonnement partagé au registre d’alarmes sur le WebSocket /ws. */
(function (root) {
    'use strict';

    function create(connect, timers = root) {
        const listeners = new Set();
        const rows = new Map();
        let socket;
        let reconnect;
        let delay = 1000;
        let state = 'connecting';
        let canAcknowledge = false;
        const pending = new Map();

        function publish(next) {
            state = next;
            for (const listener of listeners) listener(state, [...rows.values()], canAcknowledge);
        }

        function open() {
            const current = connect();
            socket = current;
            current.addEventListener('open', () => {
                if (socket === current) current.send(JSON.stringify({ type: 'subscribe_alarms' }));
            });
            current.addEventListener('message', event => {
                if (socket !== current) return;
                const message = JSON.parse(event.data);
                if (message.type === 'error' && message.code === 'ALARM_STORE_UNAVAILABLE') {
                    current.close();
                    return;
                }
                if (message.type === 'alarm_snapshot') {
                    rows.clear();
                    for (const row of message.alarms) {
                        if (row.active) rows.set(row.id, row);
                    }
                    canAcknowledge = message.can_acknowledge === true;
                    delay = 1000;
                } else if (message.type === 'alarm_changes' && state === 'ready') {
                    for (const id of message.removed) rows.delete(id);
                    for (const row of message.upserts) {
                        if (row.active) rows.set(row.id, row);
                    }
                } else if (message.type === 'alarm_acknowledged') {
                    finish(message.id, message.error);
                    return;
                } else {
                    return;
                }
                publish('ready');
            });
            current.addEventListener('close', () => {
                if (socket !== current) return;
                socket = undefined;
                reset();
                reconnect = timers.setTimeout(open, delay);
                delay = Math.min(delay * 2, 30000);
                publish('disconnected');
            });
        }

        // Le rappel reçoit l’état courant, les occurrences et le droit d’acquitter.
        // Le désabonnement du dernier composant ferme la connexion.
        function subscribe(listener) {
            listeners.add(listener);
            if (listeners.size === 1) open();
            listener(state, [...rows.values()], canAcknowledge);
            return () => {
                if (!listeners.delete(listener) || listeners.size) return;
                timers.clearTimeout(reconnect);
                const closing = socket;
                socket = undefined;
                closing?.close();
                reset();
                state = 'connecting';
                delay = 1000;
            };
        }

        function finish(id, error) {
            const command = pending.get(id);
            if (!command) return;
            timers.clearTimeout(command.timeout);
            pending.delete(id);
            if (error) command.reject(new Error(error));
            else command.resolve();
        }

        function reset() {
            rows.clear();
            canAcknowledge = false;
            for (const id of pending.keys()) finish(id, 'Connexion au flux d’alarmes interrompue');
        }

        function acknowledge(id) {
            if (!socket || state !== 'ready' || !canAcknowledge) {
                return Promise.reject(new Error('Acquittement indisponible'));
            }
            // Les boutons de plusieurs bandeaux peuvent viser la même occurrence.
            if (pending.has(id)) return pending.get(id).promise;
            const command = {};
            command.promise = new Promise((resolve, reject) => Object.assign(command, { resolve, reject }));
            command.timeout = timers.setTimeout(() => finish(id, 'Le serveur n’a pas confirmé l’acquittement'), 10000);
            pending.set(id, command);
            try {
                socket.send(JSON.stringify({ type: 'acknowledge_alarm', id }));
            } catch {
                finish(id, 'Impossible d’envoyer l’acquittement');
            }
            return command.promise;
        }

        return { subscribe, acknowledge };
    }

    const feed = create(() => {
        const scheme = root.location.protocol === 'https:' ? 'wss:' : 'ws:';
        return new root.WebSocket(`${scheme}//${root.location.host}/ws`);
    });
    root.InstantServiceAlarmFeed = feed;
    if (typeof module !== 'undefined') module.exports = { create };
})(typeof window !== 'undefined' ? window : globalThis);
