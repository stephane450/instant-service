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
/* États, filtres et action d’acquittement communs à Debug et aux bandeaux. */
(function (root) {
    'use strict';

    function stateKey(alarm) {
        if (alarm.active) return alarm.acknowledged_at ? 'activeAcknowledged' : 'activePending';
        return alarm.acknowledged_at ? 'closed' : 'clearedPending';
    }

    function matches(alarm, filter) {
        switch (filter) {
            case 'pending': return alarm.active && !alarm.acknowledged_at;
            case 'normal':
            case 'closed': return !alarm.active; // Les disparitions sont uniquement consultées en historique.
            default: return alarm.active;
        }
    }

    function appendAction(cell, alarm, feed, allowed, label) {
        if (!allowed || alarm.acknowledged_at || !alarm.id) return;
        const button = cell.ownerDocument.createElement('button');
        const status = cell.ownerDocument.createElement('span');
        status.className = 'alarm-ack-status';
        status.setAttribute('role', 'status');
        button.type = 'button';
        button.className = 'alarm-ack-button';
        button.textContent = label;
        button.addEventListener('click', async event => {
            event.stopPropagation();
            button.disabled = true;
            button.setAttribute('aria-busy', 'true');
            status.textContent = '';
            try {
                await feed.acknowledge(alarm.id);
            } catch (error) {
                status.textContent = error.message;
                button.disabled = false;
                button.removeAttribute('aria-busy');
            }
        });
        cell.append(button, status);
    }

    const api = { stateKey, matches, appendAction };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    else root.AlarmOccurrence = api;
})(typeof window !== 'undefined' ? window : globalThis);
