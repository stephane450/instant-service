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
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const path = require('node:path');

async function makePage(language, protocolId = 'modbus_tcp', runtimeStatuses = [], pageOptions = {}) {
    const nodes = [];
    function element() {
        const node = {
            value: '', children: [], listeners: {}, style: {}, attributes: {},
            setAttribute(name, value) { this.attributes[name] = value; this[name] = value; },
            getAttribute(name) { return this.attributes[name]; },
            removeAttribute(name) { delete this.attributes[name]; },
            matches(selector) { return Object.hasOwn(this.attributes, selector.slice(1, -1)); },
            querySelectorAll(selector) {
                return this.children.flatMap(child => [child, ...(child.querySelectorAll ? child.querySelectorAll('*') : [])])
                    .filter(child => selector === '*' || (child.matches && child.matches(selector)));
            },
            classList: { add() {}, remove() {}, toggle() {} },
            set innerHTML(value) { this.children = []; },
            appendChild(child) { this.children.push(child); },
            remove() {}, click() {}, focus() { this.focused = true; document.activeElement = this; },
            showModal() { this.open = true; }, close() { this.open = false; },
            blur() { document.activeElement = null; },
            contains(other) { return this === other || this.children.some(child => child.contains?.(other)); },
            addEventListener(event, handler) { this.listeners[event] = handler; },
            getBoundingClientRect() { return { left: 0, bottom: 20, width: 200 }; },
            async emit(event) { await this.listeners[event]({ preventDefault() {} }); },
        };
        nodes.push(node);
        return node;
    }
    const elements = new Map();
    const document = {
        body: element(), documentElement: {}, readyState: 'complete',
        createElement: element, createTextNode: text => ({ textContent: text }),
        querySelectorAll: selector => selector.startsWith('[') ? nodes.filter(node => node.matches(selector)) : [],
        getElementById(id) {
            if (!elements.has(id)) elements.set(id, element());
            return elements.get(id);
        },
    };
    const requests = [];
    const alerts = [];
    const copies = [];
    const downloads = [];
    const confirmations = [];
    const listeners = new Map();
    const pollers = [];
    const protocol = {
        protocol_id: protocolId,
        connection_config_schema: {
            type: 'object', properties: {
                host: { type: 'string', title: 'Adresse IP / hostname' },
                unit_id: { type: 'integer', title: 'Unit ID (esclave)' },
                read_frames: { type: 'array', title: 'Trames de lecture', items: {
                    type: 'object', properties: {
                        id: { type: 'string', title: 'Identifiant de trame' },
                        function: { type: 'string', enum: ['coils', 'holding_registers'] },
                        start: { type: 'integer' },
                    }
                } },
                write_rules: { type: 'array', title: "Règles d'écriture par plage", items: {
                    type: 'object', properties: {
                        range: { type: 'array', title: "Plage d'adresses (inclusive)", items: [
                            { type: 'integer', title: 'start' }, { type: 'integer', title: 'quantity' }
                        ] }
                    }
                } }
            }
        },
        assistance: pageOptions.assistanceCapabilities || [],
        address_help: { description: 'Description technique française', placeholder: 'HR100:FLOAT32:BE', example: 'HR100:FLOAT32:BE' }
    };
    const connection = {
        id: 'plc', name: 'PLC français', protocol: protocolId, enabled: true,
        config: pageOptions.connectionConfig || { host: '192.0.2.20', unit_id: 1, read_frames: [{ id: 'fast', function: 'holding_registers', start: 100 }], write_rules: [{ range: [100, 3] }] }
    };
    const mapping = {
        id: 'temp', connection_id: 'plc', context_path: 'sensors.temperature',
        address: 'HR100:FLOAT32', direction: 'read', io_type: 'float', deadband: 0,
    };
    const sandbox = {
        document, setTimeout, clearTimeout, Blob, AbortController,
        URL: { createObjectURL(blob) { downloads.push(blob); return 'blob:test'; }, revokeObjectURL() {} },
        navigator: { clipboard: { async writeText(text) { copies.push(text); } } },
        CustomEvent: class { constructor(type) { this.type = type; } },
        window: {
            crypto: require('node:crypto').webcrypto,
            setInterval: callback => pollers.push(callback),
            alert: message => alerts.push(message),
            confirm: message => { confirmations.push(message); return false; },
            InstantServiceErrorBanner: { handleApiError() {} },
            localStorage: { getItem: () => null, setItem() {} },
            addEventListener(name, callback) {
                if (!listeners.has(name)) listeners.set(name, []);
                listeners.get(name).push(callback);
            },
            dispatchEvent(event) { (listeners.get(event.type) || []).forEach(callback => callback(event)); },
        },
        async fetch(url, options = {}) {
            if (options.method === 'PUT' || (options.method === 'POST' && (url.endsWith('/mappings') || url.endsWith('/mappings/apply') || url.endsWith('/mappings/validate') || url.endsWith('/assistance') || url.endsWith('/connections')))) {
                requests.push({ url, method: options.method, payload: JSON.parse(options.body) });
            }
            if (url.endsWith('/assistance') && pageOptions.assistanceResponder) {
                return { ok: true, json: async () => pageOptions.assistanceResponder(JSON.parse(options.body), options.signal) };
            }
            const data = url === '/api/auth/me' ? (pageOptions.user || { builtin_rights: [] }) : url.endsWith('/assistance') ? (pageOptions.assistanceResult || { candidates: [], warnings: [] })
                : url.endsWith('/mappings/validate') ? (pageOptions.validationReport || { issues: [], unresolved_type_count: 0 })
                : url.endsWith('/mappings/apply') ? (pageOptions.applyIssues ? { issues: pageOptions.applyIssues } : JSON.parse(options.body).mappings) : url === '/api/config/ui' ? { default_language: language, allow_language_selection: true }
                : url.includes('/protocols') ? [protocol]
                : url.includes('validate_address') ? { valid: true }
                : url === '/api/schedulers' ? (pageOptions.schedulers || [])
                : url === '/api/acquisition/connections/status' ? (pageOptions.connectionStatuses || [])
                : url.includes('/connections') ? [connection]
                : url.includes('/mappings') ? Array.from({ length: pageOptions.pointCount || 1 }, (_, i) => ({ ...mapping, id: i ? `point-${i}` : mapping.id }))
                : url === '/api/acquisition/status' ? runtimeStatuses
                : url.includes('/bindable_variables') ? [
                    { path: 'sensors.temperature.data', field_type: 'Float', io_type: 'float' },
                    { path: 'sensors.enabled.data', field_type: 'Boolean', io_type: 'bool' },
                    { path: 'sensors.counter', field_type: 'Int' },
                    { path: 'ordinary.data', field_type: 'Float' },
                ] : [];
            return { ok: !((pageOptions.failApply || pageOptions.applyIssues) && url.endsWith('/mappings/apply')), status: pageOptions.applyIssues && url.endsWith('/mappings/apply') ? 400 : 200, json: async () => data };
        },
    };
    if (language) {
        for (const file of ['../web/common/i18n-common.js', '../web/acquisition/i18n.js', '../web/common/i18n.js']) {
            vm.runInNewContext(fs.readFileSync(path.join(__dirname, file), 'utf8'), sandbox);
        }
    }
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../web/common/schema-form.js'), 'utf8'), sandbox);
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../web/acquisition/mapping-workspace.js'), 'utf8'), sandbox);
    for (const file of ['mapping-csv.js', 'mapping-csv-ui.js', 'diagnostics.js', 'bacnet-schedule-link.js', 'assistance.js', 'app.js']) {
        vm.runInNewContext(fs.readFileSync(path.join(__dirname, '../web/acquisition', file), 'utf8'), sandbox);
    }
    await new Promise(resolve => setImmediate(resolve));
    return { get: id => document.getElementById(id), copies, downloads, requests, alerts, confirmations, body: document.body, api: sandbox.window.InstantServiceI18n, nodes, protocol, connection, pollRuntime: () => pollers[0]() };
}

test('mapping dialog saves unresolved paths and infers known IO types', async () => {
    const { get, requests, alerts } = await makePage();
    await get('newMappingBtn').emit('click');
    get('mappingContextPathInput').value = 'future.temperature.data';
    get('mappingAddressInput').value = 'HR100:FLOAT32';
    await get('mappingForm').emit('submit');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, null);
    assert.equal(requests.at(-1).payload.mappings.at(-1).context_path, 'future.temperature.data');
    assert.equal(alerts.length, 0);
    await get('newMappingBtn').emit('click');
    get('mappingContextPathInput').value = 'sensors.temperature.data';
    await get('mappingForm').emit('submit');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, 'float');
    const edit = get('mappingsBody').children[0].children[6].children[0].children[0];
    await edit.emit('click');
    get('mappingContextPathInput').value = 'sensors.enabled.data';
    await get('mappingForm').emit('submit');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).method, 'POST');
    assert.equal(requests.at(-1).payload.mappings[0].io_type, 'bool');
});

test('inline draft derives Io type from the path without a type column', async () => {
    const { get, requests } = await makePage();
    const draft = get('mappingDraftBody').children[0];
    const input = column => draft.children[column].children[0];
    assert.equal(draft.children.length, 8);
    input(1).value = 'sensors.temperature.data';
    await input(1).emit('change');
    input(2).value = 'HR100:FLOAT32';
    await input(2).emit('change');
    assert.equal(requests.length, 0);
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, 'float');
    const direction = get('mappingsBody').children[0].children[3].children[0];
    direction.value = 'bidirectional';
    await direction.emit('change');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).method, 'POST');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, 'float');
});

test('inline draft saves a not-yet-declared IO path without a blocking alert', async () => {
    const { get, requests, alerts } = await makePage();
    const draft = get('mappingDraftBody').children[0];
    const pathInput = draft.children[1].children[0];
    pathInput.value = 'future.temperature.data';
    await pathInput.emit('change');
    const addressInput = draft.children[2].children[0];
    addressInput.value = 'HR100:FLOAT32';
    await addressInput.emit('change');
    assert.equal(requests.length, 0);
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).method, 'POST');
    assert.equal(requests.at(-1).payload.mappings.at(-1).context_path, 'future.temperature.data');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, null);
    assert.equal(alerts.length, 0);
});

test('path autocomplete only suggests Io measurements, not primitive fields', async () => {
    const { get, body } = await makePage();
    const pathInput = get('mappingDraftBody').children[0].children[1].children[0];
    await pathInput.emit('focus');
    const suggestions = body.children.find(child => child.className === 'autocomplete-list');
    assert.deepEqual(suggestions.children.map(child => child.textContent), [
        'sensors.temperature.data', 'sensors.enabled.data',
    ]);
    await get('newMappingBtn').emit('click');
    const advanced = get('mappingContextPathInput');
    await advanced.emit('focus');
    assert.deepEqual(suggestions.children.map(child => child.textContent), [
        'sensors.temperature.data', 'sensors.enabled.data',
    ]);
    advanced.value = 'sensors.enabled.data';
    await get('mappingForm').emit('submit');
    await get('applyMappingsBtn').emit('click');
});

test('English acquisition labels switch in place without changing a draft or saving it', async () => {
    const { get, api, requests } = await makePage('en');
    const row = get('connectionsBody').children[0];
    assert.equal(row.children[1].textContent, 'PLC français');
    assert.equal(row.children[3].textContent, 'yes');
    assert.equal(row.children[4].children[0].textContent, 'Edit');
    const draft = get('mappingDraftBody').children[0];
    const address = draft.children[2].children[0];
    address.value = 'HR123:FLOAT32:BE';
    assert.equal(draft.children[3].children[0].children[0].textContent, 'Read');
    api.setLanguage('fr');
    assert.equal(row.children[3].textContent, 'oui');
    assert.equal(row.children[4].children[0].textContent, 'Modifier');
    assert.equal(draft.children[3].children[0].children[0].textContent, 'Lecture');
    assert.equal(address.value, 'HR123:FLOAT32:BE');
    assert.equal(get('mappingDraftBody').children[0], draft);
    assert.equal(requests.length, 0);
});

test('connection schema labels change without rebuilding fields or altering payloads', async () => {
    const { get, api, nodes, requests, protocol, connection } = await makePage('en');
    const originalSchema = JSON.stringify(protocol.connection_config_schema);
    await get('connectionsBody').children[0].children[4].children[0].emit('click');
    assert.equal(get('connectionDialogTitle').textContent, "Edit 'plc'");
    const hostLabel = nodes.find(node => node.attributes['data-i18n'] === 'acquisition.protocols.modbus_tcp.host.title');
    assert.equal(hostLabel.textContent, 'IP address / hostname');
    const root = get('protocolConfigContainer').children[0];
    const hostInput = root.children[0].children[1];
    hostInput.value = '192.0.2.99';
    api.setLanguage('fr');
    assert.equal(hostLabel.textContent, 'Adresse IP / hostname');
    assert.equal(get('connectionDialogTitle').textContent, "Modifier 'plc'");
    assert.equal(get('protocolConfigContainer').children[0], root);
    assert.equal(hostInput.value, '192.0.2.99');
    assert.equal(requests.length, 0);
    await get('connectionForm').emit('submit');
    assert.deepEqual(requests.at(-1).payload.config, { ...connection.config, host: '192.0.2.99' });
    assert.equal(requests.at(-1).payload.protocol, 'modbus_tcp');
    assert.equal(JSON.stringify(protocol.connection_config_schema), originalSchema);
});

test('English mapping dialogs preserve API enum values and localize validation and confirmation', async () => {
    const { get, api, requests, confirmations, alerts } = await makePage('en');
    await get('newMappingBtn').emit('click');
    assert.equal(get('mappingDialogTitle').textContent, 'New mapping');
    assert.equal(alerts.length, 0);
    get('mappingConnectionSelect').value = 'plc';
    get('mappingAddressInput').value = 'HR100:FLOAT32';
    await get('validateAddressBtn').emit('click');
    assert.equal(get('mappingAddressValidation').textContent, 'Valid address');
    api.setLanguage('fr');
    assert.equal(get('mappingAddressValidation').textContent, 'Adresse valide');
    api.setLanguage('en');
    get('mappingContextPathInput').value = 'sensors.temperature.data';
    get('mappingDirectionSelect').value = 'bidirectional';
    get('mappingDescriptionInput').value = 'Température chaufferie';
    await get('mappingForm').emit('submit');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.at(-1).payload.mappings.at(-1).direction, 'bidirectional');
    assert.equal(requests.at(-1).payload.mappings.at(-1).io_type, 'float');
    assert.equal(requests.at(-1).payload.mappings.at(-1).description, 'Température chaufferie');
    await get('mappingsBody').children[0].children[6].children[0].children[1].emit('click');
    assert.equal(confirmations.length, 0);
    assert.match(get('mappingChanges').textContent, /1 deleted/);
});

test('unknown protocol labels and descriptions keep their original text as fallback', async () => {
    const { get, api, nodes } = await makePage('en', 'custom_protocol');
    await get('connectionsBody').children[0].children[4].children[0].emit('click');
    const hostLabel = nodes.find(node => node.attributes['data-i18n'] === 'acquisition.protocols.custom_protocol.host.title');
    assert.equal(hostLabel.textContent, 'Adresse IP / hostname');
    api.setLanguage('fr');
    api.setLanguage('en');
    assert.equal(hostLabel.textContent, 'Adresse IP / hostname');
    await get('newMappingBtn').emit('click');
    assert.equal(get('mappingAddressHelp').textContent, 'Description technique française Examples: HR100:FLOAT32:BE');
    assert.equal(get('mappingAddressInput').placeholder, 'HR100:FLOAT32:BE');
});

test('runtime errors are visible and recover without rebuilding edited rows', async () => {
    const statuses = [{ id: 'temp', state: 'error', errors: { resolution: 'Chemin introuvable', read: 'BadNodeIdUnknown' }, last_success: null }];
    const { get, pollRuntime } = await makePage('en', 'opcua', statuses);
    const row = get('mappingsBody').children[0];
    const cell = row.children[7];
    assert.equal(cell.children[0].textContent, 'Error');
    assert.match(cell.children[1].textContent, /Chemin introuvable.*BadNodeIdUnknown/);
    assert.equal(get('mappingRuntimeSummary').hidden, false);
    const draftPath = get('mappingDraftBody').children[0].children[1].children[0];
    draftPath.value = 'draft not saved';
    statuses[0] = { id: 'temp', state: 'ok', errors: {}, last_success: '2026-10-16T17:00:00Z' };
    await pollRuntime();
    assert.equal(cell.children[0].textContent, 'Operational');
    assert.equal(cell.children[1].textContent, '');
    assert.equal(get('mappingRuntimeSummary').hidden, true);
    assert.equal(draftPath.value, 'draft not saved');
});

test('filtering preserves pending edits and applying sends one batch', async () => {
    const { get, requests } = await makePage();
    const input = get('mappingsBody').children[0].children[1].children[0];
    input.value = 'future.updated';
    await input.emit('change');
    assert.equal(requests.length, 0);
    get('mappingSearch').value = 'no match';
    await get('mappingSearch').emit('input');
    assert.equal(get('mappingsBody').children.length, 0);
    get('mappingSearch').value = '';
    await get('mappingSearch').emit('input');
    assert.equal(get('mappingsBody').children[0].children[1].children[0].value, 'future.updated');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests.length, 1);
    assert.equal(requests[0].url, '/api/acquisition/mappings/apply');
    assert.equal(requests[0].payload.baseline[0].context_path, 'sensors.temperature');
    assert.equal(requests[0].payload.mappings[0].context_path, 'future.updated');
    assert.equal(get('applyMappingsBtn').disabled, true);
});

test('grid bounds DOM rows to 100 for a project with 10001 points', async () => {
    const { get } = await makePage(undefined, 'modbus_tcp', [], { pointCount: 10001 });
    assert.equal(get('mappingsBody').children.length, 100);
    assert.equal(get('mappingPage').textContent, 'Points 1 à 100 sur 10001 — page 1 sur 101');
    await get('mappingNext').emit('click');
    assert.equal(get('mappingsBody').children.length, 100);
    assert.equal(get('mappingPage').textContent, 'Points 101 à 200 sur 10001 — page 2 sur 101');
});

test('failed apply preserves local edits and leaves retry available', async () => {
    const { get } = await makePage(undefined, 'modbus_tcp', [], { failApply: true });
    const input = get('mappingsBody').children[0].children[1].children[0];
    input.value = 'future.preserved';
    await input.emit('change');
    await get('applyMappingsBtn').emit('click');
    assert.equal(input.value, 'future.preserved');
    assert.equal(get('applyMappingsBtn').disabled, false);
    assert.equal(get('tab-mappings').inert, false);
    assert.match(get('mappingChanges').textContent, /Brouillon conservé/);
});

test('CSV import requires a preview, invalidates it on mode change and stages updates', async () => {
    const { get, requests } = await makePage();
    await get('importMappingsBtn').emit('click');
    assert.equal(get('mappingImportMode').value, 'update');
    assert.equal(get('mappingImportScope').value, '');
    assert.equal(get('confirmImportBtn').disabled, true);
    get('mappingImportText').value = 'id;connection_id;context_path;address\ntemp;plc;sensors.updated;HR5:INT16';
    await get('previewImportBtn').emit('click');
    assert.match(get('mappingImportPreview').textContent, /1 modification/);
    assert.equal(requests.length, 0);
    assert.equal(get('mappingsBody').children[0].children[1].children[0].value, 'sensors.temperature');
    get('mappingImportMode').value = 'replace';
    await get('mappingImportMode').emit('change');
    assert.equal(get('confirmImportBtn').disabled, true);
    await get('previewImportBtn').emit('click');
    await get('confirmImportBtn').emit('click');
    assert.equal(requests.length, 0);
    assert.equal(get('mappingsBody').children[0].children[1].children[0].value, 'sensors.updated');
    await get('applyMappingsBtn').emit('click');
    assert.equal(requests[0].payload.mappings[0].id, 'temp');
});

test('CSV replacement shows deletions before staging and invalid input preserves points', async () => {
    const { get } = await makePage();
    await get('importMappingsBtn').emit('click');
    get('mappingImportMode').value = 'replace';
    get('mappingImportText').value = 'connection_id;context_path;address\nunknown;a;HR0';
    await get('previewImportBtn').emit('click');
    assert.match(get('mappingImportError').textContent, /inconnue/);
    assert.equal(get('confirmImportBtn').disabled, true);
    assert.equal(get('mappingsBody').children.length, 1);
    get('mappingImportText').value = 'connection_id;context_path;address\n';
    await get('previewImportBtn').emit('click');
    assert.match(get('mappingImportPreview').textContent, /1 suppression/);
    assert.equal(get('mappingsBody').children.length, 1);
    await get('confirmImportBtn').emit('click');
    assert.equal(get('mappingsBody').children.length, 0);
});

test('copy, export and template share headers and export respects the chosen scope', async () => {
    const { get, copies, downloads } = await makePage();
    await get('copyMappingsBtn').emit('click');
    assert.match(copies[0], /^id\tconnection_id\tcontext_path/);
    assert.match(copies[0], /temp\tplc\tsensors.temperature/);
    await get('exportMappingsBtn').emit('click');
    assert.match(await downloads[0].text(), /^id;connection_id;context_path/);
    get('mappingSearch').value = 'no match';
    await get('mappingSearch').emit('input');
    get('mappingExportScope').value = 'filtered';
    await get('exportMappingsBtn').emit('click');
    assert.equal((await downloads[1].text()).trim().split('\r\n').length, 1);
    await get('templateMappingsBtn').emit('click');
    const template = await downloads[2].text();
    assert.equal(template.split('\r\n')[0], copies[0].split('\r\n')[0].replaceAll('\t', ';'));
    assert.match(template, /ADRESSE_A_ADAPTER/);
});

test('file import awaits reading and previews the loaded CSV before staging it', async () => {
    const { get, requests } = await makePage();
    await get('importMappingsBtn').emit('click');
    let finishRead;
    get('mappingImportFile').files = [{ text: () => new Promise(resolve => { finishRead = resolve; }) }];
    const pending = get('mappingImportFile').emit('change');
    assert.equal(get('previewImportBtn').disabled, true);
    await get('previewImportBtn').emit('click');
    assert.equal(get('confirmImportBtn').disabled, true);
    finishRead('connection_id;context_path;address\nplc;sensors.file;HR6:INT16');
    await pending;
    assert.equal(get('previewImportBtn').disabled, false);
    await get('previewImportBtn').emit('click');
    assert.match(get('mappingImportPreview').textContent, /1 ajout/);
    await get('confirmImportBtn').emit('click');
    assert.equal(get('mappingsBody').children.length, 2);
    assert.equal(requests.length, 0);
});


test('single-page pagination explains the count and hides navigation', async () => {
    const { get } = await makePage(undefined, 'modbus_tcp', [], { pointCount: 2 });
    assert.equal(get('mappingPage').textContent, 'Points 1 à 2 sur 2 — page 1 sur 1');
    assert.equal(get('mappingPrevious').hidden, true);
    assert.equal(get('mappingNext').hidden, true);
    get('mappingSearch').value = 'no match';
    await get('mappingSearch').emit('input');
    assert.equal(get('mappingPage').textContent, 'Aucun point');
});

test('CSV file selection uses the app button and translates file status in place', async () => {
    const { get, api } = await makePage('en');
    let opened = false;
    get('mappingImportFile').click = () => { opened = true; };
    await get('chooseImportFileBtn').emit('click');
    assert.equal(opened, true);
    assert.equal(get('mappingImportFileName').textContent, 'No file selected');
    get('mappingImportFile').files = [{ name: 'mesures.csv', text: async () => 'connection_id;context_path;address' }];
    await get('mappingImportFile').emit('change');
    assert.equal(get('mappingImportFileName').textContent, 'Selected file: mesures.csv');
    api.setLanguage('fr');
    assert.equal(get('mappingImportFileName').textContent, 'Fichier sélectionné : mesures.csv');
    assert.equal(get('mappingImportText').value, 'connection_id;context_path;address');
});

test('draft summary translates on language changes without rebuilding edited fields', async () => {
    const { get, api, requests } = await makePage('fr');
    assert.equal(get('mappingChanges').textContent, '0 ajout(s), 0 modification(s), 0 suppression(s)');
    api.setLanguage('en');
    assert.equal(get('mappingChanges').textContent, '0 added, 0 changed, 0 deleted');
    const input = get('mappingsBody').children[0].children[1].children[0];
    input.value = 'sensors.modified';
    await input.emit('change');
    assert.equal(get('mappingChanges').textContent, '0 added, 1 changed, 0 deleted');
    api.setLanguage('fr');
    assert.equal(get('mappingChanges').textContent, '0 ajout(s), 1 modification(s), 0 suppression(s)');
    assert.equal(get('mappingsBody').children[0].children[1].children[0], input);
    assert.equal(input.value, 'sensors.modified');
    assert.equal(requests.length, 0);
});


test('paste action opens the shared import flow and focuses the table input', async () => {
    const { get, requests } = await makePage();
    await get('pasteMappingsBtn').emit('click');
    assert.equal(get('mappingImportText').focused, true);
    assert.equal(get('mappingImportMode').value, 'update');
    assert.equal(get('mappingImportScope').value, '');
    get('mappingImportText').value = 'connection_id\tcontext_path\taddress\nplc\tsensors.pasted\tHR0:INT16';
    await get('previewImportBtn').emit('click');
    assert.equal(get('confirmImportBtn').disabled, false);
    await get('confirmImportBtn').emit('click');
    assert.equal(get('mappingsBody').children.length, 2);
    assert.equal(requests.length, 0);
});

test('runtime filter selects errors across the draft and recovers without a write', async () => {
    const statuses = [{ id: 'temp', state: 'error', errors: { resolution: 'Missing IO' }, last_success: null }];
    const { get, pollRuntime, requests } = await makePage('en', 'opcua', statuses);
    get('mappingStatusFilter').value = 'error';
    await get('mappingStatusFilter').emit('change');
    assert.equal(get('mappingsBody').children.length, 1);
    statuses[0] = { id: 'temp', state: 'ok', errors: {}, last_success: '2026-10-17T12:00:00Z' };
    await pollRuntime();
    assert.equal(get('mappingsBody').children.length, 0);
    assert.equal(requests.length, 0);
});

test('connection diagnostics distinguish a connected transport from faulty points', async () => {
    const connectionStatuses = [{ connection_id: 'plc', state: 'connected', point_count: 1, error_count: 1,
        errors: {}, last_success: '2026-10-17T12:00:00Z', diagnostic_code: null }];
    const { get, api, pollRuntime } = await makePage('en', 'opcua', [], { connectionStatuses });
    const cell = get('connectionsBody').children[0].children[5];
    assert.equal(cell.children[0].textContent, 'Connected');
    assert.equal(cell.children[1].textContent, '1 point(s) in error out of 1');
    connectionStatuses[0] = { ...connectionStatuses[0], state: 'error', errors: { connexion: 'BadTcpEndpointUrlInvalid' }, diagnostic_code: 'endpoint_security' };
    await pollRuntime();
    assert.match(cell.children[3].textContent, /BadTcpEndpointUrlInvalid/);
    assert.match(cell.children[4].textContent, /complete URL/);
    api.setLanguage('fr');
    assert.match(cell.children[4].textContent, /URL complète/);
});

test('point diagnostic shows configuration and communication errors without changing the draft', async () => {
    const statuses = [{ id: 'temp', state: 'error', errors: { resolution: 'Missing IO', read: 'BadNodeIdUnknown' }, last_success: null }];
    const { get, requests } = await makePage('en', 'opcua', statuses);
    const cell = get('mappingsBody').children[0].children[7];
    await cell.children[2].emit('click');
    assert.equal(get('pointDiagnosticState').textContent, 'Error');
    const errors = get('pointDiagnosticErrors').children;
    assert.match(errors[0].textContent, /Configuration.*Missing IO/);
    assert.match(errors[1].textContent, /Communication.*BadNodeIdUnknown/);
    assert.equal(requests.length, 0);
});

test('draft validation lists all issues and opens the field to correct', async () => {
    const report = { issues: [
        { id: 'temp', context_path: 'sensors.temperature', field: 'address', code: 'invalid_address', message: 'Invalid address' },
        { id: 'temp', context_path: 'sensors.temperature', field: 'deadband', code: 'invalid_deadband', message: 'Invalid deadband' },
    ], unresolved_type_count: 1 };
    const { get, api, requests } = await makePage('en', 'opcua', [], { validationReport: report });
    await get('validateMappingsBtn').emit('click');
    assert.equal(requests[0].url, '/api/acquisition/mappings/validate');
    assert.match(get('mappingValidationSummary').textContent, /2 configuration error/);
    assert.equal(get('mappingValidationIssues').children.length, 2);
    await get('mappingValidationIssues').children[0].children[0].emit('click');
    assert.equal(get('mappingAddressInput').focused, true);
    api.setLanguage('fr');
    assert.match(get('mappingValidationSummary').textContent, /2 erreur/);
    assert.equal(requests.length, 1);
});

test('apply validation errors are structured and preserve pending edits', async () => {
    const issues = [{ id: 'temp', context_path: 'changed', field: 'address', code: 'invalid_address', message: 'Bad address' }];
    const { get } = await makePage('en', 'opcua', [], { applyIssues: issues });
    const input = get('mappingsBody').children[0].children[1].children[0];
    input.value = 'changed';
    await input.emit('change');
    await get('applyMappingsBtn').emit('click');
    assert.equal(get('mappingValidationPanel').hidden, false);
    assert.equal(get('mappingValidationIssues').children.length, 1);
    assert.equal(input.value, 'changed');
    assert.equal(get('applyMappingsBtn').disabled, false);
});

test('runtime filtering keeps the active edited row until focus leaves the grid', async () => {
    const statuses = [{ id: 'temp', state: 'error', errors: { read: 'failed' }, last_success: null }];
    const { get, pollRuntime } = await makePage('en', 'opcua', statuses);
    get('mappingStatusFilter').value = 'error';
    await get('mappingStatusFilter').emit('change');
    const input = get('mappingsBody').children[0].children[1].children[0];
    input.focus(); input.value = 'editing in progress';
    statuses[0] = { id: 'temp', state: 'ok', errors: {}, last_success: null };
    await pollRuntime();
    assert.equal(get('mappingsBody').children[0].children[1].children[0], input);
    assert.equal(input.value, 'editing in progress');
    input.blur();
    await pollRuntime();
    assert.equal(get('mappingsBody').children.length, 0);
});

test('validation lists thousands of errors in bounded pages', async () => {
    const issues = Array.from({ length: 1001 }, (_, i) => ({ id: `point-${i}`, context_path: `sensor${i}`, field: 'address', code: 'invalid_address', message: 'Invalid' }));
    const { get } = await makePage('en', 'opcua', [], { validationReport: { issues, unresolved_type_count: 0 } });
    await get('validateMappingsBtn').emit('click');
    assert.equal(get('mappingValidationIssues').children.length, 100);
    assert.equal(get('validationPage').textContent, 'Errors: page 1 of 11');
    await get('validationNext').emit('click');
    assert.match(get('mappingValidationIssues').children[0].children[0].textContent, /sensor100/);
});

const generationCapability = [{ id: 'range', label: 'Générer une plage', network: false,
    parameters_schema: { type: 'object', properties: { start: { type: 'integer', default: 0 } } } }];

test('optional driver assistant generates candidates and adds only the selection to the draft', async () => {
    const { get, requests } = await makePage('en', 'modbus_tcp', [], {
        assistanceCapabilities: generationCapability,
        assistanceResult: { candidates: [{ reference: 'HR2', label: 'temperature', address: 'HR2:INT16', io_type: 'int', browsable: false }], warnings: [] },
    });
    get('assistantPrefix').value = 'sensors';
    await get('openAssistantBtn').emit('click');
    assert.match(get('assistantNetwork').textContent, /Local generation/);
    await get('assistantRun').emit('click');
    assert.equal(requests.at(-1).url, '/api/acquisition/connections/plc/assistance');
    assert.equal(requests.at(-1).payload.capability, 'range');
    const checkbox = get('assistantRows').children[0].children[0].children[0];
    checkbox.checked = true; await checkbox.emit('change');
    const path = get('assistantRows').children[0].children[3].children[0];
    assert.equal(path.value, 'sensors.temperature_2');
    path.value = 'sensors.new_temperature'; await path.emit('change');
    await get('assistantAdd').emit('click');
    assert.equal(get('mappingsBody').children.length, 2);
    assert.equal(requests.length, 1);
    assert.equal(get('mappingsBody').children[1].children[1].children[0].value, 'sensors.new_temperature');
});

test('assistant selection is bounded in the DOM, spans pages and blocks duplicate paths', async () => {
    const candidates = Array.from({ length: 201 }, (_, i) => ({ reference: `r${i}`, label: i ? `point${i}` : 'temperature', address: `HR${i + 10}:INT16`, io_type: 'int', browsable: false }));
    const { get, requests } = await makePage('en', 'modbus_tcp', [], { assistanceCapabilities: generationCapability, assistanceResult: { candidates, warnings: [] } });
    get('assistantPrefix').value = 'sensors';
    await get('openAssistantBtn').emit('click'); await get('assistantRun').emit('click');
    assert.equal(get('assistantRows').children.length, 100);
    await get('assistantSelectAll').emit('click');
    assert.equal(get('assistantSelection').textContent, '201 point(s) selected');
    const path = get('assistantRows').children[0].children[3].children[0];
    path.value = 'sensors.temperature'; await path.emit('change');
    await get('assistantAdd').emit('click');
    assert.match(get('assistantMessage').textContent, /sensors.temperature.*already used/);
    assert.equal(get('assistantMessage').getAttribute('role'), 'alert');
    assert.equal(get('mappingsBody').children.length, 1);
    assert.equal(requests.length, 1);
});

test('assistant remains optional and language switches preserve edited candidate paths', async () => {
    const unavailable = await makePage('en');
    await unavailable.get('openAssistantBtn').emit('click');
    assert.equal(unavailable.get('assistantRun').disabled, true);
    const { get, api } = await makePage('en', 'modbus_tcp', [], { assistanceCapabilities: generationCapability,
        assistanceResult: { candidates: [{ reference: 'x', label: 'new', address: 'HR2', io_type: null, browsable: false }], warnings: [] } });
    await get('openAssistantBtn').emit('click'); await get('assistantRun').emit('click');
    await get('assistantSelectAll').emit('click');
    const input = get('assistantRows').children[0].children[3].children[0];
    input.value = 'uncommitted edit';
    api.setLanguage('fr');
    assert.equal(get('assistantRows').children[0].children[3].children[0], input);
    assert.equal(input.value, 'uncommitted edit');
    assert.match(get('assistantNetwork').textContent, /Génération locale/);
});

test('generic browse navigation preserves the selection across branches', async () => {
    const capabilities = [{ id: 'browse', label: 'Parcourir les nœuds', network: true, parameters_schema: { type: 'object', properties: {} } }];
    const { get } = await makePage('en', 'opcua', [], { assistanceCapabilities: capabilities,
        assistanceResponder: request => ({ candidates: request.reference
            ? [{ reference: `v${request.reference}`, label: `value${request.reference}`, address: `ns=2;s=${request.reference}`, io_type: null, browsable: false }]
            : ['A', 'B'].map(name => ({ reference: name, label: name, address: null, io_type: null, browsable: true })), warnings: [] }) });
    get('assistantPrefix').value = 'sensors';
    await get('openAssistantBtn').emit('click'); await get('assistantRun').emit('click');
    await get('assistantRows').children[0].children[4].children[0].emit('click');
    await get('assistantSelectAll').emit('click');
    await get('assistantBack').emit('click');
    await get('assistantRows').children[1].children[4].children[0].emit('click');
    await get('assistantSelectAll').emit('click');
    assert.equal(get('assistantSelection').textContent, '2 point(s) selected');
    get('assistantSelectedOnly').checked = true; await get('assistantSelectedOnly').emit('change');
    assert.equal(get('assistantRows').children.length, 2);
    await get('assistantAdd').emit('click');
    assert.equal(get('mappingsBody').children.length, 3);
});

test('cancelled assistance ignores late results', async () => {
    let finish;
    const { get } = await makePage('en', 'modbus_tcp', [], { assistanceCapabilities: generationCapability,
        assistanceResponder: () => new Promise(resolve => { finish = resolve; }) });
    await get('openAssistantBtn').emit('click');
    const pending = get('assistantRun').emit('click');
    await new Promise(resolve => setImmediate(resolve));
    await get('assistantCancel').emit('click');
    finish({ candidates: [{ reference: 'late', label: 'late', address: 'HR2', io_type: null, browsable: false }], warnings: [] });
    await pending;
    assert.equal(get('assistantRows').children.length, 0);
    assert.equal(get('assistantMessage').textContent, 'Operation cancelled.');
});


test('Modbus range warns about mapped addresses but allows adding them to distinct paths', async () => {
    const { get, requests } = await makePage('en', 'modbus_tcp', [], {
        assistanceCapabilities: generationCapability,
        assistanceResult: { candidates: [
            { reference: 'HR100:FLOAT32', label: 'temperature', address: 'HR100:FLOAT32', io_type: 'float', browsable: false },
            { reference: 'HR102:FLOAT32', label: 'point_102', address: 'HR102:FLOAT32', io_type: 'float', browsable: false },
        ], warnings: [] },
    });
    get('assistantPrefix').value = 'sensors';
    await get('openAssistantBtn').emit('click');
    await get('assistantRun').emit('click');
    assert.notEqual(get('assistantRows').children[0].children[0].children[0].disabled, true);
    assert.match(get('assistantRows').children[0].children[2].children[1].textContent, /Address already used/);
    await get('assistantSelectAll').emit('click');
    assert.equal(get('assistantSelection').textContent, '2 point(s) selected');
    await get('assistantAdd').emit('click');
    assert.equal(get('mappingsBody').children.length, 3);
    assert.equal(get('mappingsBody').children[1].children[1].children[0].value, 'sensors.temperature_2');
    assert.equal(requests.length, 1);
});

test('assistant identifies invalid paths as errors and preserves the draft', async () => {
    const { get } = await makePage('en', 'modbus_tcp', [], {
        assistanceCapabilities: generationCapability,
        assistanceResult: { candidates: [{ reference: 'HR2', label: 'point_2', address: 'HR2:INT16:LE_SWAP', io_type: 'int', browsable: false }], warnings: [] },
    });
    await get('openAssistantBtn').emit('click');
    await get('assistantRun').emit('click');
    await get('assistantSelectAll').emit('click');
    const path = get('assistantRows').children[0].children[3].children[0];
    path.value = 'bad path'; await path.emit('change');
    await get('assistantAdd').emit('click');
    assert.match(get('assistantMessage').textContent, /Invalid path.*bad path.*point_2/);
    assert.equal(get('assistantMessage').getAttribute('role'), 'alert');
    assert.equal(get('mappingsBody').children.length, 1);
    await get('assistantRun').emit('click');
    assert.equal(get('assistantMessage').getAttribute('role'), 'status');
});

test('assistant reads selected device values and displays individual errors without changing the draft', async () => {
    const candidates = [1, 2].map(i => ({ reference: `HR${i}`, label: `point_${i}`, address: `HR${i}:INT16:BE`, io_type: 'int', browsable: false }));
    const { get, requests } = await makePage('en', 'modbus_tcp', [], {
        assistanceCapabilities: generationCapability,
        assistanceResponder: body => body.capability === 'preview' ? {
            previews: [
                { address: candidates[0].address, value: 42, error: null, read_at: '2026-10-18T12:00:00Z' },
                { address: candidates[1].address, value: null, error: 'Read failed', read_at: '2026-10-18T12:00:00Z' },
            ],
        } : { candidates, warnings: [] },
    });
    await get('openAssistantBtn').emit('click'); await get('assistantRun').emit('click');
    await get('assistantSelectAll').emit('click'); await get('assistantPreview').emit('click');
    assert.equal(requests.at(-1).payload.capability, 'preview');
    assert.equal(requests.at(-1).payload.parameters.addresses.length, 2);
    assert.equal(get('assistantRows').children[0].children[5].textContent, '42');
    assert.equal(get('assistantRows').children[1].children[5].textContent, 'Read failed');
    assert.equal(get('assistantRows').children[1].children[5].className, 'runtime-error');
    assert.equal(get('mappingsBody').children.length, 1);
    assert.equal(get('assistantPreview').disabled, false);
});

test('assistant links a discovered BACnet Schedule to the chosen existing StateScheduler', async () => {
    const { get, requests } = await makePage('en', 'bacnet_ip', [], {
        connectionConfig: { endpoint: '127.0.0.1:47808', poll_ms: 7150 },
        assistanceCapabilities: [{ id: 'browse', label: 'Browse', network: true, parameters_schema: { type: 'object' } }],
        assistanceResult: {
            candidates: [
                { reference: 'schedule:4', label: 'Office hours', address: null },
                { reference: 'analog-input:1', label: 'Temperature', address: 'analog-input:1', io_type: 'float' },
            ],
            warnings: [],
        },
        schedulers: [
            { name: 'site.old', description: 'Office hours' },
            { name: 'site.office', description: 'Office hours' },
        ],
    });
    await get('openAssistantBtn').emit('click');
    await get('assistantRun').emit('click');
    assert.equal(get('assistantRows').children.length, 2, get('assistantMessage').textContent);
    const [schedule, point] = get('assistantRows').children;
    assert.equal(point.children[4].children.length, 0);
    await schedule.children[4].children[0].emit('click');
    const target = get('bacnetScheduleLinkTarget');
    assert.equal(target.value, '');
    assert.equal(target.children[1].textContent, 'Office hours (site.office)');
    assert.equal(requests.filter(request => request.method === 'PUT').length, 0);
    target.value = 'site.office';
    await target.emit('change');
    await get('bacnetScheduleLinkForm').emit('submit');
    assert.equal(requests.filter(request => request.method === 'PUT').length, 0);
    assert.equal(get('bacnetScheduleLinkDialog').open, false);
    assert.equal(get('assistantMessage').textContent, 'Link to site.office added to the mapping draft.');
    const linked = get('mappingsBody').children.find(row => row.children[2].children[0].value === 'schedule:4');
    const targetInput = linked.children[1].children[0];
    assert.equal(targetInput.value, 'site.office');
    targetInput.value = 'site.old';
    await targetInput.emit('change');
    await get('applyMappingsBtn').emit('click');
    const update = requests.at(-1);
    assert.equal(update.url, '/api/acquisition/mappings/apply');
    const mapping = update.payload.mappings.find(point => point.address === 'schedule:4');
    assert.equal(mapping.context_path, 'site.old');
    assert.equal(mapping.io_type, null);
});

test('cancelled preview ignores late device values', async () => {
    let finish;
    const { get } = await makePage('en', 'modbus_tcp', [], {
        assistanceCapabilities: generationCapability,
        assistanceResponder: body => body.capability === 'preview' ? new Promise(resolve => { finish = resolve; }) : {
            candidates: [{ reference: 'HR1', label: 'point_1', address: 'HR1:INT16:BE', browsable: false }], warnings: [],
        },
    });
    await get('openAssistantBtn').emit('click'); await get('assistantRun').emit('click');
    await get('assistantSelectAll').emit('click');
    const pending = get('assistantPreview').emit('click');
    await new Promise(resolve => setImmediate(resolve));
    await get('assistantCancel').emit('click');
    finish({ previews: [{ address: 'HR1:INT16:BE', value: 99, read_at: '2026-10-18T12:00:00Z' }] });
    await pending;
    assert.equal(get('assistantRows').children[0].children[5].textContent, '—');
    assert.equal(get('assistantMessage').textContent, 'Operation cancelled.');
});


test('context debug link requires both rights and encodes the mapping path', async () => {
    for (const rights of [[], ['debug.view_context'], ['context.read_variables'], ['debug.view_context', 'context.read_variables']]) {
        const { get } = await makePage('en', 'modbus_tcp', [], { user: { builtin_rights: rights } });
        const actions = get('mappingsBody').children[0].children[6].children[0].children;
        const link = actions.find(node => node.href?.startsWith('/debug/'));
        assert.equal(Boolean(link), rights.length === 2);
        if (link) assert.equal(link.href, '/debug/?path=sensors.temperature');
    }
});
