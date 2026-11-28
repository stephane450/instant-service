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
(function () {
    'use strict';

    const catalogs = window.InstantServiceI18nCatalogs || (window.InstantServiceI18nCatalogs = { fr: {}, en: {} });
    const storageKey = 'instantservice.ui.language';
    let language = 'fr';
    let allowLanguageSelection = false;
    const originalText = new WeakMap();
    const isSupported = value => value === 'fr' || value === 'en';

    function tr(key, params = {}, fallback = key) {
        const translated = Object.prototype.hasOwnProperty.call(catalogs[language], key) ? catalogs[language][key] : '';
        const french = Object.prototype.hasOwnProperty.call(catalogs.fr, key) ? catalogs.fr[key] : '';
        const fallbackText = typeof fallback === 'string' ? fallback : '';
        const keyText = typeof key === 'string' ? key : '';
        const text = translated || french || fallbackText || keyText;
        return String(text).replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
    }

    function translate(root = document) {
        const attributes = {
            'data-i18n': null,
            'data-i18n-title': 'title',
            'data-i18n-placeholder': 'placeholder',
            'data-i18n-aria-label': 'aria-label',
            'data-i18n-alt': 'alt',
            'data-i18n-empty-text': 'data-empty-text'
        };
        Object.entries(attributes).forEach(([marker, attribute]) => {
            const elements = Array.from(root.querySelectorAll(`[${marker}]`));
            if (root.matches && root.matches(`[${marker}]`)) elements.unshift(root);
            elements.forEach(element => {
                let sourceText = originalText.get(element);
                if (!sourceText) {
                    sourceText = {};
                    originalText.set(element, sourceText);
                }
                if (!Object.prototype.hasOwnProperty.call(sourceText, marker)) {
                    const explicitFallback = element.getAttribute('data-i18n-fallback');
                    sourceText[marker] = explicitFallback !== null && explicitFallback !== undefined
                        ? explicitFallback
                        : (attribute ? element.getAttribute(attribute) : element.textContent);
                }
                const text = tr(element.getAttribute(marker), {}, sourceText[marker]);
                if (attribute) element.setAttribute(attribute, text);
                else element.textContent = text;
            });
        });
    }

    function applyLanguage() {
        document.documentElement.lang = language;
        translate();
        document.querySelectorAll('[data-language-selector]').forEach(select => {
            select.hidden = !allowLanguageSelection;
            select.value = language;
        });
        window.dispatchEvent(new CustomEvent('instantservice:languagechange', { detail: { language } }));
    }

    function setLanguage(value) {
        if (!allowLanguageSelection || !isSupported(value)) return false;
        language = value;
        try { window.localStorage.setItem(storageKey, value); } catch {}
        applyLanguage();
        return true;
    }

    function createLanguageSelector() {
        const select = document.createElement('select');
        select.setAttribute('data-language-selector', '');
        select.setAttribute('data-i18n-aria-label', 'ui.language');
        select.setAttribute('aria-label', tr('ui.language'));
        select.hidden = !allowLanguageSelection;
        [['fr', 'Français'], ['en', 'English']].forEach(([value, label]) => {
            const option = document.createElement('option');
            option.value = value;
            option.textContent = label;
            option.lang = value;
            select.appendChild(option);
        });
        select.value = language;
        select.addEventListener('change', () => setLanguage(select.value));
        return select;
    }

    const ready = Promise.all([
        fetch('/api/config/ui', { cache: 'no-store' })
            .then(response => response.ok ? response.json() : {})
            .catch(() => ({})),
        document.readyState === 'loading'
            ? new Promise(resolve => document.addEventListener('DOMContentLoaded', resolve, { once: true }))
            : Promise.resolve()
    ]).then(([responseConfig]) => {
        const config = responseConfig || {};
        language = isSupported(config.default_language) ? config.default_language : 'fr';
        allowLanguageSelection = config.allow_language_selection === true;
        if (allowLanguageSelection) {
            try {
                const stored = window.localStorage.getItem(storageKey);
                if (isSupported(stored)) language = stored;
            } catch {}
        }
        applyLanguage();
    });

    window.InstantServiceI18n = {
        tr, translate, setLanguage, createLanguageSelector, ready,
        get language() { return language; }
    };
})();