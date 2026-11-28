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

// Pilote la connexion du fournisseur sans exposer les jetons OAuth au navigateur.
(() => {
    const t = (key, params) => window.InstantServiceI18n.tr('editor.assistant.' + key, params);
    const element = id => document.getElementById('editor-assistant-' + id);
    const provider = element('provider');
    const account = element('account');
    const connect = element('account-connect');
    const connected = element('account-model');
    const accountStatus = element('account-status');
    const model = element('model');
    const start = element('chatgpt-start');
    const switchAccount = element('chatgpt-switch');
    const disconnect = element('chatgpt-disconnect');
    const path = '/api/ai/chatgpt';
    const preference = 'instantservice.editor.assistant.';
    let state;
    let timer;
    let busy = false;
    let accountMessage;

    function read(key) {
        try { return localStorage.getItem(preference + key); }
        catch { return null; }
    }

    function save(key, value) {
        try { localStorage.setItem(preference + key, value); }
        catch { /* La préférence reste facultative. */ }
    }

    provider.value = read('provider') === 'chatgpt' ? 'chatgpt' : 'ollama';

    function render(message) {
        account.hidden = provider.value !== 'chatgpt';
        connect.hidden = Boolean(state?.connected || state?.pending);
        connected.hidden = !state?.connected;
        start.disabled = busy;
        switchAccount.disabled = busy;
        switchAccount.hidden = !state?.registered;
        disconnect.disabled = busy;
        accountMessage = message;
        renderAccountStatus();
        document.dispatchEvent(new Event('editor-assistant-provider-change'));
    }

    function renderAccountStatus() {
        const message = typeof accountMessage === 'function' ? accountMessage() : accountMessage;
        accountStatus.textContent = message || state?.error
            || (state?.pending ? t('pending') : '')
            || (state?.connected ? t('activePlan') + (state.email ? ' · ' + state.email : '') : '');
    }

    window.addEventListener('instantservice:languagechange', renderAccountStatus);

    async function call(route = '', body) {
        const response = await fetch(path + route, {
            cache: 'no-store',
            signal: AbortSignal.timeout(35000),
            ...(body && {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify(body)
            })
        });
        if (!response.ok) throw new Error(await response.text() || t('connectionUnavailable'));
        return response.json();
    }

    async function refresh(message) {
        clearTimeout(timer);
        if (provider.value !== 'chatgpt' || busy) return;
        try {
            state = await call();
            if (state.connected) {
                const preferred = model.value || read('model');
                model.replaceChildren(...state.models.map(item => new Option(item.display_name || item.slug, item.slug)));
                if (state.models.some(item => item.slug === preferred)) model.value = preferred;
            }
            render(message);
            if (state.pending && provider.value === 'chatgpt') timer = setTimeout(refresh, 1500);
        } catch (error) {
            state = null;
            render(error.message);
        }
    }

    async function authorize(newAccount) {
        // Ouvre l'onglet pendant le clic, puis coupe le lien avec l'éditeur avant la navigation.
        const popup = window.open('about:blank', '_blank');
        if (!popup) {
            render(() => t('allowPopup'));
            return;
        }
        popup.opener = null;
        busy = true;
        render(() => t('openingConnection'));
        try {
            const { url } = await call('/start', { new_account: newAccount });
            const target = new URL(url);
            if (target.origin !== 'https://auth.openai.com') throw new Error(t('invalidConnection'));
            popup.location.replace(target.href);
        } catch (error) {
            popup.close();
            busy = false;
            render(error.message);
            return;
        }
        busy = false;
        await refresh();
    }

    provider.addEventListener('change', () => {
        clearTimeout(timer);
        save('provider', provider.value);
        render();
        void refresh();
    });
    model.addEventListener('change', () => save('model', model.value));
    start.addEventListener('click', () => authorize(false));
    switchAccount.addEventListener('click', () => authorize(true));
    disconnect.addEventListener('click', async () => {
        busy = true;
        render();
        let message;
        try {
            const { revoked } = await call('/disconnect', {});
            if (!revoked) message = () => t('revocation');
        } catch (error) {
            message = error.message;
        } finally {
            busy = false;
            await refresh(message);
        }
    });

    window.EditorAssistantProvider = {
        refresh,
        ready: () => provider.value === 'ollama' || Boolean(state?.connected && model.value && !busy),
        selection: () => ({ provider: provider.value, model: provider.value === 'chatgpt' ? model.value : '' })
    };
    render();
})();
