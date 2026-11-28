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

const i18n = window.InstantServiceI18n;
const tr = (key, fallback) => i18n ? i18n.tr(key, {}, fallback) : fallback;
if (i18n) {
    i18n.ready.then(() => {
        document.getElementById('login-language').appendChild(i18n.createLanguageSelector());
    });
}

function getRedirectTarget() {
    const params = new URLSearchParams(window.location.search);
    const target = params.get('redirect');
    // Refuse "//host" et "/\host" (URL absolues déguisées) pour éviter une redirection ouverte.
    return (target && target.startsWith('/') && !target.startsWith('//') && !target.startsWith('/\\')) ? target : '/';
}

const LOGIN_REASONS = {
    forbidden: ['auth.forbidden', 'Droits insuffisants : connectez-vous avec un compte disposant des droits requis.'],
    unauthenticated: ['auth.unauthenticated', 'Session expirée ou absente : veuillez vous connecter.'],
};
const loginReason = LOGIN_REASONS[new URLSearchParams(window.location.search).get('reason')];
if (loginReason) window.InstantServiceErrorBanner.show(tr(...loginReason));

function finishLogin(data) {
    const target = data.must_change_password
        ? '/change-password.html?redirect=' + encodeURIComponent(getRedirectTarget())
        : getRedirectTarget();
    document.getElementById('password').value = '';
    document.getElementById('totp-code').value = '';
    if (document.getElementById('persistent-login').checked && !data.persistent_login) {
        window.InstantServiceErrorBanner.show(tr('auth.persistentLoginDenied', 'Connexion réussie sans persistance : votre compte ne l’autorise pas ou un changement de mot de passe est requis.'));
        document.getElementById('login-form').style.display = 'none';
        document.getElementById('totp-form').style.display = 'none';
        const button = document.getElementById('login-continue');
        button.hidden = false;
        button.onclick = () => { window.location.href = target; };
        button.focus();
        return;
    }
    window.location.href = target;
}

document.getElementById('login-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    window.InstantServiceErrorBanner.hide();
    const username = document.getElementById('username').value.trim();
    const password = document.getElementById('password').value;
    const submitBtn = document.getElementById('login-submit');
    submitBtn.disabled = true;

    try {
        const r = await fetch('/api/auth/login', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ username, password, persistent_login: document.getElementById('persistent-login').checked }),
        });
        const text = await r.text();
        if (!r.ok) {
            window.InstantServiceErrorBanner.show(text || tr('auth.invalidCredentials', 'Identifiants invalides'));
            return;
        }
        const data = JSON.parse(text);
        if (data.mfa_required) {
            document.getElementById('login-form').dataset.challengeId = data.challenge_id;
            document.getElementById('login-form').style.display = 'none';
            document.getElementById('totp-form').style.display = 'block';
            document.getElementById('totp-form').dataset.challengeId = data.challenge_id;
            document.getElementById('totp-code').focus();
            return;
        }
        finishLogin(data);
    } catch {
        window.InstantServiceErrorBanner.show(tr('auth.unreachable', 'Serveur injoignable'));
    } finally {
        submitBtn.disabled = false;
    }
});

document.getElementById('totp-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    window.InstantServiceErrorBanner.hide();
    const challengeId = document.getElementById('totp-form').dataset.challengeId;
    const code = document.getElementById('totp-code').value.trim();
    const submitBtn = document.getElementById('totp-submit');
    submitBtn.disabled = true;

    try {
        const r = await fetch('/api/auth/verify_totp', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ challenge_id: challengeId, code }),
        });
        const text = await r.text();
        if (!r.ok) {
            window.InstantServiceErrorBanner.show(text || tr('auth.invalidCode', 'Code invalide'));
            return;
        }
        const data = JSON.parse(text);
        finishLogin(data);
    } catch {
        window.InstantServiceErrorBanner.show(tr('auth.unreachable', 'Serveur injoignable'));
    } finally {
        submitBtn.disabled = false;
    }
});
