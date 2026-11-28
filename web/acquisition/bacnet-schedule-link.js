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
/* Propose le lien d'un Schedule découvert vers un StateScheduler existant.
 * La liaison suit le brouillon de mappings et son application explicite. */
(function () {
    'use strict';

    window.AcquisitionBacnetScheduleLink = {
        bind({ tr, checkResponse, workspace, onChange }) {
            const dialog = document.getElementById('bacnetScheduleLinkDialog');
            const form = document.getElementById('bacnetScheduleLinkForm');
            const target = document.getElementById('bacnetScheduleLinkTarget');
            const title = document.getElementById('bacnetScheduleLinkTitle');
            const message = document.getElementById('bacnetScheduleLinkMessage');
            const submit = document.getElementById('bacnetScheduleLinkSubmit');
            const cancel = document.getElementById('bacnetScheduleLinkCancel');
            let selection = null;

            cancel.addEventListener('click', () => dialog.close());
            dialog.addEventListener('cancel', event => {
                if (cancel.disabled) event.preventDefault();
            });

            async function open(connection, candidate, onSaved) {
                const existing = workspace.points.find(mapping =>
                    mapping.connection_id === connection.id && mapping.address === candidate.reference
                );
                const current = { connection, candidate, existing, onSaved };
                selection = current;
                title.textContent = tr('acquisition.bacnet.linkTitle', 'Lier {schedule} à un StateScheduler', {
                    schedule: `${candidate.label} (${candidate.reference})`,
                });
                target.innerHTML = '';
                target.disabled = true;
                submit.disabled = true;
                message.textContent = tr('acquisition.bacnet.loadingSchedulers', 'Chargement des StateScheduler…');
                dialog.showModal();
                try {
                    const response = await fetch('/api/schedulers', { credentials: 'include' });
                    await checkResponse(response);
                    const schedulers = await response.json();
                    if (!dialog.open || selection !== current) return;
                    if (schedulers.length === 0) {
                        message.textContent = tr('acquisition.bacnet.noSchedulers', 'Déclarez un StateScheduler dans le projet pour pouvoir le sélectionner.');
                        return;
                    }
                    const placeholder = document.createElement('option');
                    placeholder.value = '';
                    placeholder.textContent = tr('acquisition.bacnet.chooseScheduler', 'Choisir un StateScheduler');
                    target.appendChild(placeholder);
                    const label = scheduler => scheduler.description ? `${scheduler.description} (${scheduler.name})` : scheduler.name;
                    schedulers.sort((left, right) => label(left).localeCompare(label(right), undefined, { numeric: true }));
                    for (const scheduler of schedulers) {
                        const option = document.createElement('option');
                        option.value = scheduler.name;
                        option.textContent = label(scheduler);
                        target.appendChild(option);
                    }
                    const previous = existing?.context_path;
                    target.value = schedulers.some(scheduler => scheduler.name === previous) ? previous : '';
                    message.textContent = previous
                        ? tr('acquisition.bacnet.replaceLink', 'Le mapping est actuellement lié à {scheduler}.', { scheduler: previous })
                        : '';
                    target.disabled = false;
                    submit.disabled = !target.value;
                    target.focus();
                } catch (error) {
                    if (dialog.open && selection === current) {
                        message.textContent = error.message;
                    }
                }
            }

            target.addEventListener('change', () => { submit.disabled = !target.value; });
            form.addEventListener('submit', async event => {
                event.preventDefault();
                if (submit.disabled || !selection || !target.value) return;
                const scheduler = target.value;
                submit.disabled = target.disabled = cancel.disabled = true;
                try {
                    const { connection, candidate, existing } = selection;
                    if (existing) {
                        existing.context_path = scheduler;
                    } else {
                        workspace.add({
                            connection_id: connection.id, address: candidate.reference, context_path: scheduler,
                            direction: 'read', io_type: null, scaling: null, deadband: 0, description: candidate.label,
                        });
                    }
                    onChange();
                    dialog.close();
                    selection.onSaved(scheduler);
                } catch (error) {
                    message.textContent = error.message;
                } finally {
                    submit.disabled = target.disabled = cancel.disabled = false;
                }
            });

            return function appendAction(cell, candidate, connection, onSaved) {
                if (connection?.protocol !== 'bacnet_ip' || candidate.address) return;
                const match = /^schedule:(\d+)$/.exec(candidate.reference);
                if (!match) return;
                const instance = Number(match[1]);
                if (!Number.isSafeInteger(instance) || instance > 4194302) return;
                const button = document.createElement('button');
                button.type = 'button';
                button.className = 'btn btn-secondary btn-sm';
                button.textContent = tr('acquisition.bacnet.linkSchedule', 'Lier à un StateScheduler');
                button.addEventListener('click', () => open(connection, candidate, onSaved));
                cell.appendChild(button);
            };
        },
    };
})();
