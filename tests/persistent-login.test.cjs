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

function login(responses) {
    const nodes = new Map();
    const node = id => {
        if (!nodes.has(id)) nodes.set(id, {
            value: '', checked: false, disabled: false, style: {}, dataset: {}, listeners: {},
            addEventListener(name, callback) { this.listeners[name] = callback; },
            removeAttribute() {}, setAttribute() {}, focus() {},
        });
        return nodes.get(id);
    };
    const calls = [];
    const banners = [];
    const window = {
        location: { search: '?redirect=%2Fschedulers%2F', href: '' },
        alert: () => assert.fail('native alert must not be used'),
        InstantServiceErrorBanner: { show: value => banners.push(value), hide() {} },
    };
    const context = vm.createContext({
        document: { getElementById: node }, window, URLSearchParams,
        fetch: async (url, options) => {
            calls.push({ url, body: JSON.parse(options.body) });
            const response = responses.shift();
            if (response.networkFailure) throw new TypeError('network');
            return { ok: response.ok !== false, text: async () => response.text ?? JSON.stringify(response.body) };
        },
    });
    vm.runInContext(fs.readFileSync('web/login.js', 'utf8'), context);
    node('username').value = 'operator';
    node('password').value = 'test-password';
    return { node, calls, banners, window, submit: async id => node(id).listeners.submit({ preventDefault() {} }) };
}

test('persistent checkbox is always present and unchecked by default', () => {
    const html = fs.readFileSync('web/login.html', 'utf8');
    const checkbox = html.match(/<input[^>]*id="persistent-login"[^>]*>/)[0];
    assert.match(checkbox, /type="checkbox"/);
    assert.doesNotMatch(checkbox, /checked|disabled|hidden/);
    assert.match(html, /aria-describedby="persistent-login-help"/);
});

test('normal login remains nonpersistent and keeps the requested destination', async () => {
    const w = login([{ body: { mfa_required: false, persistent_login: false } }]);
    await w.submit('login-form');
    assert.equal(w.calls[0].body.persistent_login, false);
    assert.equal(w.window.location.href, '/schedulers/');
    assert.deepEqual(w.banners, []);
});

test('persistent request is submitted and a denied request informs the user', async () => {
    const w = login([{ body: { mfa_required: false, persistent_login: false } }]);
    w.node('persistent-login').checked = true;
    await w.submit('login-form');
    assert.equal(w.calls[0].body.persistent_login, true);
    assert.equal(w.banners.length, 1);
    assert.match(w.banners[0], /sans persistance/);
    assert.equal(w.window.location.href, '');
    assert.equal(w.node('login-continue').hidden, false);
    assert.equal(w.node('password').value, '');
    w.node('login-continue').onclick();
    assert.equal(w.window.location.href, '/schedulers/');
});

test('MFA carries the server challenge without resubmitting a mutable persistence choice', async () => {
    const w = login([
        { body: { mfa_required: true, challenge_id: 'challenge' } },
        { body: { mfa_required: false, persistent_login: true } },
    ]);
    w.node('persistent-login').checked = true;
    await w.submit('login-form');
    assert.equal(w.window.location.href, '');
    assert.equal(w.node('totp-form').style.display, 'block');
    w.node('totp-code').value = '123456';
    await w.submit('totp-form');
    assert.equal(w.calls[1].url, '/api/auth/verify_totp');
    assert.deepEqual(w.calls[1].body, { challenge_id: 'challenge', code: '123456' });
    assert.deepEqual(w.banners, []);
    assert.equal(w.window.location.href, '/schedulers/');
});

test('mandatory password change is still enforced without persisting the login', async () => {
    const w = login([{ body: { must_change_password: true, persistent_login: false } }]);
    w.node('persistent-login').checked = true;
    await w.submit('login-form');
    assert.equal(w.window.location.href, '');
    w.node('login-continue').onclick();
    assert.equal(w.window.location.href, '/change-password.html?redirect=%2Fschedulers%2F');
    assert.equal(w.banners.length, 1);
});

test('user form revokes persistent logins explicitly and reports network errors', async () => {
    const button = { disabled: false };
    const calls = [], dialogs = [], errors = [], confirmations = [];
    let fail = false;
    let approved = true;
    let status = 200;
    const context = vm.createContext({
        document: { addEventListener() {}, getElementById: () => button },
        window: {
            confirm: () => assert.fail('native confirm must not be used'),
            alert: () => assert.fail('native alert must not be used'),
            uiConfirm: async message => { confirmations.push(message); return approved; },
            uiAlert: async message => dialogs.push(message),
            InstantServiceErrorBanner: {
                show: message => errors.push(message),
                handleApiError: async response => errors.push(`HTTP ${response.status}`),
            },
        },
        fetch: async (url, options) => {
            calls.push({ url, options });
            if (fail) throw new TypeError('network');
            return { ok: status === 200, status };
        },
    });
    vm.runInContext(fs.readFileSync('web/admin/rights.js', 'utf8'), context);
    await vm.runInContext("editingUsername = 'operator'; revokePersistent()", context);
    assert.equal(calls[0].url, '/api/admin/users/operator/revoke_persistent');
    assert.equal(calls[0].options.method, 'POST');
    assert.equal(confirmations[0].key, 'rights.confirmRevokePersistent');
    assert.equal(dialogs[0].key, 'rights.persistentRevoked');
    assert.equal(button.disabled, false);
    approved = false;
    await vm.runInContext('revokePersistent()', context);
    assert.equal(calls.length, 1);
    assert.equal(button.disabled, false);
    approved = true;
    fail = true;
    await vm.runInContext('revokePersistent()', context);
    assert.equal(errors.length, 1);
    assert.equal(dialogs.length, 1);
    assert.equal(button.disabled, false);
    fail = false;
    status = 403;
    await vm.runInContext('revokePersistent()', context);
    assert.equal(errors[1], 'HTTP 403');
    assert.equal(dialogs.length, 1);
    assert.equal(button.disabled, false);
});

test('login failures and network errors use the bottom banner', async () => {
    for (const response of [{ ok: false, text: 'Identifiants invalides' }, { networkFailure: true }]) {
        const w = login([response]);
        await w.submit('login-form');
        assert.equal(w.banners.length, 1);
        assert.equal(w.window.location.href, '');
        assert.equal(w.node('login-submit').disabled, false);
    }
});

test('MFA persistence refusal keeps the banner visible until explicit continuation', async () => {
    const w = login([
        { body: { mfa_required: true, challenge_id: 'challenge' } },
        { body: { persistent_login: false } },
    ]);
    w.node('persistent-login').checked = true;
    await w.submit('login-form');
    w.node('totp-code').value = '123456';
    await w.submit('totp-form');
    assert.equal(w.banners.length, 1);
    assert.equal(w.window.location.href, '');
    assert.equal(w.node('totp-form').style.display, 'none');
    assert.equal(w.node('totp-code').value, '');
    w.node('login-continue').onclick();
    assert.equal(w.window.location.href, '/schedulers/');
});

test('shared dialogs and their styles are loaded independently of the editor module', () => {
    for (const name of ['web/editor/index.html', 'web/admin/rights.html']) {
        const html = fs.readFileSync(name, 'utf8');
        assert.match(html, /href="\/common\/ui-dialogs.css"/);
        assert.match(html, /src="\/common\/ui-dialogs.js"/);
        assert.doesNotMatch(html, /src="\/editor\/ui-dialogs.js"/);
    }
    for (const name of ['web/login.js', 'web/admin/rights.js']) {
        assert.doesNotMatch(fs.readFileSync(name, 'utf8'), /\b(?:alert|confirm)\s*\(/);
    }
});
