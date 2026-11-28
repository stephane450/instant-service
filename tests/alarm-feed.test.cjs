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
const assert = require('node:assert/strict');
const { test } = require('node:test');
const { create } = require('../web/common/alarm-feed.js');

test('alarm subscribers share the socket and resume from a fresh snapshot', async () => {
    const sockets = [];
    const connect = () => {
        const listeners = {};
        const socket = {
            sent: [],
            addEventListener(type, listener) { listeners[type] = listener; },
            emit(type, message) { listeners[type]({ data: JSON.stringify(message) }); },
            send(message) { this.sent.push(JSON.parse(message)); },
            close() { this.emit('close'); },
        };
        sockets.push(socket);
        return socket;
    };
    let retry;
    const feed = create(connect, {
        setTimeout(callback) { retry = callback; return 1; },
        clearTimeout() { retry = undefined; },
    });
    const primary = [];
    const secondary = [];
    const stop = feed.subscribe((state, rows) => primary.push({ state, rows }));
    const stopSecondary = feed.subscribe((state, rows) => secondary.push({ state, rows }));
    assert.equal(sockets.length, 1);
    sockets[0].emit('open');
    assert.deepEqual(sockets[0].sent, [{ type: 'subscribe_alarms' }]);

    const pump = { id: 'pump-1', path: ['demo', 'pump', 'pressure'], active: true };
    const tank = { id: 'tank-1', path: ['demo', 'tank', 'level'], active: true };
    sockets[0].emit('message', { type: 'alarm_snapshot', alarms: [pump] });
    await assert.rejects(feed.acknowledge(pump.id), /indisponible/);
    sockets[0].emit('message', { type: 'alarm_snapshot', alarms: [pump], can_acknowledge: true });
    // La disparition retire une occurrence du bandeau, même sans acquittement.
    sockets[0].emit('message', { type: 'alarm_changes', upserts: [tank], removed: [pump.id] });
    assert.deepEqual(primary.at(-1), { state: 'ready', rows: [tank] });
    const activePump = { ...pump, id: 'pump-2' };
    sockets[0].emit('message', { type: 'alarm_changes', upserts: [activePump], removed: [] });
    const acknowledgment = feed.acknowledge(activePump.id);
    assert.deepEqual(sockets[0].sent.at(-1), { type: 'acknowledge_alarm', id: activePump.id });
    sockets[0].emit('message', { type: 'alarm_acknowledged', id: activePump.id, error: null });
    await acknowledgment;
    const acknowledged = { ...activePump, acknowledged_at: 1 };
    sockets[0].emit('message', { type: 'alarm_changes', upserts: [acknowledged], removed: [] });
    assert.deepEqual(secondary.at(-1), { state: 'ready', rows: [tank, acknowledged] });

    stopSecondary();
    sockets[0].close();
    assert.deepEqual(primary.at(-1), { state: 'disconnected', rows: [] });
    retry();
    sockets[1].emit('open');
    assert.deepEqual(sockets[1].sent, [{ type: 'subscribe_alarms' }]);
    sockets[1].emit('message', { type: 'alarm_snapshot', alarms: [acknowledged] });
    assert.deepEqual(primary.at(-1), { state: 'ready', rows: [acknowledged] });
    stop();
    assert.equal(retry, undefined);
});
