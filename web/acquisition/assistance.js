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
/* Parcours commun aux assistants : aucune grammaire d'adresse ni opération
 * propre à un protocole ici. Seuls les candidats sélectionnés rejoignent le brouillon. */
(function () {
    'use strict';
    window.AcquisitionAssistance = { bind({ getConnections, getProtocols, getDefaultConnection, workspace, inferType, render, tr, localizeSchema, appendScheduleAction }) {
        const get = id => document.getElementById(id);
        let form = null, results = [], page = 0, navigation = [null], abort = null, generation = 0;
        const selected = new Map();
        const previews = new Map();
        let messageState = null;
        function displayMessage(key, fallback, params, error = false) {
            messageState = { key, fallback, params, error };
            get('assistantMessage').setAttribute('role', error ? 'alert' : 'status');
            get('assistantMessage').textContent = tr(key, fallback, params || {});
        }
        function warningsMessage(warnings) {
            messageState = { warnings };
            get('assistantMessage').setAttribute('role', 'status');
            get('assistantMessage').textContent = warnings.map(w => tr(`acquisition.assistance.warning.${w.code}`, w.message)).join('\n');
        }
        let pageInfo = { count: 0, page: 1, pages: 1 };
        const exploreButtons = [];
        const candidateCheckboxes = [];
        function networkInfo() {
            const current = capability();
            get('assistantNetwork').textContent = current ? tr(current.network ? 'acquisition.assistance.network' : 'acquisition.assistance.local', current.network ? 'Cette opération interroge l’équipement avec une session distincte.' : 'Génération locale, sans communication avec l’équipement.') : tr('acquisition.assistance.unavailable', 'Ce driver ne propose pas d’assistance.');
        }
        function pageLabel() {
            get('assistantPage').textContent = tr('acquisition.assistance.page', '{count} résultat(s) — page {page} sur {pages}', pageInfo);
        }
        const capability = () => {
            const connection = getConnections().find(c => c.id === get('assistantConnection').value);
            return getProtocols().find(p => p.protocol_id === connection?.protocol)?.assistance?.find(c => c.id === get('assistantCapability').value);
        };
        function cancel() { generation++; abort?.abort(); abort = null; get('assistantRun').disabled = false; get('assistantPreview').disabled = selected.size === 0; }
        function pathFor(candidate) {
            const rule = get('assistantPathRule').value.trim();
            const clean = text => text.normalize('NFKD').replace(/[\u0300-\u036f]/g, '').replace(/[^a-zA-Z0-9_]/g, '_').replace(/^[0-9]/, '_$&');
            let name = clean(candidate.label);
            if (rule) {
                if (!/^\{[1-9][0-9]*\}(?:\.\{[1-9][0-9]*\})*(?:\.\{\*\})?$|^\{\*\}$/.test(rule)) return '';
                const chars = Array.from(candidate.label);
                let offset = 0;
                const segments = rule.split('.').map(token => {
                    const count = token === '{*}' ? chars.length - offset : Number(token.slice(1, -1));
                    if (!Number.isSafeInteger(count) || count <= 0 || offset + count > chars.length) return '';
                    const segment = clean(chars.slice(offset, offset + count).join(''));
                    offset += count;
                    return segment;
                });
                if (segments.some(segment => !segment) || offset !== chars.length) return '';
                name = segments.join('.');
            }
            const prefix = get('assistantPrefix').value.trim();
            const base = `${prefix ? prefix + '.' : ''}${name || 'point'}`;
            const canonical = value => value.replace(/\.data$/, '');
            const used = new Set([...workspace.points.map(p => p.context_path), ...[...selected.values()].map(p => p.path)].map(canonical));
            let path = base, suffix = 2;
            while (used.has(canonical(path))) path = `${base}_${suffix++}`;
            return path;
        }
        function isMapped(candidate) {
            return workspace.points.some(point => point.connection_id === get('assistantConnection').value && point.address === candidate.address);
        }
        function selectionSummary() {
            get('assistantSelection').textContent = tr('acquisition.assistance.selection', '{count} point(s) sélectionné(s)', { count: selected.size });
            get('assistantAdd').disabled = selected.size === 0 || [...selected.values()].some(item => !item.path);
            get('assistantPreview').disabled = selected.size === 0 || abort !== null;
        }
        function renderResults() {
            const query = get('assistantSearch').value.toLowerCase();
            const source = get('assistantSelectedOnly').checked ? [...selected.values()].map(item => item.candidate) : results;
            const filtered = source.filter(c => `${c.label} ${c.address || ''}`.toLowerCase().includes(query));
            const pages = Math.max(1, Math.ceil(filtered.length / 100));
            page = Math.max(0, Math.min(page, pages - 1));
            get('assistantRows').innerHTML = '';
            exploreButtons.length = 0; candidateCheckboxes.length = 0;
            const connection = getConnections().find(item => item.id === get('assistantConnection').value);
            for (const candidate of filtered.slice(page * 100, page * 100 + 100)) {
                const row = document.createElement('tr');
                const choose = document.createElement('td');
                if (candidate.address) {
                    const checkbox = document.createElement('input'); checkbox.type = 'checkbox'; checkbox.checked = selected.has(candidate.reference);
                    checkbox.setAttribute('aria-label', tr('acquisition.assistance.selectPoint', 'Sélectionner {name}', { name: candidate.label }));
                    checkbox.addEventListener('change', () => {
                        if (checkbox.checked) selected.set(candidate.reference, { candidate, path: pathFor(candidate) });
                        else selected.delete(candidate.reference);
                        renderResults();
                    });
                    candidateCheckboxes.push([checkbox, candidate.label]);
                    choose.appendChild(checkbox);
                }
                row.appendChild(choose);
                for (const value of [candidate.label, candidate.address || candidate.reference]) {
                    const cell = document.createElement('td'); cell.textContent = value;
                    if (value === candidate.address && isMapped(candidate)) {
                        const notice = document.createElement('small');
                        notice.setAttribute('data-i18n', 'acquisition.assistance.alreadyMapped');
                        notice.textContent = tr('acquisition.assistance.alreadyMapped', 'Adresse déjà utilisée — ajout autorisé.');
                        cell.appendChild(document.createElement('br'));
                        cell.appendChild(notice);
                    }
                    row.appendChild(cell);
                }
                const pathCell = document.createElement('td');
                if (selected.has(candidate.reference)) {
                    const input = document.createElement('input'); input.className = 'grid-input'; input.value = selected.get(candidate.reference).path;
                    input.setAttribute('aria-label', tr('acquisition.contextPath', 'Chemin contexte'));
                    input.addEventListener('change', () => { selected.get(candidate.reference).path = input.value.trim(); });
                    pathCell.appendChild(input);
                } else if (candidate.address) {
                    pathCell.textContent = pathFor(candidate) || tr('acquisition.assistance.ruleInvalid', 'Règle invalide ou incompatible avec la longueur du nom.');
                }
                row.appendChild(pathCell);
                const action = document.createElement('td');
                if (candidate.browsable) {
                    const explore = document.createElement('button'); explore.type = 'button'; explore.className = 'btn btn-secondary btn-sm';
                    explore.textContent = tr('acquisition.assistance.explore', 'Explorer');
                    exploreButtons.push(explore);
                    explore.addEventListener('click', () => run(candidate.reference, true)); action.appendChild(explore);
                }
                appendScheduleAction?.(action, candidate, connection, scheduler => {
                    renderResults();
                    displayMessage('acquisition.bacnet.linkSaved', 'Lien vers {scheduler} ajouté au brouillon des mappings.', { scheduler });
                });
                row.appendChild(action);
                const valueCell = document.createElement('td');
                const preview = previews.get(candidate.address);
                if (preview) {
                    valueCell.textContent = preview.error || String(preview.value ?? '—');
                    if (preview.error) valueCell.className = 'runtime-error';
                    const time = document.createElement('small');
                    time.textContent = new Date(preview.read_at).toLocaleTimeString();
                    valueCell.appendChild(document.createElement('br')); valueCell.appendChild(time);
                } else valueCell.textContent = '—';
                row.appendChild(valueCell); get('assistantRows').appendChild(row);
            }
            pageInfo = { count: filtered.length, page: page + 1, pages }; pageLabel();
            get('assistantPrevious').disabled = page === 0; get('assistantNext').disabled = page + 1 === pages;
            get('assistantBack').disabled = navigation.length <= 1;
            selectionSummary();
        }
        function configure() {
            cancel(); previews.clear(); results = []; selected.clear(); navigation = [null]; page = 0;
            messageState = null; get('assistantMessage').textContent = ''; get('assistantMessage').setAttribute('role', 'status');
            get('assistantSelectedOnly').checked = false;
            const connection = getConnections().find(c => c.id === get('assistantConnection').value);
            const current = capability();
            get('assistantParams').innerHTML = '';
            form = current ? window.InstantServiceSchemaForm.build(get('assistantParams'), localizeSchema(current.parameters_schema,
                `acquisition.assistance.${connection.protocol}.${current.id}`)) : null;
            get('assistantRun').disabled = !current;
            networkInfo();
            renderResults();
        }
        function connectionChanged() {
            const connection = getConnections().find(c => c.id === get('assistantConnection').value);
            const capabilities = getProtocols().find(p => p.protocol_id === connection?.protocol)?.assistance || [];
            get('assistantCapability').innerHTML = '';
            for (const item of capabilities) {
                const option = document.createElement('option'); option.value = item.id;
                option.textContent = tr(`acquisition.assistance.${connection.protocol}.${item.id}.label`, item.label);
                get('assistantCapability').appendChild(option);
            }
            get('assistantCapability').value = capabilities[0]?.id || '';
            configure();
        }
        async function run(reference = null, forward = false) {
            const current = capability(); if (!current || !form) return;
            cancel(); abort = new AbortController(); const version = generation;
            const connection = get('assistantConnection').value;
            get('assistantRun').disabled = true;
            displayMessage('acquisition.assistance.running', 'Préparation en cours…');
            try {
                const response = await fetch(`/api/acquisition/connections/${encodeURIComponent(connection)}/assistance`, {
                    method: 'POST', credentials: 'include', signal: abort.signal, headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ capability: current.id, parameters: form.getValue(), reference }),
                });
                if (!response.ok) throw new Error(await response.text());
                const result = await response.json();
                if (version !== generation) return;
                results = result.candidates; page = 0; get('assistantSelectedOnly').checked = false;
                if (forward) navigation.push(reference);
                else if (reference === null) navigation = [null];
                warningsMessage(result.warnings);
                renderResults();
            } catch (error) {
                if (version === generation) { messageState = null; get('assistantMessage').setAttribute('role', 'alert'); get('assistantMessage').textContent = error.message; }
            } finally { if (version === generation) { abort = null; get('assistantRun').disabled = false; get('assistantPreview').disabled = selected.size === 0; } }
        }
        get('openAssistantBtn').addEventListener('click', () => {
            get('assistantConnection').innerHTML = '';
            for (const connection of getConnections()) {
                const option = document.createElement('option'); option.value = connection.id; option.textContent = connection.name;
                get('assistantConnection').appendChild(option);
            }
            get('assistantConnection').value = getDefaultConnection?.() || getConnections()[0]?.id || '';
            connectionChanged(); get('assistanceDialog').classList.add('show');
        });
        get('assistantParams').addEventListener('change', () => { cancel(); previews.clear(); results = []; selected.clear(); navigation = [null]; renderResults(); });
        get('assistantConnection').addEventListener('change', connectionChanged);
        get('assistantCapability').addEventListener('change', configure);
        get('assistantRun').addEventListener('click', () => run());
        get('assistantPreview').addEventListener('click', async () => {
            const addresses = [...new Set([...selected.values()].map(item => item.candidate.address))];
            if (!addresses.length || addresses.length > 100) {
                displayMessage('acquisition.assistance.previewLimit', 'Sélectionnez de 1 à 100 adresses pour l’aperçu.', {}, true); return;
            }
            cancel(); abort = new AbortController(); const version = generation;
            get('assistantPreview').disabled = true; get('assistantRun').disabled = true;
            displayMessage('acquisition.assistance.reading', 'Lecture des valeurs sur l’équipement…');
            try {
                const response = await fetch(`/api/acquisition/connections/${encodeURIComponent(get('assistantConnection').value)}/assistance`, {
                    method: 'POST', credentials: 'include', signal: abort.signal, headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ capability: 'preview', parameters: { addresses } }),
                });
                if (!response.ok) throw new Error(await response.text());
                const result = await response.json();
                if (version !== generation) return;
                for (const preview of result.previews) previews.set(preview.address, preview);
                displayMessage('acquisition.assistance.readComplete', 'Lecture terminée. Valeurs ponctuelles de l’équipement, sans mise à l’échelle.');
                renderResults();
            } catch (error) {
                if (version === generation) {
                    messageState = null; get('assistantMessage').setAttribute('role', 'alert'); get('assistantMessage').textContent = error.message;
                }
            } finally { if (version === generation) { abort = null; get('assistantRun').disabled = false; selectionSummary(); } }
        });
        get('assistantBack').addEventListener('click', () => { if (navigation.length > 1) { navigation.pop(); return run(navigation[navigation.length - 1]); } });
        get('assistantCancel').addEventListener('click', () => { cancel(); displayMessage('acquisition.assistance.cancelled', 'Opération annulée.'); });
        get('assistantClose').addEventListener('click', () => { cancel(); get('assistanceDialog').classList.remove('show'); });
        get('assistantSelectedOnly').addEventListener('change', () => { page = 0; renderResults(); });
        get('assistantSearch').addEventListener('input', () => { page = 0; renderResults(); });
        get('assistantPrevious').addEventListener('click', () => { page--; renderResults(); });
        get('assistantNext').addEventListener('click', () => { page++; renderResults(); });
        get('assistantSelectAll').addEventListener('click', () => {
            const query = get('assistantSearch').value.toLowerCase();
            results.filter(c => c.address && `${c.label} ${c.address}`.toLowerCase().includes(query)).forEach(c => {
                if (!selected.has(c.reference)) selected.set(c.reference, { candidate: c, path: pathFor(c) });
            }); renderResults();
        });
        get('assistantClear').addEventListener('click', () => { selected.clear(); renderResults(); });
        function regeneratePaths() {
            const candidates = [...selected.values()].map(item => item.candidate);
            selected.clear();
            for (const candidate of candidates) selected.set(candidate.reference, { candidate, path: pathFor(candidate) });
            const invalid = candidates.some(candidate => !selected.get(candidate.reference).path)
                || results.some(candidate => candidate.address && !pathFor(candidate));
            get('assistantPathRule').setAttribute('aria-invalid', String(invalid));
            get('assistantPathRuleError').textContent = invalid ? tr('acquisition.assistance.ruleInvalid', 'Règle invalide ou incompatible avec la longueur du nom.') : '';
            renderResults();
        }
        get('assistantPrefix').addEventListener('input', regeneratePaths);
        get('assistantPathRule').addEventListener('input', regeneratePaths);
        window.addEventListener('instantservice:languagechange', () => {
            networkInfo(); selectionSummary(); pageLabel();
            if (messageState?.warnings) warningsMessage(messageState.warnings);
            else if (messageState) displayMessage(messageState.key, messageState.fallback, messageState.params, messageState.error);
            const connection = getConnections().find(c => c.id === get('assistantConnection').value);
            for (const option of get('assistantCapability').children) {
                const item = getProtocols().find(p => p.protocol_id === connection?.protocol)?.assistance?.find(c => c.id === option.value);
                if (item) option.textContent = tr(`acquisition.assistance.${connection.protocol}.${item.id}.label`, item.label);
            }
            exploreButtons.forEach(button => { button.textContent = tr('acquisition.assistance.explore', 'Explorer'); });
            candidateCheckboxes.forEach(([box, name]) => box.setAttribute('aria-label', tr('acquisition.assistance.selectPoint', 'Sélectionner {name}', { name })));
        });
        get('assistantAdd').addEventListener('click', () => {
            const canonicalPath = path => path.replace(/\.data$/, '');
            const paths = new Set(workspace.points.map(p => canonicalPath(p.context_path)));
            const points = [];
            for (const { candidate, path } of selected.values()) {
                if (!/^[a-zA-Z_][a-zA-Z0-9_]*(\.[a-zA-Z_][a-zA-Z0-9_]*)*$/.test(path)) {
                    displayMessage('acquisition.assistance.invalidPath', 'Chemin invalide « {path} » pour {name}. Utilisez des noms séparés par des points, sans espaces.', { path, name: candidate.label }, true); return;
                }
                if (paths.has(canonicalPath(path))) {
                    displayMessage('acquisition.assistance.duplicatePath', 'Le chemin « {path} » est déjà utilisé. Choisissez un autre chemin pour {name} ; une même adresse peut être réutilisée.', { path, name: candidate.label }, true); return;
                }
                paths.add(canonicalPath(path));
                points.push({ connection_id: get('assistantConnection').value, address: candidate.address, context_path: path,
                    direction: 'read', io_type: inferType(path) || candidate.io_type || null, deadband: 0, scaling: null, description: null });
            }
            points.forEach(p => workspace.add(p));
            cancel(); get('assistanceDialog').classList.remove('show'); render();
        });
    } };
})();
