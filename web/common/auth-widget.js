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
 * Widget d'authentification partagé : affiche l'utilisateur connecté (+ déconnexion) ou un
 * lien "Se connecter", en s'appuyant sur GET /api/auth/me. Utilisable dans n'importe quelle
 * page (topbar.js moderne comme navbar.css historique) via InstantServiceAuthWidget.mount(...).
 */
(function() {
    'use strict';

    function styleButton(btn) {
        btn.style.cssText = 'background:rgba(255,255,255,0.15);color:#f5f5f5;border:1px solid rgba(255,255,255,0.3);' +
            'border-radius:4px;padding:4px 10px;font-size:12px;cursor:pointer;';
    }

    function styleLink(link) {
        link.style.cssText = 'color:#f5f5f5;font-size:13px;text-decoration:underline;';
    }

    function render(el) {
        fetch('/api/auth/me').then(r => (r.ok ? r.json() : null)).then(user => {
            el.innerHTML = '';
            if (user) {
                const span = document.createElement('span');
                span.textContent = '👤 ' + user.username;
                span.style.cssText = 'font-size:13px;color:#ffffff;font-weight:600;';
                const btn = document.createElement('button');
                btn.textContent = 'Déconnexion';
                btn.setAttribute('data-i18n', 'auth.signOut');
                styleButton(btn);
                btn.addEventListener('click', () => {
                    fetch('/api/auth/logout', { method: 'POST' }).then(() => window.location.reload());
                });
                el.appendChild(span);
                el.appendChild(btn);
            } else {
                const link = document.createElement('a');
                link.href = '/login.html?redirect=' + encodeURIComponent(window.location.pathname);
                link.textContent = 'Se connecter';
                link.setAttribute('data-i18n', 'auth.signIn');
                styleLink(link);
                el.appendChild(link);
            }
            if (window.InstantServiceI18n) window.InstantServiceI18n.translate(el);
        }).catch(() => { /* API indisponible : ne rien afficher */ });
    }

    // Crée un élément conteneur auto-rafraîchi et le retourne (à insérer où on veut)
    function createElement() {
        const el = document.createElement('div');
        el.className = 'instant-auth-widget';
        el.style.cssText = 'display:flex;align-items:center;gap:8px;margin-left:8px;';
        render(el);
        return el;
    }

    // Monte le widget dans un conteneur existant (identifié par sélecteur ou élément)
    function mount(target) {
        const container = typeof target === 'string' ? document.querySelector(target) : target;
        if (!container) return;
        container.appendChild(createElement());
    }

    window.InstantServiceAuthWidget = { createElement, mount };
})();
