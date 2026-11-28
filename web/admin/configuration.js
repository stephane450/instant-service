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
'use strict';
(() => {
    const schemas = window.InstantServiceConfigurationSchemas;
    const text = window.InstantServiceConfigurationText;
    const tr = source => text?.tr(source) ?? source;

    /** Met à jour un texte existant, sans toucher aux champs de saisie voisins. */
    function localize(node, source) {
        const key = text?.key(source);
        if (key) node.setAttribute('data-i18n', key);
        else node.removeAttribute?.('data-i18n');
        node.textContent = tr(source);
    }

    // Chaque formulaire conserve sa propre révision, ses entrées et son état occupé.
    const states = {};
    const get = (object, path) => path.split('.').reduce((value, key) => value?.[key], object);
    function set(object, path, value) {
        const keys = path.split('.');
        const last = keys.pop();
        let current = object;
        for (const key of keys) current = current[key] ??= {};
        current[last] = value;
    }
    function element(tag, textContent, className) {
        const el = document.createElement(tag);
        if (textContent !== undefined) localize(el, textContent);
        if (className) el.className = className;
        return el;
    }
    // Le contrôle de session et la redirection sont assurés par error-banner.js,
    // comme dans les autres modules. Ce marqueur interrompt seulement l’opération.
    class AccessHandled extends Error {}

    /** Traduit uniquement les erreurs réseau ; la garde commune traite les accès. */
    async function request(url, options = {}) {
        try {
            return await fetch(url, { cache: 'no-store', ...options });
        } catch {
            throw new Error('Impossible de joindre le serveur. Vérifiez votre connexion puis réessayez.');
        }
    }

    /** Les erreurs partagent le bandeau fixe commun ; les statuts locaux restent informatifs. */
    let lastErrorSource;
    function showError(error) {
        if (error instanceof AccessHandled) return;
        lastErrorSource = error.message;
        window.InstantServiceErrorBanner.show(tr(error.message));
    }

    async function api(name, options) {
        const response = await request(`/api/admin/configuration/${name}`, options);
        if (!response.ok) {
            if (response.status === 401 || response.status === 403) {
                await window.InstantServiceErrorBanner.handleApiError(response);
                throw new AccessHandled();
            }
            if (response.status === 409) throw new Error('La configuration a changé. Rechargez-la avant d’enregistrer.');
            throw new Error(await response.text());
        }
        return response.json();
    }
    /** Fonction fallback pour les navigateurs n'implémentant pas encore structuredClone */
    function deepClone(obj) {
        if (typeof structuredClone === "function") {
            return structuredClone(obj);
        }
        return JSON.parse(JSON.stringify(obj));
    }
    /** Part d’une copie complète pour préserver les champs non affichés et les extensions. */
    function collect(name) {
        const state = states[name];
        const config = deepClone(state.loaded.config);
        for (const group of schemas[name]) for (const field of group[1]) {
            if (field.disabled) continue;
            const input = state.inputs[field.path];
            let value;
            if (field.type === 'checkbox') value = input.checked;
            else if (field.type === 'number') value = Number(input.value);
            else if (field.type === 'list') value = input.value.split(',').map(item => item.trim()).filter(Boolean);
            else value = input.value.trim();
            set(config, field.path, field.nullable && value === '' ? null : value);
        }
        return config;
    }
    function dirty(name) {
        return JSON.stringify(collect(name)) !== JSON.stringify(states[name].loaded.config);
    }

    function update(name) {
        const state = states[name];
        const hasChanges = dirty(name);
        state.save.disabled = state.busy || !hasChanges;
        state.reload.disabled = state.busy;
        localize(state.marker, hasChanges ? 'Modifications non enregistrées' : 'Aucune modification en attente');
    }
    function message(state, value, kind = '') {
        state.statusSources = Array.isArray(value) ? value : [value];
        state.status.textContent = state.statusSources.map(tr).join('');
        state.status.className = `configuration-status ${kind}`;
    }

    /** Réinjecte uniquement une réponse serveur réussie dans les champs du formulaire. */
    function populate(name) {
        const state = states[name];
        for (const group of schemas[name]) for (const field of group[1]) {
            const input = state.inputs[field.path];
            const value = get(state.loaded.config, field.path);
            if (field.type === 'checkbox') input.checked = Boolean(value);
            else if (field.type === 'list') input.value = (value || []).join(', ');
            else input.value = value ?? '';
        }
        update(name);
    }
    /** Construit un champ accessible, sans injecter ses libellés ou valeurs en HTML. */
    function buildField(name, field) {
        const wrapper = element('div', undefined, 'configuration-field');
        const label = element('label');
        label.append(element('span', field.label));
        const input = element(field.type === 'select' ? 'select' : 'input');
        input.id = `${name}-${field.path.replaceAll('.', '-')}`;
        label.htmlFor = input.id;
        if (field.type === 'select') {
            for (const option of field.options) {
                const opt = element('option', option);
                opt.value = option;
                input.append(opt);
            }
        } else {
            input.type = field.type === 'list' ? 'text' : field.type;
        }
        if (field.type === 'number') {
            input.min = String(field.min);
            input.max = String(field.max);
            input.step = field.step;
        }
        input.required = !field.nullable && field.type !== 'checkbox';
        input.disabled = Boolean(field.disabled);
        if (field.type === 'checkbox') {
            label.prepend(input);
            wrapper.append(label);
        } else {
            wrapper.append(label, input);
        }
        if (field.help) {
            const help = element('small', field.help);
            help.id = `${input.id}-help`;
            input.setAttribute('aria-describedby', help.id);
            wrapper.append(help);
        }
        return { wrapper, input };
    }

    function build(name, loaded) {
        const form = element('form', undefined, 'configuration-form');
        const state = states[name] = { loaded, form, inputs: {}, busy: false };
        for (const [title, fields] of schemas[name]) {
            const group = element('fieldset');
            group.append(element('legend', title));
            const grid = element('div', undefined, 'configuration-fields');
            for (const field of fields) {
                const { wrapper, input } = buildField(name, field);
                state.inputs[field.path] = input;
                grid.append(wrapper);
            }
            group.append(grid);
            form.append(group);
        }
        const actions = element('div', undefined, 'configuration-actions');
        state.save = element('button', 'Enregistrer pour le prochain démarrage', 'btn btn-primary');
        state.save.type = 'submit';
        state.reload = element('button', 'Recharger depuis le fichier', 'btn btn-cancel');
        state.reload.type = 'button';
        state.marker = element('span', undefined, 'configuration-state');
        state.status = element('div', undefined, 'configuration-status');
        state.status.setAttribute('role', 'status');
        state.status.setAttribute('aria-live', 'polite');
        actions.append(state.save, state.reload, state.marker, state.status);
        form.append(actions);
        form.addEventListener('input', () => update(name));
        form.addEventListener('change', () => update(name));
        state.reload.addEventListener('click', () => reload(name));
        form.addEventListener('submit', event => save(name, event));
        document.getElementById(`panel-${name}`).replaceChildren(form);
        populate(name);
    }
    /** Un rechargement réussi remplace les saisies ; un échec les laisse intactes. */
    async function reload(name) {
        const state = states[name];
        if (dirty(name) && !window.confirm(tr('Abandonner les modifications non enregistrées et recharger le fichier ?'))) return;
        await operate(name, async () => {
            state.loaded = await api(name);
            populate(name);
            message(state, 'Configuration rechargée depuis le fichier.');
        });
    }

    /** La révision chargée est renvoyée telle quelle ; un 409 conserve les saisies. */
    async function save(name, event) {
        const state = states[name];
        const form = state.form;
        event.preventDefault();
        if (state.busy || !dirty(name) || !form.reportValidity()) return;
        const config = collect(name);
        if (name === 'server' && state.loaded.config.modules.admin && !config.modules.admin && !window.confirm(tr('Après redémarrage, le module Administration et ses API seront désactivés. Il faudra modifier le fichier manuellement pour le réactiver. Enregistrer ?'))) return;
        await operate(name, async () => {
            const response = await api(name, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ config, revision: state.loaded.revision }),
            });
            state.loaded = response;
            populate(name);
            message(state, ['Configuration enregistrée. ', ...(response.backup_created ? ['Version précédente sauvegardée dans le fichier .json.bak. '] : []), 'Redémarrez le service pour appliquer ces réglages.'], 'success');
        });
    }

    /** Sérialise les actions d’un formulaire et restaure son état même après erreur. */
    async function operate(name, action) {
        const state = states[name];
        if (state.busy) return;
        state.busy = true;
        update(name);
        // Empêche une saisie concurrente pendant l'enregistrement/rechargement.
        for (const group of state.form.querySelectorAll('fieldset')) group.disabled = true;
        message(state, 'Opération en cours…');
        try {
            await action();
        } catch (error) {
            message(state, '');
            showError(error);
        } finally {
            state.busy = false;
            for (const group of state.form.querySelectorAll('fieldset')) group.disabled = false;
            update(name);
        }
    }
    function activate(tab) {
        for (const button of document.querySelectorAll('[data-config]')) {
            const active = button === tab;
            button.classList.toggle('active', active);
            button.setAttribute('aria-selected', String(active));
            button.tabIndex = active ? 0 : -1;
            document.getElementById(`panel-${button.dataset.config}`).hidden = !active;
        }
    }
    document.addEventListener('DOMContentLoaded', async () => {
        // Le composant commun suit la configuration active de /api/config/ui :
        // un changement préparé dans le formulaire ne prend effet qu’au redémarrage.
        if (window.InstantServiceI18n) {
            const selector = window.InstantServiceI18n.createLanguageSelector();
            selector.className = 'configuration-language-selector';
            document.getElementById('navbar-actions').append(selector);
        }
        // La traduction du DOM ne reconstruit pas les formulaires : les valeurs,
        // révisions et états occupés restent identiques lors du changement de langue.
        window.addEventListener('instantservice:languagechange', () => {
            for (const state of Object.values(states)) {
                state.status.textContent = (state.statusSources || []).map(tr).join('');
            }
            const banner = document.getElementById('instant-error-banner');
            if (lastErrorSource && banner && banner.style.display !== 'none') {
                window.InstantServiceErrorBanner.show(tr(lastErrorSource));
            }
        });
        window.InstantServiceAuthWidget?.mount('#navbar-actions');
        const access = document.getElementById('access-status');
        try {
            if (!await window.InstantServiceErrorBanner.ready) {
                access.hidden = true;
                return;
            }
            const names = Object.keys(schemas);
            const loaded = await Promise.all(names.map(name => api(name)));
            names.forEach((name, index) => build(name, loaded[index]));
            access.hidden = true;
            document.getElementById('configuration-workspace').hidden = false;
        } catch (error) {
            access.hidden = true;
            showError(error);
        }
        const tabs = [...document.querySelectorAll('[data-config]')];
        for (const tab of tabs) {
            tab.addEventListener('click', () => activate(tab));
            tab.addEventListener('keydown', event => {
                if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
                event.preventDefault();
                const index = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (tabs.indexOf(tab) + (event.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length;
                activate(tabs[index]);
                tabs[index].focus();
            });
        }
        window.addEventListener('beforeunload', event => {
            if (!window.InstantServiceErrorBanner.isRedirecting && Object.keys(states).some(name => dirty(name))) {
                event.preventDefault();
                event.returnValue = '';
            }
        });
    });
})();
