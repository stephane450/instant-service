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
 * Chargement de la personnalisation (rebranding) globale de l'application.
 * Lit "branding.json" à côté de ce script et applique le nom, l'icône/logo
 * et les couleurs à toute page qui l'inclut (barre de menu, modules...),
 * sans dépendre du backend.
 *
 * Pour rebrander l'interface : modifier uniquement branding.json.
 * Ce fichier n'est jamais écrasé lors d'une mise à jour de l'application
 * (voir build-package.ps1 / build-package.sh qui le sauvegardent puis
 * le restaurent automatiquement).
 */
(function () {
    'use strict';

    const DEFAULTS = {
        appName: 'InstantService',
        brandIcon: 'IS',
        logoImageUrl: '',
        primaryColor: '#667eea',
        primaryColorDark: '#5568d3',
        secondaryColor: '#764ba2',
        faviconUrl: '',
        pageTitle: '{{appName}} - Plateforme d\'automatisation et de supervision',
        tagline: 'Langage, runtime et interfaces unifiés pour applications d\'automatisation',
        footerText: '© 2025 Stephane Berruer - {{appName}}',
        hideTopbar: false
    };

    // Remplace le jeton {{appName}} par le nom de marque configuré
    function resolveTemplate(text, branding) {
        return typeof text === 'string' ? text.replace(/\{\{appName\}\}/g, branding.appName) : text;
    }

    function applyBranding(branding) {
        const root = document.documentElement.style;
        root.setProperty('--brand-primary', branding.primaryColor);
        root.setProperty('--brand-primary-dark', branding.primaryColorDark);
        root.setProperty('--brand-secondary', branding.secondaryColor);

        if (branding.faviconUrl) {
            let link = document.querySelector('link[rel="icon"]');
            if (!link) {
                link = document.createElement('link');
                link.rel = 'icon';
                document.head.appendChild(link);
            }
            link.href = branding.faviconUrl;
        }

        const pageTitle = branding.pageTitle;
        const tagline = branding.tagline;
        function updateLocalizedBranding() {
            const i18n = window.InstantServiceI18n;
            branding.pageTitle = i18n && pageTitle === DEFAULTS.pageTitle
                ? i18n.tr('branding.pageTitle', { appName: branding.appName }, resolveTemplate(pageTitle, branding))
                : resolveTemplate(pageTitle, branding);
            branding.tagline = i18n && tagline === DEFAULTS.tagline
                ? i18n.tr('branding.tagline', {}, tagline) : tagline;
            window.dispatchEvent(new CustomEvent('instantservice:brandingchange'));
        }
        branding.footerText = resolveTemplate(branding.footerText, branding);

        window.InstantServiceBranding = branding;
        updateLocalizedBranding();
        window.addEventListener('instantservice:languagechange', updateLocalizedBranding);
        return branding;
    }

    window.InstantServiceBrandingPromise = fetch('/common/branding.json', { cache: 'no-store' })
        .then(res => (res.ok ? res.json() : {}))
        .catch(() => ({}))
        .then(async data => {
            if (window.InstantServiceI18n) await window.InstantServiceI18n.ready;
            return applyBranding(Object.assign({}, DEFAULTS, data));
        });
})();
