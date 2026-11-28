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
/**
 * Boîtes de dialogue partagées (alert/confirm/prompt) — remplacent les fonctions
 * natives du navigateur, non supportées dans ce webview.
 * API asynchrone : await uiAlert(msg) / await uiConfirm(msg) / await uiPrompt(msg, default)
 */

function resolveUiDialogMessage(message) {
    if (!message || typeof message !== 'object' || typeof message.key !== 'string') return message;
    const params = Object.fromEntries(Object.entries(message.params || {})
        .map(([name, value]) => [name, resolveUiDialogMessage(value)]));
    if (window.InstantServiceI18n) return window.InstantServiceI18n.tr(message.key, params, message.fallback);
    return (message.fallback || message.key).replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
        Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function localizeUiDialog(overlay, message) {
    const update = () => { overlay.querySelector('.ui-dialog-message').textContent = resolveUiDialogMessage(message); };
    update();
    if (window.InstantServiceI18n) window.InstantServiceI18n.translate(overlay);
    if (message && typeof message === 'object') {
        window.addEventListener('instantservice:languagechange', update);
        return () => window.removeEventListener('instantservice:languagechange', update);
    }
    return () => {};
}

window.uiAlert = function uiAlert(message) {
    return new Promise((resolve) => {
        const overlay = document.createElement('div');
        overlay.className = 'ui-dialog-overlay';
        overlay.innerHTML = `
            <div class="ui-dialog-box">
                <div class="ui-dialog-message"></div>
                <div class="ui-dialog-actions">
                    <button class="ui-dialog-btn ui-dialog-btn-primary" data-action="ok" data-i18n="dialog.ok">OK</button>
                </div>
            </div>
        `;
        const cleanup = localizeUiDialog(overlay, message);
        document.body.appendChild(overlay);

        const close = () => { cleanup(); overlay.remove(); resolve(undefined); };
        overlay.querySelector('[data-action="ok"]').addEventListener('click', close);
        overlay.addEventListener('click', (e) => { if (e.target === overlay) close(); });
    });
};

window.uiConfirm = function uiConfirm(message) {
    return new Promise((resolve) => {
        const overlay = document.createElement('div');
        overlay.className = 'ui-dialog-overlay';
        overlay.innerHTML = `
            <div class="ui-dialog-box">
                <div class="ui-dialog-message"></div>
                <div class="ui-dialog-actions">
                    <button class="ui-dialog-btn" data-action="cancel" data-i18n="dialog.cancel">Annuler</button>
                    <button class="ui-dialog-btn ui-dialog-btn-primary" data-action="ok" data-i18n="dialog.ok">OK</button>
                </div>
            </div>
        `;
        const cleanup = localizeUiDialog(overlay, message);
        document.body.appendChild(overlay);

        const close = (value) => { cleanup(); overlay.remove(); resolve(value); };
        overlay.querySelector('[data-action="ok"]').addEventListener('click', () => close(true));
        overlay.querySelector('[data-action="cancel"]').addEventListener('click', () => close(false));
        overlay.addEventListener('click', (e) => { if (e.target === overlay) close(false); });
    });
};

window.uiPrompt = function uiPrompt(message, defaultValue) {
    return new Promise((resolve) => {
        const overlay = document.createElement('div');
        overlay.className = 'ui-dialog-overlay';
        overlay.innerHTML = `
            <div class="ui-dialog-box">
                <div class="ui-dialog-message"></div>
                <input type="text" class="ui-dialog-input" autocomplete="off">
                <div class="ui-dialog-actions">
                    <button class="ui-dialog-btn" data-action="cancel" data-i18n="dialog.cancel">Annuler</button>
                    <button class="ui-dialog-btn ui-dialog-btn-primary" data-action="ok" data-i18n="dialog.ok">OK</button>
                </div>
            </div>
        `;
        const cleanup = localizeUiDialog(overlay, message);
        const input = overlay.querySelector('.ui-dialog-input');
        input.value = defaultValue || '';
        document.body.appendChild(overlay);
        input.focus();
        input.select();

        const close = (value) => { cleanup(); overlay.remove(); resolve(value); };
        overlay.querySelector('[data-action="ok"]').addEventListener('click', () => close(input.value.trim()));
        overlay.querySelector('[data-action="cancel"]').addEventListener('click', () => close(null));
        input.addEventListener('keydown', (e) => {
            if (e.key === 'Enter') close(input.value.trim());
            if (e.key === 'Escape') close(null);
        });
        overlay.addEventListener('click', (e) => { if (e.target === overlay) close(null); });
    });
};
