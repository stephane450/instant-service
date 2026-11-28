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

// Petit DOM de test pour exercer les échanges et les états des formulaires sans service réel.
async function workspace({ rights = ['admin.manage_configuration'], conflict = false, mustChange = false, networkFailure = false, saveNetworkFailure = false, language = null, allowLanguageSelection = true, unauthenticated = false, expiredOnSave = false, sessionStatus = 200 } = {}) {
    const nodes = [];
    class Element {
        constructor(tag) { this.tag = tag; this.children = []; this.listeners = {}; this.value = ''; this.textContent = ''; this.classList = { toggle() {} }; nodes.push(this); }
        append(...children) { this.children.push(...children); }
        appendChild(child) { this.append(child); }
        getAttribute(key) { return this[key] ?? null; }
        removeAttribute(key) { delete this[key]; }
        matches(selector) { return selector.startsWith('[') ? this.getAttribute(selector.slice(1, -1)) !== null : this.tag === selector; }
        prepend(...children) { this.children.unshift(...children); }
        replaceChildren(...children) { this.children = children; }
        setAttribute(key, value) { this[key] = value; }
        addEventListener(type, callback) { this.listeners[type] = callback; }
        querySelectorAll(tag) { return this.children.flatMap(child => [ ...(child.tag === tag ? [child] : []), ...child.querySelectorAll(tag) ]); }
        reportValidity() { return true; }
    }
    for (const id of ['access-status', 'configuration-workspace', 'panel-server', 'panel-opcua', 'panel-ai', 'panel-historian', 'navbar-actions']) { const el = new Element('section'); el.id = id; el.hidden = true; }
    const config = JSON.parse(fs.readFileSync('config/server_config.json', 'utf8'));
    config.modules.debug = true;
    config.extension = { keep: 'future' };
    const opcua = JSON.parse(fs.readFileSync('config/opcua_server_config.json', 'utf8'));
    opcua.custom_folders = [{ name: '<test>', variables: ['plant.*'] }];
    const ai = JSON.parse(fs.readFileSync('config/ai_config.json', 'utf8'));
    const historian = JSON.parse(fs.readFileSync('config/historian_config.json', 'utf8'));
    delete historian.subscriptions; // Contrat de l’API de configuration générale.
    const configurations = { server: config, opcua, ai, historian };
    const calls = [];
    const document = {
        createElement: tag => new Element(tag),
        getElementById: id => nodes.find(node => node.id === id),
        readyState: 'complete',
        documentElement: new Element('html'),
        querySelectorAll: selector => nodes.filter(node => node.matches(selector)),
        addEventListener(type, callback) { this[type] = callback; }
    };
    const banners = [];
    const redirects = [];
    const listeners = {};
    let isRedirecting = false;
    const redirectToLogin = status => { if (isRedirecting) return; isRedirecting = true; redirects.push(status); };
    // La garde commune est simulée ici ; son implémentation réelle est testée plus bas.
    const accessAllowed = !unauthenticated && sessionStatus === 200 && rights.includes('admin.manage_configuration');
    if (!accessAllowed) redirectToLogin(unauthenticated || sessionStatus !== 200 ? 401 : 403);
    const window = {
        confirm: () => true,
        localStorage: { getItem: () => null, setItem() {} },
        addEventListener(name, callback) { (listeners[name] ||= []).push(callback); },
        dispatchEvent(event) { for (const callback of listeners[event.type] || []) callback(event); },
        InstantServiceErrorBanner: {
            show: message => banners.push(message), redirectToLogin,
            ready: Promise.resolve(accessAllowed),
            get isRedirecting() { return isRedirecting; },
            async handleApiError(response) { redirectToLogin(response.status); },
        },
    };
    const fetch = async (url, options = {}) => {
        calls.push({ url, options });
        if (url === '/api/config/ui') return { ok: true, json: async () => ({ default_language: language, allow_language_selection: allowLanguageSelection }) };
        if (networkFailure || (saveNetworkFailure && options.method === 'PUT')) throw new TypeError('Failed to fetch');
        if ((url === '/api/auth/me' && unauthenticated) || (options.method === 'PUT' && expiredOnSave)) return { ok: false, status: 401 };
        if (url === '/api/auth/me' && sessionStatus !== 200) return { ok: false, status: sessionStatus };
        if (url === '/api/auth/me') return { ok: true, json: async () => ({ builtin_rights: rights, must_change_password: mustChange }) };
        const name = url.split('/').at(-1);
        if (mustChange) return { ok: false, status: 403 };
        if (options.method === 'PUT' && conflict) return { ok: false, status: 409, text: async () => 'La configuration a changé. Rechargez-la.' };
        return { ok: true, json: async () => ({ config: options.body ? JSON.parse(options.body).config : structuredClone(configurations[name]), revision: options.body ? 'new-revision' : 'original-revision', backup_created: true }) };
    };
    const context = vm.createContext({ document, window, fetch, structuredClone, console, CustomEvent: class { constructor(type, init) { this.type = type; this.detail = init.detail; } } });
    // Exerce le vrai moteur partagé pour les scénarios de traduction.
    vm.runInContext(fs.readFileSync('web/admin/configuration-i18n.js', 'utf8'), context);
    if (language) {
        vm.runInContext(fs.readFileSync('web/common/i18n.js', 'utf8'), context);
        await window.InstantServiceI18n.ready;
    }
    // Respecte le même ordre de chargement que la page HTML.
    vm.runInContext(fs.readFileSync('web/admin/configuration-schema.js', 'utf8'), context);
    vm.runInContext(fs.readFileSync('web/admin/configuration.js', 'utf8'), context);
    await document.DOMContentLoaded();
    return { nodes, calls, banners, redirects, listeners, document, window, node: id => document.getElementById(id), form: name => document.getElementById(`panel-${name}`).children[0] };
}

test('view permission alone never fetches configuration or builds forms', async () => {
    const w = await workspace({ rights: ['admin.view'] });
    assert.deepEqual(w.redirects, [403]);
    assert.deepEqual(w.banners, []);
    assert.equal(w.node('configuration-workspace').hidden, true);
});

test('password change remains mandatory with the configuration permission', async () => {
    const w = await workspace({ mustChange: true });
    assert.deepEqual(w.redirects, [403]);
    assert.deepEqual(w.banners, []);
});

test('save sends the revision, preserves extensions, then clears unsaved state', async () => {
    const w = await workspace();
    assert.equal(w.node('configuration-workspace').hidden, false);
    const form = w.form('server');
    const button = form.querySelectorAll('button').find(node => node.type === 'submit');
    assert.equal(button.disabled, true);
    w.node('server-server-port').value = '4040'; form.listeners.input();
    assert.equal(button.disabled, false);
    await form.listeners.submit({ preventDefault() {} });
    const request = w.calls.find(call => call.options.method === 'PUT');
    const body = JSON.parse(request.options.body);
    assert.equal(body.revision, 'original-revision'); assert.equal(body.config.server.port, 4040);
    assert.deepEqual(body.config.extension, { keep: 'future' });
    assert.equal(button.disabled, true);
    assert.ok(w.nodes.some(node => node.textContent.includes('Redémarrez le service')));
});

test('conflict keeps user edits pending and lets the user reload', async () => {
    const w = await workspace({ conflict: true });
    const form = w.form('server'); w.node('server-server-port').value = '4040'; form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    assert.equal(w.node('server-server-port').value, '4040');
    assert.match(w.banners.at(-1), /La configuration a changé/);
    const buttons = form.querySelectorAll('button');
    assert.equal(buttons.find(node => node.type === 'submit').disabled, false);
    await buttons.find(node => node.type === 'button').listeners.click();
    assert.equal(w.node('server-server-port').value, 3030);
    assert.equal(buttons.find(node => node.type === 'submit').disabled, true);
});

test('custom OPC UA folders survive edits', async () => {
    const w = await workspace();
    const form = w.form('opcua'); w.node('opcua-server_name').value = 'Test server'; form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    const body = JSON.parse(w.calls.find(call => call.options.method === 'PUT').options.body);
    assert.deepEqual(body.config.custom_folders, [{ name: '<test>', variables: ['plant.*'] }]);
});


test('initial network failure uses the bottom banner with a French message', async () => {
    const w = await workspace({ networkFailure: true });
    assert.match(w.banners.at(-1), /Impossible de joindre le serveur/);
    assert.equal(w.node('access-status').hidden, true);
    assert.equal(w.node('configuration-workspace').hidden, true);
    assert.ok(!w.banners.some(message => message.includes('Failed to fetch')));
});

test('network failure while saving uses the banner and preserves pending edits', async () => {
    const w = await workspace({ saveNetworkFailure: true });
    const form = w.form('server');
    w.node('server-server-port').value = '4040';
    form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    assert.match(w.banners.at(-1), /Impossible de joindre le serveur/);
    assert.equal(w.node('server-server-port').value, '4040');
    assert.equal(form.querySelectorAll('button').find(node => node.type === 'submit').disabled, false);
    assert.ok(!w.nodes.some(node => node.textContent.includes('Failed to fetch')));
});


test('English labels load and language changes preserve unsaved inputs and checkboxes', async () => {
    const w = await workspace({ language: 'en' });
    const form = w.form('server');
    const save = form.querySelectorAll('button').find(node => node.type === 'submit');
    assert.equal(save.textContent, 'Save for next startup');
    assert.ok(w.nodes.some(node => node.tag === 'legend' && node.textContent === 'Network'));
    const input = w.node('server-server-port');
    const checkbox = w.node('server-modules-editor');
    input.value = '4040';
    checkbox.checked = false;
    form.listeners.input();
    w.window.InstantServiceI18n.setLanguage('fr');
    assert.equal(save.textContent, 'Enregistrer pour le prochain démarrage');
    w.window.InstantServiceI18n.setLanguage('en');
    assert.equal(save.textContent, 'Save for next startup');
    assert.equal(w.node('server-server-port'), input);
    assert.equal(input.value, '4040');
    assert.equal(checkbox.checked, false);
    assert.equal(save.disabled, false);
    await form.listeners.submit({ preventDefault() {} });
    assert.ok(w.nodes.some(node => node.textContent.includes('Restart the service')));
});

test('server-enforced language hides selector and prevents switching', async () => {
    const w = await workspace({ language: 'en', allowLanguageSelection: false });
    const selector = w.nodes.find(node => node.getAttribute('data-language-selector') !== null);
    assert.equal(selector.hidden, true);
    assert.equal(w.window.InstantServiceI18n.setLanguage('fr'), false);
    assert.equal(w.window.InstantServiceI18n.language, 'en');
});

test('every schema label and help has a French and English catalog entry', () => {
    const window = {};
    const context = vm.createContext({ window });
    for (const file of ['configuration-i18n.js', 'configuration-schema.js']) {
        vm.runInContext(fs.readFileSync(`web/admin/${file}`, 'utf8'), context);
    }
    for (const groups of Object.values(window.InstantServiceConfigurationSchemas)) {
        for (const [title, fields] of groups) {
            const sources = [title, ...fields.flatMap(field => [field.label, field.help].filter(Boolean))];
            for (const source of sources) {
                const key = window.InstantServiceConfigurationText.key(source);
                assert.ok(key, `Missing key: ${source}`);
                assert.ok(window.InstantServiceI18nCatalogs.fr[key]);
                assert.ok(window.InstantServiceI18nCatalogs.en[key]);
            }
        }
    }
});


test('AI form preserves fractional scores and serializes document formats as a list', async () => {
    const w = await workspace({ language: 'en' });
    const form = w.form('ai');
    const save = form.querySelectorAll('button').find(node => node.type === 'submit');
    assert.equal(save.disabled, true);
    assert.equal(w.node('ai-min_similarity').min, '0');
    assert.equal(w.node('ai-min_similarity').step, 'any');
    assert.equal(w.node('ai-supported_formats').value, 'pdf, txt, md');
    w.node('ai-min_similarity').value = '0.42';
    w.node('ai-chunk_overlap').value = '0';
    w.node('ai-supported_formats').value = 'pdf, md';
    form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    const request = w.calls.find(call => call.options.method === 'PUT');
    assert.ok(request.url.endsWith('/ai'));
    const body = JSON.parse(request.options.body);
    assert.equal(body.config.min_similarity, 0.42);
    assert.equal(body.config.chunk_overlap, 0);
    assert.deepEqual(body.config.supported_formats, ['pdf', 'md']);
});

test('historian form saves connection settings without exposing subscriptions', async () => {
    const w = await workspace({ language: 'en' });
    const form = w.form('historian');
    assert.equal(form.querySelectorAll('button').find(node => node.type === 'submit').disabled, true);
    assert.ok(!w.nodes.some(node => String(node.id).includes('subscriptions')));
    assert.equal(w.node('historian-questdb-rest_url'), undefined);
    w.node('historian-questdb-pool-max_size').value = '8';
    w.node('historian-writer-retry_delay_ms').value = '0';
    form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    const request = w.calls.find(call => call.options.method === 'PUT');
    assert.ok(request.url.endsWith('/historian'));
    const body = JSON.parse(request.options.body);
    assert.equal(body.config.questdb.pool.max_size, 8);
    assert.equal(body.config.writer.retry_delay_ms, 0);
    assert.equal(body.config.questdb.rest_url, JSON.parse(fs.readFileSync('config/historian_config.json', 'utf8')).questdb.rest_url);
    assert.equal(body.config.subscriptions, undefined);
});


test('missing session redirects to login without an inline login error', async () => {
    const w = await workspace({ unauthenticated: true });
    assert.deepEqual(w.redirects, [401]);
    assert.deepEqual(w.banners, []);
    assert.equal(w.node('configuration-workspace').hidden, true);
    assert.equal(w.calls.length, 0);
});

test('expired session while saving redirects without an unsaved-changes prompt', async () => {
    const w = await workspace({ expiredOnSave: true });
    const form = w.form('server');
    w.node('server-server-port').value = '4040';
    form.listeners.input();
    await form.listeners.submit({ preventDefault() {} });
    assert.deepEqual(w.redirects, [401]);
    assert.deepEqual(w.banners, []);
    let prevented = false;
    for (const callback of w.listeners.beforeunload) callback({ preventDefault() { prevented = true; } });
    assert.equal(prevented, false);
});

test('session verification follows the common guard decision', async () => {
    const w = await workspace({ sessionStatus: 500 });
    assert.deepEqual(w.redirects, [401]);
    assert.deepEqual(w.banners, []);
});


// Vérifie le vrai composant commun, pas seulement le contrat simulé des formulaires.
async function sharedGuard({ status = 200, rights = ['admin.manage_configuration'] } = {}) {
    const nodes = [];
    const document = {
        currentScript: { dataset: { requiredRights: 'admin.manage_configuration' } },
        getElementById: id => nodes.find(node => node.id === id),
        createElement() {
            const node = { style: {}, setAttribute() {}, addEventListener() {}, appendChild() {},
                querySelector: selector => nodes.find(child => child.id === selector.slice(1)) };
            nodes.push(node);
            return node;
        },
        body: { appendChild() {} },
    };
    const window = {
        location: { href: 'http://localhost/admin/configuration.html?tab=ai#settings', origin: 'http://localhost', pathname: '/admin/configuration.html', search: '?tab=ai', hash: '#settings' },
        fetch: async url => url === '/api/auth/me'
            ? { ok: status === 200, json: async () => ({ builtin_rights: rights }) }
            : { status: 401 },
    };
    vm.runInNewContext(fs.readFileSync('web/common/error-banner.js', 'utf8'), { window, document, console, URL, encodeURIComponent });
    const allowed = await window.InstantServiceErrorBanner.ready;
    return { window, allowed };
}

test('shared guard redirects missing sessions and missing page rights with the return URL', async () => {
    for (const [options, reason] of [[{ status: 401 }, 'unauthenticated'], [{ rights: [] }, 'forbidden']]) {
        const { window, allowed } = await sharedGuard(options);
        assert.equal(allowed, false);
        assert.equal(window.InstantServiceErrorBanner.isRedirecting, true);
        const destination = new URL(window.location.href, 'http://localhost');
        assert.equal(destination.pathname, '/login.html');
        assert.equal(destination.searchParams.get('reason'), reason);
        assert.equal(destination.searchParams.get('redirect'), '/admin/configuration.html?tab=ai#settings');
    }
});

test('shared guard grants page access and redirects a later expired API session', async () => {
    const { window, allowed } = await sharedGuard();
    assert.equal(allowed, true);
    assert.equal(window.InstantServiceErrorBanner.isRedirecting, false);
    await window.fetch('/api/admin/configuration/server');
    assert.equal(window.InstantServiceErrorBanner.isRedirecting, true);
    assert.match(window.location.href, /reason=unauthenticated/);
});
