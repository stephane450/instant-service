/*
 * Chargement de la personnalisation (rebranding) du module scheduler.
 * Ce fichier lit "branding.json" (à côté de ce script) et applique les
 * titres et l'icône propres à ce module. Le nom de l'application, le logo
 * global, les couleurs et le favicon sont gérés par /common/branding.js
 * (chargé avant celui-ci), afin d'avoir une seule source de vérité pour
 * l'identité visuelle globale (barre de menu comprise).
 *
 * Pour rebrander l'interface : modifier uniquement les fichiers branding.json.
 * Ces fichiers ne sont jamais écrasés lors d'une mise à jour de l'application
 * (voir build-package.ps1 / build-package.sh qui les sauvegardent puis
 * les restaurent automatiquement).
 */
(function () {
    'use strict';

    const DEFAULTS = {
        moduleTitle: 'Configuration StateScheduler',
        holidaysTitle: 'Éditeur de Jours Fériés',
        logoIcon: 'icons/clock.svg'
    };

    let currentBranding = null;

    function applyBranding(branding) {
        const moduleTitleEl = document.getElementById('brandModuleTitle');
        const moduleTitle = branding.moduleTitle === DEFAULTS.moduleTitle && window.InstantServiceI18n
            ? window.InstantServiceI18n.tr('scheduler.title', {}, branding.moduleTitle)
            : branding.moduleTitle;
        if (moduleTitleEl) moduleTitleEl.textContent = moduleTitle;

        const holidaysTitleEl = document.getElementById('brandHolidaysTitle');
        const holidaysTitle = branding.holidaysTitle === DEFAULTS.holidaysTitle && window.InstantServiceI18n
            ? window.InstantServiceI18n.tr('holidays.title', {}, branding.holidaysTitle)
            : branding.holidaysTitle;
        if (holidaysTitleEl) holidaysTitleEl.textContent = holidaysTitle;

        const logoEl = document.getElementById('brandLogoIcon');
        if (logoEl && branding.logoIcon) logoEl.setAttribute('src', branding.logoIcon);

        if (document.title) {
            document.title = window.location.pathname.endsWith('/holidays_editor.html')
                ? holidaysTitle
                : moduleTitle;
        }

        window.InstantServiceSchedulerBranding = branding;
    }

    window.addEventListener('instantservice:languagechange', () => {
        if (currentBranding) applyBranding(currentBranding);
    });

    fetch('branding.json', { cache: 'no-store' })
        .then(res => (res.ok ? res.json() : {}))
        .catch(() => ({}))
        .then(async data => {
            if (window.InstantServiceI18n) await window.InstantServiceI18n.ready;
            currentBranding = Object.assign({}, DEFAULTS, data);
            applyBranding(currentBranding);
        });
})();
