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
const fs = require('node:fs');
const vm = require('node:vm');
const test = require('node:test');

async function load(config = {}, stored = null, options = {}) {
    const saved = [];
    const listeners = new Map();
    const document = {
        readyState: 'complete', documentElement: {},
        querySelectorAll: () => [],
        createElement: tag => ({
            tag, attributes: {}, children: [], listeners: {},
            setAttribute(name, value) { this.attributes[name] = value; },
            appendChild(child) { this.children.push(child); },
            addEventListener(name, callback) { this.listeners[name] = callback; }
        })
    };
    document.documentElement.style = { setProperty() {} };
    const window = {
        addEventListener(name, callback) {
            if (!listeners.has(name)) listeners.set(name, []);
            listeners.get(name).push(callback);
        },
        removeEventListener(name, callback) {
            listeners.set(name, (listeners.get(name) || []).filter(listener => listener !== callback));
        },
        dispatchEvent(event) { (listeners.get(event.type) || []).forEach(callback => callback(event)); },
        localStorage: {
            getItem() { if (options.storageFails) throw Error('blocked'); return stored; },
            setItem(key, value) { if (options.storageFails) throw Error('blocked'); saved.push([key, value]); }
        }
    };
    const context = {
        document, window, CustomEvent: class {
            constructor(type, init = {}) { this.type = type; this.detail = init.detail; }
        },
        fetch: async url => {
            assert.equal(url, '/api/config/ui');
            if (options.fetchFails) throw Error('offline');
            return { ok: true, json: async () => config };
        }
    };
    for (const file of [
        'web/common/i18n-common.js', 'web/common/ai/i18n.js', 'web/acquisition/i18n.js', 'web/editor/i18n.js', 'web/schedulers/i18n.js', 'web/energy/i18n.js', 'web/energy/dashboards/i18n.js', 'web/energy/meter-csv-i18n.js', 'web/energy/meter-tree-i18n.js'
    ]) {
        vm.runInNewContext(fs.readFileSync(file, 'utf8'), context);
    }
    if (options.missingEnglish) delete window.InstantServiceI18nCatalogs.en['auth.signIn'];
    window.testCatalogs = window.InstantServiceI18nCatalogs;
    vm.runInNewContext(fs.readFileSync('web/common/i18n.js', 'utf8'), context);
    await window.InstantServiceI18n.ready;
    return { api: window.InstantServiceI18n, document, saved, context, listeners };
}

async function loadOccupantTopbar(rights, options = {}) {
    let finish;
    const rendered = new Promise(resolve => { finish = resolve; });
    const document = {
        readyState: 'complete',
        currentScript: { dataset: { minimal: options.minimal === false ? 'false' : 'true' } },
        body: { insertBefore(topbar) { finish(topbar); } },
        createElement: tag => ({
            tag, children: [], attributes: {}, classList: { add() {} },
            setAttribute(name, value) { this.attributes[name] = value; },
            appendChild(child) { this.children.push(child); }
        })
    };
    const context = {
        document,
        window: { location: { pathname: '/energy/public.html' } },
        fetch: async url => {
            if (url === '/api/auth/me') {
                if (options.authFails) throw Error('offline');
                return { ok: true, json: async () => ({ builtin_rights: rights, must_change_password: !!options.mustChange }) };
            }
            assert.equal(url, '/api/config/modules');
            return { ok: true, json: async () => options.modules || {} };
        }
    };
    vm.runInNewContext(fs.readFileSync('web/common/topbar.js', 'utf8'), context);
    return rendered;
}

test('occupant topbar preserves full navigation for energy managers and disabled modules', async () => {
    const topbar = await loadOccupantTopbar(['energy.view_public', 'energy.view', 'editor.view', 'schedulers.view', 'designer.view'], { modules: { designer: false } });
    assert.equal(topbar.children[0].tag, 'a');
    assert.equal(topbar.children[0].href, '/');
    assert.deepEqual(topbar.children[1].children.map(link => link.href), ['/', '/editor/', '/schedulers/', '/energy/']);
});

test('planning operator only sees the planning module', async () => {
    const topbar = await loadOccupantTopbar(['schedulers.view', 'schedulers.edit_intervals'], { minimal: false });
    assert.deepEqual(topbar.children[1].children.map(link => link.href), ['/schedulers/']);
});

test('module links are hidden if authentication fails or password change is required', async () => {
    for (const options of [{ authFails: true }, { mustChange: true }]) {
        const topbar = await loadOccupantTopbar(['editor.view', 'schedulers.view'], { ...options, minimal: false });
        assert.deepEqual(topbar.children[1].children.map(link => link.href), ['/']);
    }
});

test('public Energy access points to the occupant view', async () => {
    const topbar = await loadOccupantTopbar(['energy.view_public', 'schedulers.view'], { minimal: false });
    assert.deepEqual(topbar.children[1].children.map(link => link.href), ['/', '/schedulers/', '/energy/public.html']);
});

test('debug navigation requires both context permissions', async () => {
    const denied = await loadOccupantTopbar(['debug.view_context'], { minimal: false });
    assert.deepEqual(denied.children[1].children.map(link => link.href), ['/']);
    const allowed = await loadOccupantTopbar(['debug.view_context', 'context.read_variables'], { minimal: false });
    assert.deepEqual(allowed.children[1].children.map(link => link.href), ['/debug/']);
});

test('occupant-only topbar retains minimal navigation', async () => {
    const topbar = await loadOccupantTopbar(['energy.view_public']);
    assert.equal(topbar.children[0].tag, 'span');
    assert.equal(topbar.children[1].children.length, 0);
});

test('occupant topbar remains minimal when user rights cannot be loaded', async () => {
    const topbar = await loadOccupantTopbar([], { authFails: true });
    assert.equal(topbar.children[0].tag, 'span');
    assert.equal(topbar.children[1].children.length, 0);
});

for (const language of ['fr', 'en', 'fallback']) {
    test(`occupant alert detail localizes the threshold and preserves its unit (${language})`, async () => {
        const { context, document } = await load({ default_language: language === 'en' ? 'en' : 'fr' });
        document.documentElement.lang = 'fr';
        if (language === 'fallback') context.window.InstantServiceI18n = undefined;
        const { formatAlert } = require('../web/energy/public-alerts.js');
        const text = (key, fallback, params) => context.window.InstantServiceI18n
            ? context.window.InstantServiceI18n.tr(key, params, fallback)
            : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) => Object.hasOwn(params, name) ? String(params[name]) : token);
        const message = formatAlert({ meter_name: 'T3000TD_01 général', rule_name: 'alerte', current_rate: 7200.3, unit_per_hour: 'kWh/h', threshold: 1 }, text, language === 'en' ? 'en' : 'fr');
        const rate = (7200.3).toLocaleString(language === 'en' ? 'en' : 'fr', { maximumFractionDigits: 1 });
        assert.equal(message, language === 'en'
            ? `T3000TD_01 général — alerte: ${rate} kWh/h (trigger threshold: 1 kWh/h)`
            : `T3000TD_01 général — alerte : ${rate} kWh/h (seuil de déclenchement : 1 kWh/h)`);
    });
}

test('occupant alert history displays trigger value rather than resolution value', () => {
    const { formatAlert } = require('../web/energy/public-alerts.js');
    const text = (key, fallback, params) => fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) => Object.hasOwn(params, name) ? String(params[name]) : token);
    const message = formatAlert({ meter_name: 'Meter', rule_name: 'Limit', current_rate: 8, trigger_value: 12, threshold: 10, unit_per_hour: 'MWh/h' }, text, 'en');
    assert.ok(message.includes('12 MWh/h'));
    assert.ok(!message.includes('8 MWh/h'));
});

test('occupant alert summary shows active alerts alongside evaluation warnings', () => {
    const { formatSummary } = require('../web/energy/public-alerts.js');
    const text = (key, fallback, params = {}) => fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) => Object.hasOwn(params, name) ? String(params[name]) : token);
    const warning = 'Certaines règles manquent de données pour être évaluées.';
    assert.equal(formatSummary(2, warning, text, 'fr'), `2 alertes en cours · ${warning}`);
    assert.equal(formatSummary(0, warning, text, 'fr'), warning);
    assert.equal(formatSummary(2, '', text, 'fr'), '2 alertes en cours');
});

async function loadEditorDialogs() {
    const result = await load({ default_language: 'en', allow_language_selection: true });
    const { document, context } = result;
    function element() {
        return {
            attributes: {}, children: [], listeners: {}, value: '',
            setAttribute(name, value) { this.attributes[name] = value; },
            getAttribute(name) { return this.attributes[name]; },
            matches(selector) { return Object.hasOwn(this.attributes, selector.slice(1, -1)); },
            addEventListener(name, callback) { this.listeners[name] = callback; },
            appendChild(child) { child.parent = this; this.children.push(child); },
            remove() { this.parent.children = this.parent.children.filter(child => child !== this); },
            focus() {}, select() {},
            set innerHTML(html) {
                this.parts = {
                    '.ui-dialog-message': element(), '.ui-dialog-input': element(),
                    '[data-action="ok"]': element(), '[data-action="cancel"]': element()
                };
                this.parts['[data-action="ok"]'].textContent = 'OK';
                this.parts['[data-action="cancel"]'].textContent = 'Annuler';
                for (const action of ['ok', 'cancel']) {
                    const key = `dialog.${action}`;
                    if (html.includes(`data-i18n="${key}"`)) this.parts[`[data-action="${action}"]`].setAttribute('data-i18n', key);
                }
            },
            querySelector(selector) { return this.parts[selector]; },
            querySelectorAll(selector) {
                return Object.values(this.parts || {}).filter(node => node.matches(selector));
            }
        };
    }
    document.body = element();
    document.createElement = element;
    document.querySelectorAll = selector => document.body.children.flatMap(overlay => overlay.querySelectorAll(selector));
    vm.runInNewContext(fs.readFileSync('web/common/ui-dialogs.js', 'utf8'), context);
    return result;
}

test('legacy configuration and unavailable endpoint keep French', async () => {
    for (const options of [{}, { fetchFails: true }]) {
        const { api, document } = await load({}, 'en', options);
        assert.equal(api.language, 'fr');
        assert.equal(api.tr('auth.signIn'), 'Se connecter');
        assert.equal(document.documentElement.lang, 'fr');
    }
});

test('English default still falls back to French for a missing translation', async () => {
    const { api } = await load({ default_language: 'en' }, null, { missingEnglish: true });
    assert.equal(api.language, 'en');
    assert.equal(api.tr('auth.signIn'), 'Se connecter');
    assert.equal(api.tr('navigation.home'), 'Home');
    assert.equal(api.tr('unknown', {}, 'Texte existant'), 'Texte existant');
    assert.equal(api.tr('toString', {}, 'Texte existant'), 'Texte existant');
    assert.equal(api.tr('missing.translation', {}, null), 'missing.translation');
});

test('user preference is used only when selection is allowed', async () => {
    const locked = await load({ default_language: 'en', allow_language_selection: false }, 'fr');
    assert.equal(locked.api.language, 'en');
    assert.equal(locked.api.setLanguage('fr'), false);
    const enabled = await load({ default_language: 'en', allow_language_selection: true }, 'fr');
    assert.equal(enabled.api.language, 'fr');
    assert.equal(enabled.api.setLanguage('en'), true);
    assert.equal(enabled.document.documentElement.lang, 'en');
    assert.deepEqual(enabled.saved, [['instantservice.ui.language', 'en']]);
    assert.equal(enabled.api.setLanguage('de'), false);
});

test('blocked storage and invalid preferences do not break translation', async () => {
    for (const options of [{}, { storageFails: true }]) {
        const { api } = await load({ default_language: 'en', allow_language_selection: true }, 'de', options);
        assert.equal(api.language, 'en');
        assert.equal(api.setLanguage('fr'), true);
    }
});

test('parameters are interpolated once without interpreting HTML', async () => {
    const { api } = await load({ default_language: 'en' });
    assert.equal(api.tr('branding.pageTitle', { appName: '<b>{appName}</b>' }),
        '<b>{appName}</b> - Automation and monitoring platform');
});

test('DOM translation preserves unmarked project content and supports attributes', async () => {
    const { api } = await load({ default_language: 'en' });
    const element = {
        textContent: 'Accueil', attributes: { 'data-i18n': 'navigation.home', 'data-i18n-title': 'ui.language', title: 'Langue', 'data-i18n-alt': 'editor.toolbar.deploy', alt: 'Déployer', 'data-i18n-empty-text': 'editor.output.empty', 'data-empty-text': 'Aucune sortie pour le moment...' },
        getAttribute(name) { return this.attributes[name]; },
        setAttribute(name, value) { this.attributes[name] = value; }
    };
    const projectContent = { textContent: 'Chaufferie' };
    api.translate({ querySelectorAll: selector => ['[data-i18n]', '[data-i18n-title]', '[data-i18n-alt]', '[data-i18n-empty-text]'].includes(selector) ? [element] : [] });
    assert.equal(element.textContent, 'Home');
    assert.equal(element.attributes.title, 'Language');
    assert.equal(element.attributes.alt, 'Deploy');
    assert.equal(element.attributes['data-empty-text'], 'No output yet...');
    assert.equal(projectContent.textContent, 'Chaufferie');
});

test('language selector uses stable native language names', async () => {
    const { api } = await load({ default_language: 'en', allow_language_selection: true });
    const select = api.createLanguageSelector();
    assert.equal(select.hidden, false);
    assert.equal(select.value, 'en');
    assert.deepEqual(Array.from(select.children, option => option.textContent), ['Français', 'English']);
    select.value = 'fr';
    select.listeners.change();
    assert.equal(api.language, 'fr');
});

test('both catalogs contain the same keys and cover migrated HTML pages', async () => {
    const { context } = await load();
    const catalogs = context.window.testCatalogs;
    const catalogFiles = {
        'web/common/i18n-common.js': { prefixes: ['ui.', 'navigation.', 'home.', 'branding.', 'auth.', 'dialog.', 'designer.states.'], hasFrench: true },
        'web/common/ai/i18n.js': { prefixes: ['editor.assistant.', 'designer.assistant.', 'acquisition.assistant.'], hasFrench: true },
        'web/acquisition/i18n.js': { prefixes: ['acquisition.', 'schemaForm.'], excludePrefixes: ['acquisition.assistant.'], hasFrench: false },
        'web/editor/i18n.js': { prefixes: ['editor.'], excludePrefixes: ['editor.assistant.'], hasFrench: false },
        'web/schedulers/i18n.js': { prefixes: ['scheduler.', 'holidays.'], hasFrench: false },
        'web/energy/i18n.js': { prefixes: ['energy.', 'kpi.'], excludePrefixes: ['energy.csv.', 'energy.tree.', 'energy.dashboards.'], hasFrench: false },
        'web/energy/dashboards/i18n.js': { prefixes: ['energy.dashboards.'], hasFrench: true },
        'web/energy/meter-csv-i18n.js': { prefixes: ['energy.csv.'], hasFrench: true },
        'web/energy/meter-tree-i18n.js': { prefixes: ['energy.tree.'], hasFrench: true }
    };
    const moduleKeys = new Set();
    for (const [file, { prefixes, excludePrefixes = [], hasFrench }] of Object.entries(catalogFiles)) {
        const isolated = { window: {} };
        vm.runInNewContext(fs.readFileSync(file, 'utf8'), isolated, { filename: file });
        const englishKeys = Object.keys(isolated.window.InstantServiceI18nCatalogs.en);
        const expected = Object.keys(catalogs.en).filter(key => prefixes.some(prefix => key.startsWith(prefix)) && !excludePrefixes.some(prefix => key.startsWith(prefix)));
        assert.deepEqual(englishKeys.sort(), expected.sort(), `${file} en`);
        const frenchKeys = Object.keys(isolated.window.InstantServiceI18nCatalogs.fr);
        if (hasFrench) {
            const expectedFrench = Object.keys(catalogs.fr).filter(key => prefixes.some(prefix => key.startsWith(prefix)) && !excludePrefixes.some(prefix => key.startsWith(prefix)));
            assert.deepEqual(frenchKeys.sort(), expectedFrench.sort(), `${file} fr`);
        } else {
            assert.deepEqual(frenchKeys, [], `${file} French labels use the original UI/schema text as fallback`);
        }
        englishKeys.forEach(key => {
            assert.ok(!moduleKeys.has(key), `Duplicate catalogue key: ${key}`);
            moduleKeys.add(key);
        });
    }
    assert.deepEqual(Array.from(moduleKeys).sort(), Object.keys(catalogs.en).sort());
    for (const file of [
        'web/index.html', 'web/login.html', 'web/acquisition/index.html', 'web/editor/index.html',
        'web/schedulers/index.html', 'web/schedulers/holidays_editor.html', 'web/energy/index.html', 'web/energy/public.html'
    ]) {
        const html = fs.readFileSync(file, 'utf8');
        if (file === 'web/energy/public.html') assert.doesNotMatch(html, /lang="fr-FR"/);
        assert.match(html, /\/common\/i18n-common\.js/);
        if (file.includes('/acquisition/')) assert.match(html, /\/acquisition\/i18n\.js/);
        if (file.includes('/editor/')) assert.match(html, /\/editor\/i18n\.js/);
        if (file.includes('/schedulers/')) assert.match(html, /\/schedulers\/i18n\.js/);
        if (file.includes('/energy/')) assert.match(html, /\/energy\/i18n\.js/);
        for (const match of html.matchAll(/data-i18n(?:-title|-placeholder|-aria-label|-alt)?="([^"]+)"/g)) {
            assert.ok(Object.hasOwn(catalogs.en, match[1]), `${file}: ${match[1]}`);
        }
    }
    for (const file of ['web/schedulers/app.js', 'web/schedulers/holidays_editor.js', 'web/schedulers/branding.js', 'web/energy/app.js', 'web/energy/public.js']) {
        const source = fs.readFileSync(file, 'utf8');
        for (const match of source.matchAll(/(?:schedulerText|holidayText|energyText|\.tr)\('([^']+)'/g)) {
            assert.ok(Object.hasOwn(catalogs.en, match[1]), `${file}: ${match[1]}`);
        }
    }
});

test('standard branding follows language while custom branding is preserved', async () => {
    for (const custom of [false, true]) {
        const { api, context } = await load({ default_language: 'en', allow_language_selection: true });
        const data = custom ? { appName: 'Site', pageTitle: 'Titre du site', tagline: 'Texte du site' } : { appName: 'Site' };
        context.fetch = async () => ({ ok: true, json: async () => data });
        vm.runInNewContext(fs.readFileSync('web/common/branding.js', 'utf8'), context);
        const branding = await context.window.InstantServiceBrandingPromise;
        assert.equal(branding.pageTitle, custom ? 'Titre du site' : 'Site - Automation and monitoring platform');
        api.setLanguage('fr');
        assert.equal(branding.pageTitle, custom ? 'Titre du site' : 'Site - Plateforme d’automatisation et de supervision');
        if (custom) assert.equal(branding.tagline, 'Texte du site');
    }
});

test('scheduler branding selects the holidays title from the page path and follows language', async () => {
    for (const page of [
        { path: '/schedulers/', expected: 'StateScheduler configuration' },
        { path: '/schedulers/holidays_editor.html', expected: 'Holiday Editor' }
    ]) {
        const { api, context, document } = await load({ default_language: 'en', allow_language_selection: true });
        context.window.location = { pathname: page.path };
        document.title = 'InstantService - Automation and monitoring platform';
        const elements = new Map([
            ['brandModuleTitle', { textContent: '' }],
            ['brandHolidaysTitle', { textContent: '' }],
            ['brandLogoIcon', { setAttribute() {} }]
        ]);
        document.getElementById = id => elements.get(id);
        context.fetch = async () => ({ ok: true, json: async () => ({}) });
        vm.runInNewContext(fs.readFileSync('web/schedulers/branding.js', 'utf8'), context);
        await new Promise(resolve => setImmediate(resolve));
        assert.equal(document.title, page.expected);
        api.setLanguage('fr');
        assert.equal(document.title, page.path.includes('holidays') ? 'Éditeur de Jours Fériés' : 'Configuration StateScheduler');
    }
});

test('null configuration remains usable in French', async () => {
    const { api } = await load(null);
    assert.equal(api.language, 'fr');
});

test('migrated scripts and inline code remain syntactically valid', () => {
    for (const file of ['web/common/i18n.js', 'web/common/i18n-common.js', 'web/common/ai/i18n.js', 'web/common/branding.js', 'web/common/topbar.js', 'web/common/auth-widget.js', 'web/common/schema-form.js', 'web/acquisition/i18n.js', 'web/acquisition/app.js', 'web/editor/i18n.js', 'web/common/ui-dialogs.js', 'web/editor/context-menu.js', 'web/editor/editor.js', 'web/editor/code-files.js', 'web/editor/tree-view.js', 'web/editor/section-table.js', 'web/schedulers/i18n.js', 'web/schedulers/app.js', 'web/schedulers/holidays_editor.js', 'web/schedulers/branding.js', 'web/energy/i18n.js', 'web/energy/app.js', 'web/energy/public.js', 'web/login.js']) {
        assert.doesNotThrow(() => new vm.Script(fs.readFileSync(file, 'utf8'), { filename: file }));
    }
    for (const file of ['web/index.html', 'web/editor/index.html']) {
        const html = fs.readFileSync(file, 'utf8');
        for (const match of html.matchAll(/<script>([\s\S]*?)<\/script>/g)) {
            assert.doesNotThrow(() => new vm.Script(match[1]));
        }
    }
});

test('editor prompt switches language without recreating the input or changing its result', async () => {
    const { api, document, context, listeners } = await loadEditorDialogs();
    const promise = context.window.uiPrompt({
        key: 'editor.dialog.duplicateFile', fallback: 'Nouveau nom pour la copie de "{filename}" :', params: { filename: '<script>{filename}.is' }
    }, 'copie.is');
    const overlay = document.body.children[0];
    const input = overlay.querySelector('.ui-dialog-input');
    input.value = '  copie française.is  ';
    assert.equal(overlay.querySelector('.ui-dialog-message').textContent, 'New name for the copy of "<script>{filename}.is":');
    assert.equal(overlay.querySelector('[data-action="cancel"]').textContent, 'Cancel');
    api.setLanguage('fr');
    assert.equal(overlay.querySelector('.ui-dialog-message').textContent, 'Nouveau nom pour la copie de "<script>{filename}.is" :');
    assert.equal(overlay.querySelector('[data-action="cancel"]').textContent, 'Annuler');
    assert.equal(overlay.querySelector('.ui-dialog-input'), input);
    assert.equal(input.value, '  copie française.is  ');
    overlay.querySelector('[data-action="ok"]').listeners.click();
    assert.equal(await promise, 'copie française.is');
    assert.equal(document.body.children.length, 0);
    assert.equal(listeners.get('instantservice:languagechange').length, 0);
});

test('editor dialogs keep plain string compatibility and their cancel semantics', async () => {
    const { api, document, context } = await loadEditorDialogs();
    const confirm = context.window.uiConfirm('Message technique inchangé');
    let overlay = document.body.children[0];
    api.setLanguage('fr');
    assert.equal(overlay.querySelector('.ui-dialog-message').textContent, 'Message technique inchangé');
    overlay.querySelector('[data-action="cancel"]').listeners.click();
    assert.equal(await confirm, false);
    const prompt = context.window.uiPrompt({ key: 'editor.dialog.templateName', fallback: 'Nom du template :' });
    overlay = document.body.children[0];
    overlay.querySelector('.ui-dialog-input').listeners.keydown({ key: 'Escape' });
    assert.equal(await prompt, null);
    const alert = context.window.uiAlert('Diagnostic du serveur');
    overlay = document.body.children[0];
    overlay.querySelector('[data-action="ok"]').listeners.click();
    assert.equal(await alert, undefined);
});

test('editor dirty confirmation translates nested actions without changing file names', async () => {
    const { api, document, context } = await loadEditorDialogs();
    const promise = context.window.uiConfirm({
        key: 'editor.dialog.discardFile', fallback: '{filename}: {action}', params: {
            filename: 'chauffage.is',
            action: { key: 'editor.dialog.openFile', fallback: 'Ouvrir le fichier "{filename}"', params: { filename: 'été.is' } }
        }
    });
    const overlay = document.body.children[0];
    assert.match(overlay.querySelector('.ui-dialog-message').textContent, /Open file "été.is"/);
    api.setLanguage('fr');
    assert.match(overlay.querySelector('.ui-dialog-message').textContent, /Ouvrir le fichier "été.is"/);
    overlay.querySelector('[data-action="cancel"]').listeners.click();
    assert.equal(await promise, false);
});

test('editor menu translations keep every action identifier and startup state', async () => {
    const { api, context } = await loadEditorDialogs();
    vm.runInNewContext(fs.readFileSync('web/editor/context-menu.js', 'utf8'), context);
    const menu = context.window.ContextMenu.prototype;
    for (const type of ['section', 'template', 'instance', 'file', 'function']) {
        const items = menu.getMenuItems(type, { loadAtStartup: true }).filter(item => !item.separator);
        for (const item of items) {
            assert.ok(Object.hasOwn(context.window.testCatalogs.en, item.labelKey));
            assert.notEqual(api.tr(item.labelKey), item.labelKey);
        }
        const actions = Array.from(items, item => item.action);
        api.setLanguage('fr');
        assert.deepEqual(Array.from(menu.getMenuItems(type, { loadAtStartup: true }).filter(item => !item.separator), item => item.action), actions);
        api.setLanguage('en');
    }
    assert.equal(menu.getMenuItems('file', { loadAtStartup: true }).find(item => item.action === 'toggle-startup').labelKey, 'editor.menu.file.noStartup');
    assert.equal(menu.getMenuItems('file', { loadAtStartup: false }).find(item => item.action === 'toggle-startup').labelKey, 'editor.menu.file.startup');
});

test('editor TreeView translates labels and badges while preserving model names', async () => {
    const { api, context } = await load({ default_language: 'en', allow_language_selection: true });
    vm.runInNewContext(fs.readFileSync('web/editor/tree-view.js', 'utf8'), context);
    const tree = Object.create(context.window.TreeView.prototype);
    tree.searchQuery = '';
    tree.selectedNode = null;
    tree.expandedNodes = new Set();
    tree.impactedNodes = new Map([['section-plant', 2]]);
    tree.data = {
        sections: [{ name: 'plant', version: 3, instances: [{ name: 'boiler', template: 'Boiler' }] }],
        templates: [{ name: 'Boiler', locked: true, version: 2 }],
        functions: [{ name: 'calculate_flow', is_builtin: true, version: 1 }]
    };

    const englishCategories = [
        tree.renderSection(tree.treeText('editor.tree.library', 'Bibliothèque'), 'files', [], () => ''),
        tree.renderSection(tree.treeText('editor.tree.sections', 'Sections'), 'sections', [], () => ''),
        tree.renderSection(tree.treeText('editor.tree.templates', 'Templates'), 'templates', [], () => ''),
        tree.renderSection(tree.treeText('editor.tree.functions', 'Fonctions'), 'functions', [], () => '')
    ].join(' ');
    assert.match(englishCategories, /Library/);
    assert.match(englishCategories, /Functions/);
    assert.match(tree.renderFileNode({ filename: 'chauffage.is', loadAtStartup: true }), /Loaded at startup/);

    tree.expandedNodes.add('section-plant');
    const englishSection = tree.renderSectionNode(tree.data.sections[0]);
    assert.match(englishSection, /Affected reference\(s\): 2/);
    assert.match(englishSection, /Version history/);
    assert.match(englishSection, />plant</);
    assert.match(englishSection, />boiler</);
    assert.match(tree.renderTemplateNode(tree.data.templates[0]), /Locked template/);
    assert.match(tree.renderFunctionNode(tree.data.functions[0]), /Locked function/);

    api.setLanguage('fr');
    const frenchSection = tree.renderSectionNode(tree.data.sections[0]);
    assert.match(frenchSection, /Référence\(s\) impactée\(s\) : 2/);
    assert.match(frenchSection, /Historique des versions/);
    assert.match(tree.renderFileNode({ filename: 'chauffage.is', loadAtStartup: true }), /Chargé au démarrage/);
});

test('section table labels follow language and preserve the active draft field', async () => {
    const { api, context, listeners } = await load({ default_language: 'en', allow_language_selection: true });
    vm.runInNewContext(fs.readFileSync('web/editor/section-table.js', 'utf8'), context);
    const view = { style: { display: 'flex' }, contains: () => true };
    const title = { textContent: '', setAttribute() {}, getAttribute() { return null; } };
    const replacement = {
        id: 'st-new-section-name', value: '', checked: false, focused: false,
        focus() { this.focused = true; context.document.activeElement = this; },
        setSelectionRange(start, end) { this.selection = [start, end]; }
    };
    const active = { id: 'st-new-section-name', value: 'plant_area', checked: false, selectionStart: 5, selectionEnd: 10 };
    context.document.activeElement = active;
    context.document.getElementById = id => id === 'section-table-view' ? view
        : id === 'editor-panel-title' ? title
            : id === 'st-new-section-name' ? replacement : null;
    context.getSectionTableView = () => view;
    let renders = 0;
    context.renderSectionTable = () => { renders++; };

    assert.equal(context.sectionTableText('editor.section.newHint', 'Saisissez un nom de section pour commencer.'), 'Enter a section name to get started.');
    context.refreshSectionTableLanguage();
    assert.equal(title.textContent, 'New section');
    assert.equal(replacement.value, 'plant_area');
    assert.deepEqual(replacement.selection, [5, 10]);
    assert.equal(replacement.focused, true);

    api.setLanguage('fr');
    assert.equal(title.textContent, 'Nouvelle section');
    assert.equal(context.sectionTableText('editor.section.create', 'Créer'), 'Créer');
    assert.equal(replacement.value, 'plant_area');
    assert.equal(renders, 2);
    assert.ok(listeners.get('instantservice:languagechange').length > 0);
});

test('reference result panel and symbol labels update when language changes', async () => {
    const { api, context } = await load({ default_language: 'en', allow_language_selection: true });
    context.window.location = { origin: 'https://example.invalid' };
    context.URLSearchParams = URLSearchParams;
    context.document.addEventListener = () => {};
    const closeButton = { addEventListener() {} };
    const panel = {
        style: {}, dataset: {}, innerHTML: '',
        querySelectorAll: () => []
    };
    context.document.getElementById = id => id === 'impact-panel' ? panel : id === 'refs-close-btn' ? closeButton : null;
    context.window.checkApiResponse = async response => response;
    context.window.handleApiError = async () => {};
    context.fetch = async () => ({
        ok: true,
        json: async () => ({ success: true, references: [{ from: { Function: 'calculate_flow' } }] })
    });
    vm.runInNewContext(fs.readFileSync('web/editor/editor.js', 'utf8'), context);

    await context.window.showReferencesPanel('template', 'Boiler');
    assert.match(panel.innerHTML, /1 reference\(s\) to "Boiler"/);
    assert.match(panel.innerHTML, /function calculate_flow/);
    api.setLanguage('fr');
    assert.match(panel.innerHTML, /1 référence\(s\) à "Boiler"/);
    assert.match(panel.innerHTML, /fonction calculate_flow/);
});

test('deletion with references has no confirm action and never invokes delete callback', async () => {
    const { context } = await load({ default_language: 'en', allow_language_selection: true });
    context.window.location = { origin: 'https://example.invalid' };
    context.document.addEventListener = () => {};
    const buttons = new Map();
    const panel = {
        style: {}, innerHTML: '',
        querySelectorAll: () => []
    };
    context.document.getElementById = id => {
        if (id === 'impact-panel') return panel;
        if (id === 'impact-cancel-btn') return { addEventListener: (name, callback) => buttons.set(id, callback) };
        if (id === 'impact-confirm-btn') return null;
        return null;
    };
    context.window.handleApiError = async () => {};
    context.fetch = async () => ({
        ok: true,
        status: 200,
        json: async () => ({ impact: [{
            changed_symbol: { Template: 'Pump' },
            referrers: [{ from: { Function: 'calculate_flow' } }]
        }] })
    });
    vm.runInNewContext(fs.readFileSync('web/editor/editor.js', 'utf8'), context);
    let deletions = 0;
    await context.checkImpactBeforeDelete('template', 'Pump', async () => { deletions++; });
    assert.match(panel.innerHTML, /Deletion refused: "Pump" is still referenced/);
    assert.match(panel.innerHTML, /calculate_flow/);
    assert.match(panel.innerHTML, /impact-cancel-btn/);
    assert.doesNotMatch(panel.innerHTML, /impact-confirm-btn|Confirm deletion/);
    assert.equal(typeof buttons.get('impact-cancel-btn'), 'function');
    buttons.get('impact-cancel-btn')();
    assert.equal(panel.style.display, 'none');
    assert.equal(deletions, 0);
});

test('section deletion does not show a confirmation prompt before impact checks', async () => {
    const { context } = await load();
    vm.runInNewContext(fs.readFileSync('web/editor/context-menu.js', 'utf8'), context);
    let confirmations = 0;
    let deletions = 0;
    let checked = false;
    context.uiConfirm = async () => { confirmations++; return true; };
    context.window.checkImpactBeforeDelete = async (kind, name, deleteAfterCheck) => {
        checked = true;
        assert.equal(kind, 'global');
        assert.equal(name, 'equipment');
        // Simulate the referenced-symbol result: the impact guard deliberately does not
        // invoke the callback, so no generic confirmation or delete request is possible.
    };
    context.window.deleteGlobalSection = async () => { deletions++; };

    await context.window.ContextMenu.prototype.deleteSection.call({}, { name: 'equipment' });
    assert.equal(checked, true);
    assert.equal(confirmations, 0);
    assert.equal(deletions, 0);
});

test('section deletion keeps its confirmation after the impact check allows deletion', async () => {
    const { context } = await load();
    vm.runInNewContext(fs.readFileSync('web/editor/context-menu.js', 'utf8'), context);
    let confirmations = 0;
    let deletions = 0;
    context.uiConfirm = async () => { confirmations++; return true; };
    context.window.checkImpactBeforeDelete = async (kind, name, deleteAfterCheck) => deleteAfterCheck();
    context.window.deleteGlobalSection = async name => { assert.equal(name, 'equipment'); deletions++; };

    await context.window.ContextMenu.prototype.deleteSection.call({}, { name: 'equipment' });
    assert.equal(confirmations, 1);
    assert.equal(deletions, 1);
});

test('deletion without references still invokes the delete callback', async () => {
    const { context } = await load();
    context.window.location = { origin: 'https://example.invalid' };
    context.document.addEventListener = () => {};
    const panel = { style: {} };
    context.document.getElementById = id => id === 'impact-panel' ? panel : null;
    context.fetch = async () => ({ ok: true, status: 200, json: async () => ({ impact: [] }) });
    vm.runInNewContext(fs.readFileSync('web/editor/editor.js', 'utf8'), context);
    let deletions = 0;
    await context.checkImpactBeforeDelete('template', 'UnusedPump', async () => { deletions++; });
    assert.equal(deletions, 1);
    assert.equal(panel.style.display, 'none');
});

test('hot reload impact for referenced removals offers only cancellation and does not run code', async () => {
    const { context } = await load({ default_language: 'en', allow_language_selection: true });
    context.window.location = { origin: 'https://example.invalid' };
    context.document.addEventListener = () => {};
    const buttons = new Map();
    const panel = {
        style: {}, innerHTML: '',
        querySelectorAll: () => []
    };
    context.document.getElementById = id => {
        if (id === 'impact-panel') return panel;
        if (id === 'impact-cancel-btn') return { addEventListener: (name, callback) => buttons.set(id, callback) };
        if (id === 'impact-confirm-btn') return null;
        return null;
    };
    let requests = 0;
    context.fetch = async () => {
        requests++;
        return {
            ok: true,
            status: 200,
            json: async () => ({ impact: [{
                changed_symbol: { GlobalInstance: { section: 'equipment', name: 'pump' } },
                referrers: [{ from: { Function: 'calculate_flow' } }]
            }] })
        };
    };
    vm.runInNewContext(fs.readFileSync('web/editor/editor.js', 'utf8'), context);

    assert.equal(await context.checkImpactBeforeRun('global equipment {}'), true);
    assert.match(panel.innerHTML, /Execution refused/);
    assert.match(panel.innerHTML, /equipment\.pump/);
    assert.match(panel.innerHTML, /calculate_flow/);
    assert.match(panel.innerHTML, /impact-cancel-btn/);
    assert.doesNotMatch(panel.innerHTML, /impact-confirm-btn|Confirm and run/);
    assert.equal(requests, 1);
    buttons.get('impact-cancel-btn')();
    assert.equal(panel.style.display, 'none');
    assert.equal(requests, 1);
});

test('canceling a translated editor file deletion sends no request', async () => {
    const { api, document, context } = await loadEditorDialogs();
    vm.runInNewContext(fs.readFileSync('web/editor/context-menu.js', 'utf8'), context);
    context.uiConfirm = context.window.uiConfirm;
    let requests = 0;
    context.fetch = async () => { requests++; throw Error('unexpected request'); };
    const pending = context.window.ContextMenu.prototype.deleteFile.call({}, { filename: 'chauffage.is' });
    const overlay = document.body.children[0];
    assert.equal(overlay.querySelector('.ui-dialog-message').textContent, 'Delete file "chauffage.is"?');
    api.setLanguage('fr');
    assert.equal(overlay.querySelector('.ui-dialog-message').textContent, 'Supprimer le fichier "chauffage.is" ?');
    overlay.querySelector('[data-action="cancel"]').listeners.click();
    await pending;
    assert.equal(requests, 0);
});

test('real editor dirty guard preserves its state when a translated dialog is canceled', async () => {
    const { api, document, context } = await loadEditorDialogs();
    document.addEventListener = () => {};
    context.window.location = { origin: 'http://example.invalid' };
    context.uiConfirm = context.window.uiConfirm;
    vm.runInNewContext(fs.readFileSync('web/editor/code-files.js', 'utf8'), context);
    context.window.code_files_js_updateCurrentFile('chauffage.is', true);
    let valueChanges = 0;
    context.window.editorAPI = { setValue: () => valueChanges++ };
    for (const language of ['en', 'fr']) {
        api.setLanguage(language);
        const pending = context.window.guardDirty({ key: 'editor.dialog.createFile', fallback: 'Créer un nouveau fichier' });
        const overlay = document.body.children[0];
        assert.match(overlay.querySelector('.ui-dialog-message').textContent, /chauffage\.is/);
        overlay.querySelector('[data-action="cancel"]').listeners.click();
        assert.equal(await pending, false);
    }
    assert.equal(valueChanges, 0);
});

test('missing catalog entries with null DOM fallbacks never crash translation', async () => {
    const { api } = await load({ default_language: 'en' });
    const element = {
        attributes: { 'data-i18n-title': 'editor.tree.newKey' },
        getAttribute(name) { return this.attributes[name] ?? null; },
        setAttribute(name, value) { this.attributes[name] = value; }
    };
    assert.doesNotThrow(() => api.translate({
        querySelectorAll: selector => selector === '[data-i18n-title]' ? [element] : []
    }));
    assert.equal(element.attributes.title, 'editor.tree.newKey');
});

test('scheduler catalog translates UI labels without translating scheduler and state data', async () => {
    const { api } = await load({ default_language: 'en' });
    assert.equal(api.tr('scheduler.day.monday', {}, 'Lundi'), 'Monday');
    assert.equal(api.tr('holidays.entry.weeklyLabel', { weekday: 'Mardi' }, 'Hebdomadaire : {weekday}'), 'Weekly: Mardi');
    assert.equal(api.tr('scheduler.state.current', {}, 'État actuel:'), 'Current state:');
});

test('scheduler date format follows the selected language while source dates stay ISO', () => {
    const selectedLanguage = { value: 'en' };
    const window = {
        location: { origin: 'https://example.invalid' },
        addEventListener() {},
        InstantServiceI18n: { get language() { return selectedLanguage.value; }, tr: (_key, _params, fallback) => fallback }
    };
    const document = {
        documentElement: { lang: 'en' },
        addEventListener() {},
        getElementById: () => ({ addEventListener() {} })
    };
    const appContext = { window, document };
    vm.runInNewContext(fs.readFileSync('web/schedulers/app.js', 'utf8'), appContext);
    const holidaysContext = { window, document };
    vm.runInNewContext(fs.readFileSync('web/schedulers/holidays_editor.js', 'utf8'), holidaysContext);

    const sourceDate = '2026-01-02';
    const localDate = new Date(2026, 0, 2);
    const englishDate = new Intl.DateTimeFormat('en', { day: '2-digit', month: '2-digit', year: 'numeric' }).format(localDate);
    const frenchDate = new Intl.DateTimeFormat('fr', { day: '2-digit', month: '2-digit', year: 'numeric' }).format(localDate);
    assert.equal(appContext.formatSchedulerDate(sourceDate), englishDate);
    assert.equal(holidaysContext.formatHolidayDate(sourceDate), new Intl.DateTimeFormat('en', { day: 'numeric', month: 'long', year: 'numeric' }).format(localDate));

    selectedLanguage.value = 'fr';
    document.documentElement.lang = 'fr';
    assert.equal(appContext.formatSchedulerDate(sourceDate), frenchDate);
    assert.equal(holidaysContext.formatHolidayDate(sourceDate), new Intl.DateTimeFormat('fr', { day: 'numeric', month: 'long', year: 'numeric' }).format(localDate));
    assert.equal(sourceDate, '2026-01-02');
});
