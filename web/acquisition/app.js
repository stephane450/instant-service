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
/*
 * Page Acquisition terrain : liste des connexions, CRUD via formulaire dont la
 * partie "config" est générée dynamiquement depuis le schéma JSON du protocole
 * sélectionné (GET /api/acquisition/protocols) — aucun code spécifique à un
 * protocole ici.
 */
(function () {
    'use strict';
    let canBrowseContext = false;

    const i18n = window.InstantServiceI18n;
    function tr(key, fallback, params = {}) {
        if (i18n) return i18n.tr(key, params, fallback);
        return fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    }

    function localize(element, key, fallback, attribute) {
        element.setAttribute(attribute ? `data-i18n-${attribute}` : 'data-i18n', key);
        element.setAttribute('data-i18n-fallback', fallback);
        const text = tr(key, fallback);
        if (attribute) element.setAttribute(attribute, text);
        else element.textContent = text;
    }

    const connectionsBody = document.getElementById('connectionsBody');
    const connectionRuntimeCells = new Map();
    let diagnostics = null;
    let renderedIds = '';
    let runtimeById = new Map();
    let runtimeUnavailable = false;
    const dialog = document.getElementById('connectionDialog');
    const form = document.getElementById('connectionForm');
    const dialogTitle = document.getElementById('connectionDialogTitle');
    const idInput = document.getElementById('connIdInput');
    const nameInput = document.getElementById('connNameInput');
    const protocolSelect = document.getElementById('connProtocolSelect');
    const enabledInput = document.getElementById('connEnabledInput');
    const configContainer = document.getElementById('protocolConfigContainer');

    const mappingsBody = document.getElementById('mappingsBody');
    const mappingDraftBody = document.getElementById('mappingDraftBody');
    const mappingDialog = document.getElementById('mappingDialog');
    const mappingForm = document.getElementById('mappingForm');
    const mappingDialogTitle = document.getElementById('mappingDialogTitle');
    const mappingConnectionSelect = document.getElementById('mappingConnectionSelect');
    const mappingConnectionFilter = document.getElementById('mappingConnectionFilter');
    const mappingContextPathInput = document.getElementById('mappingContextPathInput');
    const mappingAddressInput = document.getElementById('mappingAddressInput');
    const mappingAddressHelp = document.getElementById('mappingAddressHelp');
    const mappingAddressValidation = document.getElementById('mappingAddressValidation');
    const mappingDirectionSelect = document.getElementById('mappingDirectionSelect');
    const ioTypes = ['int', 'float', 'string', 'bool'];
    const mappingDeadbandInput = document.getElementById('mappingDeadbandInput');
    const mappingDescriptionInput = document.getElementById('mappingDescriptionInput');
    const mappingScalingEnabled = document.getElementById('mappingScalingEnabled');
    const mappingScalingFields = document.getElementById('mappingScalingFields');
    const mappingRawMin = document.getElementById('mappingRawMin');
    const mappingRawMax = document.getElementById('mappingRawMax');
    const mappingEngMin = document.getElementById('mappingEngMin');
    const mappingEngMax = document.getElementById('mappingEngMax');
    const mappingClamp = document.getElementById('mappingClamp');

    let protocols = [];
    let connections = [];
    let editingId = null;
    let currentConfigForm = null;

    async function checkResponse(response) {
        if (!response.ok) {
            await window.InstantServiceErrorBanner.handleApiError(response);
            throw new Error(tr('acquisition.requestFailed', 'Requête échouée'));
        }
        return response;
    }

    async function loadProtocols() {
        const response = await fetch('/api/acquisition/protocols', { credentials: 'include' });
        await checkResponse(response);
        protocols = await response.json();
        protocolSelect.innerHTML = '';
        protocols.forEach((p) => {
            const option = document.createElement('option');
            option.value = p.protocol_id;
            option.textContent = p.protocol_id;
            protocolSelect.appendChild(option);
        });
    }

    function localizeProtocolSchema(schema, prefix) {
        const localized = { ...schema, title_i18n: `${prefix}.title`, description_i18n: `${prefix}.description` };
        if (schema.properties) {
            localized.properties = Object.fromEntries(Object.entries(schema.properties)
                .map(([key, value]) => [key, localizeProtocolSchema(value, `${prefix}.${key}`)]));
        }
        if (Array.isArray(schema.items)) {
            localized.items = schema.items.map((item, index) => localizeProtocolSchema(item, `${prefix}.items.${index}`));
        } else if (schema.items) {
            localized.items = localizeProtocolSchema(schema.items, `${prefix}.items`);
        }
        return localized;
    }

    function renderProtocolForm(protocolId, initialConfig) {
        const protocol = protocols.find((p) => p.protocol_id === protocolId);
        configContainer.innerHTML = '';
        if (!protocol) { currentConfigForm = null; return; }
        const schema = localizeProtocolSchema(protocol.connection_config_schema, `acquisition.protocols.${protocolId}`);
        currentConfigForm = window.InstantServiceSchemaForm.build(configContainer, schema, initialConfig);
    }

    function populateConnectionSelects() {
        const selectedFilter = mappingConnectionFilter.value;
        mappingConnectionSelect.innerHTML = '';
        mappingConnectionFilter.innerHTML = '';
        const all = document.createElement('option');
        all.value = '';
        localize(all, 'acquisition.all', 'Toutes');
        mappingConnectionFilter.appendChild(all);
        for (const connection of connections) {
            for (const select of [mappingConnectionSelect, mappingConnectionFilter]) {
                const option = document.createElement('option');
                option.value = connection.id;
                option.textContent = `${connection.name} (${connection.id})`;
                select.appendChild(option);
            }
        }
        mappingConnectionFilter.value = connections.some(c => c.id === selectedFilter) ? selectedFilter : '';
        if (i18n) i18n.translate(mappingConnectionFilter);
    }

    async function readConnections() {
        const response = await fetch('/api/acquisition/connections', { credentials: 'include' });
        await checkResponse(response);
        return response.json();
    }

    async function loadConnections() {
        connections = await readConnections();
        connectionsBody.innerHTML = '';
        connectionRuntimeCells.clear();
        connections.forEach((c) => {
            const row = document.createElement('tr');
            const idCell = document.createElement('td');
            idCell.textContent = c.id;
            const nameCell = document.createElement('td');
            nameCell.textContent = c.name;
            const protocolCell = document.createElement('td');
            protocolCell.textContent = c.protocol;
            const enabledCell = document.createElement('td');
            localize(enabledCell, c.enabled ? 'acquisition.yes' : 'acquisition.no', c.enabled ? 'oui' : 'non');
            const actionsCell = document.createElement('td');

            const editBtn = document.createElement('button');
            editBtn.className = 'btn btn-primary';
            localize(editBtn, 'acquisition.edit', 'Modifier');
            editBtn.addEventListener('click', () => openDialog(c));

            const deleteBtn = document.createElement('button');
            deleteBtn.className = 'btn btn-danger';
            localize(deleteBtn, 'acquisition.delete', 'Supprimer');
            deleteBtn.addEventListener('click', () => deleteConnection(c.id));

            actionsCell.appendChild(editBtn);
            actionsCell.appendChild(deleteBtn);

            row.appendChild(idCell);
            row.appendChild(nameCell);
            row.appendChild(protocolCell);
            row.appendChild(enabledCell);
            row.appendChild(actionsCell);
            const runtimeCell = document.createElement('td');
            runtimeCell.className = 'runtime-cell';
            localize(runtimeCell, 'acquisition.runtime.waiting', 'En attente');
            connectionRuntimeCells.set(c.id, runtimeCell);
            row.appendChild(runtimeCell);
            connectionsBody.appendChild(row);
        });
        populateConnectionSelects();
    }

    function updateConnectionDialogTitle() {
        dialogTitle.removeAttribute('data-i18n');
        dialogTitle.textContent = editingId !== null
            ? tr('acquisition.connection.edit', "Modifier '{id}'", { id: editingId })
            : tr('acquisition.connection.new', 'Nouvelle connexion');
    }

    function openDialog(connection) {
        editingId = connection ? connection.id : null;
        updateConnectionDialogTitle();
        idInput.value = connection ? connection.id : '';
        idInput.disabled = !!connection;
        nameInput.value = connection ? connection.name : '';
        enabledInput.checked = connection ? connection.enabled : true;
        protocolSelect.value = connection ? connection.protocol : (protocols[0] && protocols[0].protocol_id) || '';
        protocolSelect.disabled = !!connection;
        renderProtocolForm(protocolSelect.value, connection ? connection.config : undefined);
        dialog.classList.add('show');
    }

    protocolSelect.addEventListener('change', () => renderProtocolForm(protocolSelect.value));
    document.getElementById('newConnectionBtn').addEventListener('click', () => openDialog(null));
    document.getElementById('cancelConnectionBtn').addEventListener('click', () => dialog.classList.remove('show'));
    document.getElementById('refreshBtn').addEventListener('click', async () => {
        await loadConnections();
        await loadMappings();
    });

    async function writeConnection(payload, id) {
        const url = id ? `/api/acquisition/connections/${encodeURIComponent(id)}` : '/api/acquisition/connections';
        const response = await fetch(url, {
            method: id ? 'PUT' : 'POST',
            credentials: 'include',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(payload),
        });
        await checkResponse(response);
    }

    form.addEventListener('submit', async (event) => {
        event.preventDefault();
        const payload = {
            id: idInput.value.trim(),
            name: nameInput.value.trim(),
            protocol: protocolSelect.value,
            enabled: enabledInput.checked,
            config: currentConfigForm ? currentConfigForm.getValue() : {},
        };
        try {
            await writeConnection(payload, editingId);
        } catch (e) {
            return;
        }
        dialog.classList.remove('show');
        await loadConnections();
    });

    async function deleteConnection(id) {
        if (!window.confirm(tr('acquisition.connection.delete', "Supprimer la connexion '{id}' ?", { id }))) return;
        const response = await fetch(`/api/acquisition/connections/${encodeURIComponent(id)}`, {
            method: 'DELETE',
            credentials: 'include',
        });
        try {
            await checkResponse(response);
        } catch (e) {
            return;
        }
        await loadConnections();
    }

    // ─── Mappings ────────────────────────────────────────────────────────────────

    const workspace = new window.MappingWorkspace();
    let page = 0;
    const pageSize = 100;
    let applying = false;

    function updateDraftSummary() {
        diagnostics?.draftChanged();
        const count = workspace.summary();
        document.getElementById('mappingChanges').textContent = tr('acquisition.batch.summary', '{added} ajout(s), {changed} modification(s), {removed} suppression(s)', count);
        document.getElementById('applyMappingsBtn').disabled = applying || !workspace.dirty;
        document.getElementById('discardMappingsBtn').disabled = applying || !workspace.dirty;
        if (window.AssistantHost) document.dispatchEvent(new Event('acquisition-assistant-workspace-change'));
    }

    function filteredMappings() {
        const query = document.getElementById('mappingSearch').value.toLowerCase();
        return workspace.points.filter(m => (!document.getElementById('mappingStatusFilter').value || diagnostics?.matches(m.id, document.getElementById('mappingStatusFilter').value)) && (!mappingConnectionFilter.value || m.connection_id === mappingConnectionFilter.value) &&
            (!query || [m.context_path, m.address, m.description || ''].some(v => v.toLowerCase().includes(query))));
    }

    function updatePagination(count) {
        const pages = Math.max(1, Math.ceil(count / pageSize));
        const start = count ? page * pageSize + 1 : 0;
        const end = Math.min((page + 1) * pageSize, count);
        document.getElementById('mappingPage').textContent = count === 0
            ? tr('acquisition.batch.empty', 'Aucun point')
            : tr('acquisition.batch.page', 'Points {start} à {end} sur {count} — page {page} sur {pages}',
                { start, end, count, page: page + 1, pages });
        for (const [id, disabled] of [['mappingPrevious', page === 0], ['mappingNext', page + 1 === pages]]) {
            const button = document.getElementById(id);
            button.disabled = disabled;
            button.hidden = pages <= 1;
        }
    }

    function renderMappings() {
        const filtered = filteredMappings();
        const pages = Math.max(1, Math.ceil(filtered.length / pageSize));
        page = Math.max(0, Math.min(page, pages - 1));
        mappingsBody.innerHTML = '';
        runtimeCells.clear();
        const visible = filtered.slice(page * pageSize, (page + 1) * pageSize);
        renderedIds = visible.map(m => m.id).join(',');
        visible.forEach(m => mappingsBody.appendChild(buildMappingRow(m)));
        updatePagination(filtered.length);
        updateDraftSummary();
        renderRuntimeCells(runtimeById);
    }

    window.addEventListener('beforeunload', event => {
        if (workspace.dirty) { event.preventDefault(); event.returnValue = ''; }
    });
    let editingMappingId = null;
    let bindableVariables = [];
    let bindableSchedulers = [];
    const ioTypeByTemplate = { IoInt: 'int', IoFloat: 'float', IoString: 'string', IoBool: 'bool' };
    let bindableIoTypes = new Map();
    let editingMapping = null;
    const runtimeCells = new Map();
    let runtimeLoading = false;

    function inferredIoType(path) {
        const dataPath = path.endsWith('.data') ? path : `${path}.data`;
        const direct = bindableIoTypes.get(path) || bindableIoTypes.get(dataPath);
        if (direct) return direct;
        const matches = [...bindableIoTypes].filter(([candidate]) => dataPath.endsWith(`.${candidate}`));
        return matches.length === 1 ? matches[0][1] : undefined;
    }

    // Repeindre uniquement les cellules runtime à partir du dernier snapshot.
    // Recherche et pagination ne déclenchent pas de requête réseau supplémentaire.
    function renderRuntimeCells(byId) {
        for (const [id, cell] of runtimeCells) {
            cell.removeAttribute('data-i18n');
            if (runtimeUnavailable) {
                cell.className = 'runtime-cell';
                localize(cell, 'acquisition.runtime.unavailable', 'État runtime indisponible');
                continue;
            }
            const status = byId.get(id);
            const state = status ? status.state : 'waiting';
            cell.className = `runtime-cell runtime-${state}`;
            cell.innerHTML = '';
            const label = document.createElement('strong');
            const labels = { waiting: 'En attente', ok: 'Opérationnel', error: 'En erreur', stopped: 'Arrêté' };
            localize(label, `acquisition.runtime.${state}`, labels[state] || state);
            cell.appendChild(label);
            if (status) {
                const detail = document.createElement('div');
                detail.textContent = Object.values(status.errors || {}).join(' · ');
                cell.appendChild(detail);
                cell.title = status.last_success
                    ? tr('acquisition.runtime.lastSuccess', 'Dernier succès : {time}', { time: new Date(status.last_success).toLocaleString() }) : '';
            }
            const inspect = document.createElement('button');
            inspect.type = 'button'; inspect.className = 'btn btn-secondary btn-sm';
            localize(inspect, 'acquisition.diagnostics.inspect', 'Diagnostic');
            inspect.addEventListener('click', () => diagnostics.showPoint(id));
            cell.appendChild(inspect);
        }
    }

    async function loadRuntimeStatus() {
        if (runtimeLoading) return;
        runtimeLoading = true;
        const summary = document.getElementById('mappingRuntimeSummary');
        try {
            const response = await fetch('/api/acquisition/status', { credentials: 'include' });
            if (!response.ok) throw new Error('status unavailable');
            const statuses = await response.json();
            const byId = new Map(statuses.map(status => [status.id, status]));
            runtimeById = byId;
            runtimeUnavailable = false;
            let connectionStatuses = [];
            try {
                const connectionsResponse = await fetch('/api/acquisition/connections/status', { credentials: 'include' });
                if (connectionsResponse.ok) connectionStatuses = await connectionsResponse.json();
            } catch (_) { /* Le diagnostic des points reste disponible. */ }
            diagnostics.setRuntime(statuses, connectionStatuses);
            // Actualiser l'appartenance au filtre sans détruire une saisie active.
            if (document.getElementById('mappingStatusFilter').value && !mappingsBody.contains?.(document.activeElement)) {
                const visible = filteredMappings().slice(page * pageSize, (page + 1) * pageSize).map(m => m.id).join(',');
                if (visible !== renderedIds) renderMappings();
            }
            const failures = statuses.filter(status => status.state === 'error');
            summary.hidden = failures.length === 0;
            // Dynamic count cannot be stored in a static translation attribute.
            summary.removeAttribute('data-i18n');
            summary.textContent = tr('acquisition.runtime.errors', '{count} mapping(s) en erreur', { count: failures.length });
            renderRuntimeCells(byId);
        } catch (_) {
            runtimeUnavailable = true;
            diagnostics.unavailable();
            summary.hidden = false;
            localize(summary, 'acquisition.runtime.unavailable', 'État runtime indisponible');
            for (const cell of runtimeCells.values()) {
                cell.className = 'runtime-cell';
                localize(cell, 'acquisition.runtime.unavailable', 'État runtime indisponible');
            }
        } finally { runtimeLoading = false; }
    }

    function isScheduleMapping(connectionId, address) {
        return connectionById(connectionId)?.protocol === 'bacnet_ip' && /^schedule:\d+$/.test(address.trim());
    }

    async function loadBindableSchedulers() {
        if (!connections.some(connection => connection.protocol === 'bacnet_ip')) return;
        try {
            const response = await fetch('/api/schedulers', { credentials: 'include' });
            if (response.ok) bindableSchedulers = (await response.json()).map(scheduler => scheduler.name);
        } catch (_) { /* La saisie du nom reste disponible. */ }
    }

    async function loadBindableVariables() {
        try {
            const response = await fetch('/api/context/bindable_variables', { credentials: 'include' });
            if (!response.ok) return; // droit/module designer absent : simple champ texte libre, pas bloquant
            const variables = await response.json();
            const measurements = variables.filter((v) => ioTypes.includes(v.io_type) || ioTypeByTemplate[v.field_type]);
            bindableVariables = measurements.map((v) => v.path);
            bindableIoTypes = new Map(measurements.map((v) => [v.path, v.io_type || ioTypeByTemplate[v.field_type]]));
        } catch (e) {
            // Pas bloquant : le context_path reste un champ texte libre (tolérance déjà
            // appliquée côté résolution runtime, cf. docs/internals/acquisition-architecture.md).
        }
    }

    // ─── Autocomplétion custom (positionnée en JS, fiable même dans une table
    // avec overflow-x: auto — contrairement au <datalist> natif) ───────────────
    let autocompleteBox = null;

    function ensureAutocompleteBox() {
        if (!autocompleteBox) {
            autocompleteBox = document.createElement('div');
            autocompleteBox.className = 'autocomplete-list';
            document.body.appendChild(autocompleteBox);
        }
        return autocompleteBox;
    }

    function attachAutocomplete(inputEl, getItems) {
        const box = ensureAutocompleteBox();
        function showSuggestions() {
            const query = inputEl.value.trim().toLowerCase();
            const items = getItems().filter((item) => !query || item.toLowerCase().includes(query)).slice(0, 20);
            if (items.length === 0) { box.classList.remove('show'); return; }
            box.innerHTML = '';
            items.forEach((item) => {
                const el = document.createElement('div');
                el.className = 'autocomplete-item';
                el.textContent = item;
                el.addEventListener('mousedown', (event) => {
                    event.preventDefault(); // évite que le blur ne ferme la liste avant le clic
                    inputEl.value = item;
                    inputEl.dispatchEvent(new Event('change', { bubbles: true }));
                    box.classList.remove('show');
                });
                box.appendChild(el);
            });
            const rect = inputEl.getBoundingClientRect();
            box.style.left = `${rect.left}px`;
            box.style.top = `${rect.bottom + 2}px`;
            box.style.width = `${Math.max(rect.width, 220)}px`;
            box.classList.add('show');
        }
        inputEl.addEventListener('focus', showSuggestions);
        inputEl.addEventListener('input', showSuggestions);
        inputEl.addEventListener('blur', () => setTimeout(() => box.classList.remove('show'), 150));
    }

    function connectionById(id) {
        return connections.find((c) => c.id === id);
    }

    function protocolOf(connection) {
        return connection ? protocols.find((p) => p.protocol_id === connection.protocol) : undefined;
    }

    function updateAddressHelp() {
        const protocol = protocolOf(connectionById(mappingConnectionSelect.value));
        if (!protocol) { mappingAddressHelp.textContent = ''; return; }
        mappingAddressInput.placeholder = protocol.address_help.placeholder || '';
        const description = tr(`acquisition.protocols.${protocol.protocol_id}.addressHelp`, protocol.address_help.description);
        mappingAddressHelp.textContent = `${description} ${tr('acquisition.address.examples', 'Exemples : {examples}', { examples: protocol.address_help.example })}`;
    }

    function updateScalingVisibility() {
        mappingScalingFields.classList.toggle('hidden', !mappingScalingEnabled.checked);
    }

    function debounce(fn, delayMs) {
        let timer = null;
        return (...args) => {
            clearTimeout(timer);
            timer = setTimeout(() => fn(...args), delayMs);
        };
    }

    function buildScalingCell(initialScaling, onPatch) {
        const cell = document.createElement('td');
        const controls = document.createElement('div');
        controls.className = 'scaling-cell';

        const enableCheckbox = document.createElement('input');
        enableCheckbox.type = 'checkbox';
        enableCheckbox.checked = !!initialScaling;

        const inline = document.createElement('div');
        inline.className = 'scaling-inline' + (initialScaling ? '' : ' hidden');

        const rawMin = document.createElement('input');
        rawMin.type = 'number'; rawMin.step = 'any'; rawMin.className = 'grid-input grid-input-sm';
        localize(rawMin, 'acquisition.scaling.rawMin', 'Brut min', 'title');
        rawMin.value = initialScaling ? initialScaling.raw_min : 0;
        const rawMax = document.createElement('input');
        rawMax.type = 'number'; rawMax.step = 'any'; rawMax.className = 'grid-input grid-input-sm';
        localize(rawMax, 'acquisition.scaling.rawMax', 'Brut max', 'title');
        rawMax.value = initialScaling ? initialScaling.raw_max : 100;
        const arrow = document.createElement('span');
        arrow.textContent = '→';
        const engMin = document.createElement('input');
        engMin.type = 'number'; engMin.step = 'any'; engMin.className = 'grid-input grid-input-sm';
        localize(engMin, 'acquisition.scaling.engMin', 'Ingénierie min', 'title');
        engMin.value = initialScaling ? initialScaling.eng_min : 0;
        const engMax = document.createElement('input');
        engMax.type = 'number'; engMax.step = 'any'; engMax.className = 'grid-input grid-input-sm';
        localize(engMax, 'acquisition.scaling.engMax', 'Ingénierie max', 'title');
        engMax.value = initialScaling ? initialScaling.eng_max : 100;
        const clampLabel = document.createElement('label');
        const clampCheckbox = document.createElement('input');
        clampCheckbox.type = 'checkbox';
        clampCheckbox.checked = !!(initialScaling && initialScaling.clamp);
        clampLabel.appendChild(clampCheckbox);
        const clampText = document.createElement('span');
        localize(clampText, 'acquisition.scaling.clamp', 'Limiter aux bornes (clamp)');
        clampLabel.appendChild(clampText);

        inline.appendChild(rawMin);
        inline.appendChild(rawMax);
        inline.appendChild(arrow);
        inline.appendChild(engMin);
        inline.appendChild(engMax);
        inline.appendChild(clampLabel);

        function currentScaling() {
            return {
                enabled: true,
                raw_min: parseFloat(rawMin.value) || 0,
                raw_max: parseFloat(rawMax.value) || 0,
                eng_min: parseFloat(engMin.value) || 0,
                eng_max: parseFloat(engMax.value) || 0,
                clamp: clampCheckbox.checked,
            };
        }

        enableCheckbox.addEventListener('change', () => {
            inline.classList.toggle('hidden', !enableCheckbox.checked);
            onPatch(enableCheckbox.checked ? currentScaling() : null);
        });
        [rawMin, rawMax, engMin, engMax, clampCheckbox].forEach((input) => {
            input.addEventListener('change', () => { if (enableCheckbox.checked) onPatch(currentScaling()); });
        });

        controls.appendChild(enableCheckbox);
        controls.appendChild(inline);
        cell.appendChild(controls);
        return cell;
    }

    /// Valide une adresse (sans bloquer la saisie) et colore le champ en rouge si invalide.
    async function validateAddressInput(connectionId, inputEl) {
        const connection = connectionById(connectionId);
        if (!connection || !inputEl.value.trim()) { inputEl.classList.remove('invalid'); return; }
        try {
            const response = await fetch('/api/acquisition/validate_address', {
                method: 'POST',
                credentials: 'include',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ protocol: connection.protocol, config: connection.config, address: inputEl.value }),
            });
            if (!response.ok) return;
            const result = await response.json();
            inputEl.classList.toggle('invalid', !result.valid);
            inputEl.removeAttribute('data-i18n-title');
            if (!result.valid && !result.error) localize(inputEl, 'acquisition.address.invalid', 'Adresse invalide', 'title');
            else inputEl.title = result.valid ? '' : result.error;
        } catch (e) {
            // Validation live best-effort : une erreur réseau ne doit pas bloquer la saisie.
        }
    }
    const debouncedValidateAddress = debounce(validateAddressInput, 400);

    // Les contrôles ne modifient que le brouillon local. Aucun redémarrage réseau
    // n'est déclenché avant l'application explicite du lot.
    async function patchMapping(mapping, changes) {
        Object.assign(mapping, changes);
        updateDraftSummary();
        return true;
    }

    async function tryCreateFromDraft(draft) {
        if (!draft.connection_id || !draft.context_path.trim() || !draft.address.trim()) return false;
        workspace.add(draft);
        renderMappings();
        resetDraftRow();
        return true;
    }

    function resetDraftRow() {
        mappingDraftBody.innerHTML = '';
        mappingDraftBody.appendChild(buildMappingRow({
            id: null, connection_id: mappingConnectionFilter.value || connections[0]?.id || '',
            context_path: '', address: '', direction: 'read', io_type: null,
            deadband: 0, description: null, scaling: null,
        }));
    }

    window.AcquisitionAssistantWorkspace = {
        dirty: () => workspace.dirty,
        async refresh() {
            await loadConnections();
            await loadMappings();
            await loadRuntimeStatus();
        }
    };

    async function loadMappings() {
        // Un filtre ne recharge jamais les données : le brouillon porte sur le projet entier.
        if (workspace.dirty) { renderMappings(); return; }
        const response = await fetch('/api/acquisition/mappings', { credentials: 'include' });
        await checkResponse(response);
        workspace.reset(await response.json());
        renderMappings();
        resetDraftRow();
        await loadRuntimeStatus();
    }

    // Construit une ligne persistante dans le brouillon ou la ligne de création rapide.
    function buildMappingRow(m) {
        const isDraft = !m.id;
        const row = document.createElement('tr');
        if (isDraft) row.classList.add('draft-row');

        async function commit(changes) {
            if (isDraft) {
                Object.assign(m, changes);
                await tryCreateFromDraft(m);
                return;
            }
            await patchMapping(m, changes);
        }

        // Connexion
        const connCell = document.createElement('td');
        const connSelect = document.createElement('select');
        connSelect.className = 'grid-input';
        connections.forEach((c) => {
            const option = document.createElement('option');
            option.value = c.id;
            option.textContent = `${c.name} (${c.id})`;
            if (c.id === m.connection_id) option.selected = true;
            connSelect.appendChild(option);
        });
        connSelect.addEventListener('change', async () => {
            await commit({ connection_id: connSelect.value });
            if (isDraft) updateAddressPlaceholder();
            debouncedValidateAddress(connSelect.value, addressInput);
        });
        connCell.appendChild(connSelect);

        // Chemin du contexte (autocomplétion custom, cf. bindableVariables)
        const pathCell = document.createElement('td');
        const pathInput = document.createElement('input');
        pathInput.type = 'text';
        pathInput.className = 'grid-input';
        pathInput.placeholder = isDraft ? 'sensors.zone1.temperature' : '';
        pathInput.value = m.context_path;
        pathInput.addEventListener('change', () => {
            const contextPath = pathInput.value.trim();
            const ioType = inferredIoType(contextPath);
            return commit({ context_path: contextPath, io_type: ioType || null });
        });
        attachAutocomplete(pathInput, () => isScheduleMapping(connSelect.value, addressInput.value) ? bindableSchedulers : bindableVariables);
        pathCell.appendChild(pathInput);

        // Adresse technique, validation live (encadré rouge si invalide)
        const addressCell = document.createElement('td');
        const addressInput = document.createElement('input');
        addressInput.type = 'text';
        addressInput.className = 'grid-input';
        function updateAddressPlaceholder() {
            const protocol = protocolOf(connectionById(connSelect.value || m.connection_id));
            const placeholder = protocol?.address_help?.placeholder;
            if (placeholder) {
                addressInput.removeAttribute('data-i18n-placeholder');
                addressInput.placeholder = placeholder;
            } else {
                localize(addressInput, 'acquisition.address.example', 'ex: HR100:FLOAT32', 'placeholder');
            }
        }
        if (isDraft) updateAddressPlaceholder();
        addressInput.value = m.address;
        addressInput.addEventListener('input', () => debouncedValidateAddress(connSelect.value, addressInput));
        addressInput.addEventListener('change', async () => {
            await commit({ address: addressInput.value.trim() });
            validateAddressInput(connSelect.value, addressInput);
        });
        addressCell.appendChild(addressInput);

        // Direction
        const directionCell = document.createElement('td');
        const directionSelect = document.createElement('select');
        directionSelect.className = 'grid-input';
        [['read', 'Lecture'], ['write', 'Écriture'], ['bidirectional', 'Bidirectionnel']].forEach(([value, label]) => {
            const option = document.createElement('option');
            option.value = value;
            localize(option, `acquisition.direction.${value}`, label);
            if (value === m.direction) option.selected = true;
            directionSelect.appendChild(option);
        });
        directionSelect.addEventListener('change', () => commit({ direction: directionSelect.value }));
        directionCell.appendChild(directionSelect);

        // Deadband
        const deadbandCell = document.createElement('td');
        const deadbandInput = document.createElement('input');
        deadbandInput.type = 'number';
        deadbandInput.step = 'any';
        deadbandInput.className = 'grid-input grid-input-sm';
        deadbandInput.value = m.deadband;
        deadbandInput.addEventListener('change', () => commit({ deadband: parseFloat(deadbandInput.value) || 0 }));
        deadbandCell.appendChild(deadbandInput);

        // Scaling, éditable directement dans la grille
        const scalingCell = buildScalingCell(m.scaling, (scaling) => commit({ scaling }));

        // Actions : "..." (dialogue complet) + "✕" (suppression) — absentes sur le brouillon
        const actionsCell = document.createElement('td');
        const actions = document.createElement('div');
        actions.className = 'row-actions';
        actionsCell.appendChild(actions);
        if (!isDraft) {
            const moreBtn = document.createElement('button');
            moreBtn.type = 'button';
            moreBtn.className = 'icon-btn';
            localize(moreBtn, 'acquisition.fullEdit', 'Édition complète', 'title');
            localize(moreBtn, 'acquisition.fullEdit', 'Édition complète', 'aria-label');
            moreBtn.textContent = '…';
            moreBtn.addEventListener('click', () => openMappingDialog(m));
            const deleteBtn = document.createElement('button');
            deleteBtn.type = 'button';
            deleteBtn.className = 'icon-btn danger';
            localize(deleteBtn, 'acquisition.delete', 'Supprimer', 'title');
            localize(deleteBtn, 'acquisition.delete', 'Supprimer', 'aria-label');
            deleteBtn.textContent = '✕';
            deleteBtn.addEventListener('click', () => deleteMapping(m.id));
            if (canBrowseContext) {
                const contextLink = document.createElement('a');
                contextLink.className = 'icon-btn';
                contextLink.href = `/debug/?path=${encodeURIComponent(m.context_path)}`;
                contextLink.target = '_blank'; contextLink.rel = 'noopener';
                contextLink.textContent = '↗';
                localize(contextLink, 'acquisition.contextBrowser', 'Voir dans le contexte', 'title');
                localize(contextLink, 'acquisition.contextBrowser', 'Voir dans le contexte', 'aria-label');
                actions.appendChild(contextLink);
            }
            actions.appendChild(moreBtn);
            actions.appendChild(deleteBtn);
        }

        row.appendChild(connCell);
        row.appendChild(pathCell);
        row.appendChild(addressCell);
        row.appendChild(directionCell);
        row.appendChild(deadbandCell);
        row.appendChild(scalingCell);
        row.appendChild(actionsCell);
        const runtimeCell = document.createElement('td');
        runtimeCell.className = 'runtime-cell';
        if (!isDraft) {
            runtimeCells.set(m.id, runtimeCell);
            localize(runtimeCell, 'acquisition.runtime.waiting', 'En attente');
        }
        row.appendChild(runtimeCell);
        return row;
    }


    function openMappingDialog(mapping) {
        editingMappingId = mapping ? mapping.id : null;
        editingMapping = mapping;
        localize(mappingDialogTitle, mapping ? 'acquisition.mapping.edit' : 'acquisition.mapping.new', mapping ? 'Modifier le mapping' : 'Nouveau mapping');
        mappingAddressValidation.removeAttribute('data-i18n');
        mappingAddressValidation.textContent = '';
        mappingAddressValidation.className = '';

        mappingConnectionSelect.value = mapping ? mapping.connection_id : (mappingConnectionFilter.value || (connections[0] && connections[0].id) || '');
        mappingContextPathInput.value = mapping ? mapping.context_path : '';
        mappingAddressInput.value = mapping ? mapping.address : '';
        mappingDirectionSelect.value = mapping ? mapping.direction : 'read';
        mappingDeadbandInput.value = mapping ? mapping.deadband : 0;
        mappingDescriptionInput.value = mapping && mapping.description ? mapping.description : '';

        const scaling = mapping && mapping.scaling;
        mappingScalingEnabled.checked = !!scaling;
        mappingRawMin.value = scaling ? scaling.raw_min : 0;
        mappingRawMax.value = scaling ? scaling.raw_max : 100;
        mappingEngMin.value = scaling ? scaling.eng_min : 0;
        mappingEngMax.value = scaling ? scaling.eng_max : 100;
        mappingClamp.checked = !!(scaling && scaling.clamp);
        updateScalingVisibility();
        updateAddressHelp();
        mappingDialog.classList.add('show');
    }

    mappingConnectionSelect.addEventListener('change', updateAddressHelp);
    mappingScalingEnabled.addEventListener('change', updateScalingVisibility);
    mappingConnectionFilter.addEventListener('change', () => { page = 0; renderMappings(); resetDraftRow(); });
    attachAutocomplete(mappingContextPathInput, () =>
        isScheduleMapping(mappingConnectionSelect.value, mappingAddressInput.value) ? bindableSchedulers : bindableVariables
    );
    document.getElementById('newMappingBtn').addEventListener('click', () => openMappingDialog(null));
    document.getElementById('cancelMappingBtn').addEventListener('click', () => mappingDialog.classList.remove('show'));

    document.getElementById('validateAddressBtn').addEventListener('click', async () => {
        const connection = connectionById(mappingConnectionSelect.value);
        if (!connection) return;
        const response = await fetch('/api/acquisition/validate_address', {
            method: 'POST',
            credentials: 'include',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ protocol: connection.protocol, config: connection.config, address: mappingAddressInput.value }),
        });
        try {
            await checkResponse(response);
        } catch (e) {
            return;
        }
        const result = await response.json();
        if (result.valid || !result.error) {
            localize(mappingAddressValidation, result.valid ? 'acquisition.address.valid' : 'acquisition.address.invalid', result.valid ? 'Adresse valide' : 'Adresse invalide');
        } else {
            mappingAddressValidation.removeAttribute('data-i18n');
            mappingAddressValidation.textContent = result.error;
        }
        mappingAddressValidation.className = result.valid ? 'valid' : 'invalid';
    });

    mappingForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        const contextPath = mappingContextPathInput.value.trim();
        const schedule = isScheduleMapping(mappingConnectionSelect.value, mappingAddressInput.value);
        const ioType = schedule ? null : inferredIoType(contextPath) ||
            (editingMapping && editingMapping.context_path === contextPath ? editingMapping.io_type : undefined);
        const payload = {
            connection_id: mappingConnectionSelect.value,
            context_path: mappingContextPathInput.value.trim(),
            address: mappingAddressInput.value.trim(),
            direction: schedule ? 'read' : mappingDirectionSelect.value,
            io_type: ioType || null,
            deadband: schedule ? 0 : parseFloat(mappingDeadbandInput.value) || 0,
            description: mappingDescriptionInput.value.trim() || null,
            scaling: !schedule && mappingScalingEnabled.checked ? {
                enabled: true,
                raw_min: parseFloat(mappingRawMin.value) || 0,
                raw_max: parseFloat(mappingRawMax.value) || 0,
                eng_min: parseFloat(mappingEngMin.value) || 0,
                eng_max: parseFloat(mappingEngMax.value) || 0,
                clamp: mappingClamp.checked,
            } : null,
        };
        if (editingMapping) await patchMapping(editingMapping, payload);
        else workspace.add(payload);
        mappingDialog.classList.remove('show');
        renderMappings();
    });

    async function deleteMapping(id) {
        workspace.remove(id);
        renderMappings();
    }

    document.getElementById('mappingStatusFilter').addEventListener('change', () => { page = 0; renderMappings(); });
    document.getElementById('mappingSearch').addEventListener('input', () => { page = 0; renderMappings(); });
    document.getElementById('mappingPrevious').addEventListener('click', () => { page--; renderMappings(); });
    document.getElementById('mappingNext').addEventListener('click', () => { page++; renderMappings(); });
    document.getElementById('discardMappingsBtn').addEventListener('click', () => {
        if (!window.confirm(tr('acquisition.batch.discardConfirm', 'Abandonner toutes les modifications en attente ?'))) return;
        workspace.reset(workspace.baseline);
        renderMappings();
        resetDraftRow();
    });
    document.getElementById('applyMappingsBtn').addEventListener('click', async () => {
        if (applying || !workspace.dirty) return;
        applying = true;
        updateDraftSummary();
        // Bloque l'édition pendant l'envoi pour ne pas perdre une saisie concurrente.
        document.getElementById('tab-mappings').inert = true;
        try {
            const response = await fetch('/api/acquisition/mappings/apply', {
                method: 'POST', credentials: 'include', headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ baseline: workspace.baseline, mappings: workspace.points }),
            });
            if (response.status === 400) {
                const result = await response.json();
                if (Array.isArray(result.issues)) diagnostics.showValidation(result.issues);
                throw new Error('invalid mappings');
            }
            await checkResponse(response);
            workspace.reset(await response.json());
            renderMappings();
            resetDraftRow();
        } catch (error) {
            // Le brouillon reste intact si validation, conflit ou réseau échouent.
            document.getElementById('mappingChanges').textContent = tr('acquisition.batch.failed', 'Application échouée. Brouillon conservé.');
        } finally {
            applying = false;
            document.getElementById('tab-mappings').inert = false;
            document.getElementById('applyMappingsBtn').disabled = !workspace.dirty;
            document.getElementById('discardMappingsBtn').disabled = !workspace.dirty;
        }
    });
    diagnostics = window.AcquisitionDiagnostics.bind({ tr, workspace,
        getConnectionCells: () => connectionRuntimeCells, openPoint: openMappingDialog });
    const appendScheduleAction = window.AcquisitionBacnetScheduleLink.bind({
        tr, checkResponse, workspace,
        onChange: renderMappings,
    });
    window.AcquisitionAssistance.bind({ getConnections: () => connections, getProtocols: () => protocols, getDefaultConnection: () => mappingConnectionFilter.value,
        workspace, inferType: inferredIoType, render: renderMappings, tr, localizeSchema: localizeProtocolSchema, appendScheduleAction });
    window.MappingCsvUi.bind({ workspace, getConnections: () => connections,
        getVisible: filteredMappings, render: renderMappings, inferType: inferredIoType, tr });

    // ─── Onglets ─────────────────────────────────────────────────────────────────

    function activateTab(btn) {
        document.querySelectorAll('.tab-btn').forEach((b) => b.classList.remove('active'));
        document.querySelectorAll('.tab-panel').forEach((p) => p.classList.remove('active'));
        btn.classList.add('active');
        document.getElementById(`tab-${btn.dataset.tab}`).classList.add('active');
    }
    document.querySelectorAll('.tab-btn').forEach((btn) => {
        btn.addEventListener('click', () => activateTab(btn));
        if (window.location && window.location.hash === `#${btn.dataset.tab}`) activateTab(btn);
    });

    if (i18n) {
        window.addEventListener('instantservice:languagechange', () => {
            updateConnectionDialogTitle();
            updateDraftSummary();
            updatePagination(filteredMappings().length);
            updateAddressHelp();
            loadRuntimeStatus();
        });
    }

    (async function init() {
        if (i18n) await i18n.ready;
        try {
            const response = await fetch('/api/auth/me', { credentials: 'include', cache: 'no-store' });
            if (response.ok) {
                const user = await response.json();
                canBrowseContext = !user.must_change_password && ['debug.view_context', 'context.read_variables'].every(right => (user.builtin_rights || []).includes(right));
            }
        } catch (_) { canBrowseContext = false; }
        await loadProtocols();
        await loadConnections();
        await Promise.all([loadBindableVariables(), loadBindableSchedulers()]);
        await loadMappings();
        if (typeof window.setInterval === 'function') window.setInterval(loadRuntimeStatus, 2000);
    })();
})();
