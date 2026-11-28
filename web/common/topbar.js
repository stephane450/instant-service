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
 * Script de barre de navigation unifiée InstantService
 * Crée une topbar avec navigation globale + menus contextuels
 */

(function() {
    'use strict';

    const topbarScript = document.currentScript;
    const minimalRequested = !!(topbarScript && topbarScript.dataset.minimal === 'true');

    // Même règle pour la navigation et les raccourcis de l'accueil.
    function canAccessModule(id, user) {
        if (id === 'home') return true;
        if (!user || user.must_change_password) return false;
        const rights = user.builtin_rights || [];
        if (id === 'debug') {
            return ['debug.view_context', 'context.read_variables'].every(right => rights.includes(right));
        }
        const required = {
            designer: ['designer.view'], editor: ['editor.view'],
            schedulers: ['schedulers.view'], acquisition: ['acquisition.view'],
            energy: ['energy.view', 'energy.view_public'], runtime: ['runtime.view'],
            assistant: ['assistant.view'],
            admin: ['admin.view', 'admin.manage_profiles', 'admin.manage_configuration', 'admin.manage_websocket']
        };
        return (required[id] || []).some(right => rights.includes(right));
    }

    function modulePath(id, user, defaultPath) {
        if (id === 'admin') {
            const rights = user.builtin_rights || [];
            if (rights.includes('admin.view') || rights.includes('admin.manage_profiles')) return '/admin/rights.html';
            if (rights.includes('admin.manage_configuration')) return '/admin/configuration.html';
            return '/admin/websocket-monitor.html';
        }
        return id === 'energy' && !(user.builtin_rights || []).includes('energy.view')
            ? '/energy/public.html' : defaultPath;
    }

    // Configuration des modules
    // backendKey correspond au champ de ModulesConfig (voir src/rest/config.rs) exposé par /api/config/modules
    const modules = [
        { id: 'home', name: 'Accueil', icon: 'H', path: '/', backendKey: null },
        { id: 'designer', name: 'Designer', icon: 'D', path: '/designer/', backendKey: 'designer' },
        { id: 'editor', name: 'Éditeur', icon: 'E', path: '/editor/', backendKey: 'editor' },
        { id: 'schedulers', name: 'Planning', icon: 'S', path: '/schedulers/', backendKey: 'schedulers' },
        { id: 'acquisition', name: 'Acquisition', icon: 'A', path: '/acquisition/', backendKey: 'acquisition' },
        { id: 'debug', name: 'Debug · Contexte', icon: '⌘', path: '/debug/', backendKey: 'debug' },
        { id: 'energy', name: 'Energy', path: '/energy/', backendKey: 'energy_manager' }
    ];
    
    // Détecter le module actif
    function getActiveModule() {
        const path = window.location.pathname;
        if (path === '/' || path === '/index.html') return 'home';
        if (path.startsWith('/designer')) return 'designer';
        if (path.startsWith('/editor')) return 'editor';
        if (path.startsWith('/schedulers')) return 'schedulers';
        if (path.startsWith('/acquisition')) return 'acquisition';
        if (path.startsWith('/debug')) return 'debug';
        if (path.startsWith('/energy')) return 'energy';
        return null;
    }
    
    // Créer la barre de navigation
    function createTopbar(contextMenus = [], branding = {}, modulesConfig = {}, minimalMode = false, user = null) {
        const activeModule = getActiveModule();
        
        const topbar = document.createElement('nav');
        topbar.className = 'instant-topbar';
        topbar.setAttribute('role', 'navigation');
        topbar.setAttribute('aria-label', 'Navigation principale');
        topbar.setAttribute('data-i18n-aria-label', 'navigation.main');
        
        // Brand/Logo : en mode minimal, un simple <span> (pas de lien vers l'accueil, la vue
        // publique ne doit donner accès à aucune autre page que elle-même).
        const brand = document.createElement(minimalMode ? 'span' : 'a');
        if (!minimalMode) brand.href = '/';
        brand.className = 'instant-topbar-brand';
        const brandIconHtml = branding.logoImageUrl
            ? `<img class="instant-topbar-brand-logo" src="${branding.logoImageUrl}" alt="">`
            : `<span class="instant-topbar-brand-icon">${branding.brandIcon || 'IS'}</span>`;
        brand.innerHTML = `
            ${brandIconHtml}
            <span>${branding.appName || 'InstantService'}</span>
        `;
        
        // Navigation globale
        const nav = document.createElement('div');
        nav.className = 'instant-topbar-nav';

        const enabledModules = minimalMode ? [] : modules.filter(module =>
            (!module.backendKey || modulesConfig[module.backendKey] !== false) && canAccessModule(module.id, user));
        // Un seul module accessible : inutile de proposer un lien "Accueil" en plus
        const onlyModuleCount = enabledModules.filter(module => module.id !== 'home').length;
        const visibleModules = onlyModuleCount === 1
            ? enabledModules.filter(module => module.id !== 'home')
            : enabledModules;

        visibleModules.forEach(module => {
            const link = document.createElement('a');
            link.href = modulePath(module.id, user, module.path);
            link.className = 'instant-nav-link';
            if (!module.icon) link.classList.add('instant-nav-link-text');
            link.setAttribute('aria-label', module.name);
            link.setAttribute('data-i18n-aria-label', `navigation.${module.id}`);
            link.setAttribute('title', module.name);
            link.setAttribute('data-i18n-title', `navigation.${module.id}`);
            if (module.id === activeModule) {
                link.classList.add('active');
                link.setAttribute('aria-current', 'page');
            }
            
            link.innerHTML = `
                ${module.icon ? `<span class="instant-nav-icon">${module.icon}</span>` : ''}
                <span data-i18n="navigation.${module.id}">${module.name}</span>
            `;
            
            nav.appendChild(link);
        });
        
        topbar.appendChild(brand);
        topbar.appendChild(nav);
        
        // Séparateur si des menus contextuels existent
        if (contextMenus.length > 0) {
            const separator = document.createElement('div');
            separator.className = 'instant-topbar-separator';
            topbar.appendChild(separator);
            
            // Menus contextuels
            const menusContainer = document.createElement('div');
            menusContainer.className = 'instant-topbar-menus';
            
            contextMenus.forEach(menuConfig => {
                const menuDiv = document.createElement('div');
                menuDiv.className = 'instant-menu';
                
                const menuBtn = document.createElement('button');
                menuBtn.className = 'instant-menu-btn';
                menuBtn.innerHTML = `
                    ${menuConfig.label}
                    <span class="instant-menu-arrow" aria-hidden="true">▼</span>
                `;
                menuBtn.addEventListener('click', (e) => {
                    e.stopPropagation();
                    const isOpen = menuDiv.classList.contains('is-open');
                    // Fermer tous les menus ouverts
                    document.querySelectorAll('.instant-menu.is-open').forEach(m => m.classList.remove('is-open'));
                    if (!isOpen) menuDiv.classList.add('is-open');
                });
                
                const dropdown = document.createElement('div');
                dropdown.className = 'instant-menu-dropdown';
                
                menuConfig.items.forEach(item => {
                    if (item.separator) {
                        const sep = document.createElement('div');
                        sep.className = 'instant-menu-separator';
                        dropdown.appendChild(sep);
                    } else if (item.checkbox) {
                        // Créer un item avec checkbox
                        const label = document.createElement('label');
                        label.className = 'instant-menu-item instant-menu-checkbox';
                        label.style.cursor = 'pointer';
                        
                        const checkbox = document.createElement('input');
                        checkbox.type = 'checkbox';
                        // Conserver le suffixe -menu pour les IDs du menu
                        checkbox.id = item.id.endsWith('-menu') ? item.id : item.id.replace('-item', '');
                        checkbox.style.marginRight = '8px';
                        
                        const span = document.createElement('span');
                        span.textContent = item.label;
                        
                        label.appendChild(checkbox);
                        label.appendChild(span);
                        dropdown.appendChild(label);
                    } else {
                        // Item normal
                        const itemBtn = document.createElement('button');
                        itemBtn.className = 'instant-menu-item';
                        itemBtn.id = item.id;
                        itemBtn.innerHTML = `
                            ${item.icon ? `<span class="instant-menu-icon">${item.icon}</span>` : ''}
                            ${item.label}
                        `;
                        // Fermer le menu après le clic
                        itemBtn.addEventListener('click', () => {
                            menuDiv.classList.remove('is-open');
                        });
                        dropdown.appendChild(itemBtn);
                    }
                });
                
                menuDiv.appendChild(menuBtn);
                menuDiv.appendChild(dropdown);
                menusContainer.appendChild(menuDiv);
            });
            
            // Fermer les menus sur clic en dehors
            document.addEventListener('click', () => {
                document.querySelectorAll('.instant-menu.is-open').forEach(m => m.classList.remove('is-open'));
            });

            topbar.appendChild(menusContainer);
        }
        
        if (window.InstantServiceI18n) {
            const selector = window.InstantServiceI18n.createLanguageSelector();
            selector.className = 'instant-language-selector';
            topbar.appendChild(selector);
            window.InstantServiceI18n.translate(topbar);
        }

        // Statut d'authentification (utilisateur connecté / lien de connexion), toujours à droite
        if (window.InstantServiceAuthWidget) {
            topbar.appendChild(window.InstantServiceAuthWidget.createElement());
        }
        
        return topbar;
    }
    
    // API pour ajouter des menus contextuels
    window.InstantServiceTopbar = {
        canAccessModule,
        modulePath,
        init: function(contextMenus = []) {
            const brandingPromise = window.InstantServiceBrandingPromise instanceof Promise
                ? window.InstantServiceBrandingPromise
                : Promise.resolve({});
            const modulesConfigPromise = fetch('/api/config/modules')
                .then(res => (res.ok ? res.json() : {}))
                .catch(() => ({}));
            const userPromise = fetch('/api/auth/me').then(res => (res.ok ? res.json() : null)).catch(() => null);
            const languagePromise = window.InstantServiceI18n ? window.InstantServiceI18n.ready : Promise.resolve();
            Promise.all([brandingPromise, modulesConfigPromise, languagePromise, userPromise]).then(([branding, modulesConfig, , user]) => {
                // Permet de masquer entièrement la topbar via branding.json ("hideTopbar": true)
                if (branding && branding.hideTopbar) {
                    return;
                }
                const minimalMode = minimalRequested && !(user && (user.builtin_rights || []).includes('energy.view'));
                const topbar = createTopbar(contextMenus, branding || {}, modulesConfig || {}, minimalMode, user);
                document.body.insertBefore(topbar, document.body.firstChild);
                if (!minimalMode && (modulesConfig || {}).acquisition !== false && canAccessModule('acquisition', user)) {
                    const indicator = document.createElement('a');
                    indicator.href = '/acquisition/#mappings';
                    indicator.className = 'instant-acquisition-health';
                    indicator.hidden = true;
                    indicator.setAttribute('aria-live', 'polite');
                    topbar.appendChild(indicator);
                    const text = (key, fallback, params = {}) => window.InstantServiceI18n
                        ? window.InstantServiceI18n.tr(key, params, fallback)
                        : fallback.replace('{count}', params.count);
                    let stopped = false;
                    let timer;
                    window.addEventListener('pagehide', () => { stopped = true; clearTimeout(timer); });
                    async function updateHealth() {
                        try {
                            const response = await fetch('/api/acquisition/status', { credentials: 'include' });
                            if (!response.ok) throw new Error('unavailable');
                            const statuses = await response.json();
                            const errors = statuses.filter(status => status.state === 'error');
                            indicator.hidden = errors.length === 0;
                            indicator.textContent = text('navigation.acquisitionErrors', 'Acquisition : {count} erreur(s)', { count: errors.length });
                            indicator.title = errors.map(status => `${status.id}: ${Object.values(status.errors || {}).join(' · ')}`).join('\n');
                        } catch (_) {
                            indicator.hidden = false;
                            indicator.textContent = text('navigation.acquisitionUnavailable', 'Acquisition : état indisponible');
                            indicator.title = '';
                        } finally {
                            if (!stopped) timer = setTimeout(updateHealth, 5000);
                        }
                    }
                    updateHealth();
                }
            });
        }
    };
    
    // Initialiser automatiquement sans menus si pas déjà initialisé
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', function() {
            if (!window.InstantServiceTopbarInitialized) {
                window.InstantServiceTopbar.init();
            }
        });
    } else {
        if (!window.InstantServiceTopbarInitialized) {
            window.InstantServiceTopbar.init();
        }
    }
})();
