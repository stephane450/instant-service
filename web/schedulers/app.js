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
// Configuration chargée depuis config.json
// baseUrl par défaut = origine de la page servie (suit dynamiquement config/server_config.json)
function schedulerText(key, fallback, params = {}) {
    return window.InstantServiceI18n
        ? window.InstantServiceI18n.tr(key, params, fallback)
        : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function schedulerDays() {
    return [
        ['scheduler.day.monday', 'Lundi'], ['scheduler.day.tuesday', 'Mardi'],
        ['scheduler.day.wednesday', 'Mercredi'], ['scheduler.day.thursday', 'Jeudi'],
        ['scheduler.day.friday', 'Vendredi'], ['scheduler.day.saturday', 'Samedi'],
        ['scheduler.day.sunday', 'Dimanche']
    ].map(([key, fallback]) => schedulerText(key, fallback));
}

function schedulerLocale() {
    return window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
}

function localDateFromIso(dateValue) {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(dateValue));
    return match
        ? new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]))
        : new Date(dateValue);
}

function formatSchedulerDate(dateValue) {
    if (!dateValue || dateValue === '...') return dateValue || '...';
    return new Intl.DateTimeFormat(schedulerLocale(), {
        day: '2-digit', month: '2-digit', year: 'numeric'
    }).format(localDateFromIso(dateValue));
}

function formatSchedulerDateTime(date) {
    return new Intl.DateTimeFormat(schedulerLocale(), {
        weekday: 'long', day: 'numeric', month: 'long', year: 'numeric',
        hour: '2-digit', minute: '2-digit'
    }).format(date);
}

window.addEventListener('instantservice:languagechange', () => {
    if (typeof renderStatesList === 'function') renderStatesList();
    if (typeof updateStateSelect === 'function') updateStateSelect();
    if (typeof renderSchedule === 'function') renderSchedule();
    if (typeof renderIntervalsList === 'function') renderIntervalsList();
    if (typeof refreshCurrentState === 'function') refreshCurrentState();
    if (typeof updateScheduleTitles === 'function') updateScheduleTitles();
});

let CONFIG = {
    api: {
        baseUrl: window.location.origin,
        endpoints: {
            call_function: '/api/call',
            list_schedulers: '/api/schedulers',
            scheduler_method: '/api/schedulers'
        }
    },
    ui: {
        title: 'InstantService Web Interface',
        theme: 'light',
        refreshInterval: 5000
    }
};

// Charger la configuration au démarrage
async function loadConfig() {
    try {
        const response = await fetch('config.json');
        const loadedConfig = await response.json();
        // Fusionner avec la config par défaut
        CONFIG = {
            ...CONFIG,
            api: { ...CONFIG.api, ...(loadedConfig.api || {}) },
            ui: { ...CONFIG.ui, ...(loadedConfig.ui || {}) }
        };
        console.log('Configuration chargée depuis config.json:', CONFIG);
        
        // Mettre à jour le titre si configuré
        if (CONFIG.ui && CONFIG.ui.title && CONFIG.ui.title !== 'InstantService Web Interface') {
            document.title = CONFIG.ui.title;
        }
        
        return CONFIG;
    } catch (error) {
        console.warn('Impossible de charger config.json, utilisation de la configuration par défaut:', error);
        console.log('Configuration par défaut:', CONFIG);
        return CONFIG;
    }
}

// Helper pour construire les URLs
function getApiUrl(endpoint) {
    console.log('getApiUrl called with endpoint:', endpoint);
    console.log('CONFIG:', CONFIG);
    
    if (!CONFIG) {
        console.error('CONFIG est null');
        return null;
    }
    
    if (!CONFIG.api) {
        console.error('CONFIG.api est null');
        return null;
    }
    
    if (!CONFIG.api.baseUrl) {
        console.error('CONFIG.api.baseUrl est null');
        return null;
    }
    
    // Les endpoints sont fixés côté serveur; mapper les noms logiques aux chemins codés en dur ici.
    const ENDPOINTS = {
        call_function: '/api/call',
        list_schedulers: '/api/schedulers',
        scheduler_method: '/api/schedulers',
    };

    const path = ENDPOINTS[endpoint];
    if (!path) {
        console.error('Endpoint inconnu:', endpoint);
        return null;
    }

    const url = CONFIG.api.baseUrl + path;
    console.log('URL construite:', url);
    return url;
}

const HOURS = Array.from({length: 24}, (_, i) => i);

// Vérifie une réponse fetch : si échec (401/403/autre), affiche la bannière d'erreur fixe
// (cf. /common/error-banner.js, même mécanisme que web/admin/rights.js) puis stoppe l'appelant.
async function checkResponse(response) {
    if (!response.ok) {
        if (window.InstantServiceErrorBanner) {
            await window.InstantServiceErrorBanner.handleApiError(response);
        }
        throw new Error(`HTTP ${response.status}`);
    }
    return response;
}

let currentSchedule = { intervals: [] };
let currentSchedulerName = null;
let availableSchedulers = [];
let currentScheduleTab = 'weekly'; // 'weekly' ou 'special'

// Module admin (config/server_config.json: modules.admin) : contrôle l'affichage des
// actions de création/modification des états (ajout, renommage, couleur, défaut, suppression)
let isAdminEnabled = false;

let canEditScheduleExceptions = false;

async function loadModulesConfig() {
    try {
        const response = await fetch('/api/config/modules');
        const modules = await response.json();
        isAdminEnabled = !!modules.admin;
    } catch (error) {
        console.warn('Impossible de charger la configuration des modules:', error);
        isAdminEnabled = false;
    }

    // En plus du module, il faut le droit "schedulers.edit_states" (voir /api/auth/me) pour
    // pouvoir créer/modifier/supprimer des états : un utilisateur connecté sans ce droit reste
    // en lecture seule même si le module admin est actif globalement.
    let canEditStates;
    try {
        const meResponse = await fetch('/api/auth/me');
        if (meResponse.ok) {
            const me = await meResponse.json();
            canEditStates = (me.builtin_rights || []).includes('schedulers.edit_states');
            canEditScheduleExceptions = (me.builtin_rights || []).includes('schedulers.edit_intervals');
        } else {
            canEditStates = false;
        }
    } catch (error) {
        console.warn('Impossible de charger les droits utilisateur:', error);
        canEditStates = false;
    }
    isAdminEnabled = isAdminEnabled && canEditStates;

    const addStateForm = document.getElementById('addStateForm');
    if (addStateForm) addStateForm.style.display = isAdminEnabled ? '' : 'none';

    const clearBtn = document.getElementById('clearBtn');
    if (clearBtn) clearBtn.style.display = isAdminEnabled ? '' : 'none';
}

// État actuellement sélectionné pour dessiner des intervalles directement sur la grille
let paintSelectedStateValue = null;
// État du glisser-déposer en cours sur la grille (création graphique d'intervalles)
let isDraggingGrid = false;
let dragDayIndex = null;
let dragStartHour = null;
let dragCurrentHour = null;

// Seuls les états du scheduler sélectionné doivent être affichés.
let availableStates = [];

// Charger les états depuis le serveur
async function loadStates() {
    availableStates = [];
    renderStatesList();
    updateStateSelect();
    if (!currentSchedulerName) return;
    
    try {
        const jsonStr = await callSchedulerMethod(currentSchedulerName, 'get_states_json');
        // Parser le format "String(\"[...]\")"
        const match = jsonStr.match(/String\("(.+)"\)/);
        if (match) {
            const json = match[1].replace(/\\"/g, '"');
            availableStates = JSON.parse(json);
        }
    } catch (error) {
        console.error('Erreur chargement états:', error);
        // Ne pas présenter des états fictifs en cas d'échec de lecture.
        availableStates = [];
    }
    renderStatesList();
    updateStateSelect();
}

// Sauvegarder les états sur le serveur (rechargement complet depuis le serveur)
async function saveStates() {
    await loadStates();
    showNotification(schedulerText('scheduler.state.sync', 'États synchronisés'));
}

// Obtenir les infos d'un état
function getStateInfo(value) {
    return availableStates.find(s => s.value === value) || { name: String(value), color: '#667eea' };
}

// Afficher la liste des états
function compareStatesByName(a, b) {
    return String(a.name ?? '').localeCompare(String(b.name ?? ''), undefined, { sensitivity: 'base', numeric: true })
        || a.value - b.value;
}

function renderStatesList() {
    const list = document.getElementById('statesList');
    list.innerHTML = '';
    
    // Conserver une sélection valide pour le dessin sur la grille
    if (!availableStates.some(s => s.value === paintSelectedStateValue)) {
        const defaultState = availableStates.find(s => s.is_default) || availableStates[0];
        paintSelectedStateValue = defaultState ? defaultState.value : null;
    }

    availableStates.sort(compareStatesByName).forEach((state, index) => {
        const item = document.createElement('div');
        item.className = 'state-item';
        if (state.value === paintSelectedStateValue) item.classList.add('selected');
        item.title = schedulerText('scheduler.state.clickToPaint', 'Cliquer pour utiliser cet état sur la grille');
        
        let color;
        if (isAdminEnabled) {
            color = document.createElement('input');
            color.type = 'color';
            color.className = 'state-color';
            color.value = state.color;
            color.title = schedulerText('scheduler.state.editColor', 'Modifier la couleur de cet état');
            color.addEventListener('input', (e) => {
                e.stopPropagation();
            });
            color.addEventListener('change', async (e) => {
                if (!currentSchedulerName) return;
                const newColor = e.target.value;
                try {
                    await callSchedulerMethod(currentSchedulerName, 'update_state', [state.value, state.name, newColor, !!state.is_default], true);
                    await loadStates();
                    showNotification(schedulerText('scheduler.state.colorUpdated', 'Couleur mise à jour'));
                } catch (error) {
                    console.error('Erreur mise à jour couleur:', error);
                }
            });
        } else {
            // Sans le module admin : simple pastille de couleur non interactive
            color = document.createElement('span');
            color.className = 'state-color state-color-swatch';
            color.style.backgroundColor = state.color;
            color.title = state.color;
        }
        
        const value = document.createElement('span');
        value.className = 'state-value';
        value.textContent = state.value;
        
        const name = document.createElement('span');
        name.className = 'state-name';

        const nameText = document.createElement('span');
        nameText.className = 'state-name-text';
        nameText.textContent = state.name;
        if (isAdminEnabled) {
            nameText.title = schedulerText('scheduler.state.doubleClickRename', 'Double-cliquer pour renommer');
            nameText.addEventListener('dblclick', (e) => {
                e.stopPropagation();
                startRenameState(state, nameText);
            });
        }
        name.appendChild(nameText);

        // Indiquer visuellement l'état par défaut, systématiquement sous le nom
        if (state.is_default) {
            const badge = document.createElement('span');
            badge.className = 'state-default-badge';
            badge.textContent = schedulerText('scheduler.states.default', 'par défaut');
            name.appendChild(badge);
        }

        item.appendChild(color);
        item.appendChild(value);
        item.appendChild(name);

        // Actions de modification/suppression des états : réservées au module admin
        if (isAdminEnabled) {
            const setDefaultBtn = document.createElement('button');
            setDefaultBtn.className = 'state-set-default';
            setDefaultBtn.innerHTML = state.is_default ? '★' : '☆';
            setDefaultBtn.title = state.is_default
                ? schedulerText('scheduler.state.isDefault', 'État par défaut')
                : schedulerText('scheduler.state.setDefault', 'Définir comme état par défaut');
            setDefaultBtn.disabled = !!state.is_default;
            setDefaultBtn.onclick = async (e) => {
                e.stopPropagation();
                if (!currentSchedulerName || state.is_default) return;
                try {
                    await callSchedulerMethod(currentSchedulerName, 'update_state', [state.value, state.name, state.color, true], true);
                    await loadStates();
                    showNotification(schedulerText('scheduler.state.defaultUpdated', 'État par défaut mis à jour'));
                } catch (error) {
                    console.error('Erreur mise à jour état par défaut:', error);
                }
            };

            const renameBtn = document.createElement('button');
            renameBtn.className = 'state-rename';
            renameBtn.innerHTML = '✎';
            renameBtn.title = schedulerText('scheduler.state.rename', 'Renommer cet état');
            renameBtn.onclick = (e) => {
                e.stopPropagation();
                startRenameState(state, nameText);
            };

            const deleteBtn = document.createElement('button');
            deleteBtn.className = 'state-delete';
            deleteBtn.innerHTML = '×';
            deleteBtn.title = schedulerText('scheduler.state.delete', 'Supprimer l’état');
            deleteBtn.onclick = async () => {
                if (!currentSchedulerName) return;
                if (!confirm(schedulerText('scheduler.state.deleteConfirm', 'Supprimer l\'état "{name}" ?', { name: state.name }))) return;
                try {
                    await callSchedulerMethod(currentSchedulerName, 'remove_state', [state.value], true);
                    await loadStates();
                    showNotification(schedulerText('scheduler.state.deleted', 'État supprimé'));
                } catch (error) {
                    console.error('Erreur suppression état:', error);
                }
            };

            item.appendChild(setDefaultBtn);
            item.appendChild(renameBtn);
            item.appendChild(deleteBtn);
        }

        item.addEventListener('click', (e) => {
            if (e.target.closest('.state-delete') || e.target.closest('.state-color') || e.target.closest('.state-set-default') || e.target.closest('.state-rename')) return;
            paintSelectedStateValue = state.value;
            renderStatesList();
        });
        list.appendChild(item);
    });
}

// Remplace le texte du nom d'un état par un champ éditable, et envoie le renommage au
// serveur (qui vérifie l'unicité du nom, cf. StateScheduler::update_state) à la validation.
function startRenameState(state, nameTextEl) {
    if (!currentSchedulerName || nameTextEl.querySelector('input')) return;

    const originalText = state.name;
    const input = document.createElement('input');
    input.type = 'text';
    input.className = 'state-name-input';
    input.value = originalText;
    nameTextEl.textContent = '';
    nameTextEl.appendChild(input);
    input.focus();
    input.select();

    let settled = false;
    const commit = async () => {
        if (settled) return;
        settled = true;
        const newName = input.value.trim();
        if (!newName || newName === originalText) {
            renderStatesList();
            return;
        }
        try {
            await callSchedulerMethod(currentSchedulerName, 'update_state', [state.value, newName, state.color, !!state.is_default], true);
            await loadStates();
            showNotification(schedulerText('scheduler.state.renamed', 'État renommé'));
        } catch (error) {
            console.error('Erreur renommage état:', error);
            renderStatesList();
        }
    };

    input.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') { e.preventDefault(); commit(); }
        else if (e.key === 'Escape') { e.preventDefault(); settled = true; renderStatesList(); }
    });
    input.addEventListener('blur', commit);
}

// Mettre à jour le sélecteur d'états dans le formulaire
function updateStateSelect() {
    const select = document.getElementById('state');
    select.innerHTML = '';
    
    availableStates.sort(compareStatesByName).forEach(state => {
        const option = document.createElement('option');
        option.value = state.value;
        option.textContent = `${state.name} (${state.value})`;
        select.appendChild(option);
    });
}

// Appel API générique (ancienne méthode via fonctions globales)
async function callAPI(functionName, args = []) {
    try {
        const url = getApiUrl('call_function');
        if (!url) {
            throw new Error('Configuration API non disponible');
        }
        const response = await fetch(url, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify({
                function: functionName,
                args: args
            })
        });
        
        await checkResponse(response);
        const data = await response.json();
        
        if (data.success) {
            return data.result;
        } else {
            throw new Error(data.error || 'Erreur API');
        }
    } catch (error) {
        console.error('Erreur API:', error);
        showNotification(schedulerText('scheduler.error.generic', 'Erreur : {message}', { message: error.message }), true);
        throw error;
    }
}

// Appel API direct sur un scheduler
async function callSchedulerMethod(schedulerName, method, args = [], persist = false) {
    try {
        const baseUrl = getApiUrl('scheduler_method');
        if (!baseUrl) {
            throw new Error('Configuration API non disponible');
        }
        const response = await fetch(`${baseUrl}/${schedulerName}/${method}`, {
            method: 'POST',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(persist ? { args, persist } : { args })
        });
        
        await checkResponse(response);
        const data = await response.json();
        
        if (data.success) {
            return data.result;
        } else {
            throw new Error(data.error || 'Erreur API');
        }
    } catch (error) {
        console.error('Erreur API:', error);
        showNotification(schedulerText('scheduler.error.generic', 'Erreur : {message}', { message: error.message }), true);
        throw error;
    }
}

// Charger la liste des schedulers disponibles
async function loadSchedulersList() {
    try {
        const url = getApiUrl('list_schedulers');
        console.log('URL list_schedulers:', url);
        if (!url) {
            throw new Error('Configuration API non disponible');
        }
        const response = await fetch(url);
        console.log('Response status:', response.status);
        if (!response.ok) {
            await checkResponse(response);
        }
        availableSchedulers = await response.json();
        console.log('Schedulers chargés:', availableSchedulers);
        renderSchedulerSelector();
        
        // Le lien direct utilise le nom technique, jamais la description.
        if (availableSchedulers.length > 0 && !currentSchedulerName) {
            const requestedName = new URLSearchParams(window.location.search).get('scheduler');
            const requestedScheduler = availableSchedulers.find(scheduler => scheduler.name === requestedName);
            currentSchedulerName = requestedScheduler ? requestedScheduler.name : availableSchedulers[0].name;
            const select = document.getElementById('schedulerSelect');
            if (select) select.value = currentSchedulerName;
            if (window.schedulerDirectory) renderSchedulerSelector();
            await loadStates();
            await loadSchedule();
            await refreshCurrentState();
            if (requestedName && !requestedScheduler) {
                showNotification(schedulerText(
                    'scheduler.scheduler.notFound',
                    'Scheduler "{name}" introuvable. Scheduler sélectionné : {selected}.',
                    { name: requestedName, selected: currentSchedulerName }
                ), true);
            }
        } else if (availableSchedulers.length === 0) {
            currentSchedulerName = null;
            currentSchedule = { intervals: [], holidays_interval: [], states: [] };
            await loadStates();
            renderSchedule();
            renderIntervalsList();
            await refreshCurrentState();
            showNotification(schedulerText('scheduler.scheduler.noneAvailable', 'Aucun scheduler disponible'), true);
        }
    } catch (error) {
        console.error('Erreur chargement schedulers:', error);
        console.error('Stack:', error.stack);
        showNotification(schedulerText('scheduler.scheduler.serverUnavailable', 'Serveur non accessible : {message}', { message: error.message }), true);
    }
}

// Afficher le sélecteur de scheduler
let refreshingSchedulerDirectory = false;

// Les états sont relus en un seul appel pour tout le répertoire.
async function refreshSchedulerDirectory() {
    if (refreshingSchedulerDirectory) return;
    refreshingSchedulerDirectory = true;
    try {
        const url = getApiUrl('list_schedulers');
        if (!url) return;
        const response = await fetch(url);
        if (!response.ok) return;
        availableSchedulers = await response.json();
        renderSchedulerSelector();
    } catch (error) {
        console.warn("Actualisation des divergences indisponible :", error);
    } finally {
        refreshingSchedulerDirectory = false;
    }
}

function renderSchedulerSelector() {
    const labelCounts = new Map();
    availableSchedulers.forEach(scheduler => {
        const label = scheduler.description || scheduler.name;
        labelCounts.set(label, (labelCounts.get(label) || 0) + 1);
    });
    const schedulerLabel = scheduler => {
        const label = scheduler.description || scheduler.name;
        return labelCounts.get(label) > 1 ? `${label} (${scheduler.name})` : label;
    };
    const collator = new Intl.Collator(schedulerLocale(), { sensitivity: 'base', numeric: true });
    availableSchedulers.sort((a, b) =>
        collator.compare(schedulerLabel(a), schedulerLabel(b))
        || a.name.localeCompare(b.name, schedulerLocale()));
    
    if (window.schedulerDirectory) {
        window.schedulerDirectory.render(
            availableSchedulers.map(scheduler => ({ ...scheduler, label: schedulerLabel(scheduler) })),
            currentSchedulerName,
            selectScheduler
        );
        return;
    }

    const header = document.querySelector('header');
    let selector = document.getElementById('schedulerSelector');
    if (!selector) {
        selector = document.createElement('div');
        selector.id = 'schedulerSelector';
        selector.className = 'scheduler-selector';
        header.appendChild(selector);
    }
    selector.innerHTML = `<label>${schedulerText('scheduler.scheduler.label', 'Scheduler:')}</label>`;
    const select = document.createElement('select');
    select.id = 'schedulerSelect';
    availableSchedulers.forEach(scheduler => {
        const option = document.createElement('option');
        option.value = scheduler.name;
        option.textContent = schedulerLabel(scheduler) + (scheduler.bacnet_schedule_mismatch
            ? ' · ' + schedulerText('scheduler.exceptions.divergence', 'Divergence BACnet') : '');
        option.selected = scheduler.name === currentSchedulerName;
        select.appendChild(option);
    });
    
    select.addEventListener('change', event => selectScheduler(event.target.value));
    
    selector.appendChild(select);
}

async function selectScheduler(name) {
    currentSchedulerName = name;
    if (window.schedulerDirectory) renderSchedulerSelector();
    await loadStates();
    await loadSchedule();
    await refreshCurrentState();
}



// Notification
function showNotification(message, isError = false) {
    const notification = document.getElementById('notification');
    notification.textContent = message;
    notification.className = 'notification' + (isError ? ' error' : '');
    notification.style.display = 'block';
    
    setTimeout(() => {
        notification.style.display = 'none';
    }, 3000);
}

// L'automate calcule l'état actif. Afficher ses transitions sans les convertir en
// intervalles locaux, afin de conserver les secondes et les valeurs BACnet NULL.
function renderBacnetSchedule(snapshot) {
    const panel = document.getElementById('bacnetSchedule');
    if (!panel) return;
    panel.hidden = !snapshot;
    for (const id of ['loadBacnetBtn', 'publishBacnetBtn']) {
        const button = document.getElementById(id);
        if (button) button.hidden = !snapshot;
    }
    window.schedulerExceptions?.bacnet(snapshot);
    if (!snapshot) return;

    const displayState = value => {
        if (value === null) return 'NULL';
        const state = availableStates.find(entry => entry.value === value);
        return state ? `${state.name} (${value})` : String(value);
    };
    document.getElementById('bacnetActive').textContent = schedulerText(
        'scheduler.bacnet.active', 'État actif sur l’automate · {value}', { value: displayState(snapshot.active) }
    );
    document.getElementById('bacnetDefault').textContent = schedulerText(
        'scheduler.bacnet.default', 'État par défaut · {value}', { value: displayState(snapshot.default) }
    );

    const week = document.getElementById('bacnetWeek');
    const weekdays = new Intl.DateTimeFormat(document.documentElement.lang, { weekday: 'long', timeZone: 'UTC' });
    week.replaceChildren();
    snapshot.weekly.forEach((transitions, day) => {
        const label = document.createElement('dt');
        label.textContent = weekdays.format(new Date(Date.UTC(2024, 0, 1 + day)));
        const entries = document.createElement('dd');
        if (transitions.length === 0) {
            entries.textContent = schedulerText('scheduler.bacnet.noTransitions', 'Aucune transition');
            entries.className = 'bacnet-empty';
        } else {
            for (const entry of transitions) {
                const transition = document.createElement('span');
                transition.className = 'bacnet-transition';
                const time = document.createElement('time');
                // Afficher les secondes et centièmes uniquement s'ils précisent l'heure.
                time.textContent = entry.time.replace(/:00\.00$/, '').replace(/\.00$/, '');
                time.dateTime = entry.time;
                const state = document.createElement('span');
                state.textContent = displayState(entry.state);
                transition.append(time, state);
                entries.appendChild(transition);
            }
        }
        week.append(label, entries);
    });
}

async function publishBacnetSchedule() {
    const name = currentSchedulerName;
    const button = document.getElementById('publishBacnetBtn');
    if (!name || button.hidden || button.disabled) return;
    if (!window.confirm(schedulerText(
        'scheduler.bacnet.publishConfirm',
        'Publier la semaine, les exceptions, la période de validité et l’état par défaut de {name} sur l’automate ?',
        { name }
    ))) return;

    button.disabled = true;
    const load = document.getElementById('loadBacnetBtn');
    if (load) load.disabled = true;
    try {
        const calendars = (currentSchedule.exceptions || []).some(entry =>
            entry.calendar.type === 'calendar' && /^calendar:\d+$/.test(entry.calendar.calendar.name));
        const writeCalendars = calendars && window.confirm(schedulerText(
            'scheduler.exceptions.calendarConfirm',
            'Autoriser aussi le remplacement des listes de dates des Calendar référencés ? Ces objets peuvent servir à plusieurs plannings.'
        ));
        await callSchedulerMethod(name, 'publish_bacnet_schedule', [writeCalendars]);
        showNotification(schedulerText('scheduler.bacnet.published', 'Planning publié et vérifié par relecture sur l’automate.'));
        await refreshBacnetSchedule(name);
    } catch (error) {
        // callSchedulerMethod affiche déjà la cause de l'échec.
        console.error('BACnet Schedule:', error);
    } finally {
        button.disabled = false;
        if (load) load.disabled = false;
    }
}

async function loadBacnetSchedule() {
    const name = currentSchedulerName;
    const button = document.getElementById('loadBacnetBtn');
    if (!name || button.hidden || button.disabled) return;
    if (!window.confirm(schedulerText(
        'scheduler.bacnet.loadConfirm',
        'Charger la semaine, les exceptions, les calendriers, la période de validité et l’état par défaut de {name} depuis BACnet ?',
        { name }
    ))) return;

    const publish = document.getElementById('publishBacnetBtn');
    button.disabled = publish.disabled = true;
    try {
        await callSchedulerMethod(name, 'load_bacnet_schedule');
        if (name === currentSchedulerName) {
            await loadStates();
            await loadSchedule();
        }
        showNotification(schedulerText('scheduler.bacnet.loaded', 'Planning BACnet chargé et sauvegardé localement.'));
    } catch (error) {
        console.error('BACnet Schedule:', error);
    } finally {
        button.disabled = publish.disabled = false;
    }
}

async function refreshBacnetSchedule(name) {
    try {
        const response = await callSchedulerMethod(name, 'to_json');
        if (name !== currentSchedulerName) return;
        const match = response.match(/^String\((".+")\)$/);
        const snapshot = match ? JSON.parse(JSON.parse(match[1])).imported_weekly : null;
        renderBacnetSchedule(snapshot);
    } catch (error) {
        if (name === currentSchedulerName) renderBacnetSchedule(null);
        console.error('BACnet Schedule:', error);
    }
}

// Rafraîchir l'état actuel
async function refreshCurrentState() {
    // Afficher la date et l'heure actuelles
    const now = new Date();
    const dateStr = formatSchedulerDateTime(now);
    document.getElementById('currentDateTime').textContent = dateStr;
    
    if (!currentSchedulerName) {
        document.getElementById('currentState').textContent = '--';
        renderBacnetSchedule(null);
        return;
    }

    const bacnetRefresh = refreshBacnetSchedule(currentSchedulerName);
    try {
        const state = await callSchedulerMethod(currentSchedulerName, 'get_current_state');
        
        // Vérifier si c'est null (pas de tranche correspondante)
        if (!state || state === 'Null' || state.includes('Null')) {
            document.getElementById('currentState').textContent = schedulerText('scheduler.schedule.activeNone', 'Aucune tranche active');
            return;
        }
        
        // Parser le format "Integer(21)"
        const match = state.match(/Integer\((\d+)\)/);
        if (match) {
            const value = parseInt(match[1]);
            const stateInfo = getStateInfo(value);
            document.getElementById('currentState').textContent = `${stateInfo.name} (${value})`;
        } else {
            document.getElementById('currentState').textContent = '--';
        }
    } catch (error) {
        console.error('Erreur lors du rafraîchissement de l\'état:', error);
        document.getElementById('currentState').textContent = '--';
    } finally {
        await bacnetRefresh;
    }
}

// Charger le planning depuis le serveur
async function loadSchedule() {
    if (!currentSchedulerName) {
        window.schedulerExceptions?.render(null, null, false);
        renderBacnetSchedule(null);
        return;
    }
    
    try {
        const jsonStr = await callSchedulerMethod(currentSchedulerName, 'to_json');
        const match = jsonStr.match(/String\("(.+)"\)$/);
        if (match) {
            const json = match[1].replace(/\\"/g, '"').replace(/\\n/g, '\n');
            currentSchedule = JSON.parse(json);
            renderBacnetSchedule(currentSchedule.imported_weekly);
            // S'assurer que holidays_interval existe même si absent du JSON
            if (!currentSchedule.holidays_interval) {
                currentSchedule.holidays_interval = [];
            }
            renderSchedule();
            renderIntervalsList();
        }
    } catch (error) {
        console.error('Impossible de charger le planning:', error);
        renderBacnetSchedule(null);
        currentSchedule = { intervals: [], holidays_interval: [], states: [] };
        renderSchedule();
        renderIntervalsList();
    }
    window.schedulerExceptions?.render(currentSchedulerName, currentSchedule, canEditScheduleExceptions);
    // Le lien vers un calendrier de jours fériés peut varier d'un scheduler à l'autre
    updateTabsVisibility();
}

// Générer la grille de planning
function renderSchedule() {
    console.log('renderSchedule() called, tab:', currentScheduleTab);
    
    // choisir la grille cible en fonction de l'onglet actif
    const gridWeekly = document.getElementById('scheduleGrid');
    const gridSpecial = document.getElementById('scheduleGridSpecial');
    
    if (!gridWeekly || !gridSpecial) {
        console.error('Grid elements not found');
        return;
    }
    
    // Show/hide grids based on active tab
    if (currentScheduleTab === 'special') {
        gridWeekly.classList.add('hidden');
        gridSpecial.classList.remove('hidden');
        console.log('Showing special grid');
    } else {
        gridWeekly.classList.remove('hidden');
        gridSpecial.classList.add('hidden');
        console.log('Showing weekly grid');
    }
    
    const activeGrid = currentScheduleTab === 'special' ? gridSpecial : gridWeekly;
    
    // Effacer les DEUX grilles pour éviter les données obsolètes
    gridWeekly.innerHTML = '';
    gridSpecial.innerHTML = '';
    
    const grid = activeGrid;
    
    // Choisir les intervalles à afficher selon l'onglet actif
    // - onglet 'special' : afficher `holidays_interval` (nouveau champ côté serveur)
    // - onglet 'weekly'  : afficher les intervalles hebdomadaires dans `intervals`
    let intervalsToConsider = [];
    if (currentSchedule) {
        if (currentScheduleTab === 'special') {
            intervalsToConsider = (currentSchedule.holidays_interval || []).slice();
            console.log('Special intervals:', intervalsToConsider.length);
        } else {
            intervalsToConsider = (currentSchedule.intervals || []).filter(i => !(i.start_date || i.end_date));
            console.log('Weekly intervals:', intervalsToConsider.length);
        }
    }
    
    // En-tête (vide pour l'heure + jours)
    const emptyHeader = document.createElement('div');
    emptyHeader.className = 'schedule-header';
    emptyHeader.textContent = schedulerText('scheduler.schedule.hour', 'Heure');
    grid.appendChild(emptyHeader);

    schedulerDays().forEach(day => {
        const dayHeader = document.createElement('div');
        dayHeader.className = 'schedule-header';
        dayHeader.textContent = day;
        grid.appendChild(dayHeader);
    });

    // Fonction locale pour obtenir les états pour une cellule à partir d'une liste
    function getStatesFromList(list, day, hour, minute) {
        const states = [];
        for (const interval of list) {
            const dayNames = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
            const intervalDay = dayNames.indexOf(interval.day);
            if (intervalDay !== day) continue;

            const startMinutes = interval.start.hour * 60 + interval.start.minute;
            const endMinutes = interval.end.hour * 60 + interval.end.minute;
            const currentMinutes = hour * 60 + minute;

            if (currentMinutes >= startMinutes && currentMinutes < endMinutes) {
                states.push(interval);
            }
        }
        return states;
    }

    // Obtenir le jour et l'heure actuels pour les mettre en évidence
    const now = new Date();
    const jsDay = now.getDay();
    const currentDayIndex = (jsDay + 6) % 7; // Convertir 0=dimanche en 0=lundi
    const currentHour = now.getHours();
    
    // Afficher quel jour doit être encadré
    console.log('=== ENCADREMENT ===');
    console.log('now.getDay():', jsDay);
    console.log('currentDayIndex calculé:', currentDayIndex);
    console.log('Jour à encadrer:', schedulerDays()[currentDayIndex]);

    // Grille horaire
    HOURS.forEach(hour => {
        // Colonne heure
        const hourCell = document.createElement('div');
        hourCell.className = 'schedule-hour';
        hourCell.textContent = `${hour.toString().padStart(2, '0')}:00`;
        // Mettre en évidence l'heure actuelle
        if (hour === currentHour) {
            hourCell.style.fontWeight = 'bold';
            hourCell.style.backgroundColor = 'rgba(102, 126, 234, 0.1)';
        }
        grid.appendChild(hourCell);

        // Cellules pour chaque jour
        schedulerDays().forEach((dayName, dayIndex) => {
            const cell = document.createElement('div');
            cell.className = 'schedule-cell';
            cell.dataset.day = dayIndex;
            cell.dataset.hour = hour;
            
            // Debug: afficher dans la cellule son index
            if (hour === 0) {
                cell.title = `dayIndex=${dayIndex}, jour=${dayName}`;
            }
            
            // Mettre en évidence la cellule actuelle (jour + heure)
            if (dayIndex === currentDayIndex && hour === currentHour) {
                cell.style.border = '3px solid #667eea';
                cell.style.boxShadow = '0 0 10px rgba(102, 126, 234, 0.5)';
                console.log('Encadrement cellule:', dayName, 'dayIndex=', dayIndex, 'hour=', hour);
            }

            // Vérifier tous les intervalles actifs pour cette plage depuis la liste choisie
            const intervals = getStatesFromList(intervalsToConsider, dayIndex, hour, 0);
            if (intervals.length > 0) {
                cell.classList.add('active');

                if (intervals.length === 1) {
                    // Un seul intervalle, affichage simple
                    const interval = intervals[0];
                    const stateInfo = getStateInfo(interval.state);
                    cell.style.backgroundColor = stateInfo.color;
                    cell.textContent = stateInfo.name;

                    // Mettre en évidence les heures dont l'intervalle ne couvre pas l'heure entière
                    if (!intervalCoversFullHour(interval, hour)) {
                        cell.classList.add('partial-hour');
                        cell.title = `${stateInfo.name} (${formatTime(interval.start)} → ${formatTime(interval.end)}, heure incomplète)`;
                    }
                } else {
                    // Plusieurs intervalles, diviser horizontalement
                    cell.classList.add('multiple-intervals');
                    cell.style.padding = '0';
                    cell.style.display = 'flex';
                    cell.style.flexDirection = 'column';
                    cell.style.backgroundColor = 'transparent';

                    intervals.forEach((interval, idx) => {
                        const stateInfo = getStateInfo(interval.state);
                        const subCell = document.createElement('div');
                        subCell.className = 'sub-interval';
                        subCell.style.backgroundColor = stateInfo.color;
                        subCell.style.flex = '1';
                        subCell.style.width = '100%';
                        subCell.style.display = 'flex';
                        subCell.style.alignItems = 'center';
                        subCell.style.justifyContent = 'center';
                        subCell.style.fontSize = '10px';
                        subCell.style.fontWeight = '600';
                        subCell.style.color = 'white';
                        subCell.style.textAlign = 'center';
                        subCell.style.padding = '2px';
                        subCell.style.overflow = 'hidden';
                        subCell.style.boxSizing = 'border-box';
                        subCell.textContent = stateInfo.name;

                        // Bordure entre les sous-cellules
                        if (idx > 0) {
                            subCell.style.borderTop = '1px solid rgba(255,255,255,0.3)';
                        }

                        // Mettre en évidence les heures dont l'intervalle ne couvre pas l'heure entière
                        const partialHour = !intervalCoversFullHour(interval, hour);
                        if (partialHour) {
                            subCell.classList.add('partial-hour');
                        }

                        // Tooltip avec les détails de cet intervalle
                        const timeRange = `${formatTime(interval.start)} → ${formatTime(interval.end)}`;
                        if (interval.start_date || interval.end_date) {
                            const start = formatSchedulerDate(interval.start_date || '...');
                            const end = formatSchedulerDate(interval.end_date || '...');
                            subCell.title = `${stateInfo.name} (${start} → ${end})${partialHour ? `, ${timeRange} (heure incomplète)` : ''}`;
                        } else {
                            subCell.title = partialHour ? `${stateInfo.name} (${timeRange}, heure incomplète)` : stateInfo.name;
                        }

                        cell.appendChild(subCell);
                    });
                }
            }

            // Création graphique d'intervalles : clic ou glisser sur la grille
            cell.addEventListener('mousedown', (e) => {
                e.preventDefault();
                if (paintSelectedStateValue === null) {
                    showNotification(schedulerText('scheduler.interval.selectState', 'Sélectionnez un état dans la liste avant de dessiner sur la grille'), true);
                    return;
                }
                isDraggingGrid = true;
                dragDayIndex = dayIndex;
                dragStartHour = hour;
                dragCurrentHour = hour;
                updateDragHighlight(grid);
            });
            cell.addEventListener('mouseenter', () => {
                if (!isDraggingGrid || dragDayIndex !== dayIndex) return;
                dragCurrentHour = hour;
                updateDragHighlight(grid);
            });

            grid.appendChild(cell);
        });
    });
}

// Met en surbrillance les cellules couvertes par la sélection en cours (glisser sur la grille)
function updateDragHighlight(grid) {
    const lo = Math.min(dragStartHour, dragCurrentHour);
    const hi = Math.max(dragStartHour, dragCurrentHour);
    grid.querySelectorAll('.schedule-cell').forEach(cell => {
        const isInSelection = parseInt(cell.dataset.day) === dragDayIndex
            && parseInt(cell.dataset.hour) >= lo
            && parseInt(cell.dataset.hour) <= hi;
        cell.classList.toggle('grid-selecting', isInSelection);
    });
}

// Termine la sélection en cours sur la grille et crée l'intervalle correspondant
async function finishGridSelection() {
    if (!isDraggingGrid) return;
    isDraggingGrid = false;

    const lo = Math.min(dragStartHour, dragCurrentHour);
    const hi = Math.max(dragStartHour, dragCurrentHour);
    const endHour = Math.min(hi + 1, 24);

    // Mode pinceau : on écrase les intervalles existants qui chevauchent la plage dessinée
    await addInterval(dragDayIndex, lo, 0, endHour, 0, paintSelectedStateValue, null, null, true);
}

// Helper: vérifier s'il y a des intervalles avec start_date ou end_date
function hasDateLimitedIntervals() {
    if (!currentSchedule) return false;
    const inIntervals = (currentSchedule.intervals || []).some(i => i.start_date || i.end_date);
    const inHolidays = (currentSchedule.holidays_interval || []).length > 0;
    return inIntervals || inHolidays;
}

// Obtenir tous les états pour un moment donné (peut avoir plusieurs intervalles avec dates différentes)
function getStatesForTime(day, hour, minute) {
    if (!currentSchedule.intervals) return [];
    
    const states = [];
    
    for (const interval of currentSchedule.intervals) {
        // Convertir le nom du jour en index (Monday=0, Tuesday=1, etc.)
        const dayNames = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
        const intervalDay = dayNames.indexOf(interval.day);
        
        if (intervalDay !== day) continue;
        
        // Note: On ne filtre PAS par date ici pour l'affichage graphique
        // Tous les intervalles configurés sont affichés dans la grille
        
        const startMinutes = interval.start.hour * 60 + interval.start.minute;
        const endMinutes = interval.end.hour * 60 + interval.end.minute;
        const currentMinutes = hour * 60 + minute;
        
        if (currentMinutes >= startMinutes && currentMinutes < endMinutes) {
            states.push(interval);
        }
    }
    
    return states;
}

// Afficher la liste des intervalles
// Seuls les intervalles de la table correspondant à l'onglet actif sont affichés :
// - onglet "weekly"  -> `intervals` (planning hebdomadaire)
// - onglet "special" -> `holidays_interval` (périodes spéciales)
function renderIntervalsList() {
    const list = document.getElementById('intervalsList');

    const allIntervals = [];
    if (currentScheduleTab === 'special') {
        if (currentSchedule.holidays_interval && currentSchedule.holidays_interval.length) {
            currentSchedule.holidays_interval.forEach((it, idx) => {
                allIntervals.push({ which: 'holidays_interval', idx: idx, interval: it });
            });
        }
    } else {
        if (currentSchedule.intervals && currentSchedule.intervals.length) {
            currentSchedule.intervals.forEach((it, idx) => {
                allIntervals.push({ which: 'intervals', idx: idx, interval: it });
            });
        }
    }

    if (allIntervals.length === 0) {
        list.innerHTML = `<p style="color: #999; text-align: center;">${schedulerText('scheduler.interval.none', 'Aucun intervalle configuré')}</p>`;
        return;
    }

    list.innerHTML = '';
    allIntervals.forEach((entry) => {
        const interval = entry.interval;
        const index = entry.idx;
        const which = entry.which;

        const item = document.createElement('div');
        item.className = 'interval-item';

        const info = document.createElement('div');
        info.className = 'interval-info';

        // Convertir Monday, Tuesday, etc. en français
        const dayNames = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
        const dayIndex = dayNames.indexOf(interval.day);
        const dayFr = schedulerDays()[dayIndex] || interval.day;

        const day = document.createElement('span');
        day.className = 'interval-day';
        day.textContent = dayFr;

        const time = document.createElement('span');
        time.className = 'interval-time';
        time.textContent = `${formatTime(interval.start)} - ${formatTime(interval.end)}`;

        info.appendChild(day);
        info.appendChild(time);

        // Afficher les dates si présentes
        if (interval.start_date || interval.end_date) {
            const dates = document.createElement('span');
            dates.className = 'interval-dates';
            dates.style.fontSize = '0.8em';
            dates.style.color = '#999';
            const startDateStr = formatSchedulerDate(interval.start_date || '...');
            const endDateStr = formatSchedulerDate(interval.end_date || '...');
            dates.textContent = ` (${startDateStr} → ${endDateStr})`;
            info.appendChild(dates);
        }

        const state = document.createElement('span');
        state.className = 'interval-state';
        const stateInfo = getStateInfo(interval.state);
        state.textContent = stateInfo.name;
        state.style.backgroundColor = stateInfo.color;

        const deleteBtn = document.createElement('button');
        deleteBtn.className = 'interval-delete';
        deleteBtn.textContent = '×';
        deleteBtn.title = schedulerText('scheduler.interval.delete', 'Supprimer l’intervalle');
        deleteBtn.onclick = () => deleteInterval(which, index);

        item.appendChild(info);
        item.appendChild(state);
        item.appendChild(deleteBtn);
        list.appendChild(item);
    });
}

function formatTime(time) {
    return `${time.hour.toString().padStart(2, '0')}:${time.minute.toString().padStart(2, '0')}`;
}

// Vérifie si un intervalle couvre l'heure entière [hour:00, hour+1:00), ou seulement une partie
function intervalCoversFullHour(interval, hour) {
    const startMinutes = interval.start.hour * 60 + interval.start.minute;
    const endMinutes = interval.end.hour * 60 + interval.end.minute;
    return startMinutes <= hour * 60 && endMinutes >= (hour + 1) * 60;
}

// Ajouter un intervalle
// `overwrite` = true en mode pinceau (dessin sur la grille) : l'intervalle créé remplace
// (découpe/supprime) les intervalles existants qui chevauchent la même plage horaire,
// au lieu de renvoyer une erreur de chevauchement.
async function addInterval(day, startHour, startMinute, endHour, endMinute, state, startDate = null, endDate = null, overwrite = false) {
    if (!currentSchedulerName) return;
    
    try {
        // Si on est dans l'onglet "special" (périodes spéciales), utiliser add_holidays_interval
        if (currentScheduleTab === 'special') {
            // Utiliser la méthode add_holidays_interval qui ajoute directement dans holidays_interval
            const method = overwrite ? 'add_holidays_interval_overwrite' : 'add_holidays_interval';
            await callSchedulerMethod(currentSchedulerName, method, 
                [day, startHour, startMinute, endHour, endMinute, state, startDate || "", endDate || ""], true);
            await loadSchedule();
        } else {
            // Sinon, utiliser les méthodes API classiques pour intervals
            if (startDate || endDate) {
                // Utiliser la méthode avec dates (convertir null en chaîne vide)
                const method = overwrite ? 'add_interval_overwrite_with_dates' : 'add_interval_with_dates';
                await callSchedulerMethod(currentSchedulerName, method, 
                    [day, startHour, startMinute, endHour, endMinute, state, startDate || "", endDate || ""], true);
            } else {
                // Méthode classique sans dates
                const method = overwrite ? 'add_interval_overwrite' : 'add_interval';
                await callSchedulerMethod(currentSchedulerName, method, 
                    [day, startHour, startMinute, endHour, endMinute, state], true);
            }
            await loadSchedule();
        }
        showNotification(schedulerText('scheduler.interval.added', 'Intervalle ajouté avec succès'));
    } catch (error) {
        console.error('Erreur lors de l\'ajout:', error);
    }
}

// Supprimer un intervalle
async function deleteInterval(which, index) {
    if (!confirm(schedulerText('scheduler.interval.deleteConfirm', 'Supprimer cet intervalle ?'))) return;

    if (!currentSchedule) return;
    if (which === 'intervals') {
        if (currentSchedule.intervals && currentSchedule.intervals.length > index) {
            currentSchedule.intervals.splice(index, 1);
        }
    } else if (which === 'holidays_interval') {
        if (currentSchedule.holidays_interval && currentSchedule.holidays_interval.length > index) {
            currentSchedule.holidays_interval.splice(index, 1);
        }
    }

    await applyScheduleChanges();
}

// Appliquer les modifications du planning (envoyer le JSON modifié au serveur)
async function applyScheduleChanges() {
    if (!currentSchedulerName) return;
    
    try {
        const json = JSON.stringify(currentSchedule);
        await callSchedulerMethod(currentSchedulerName, 'load_from_json', [json], true);
        await loadSchedule();
        showNotification(schedulerText('scheduler.interval.applied', 'Modifications appliquées'));
    } catch (error) {
        console.error('Erreur lors de l\'application des modifications:', error);
    }
}

// Effacer tout
async function clearSchedule() {
    if (!currentSchedulerName) return;
    if (!confirm(schedulerText('scheduler.schedule.clearConfirm', 'Effacer tous les intervalles ?'))) return;
    
    try {
        await callSchedulerMethod(currentSchedulerName, 'clear', [], true);
        await loadSchedule();
        showNotification(schedulerText('scheduler.interval.cleared', 'Planning effacé'));
    } catch (error) {
        console.error('Erreur lors de l\'effacement:', error);
    }
}

// Exporter JSON
async function exportJSON() {
    if (!currentSchedulerName) {
        showNotification(schedulerText('scheduler.schedule.selectFirst', 'Aucun scheduler sélectionné'), true);
        return;
    }
    
    try {
        const jsonStr = await callSchedulerMethod(currentSchedulerName, 'to_json');
        const match = jsonStr.match(/String\("(.+)"\)$/);
        if (match) {
            const json = match[1].replace(/\\"/g, '"').replace(/\\n/g, '\n');
            const formatted = JSON.stringify(JSON.parse(json), null, 2);
            document.getElementById('jsonEditor').value = formatted;
            document.getElementById('jsonModal').style.display = 'block';
        }
    } catch (error) {
        console.error('Erreur export:', error);
        showNotification(schedulerText('scheduler.schedule.exportError', 'Erreur lors de l’export JSON'), true);
    }
}

// Appliquer JSON
async function applyJSON() {
    if (!currentSchedulerName) return;
    
    const json = document.getElementById('jsonEditor').value;
    
    try {
        JSON.parse(json); // Validation
        await callSchedulerMethod(currentSchedulerName, 'load_from_json', [json], true);
        await loadSchedule();
        document.getElementById('jsonModal').style.display = 'none';
        showNotification(schedulerText('scheduler.schedule.jsonApplied', 'Configuration appliquée'));
    } catch (error) {
        showNotification(schedulerText('scheduler.schedule.jsonInvalid', 'JSON invalide : {message}', { message: error.message }), true);
    }
}

// Event listeners
// Vérifie le droit "schedulers.view" avant tout rendu : sans lui, la page serait à moitié
// vide (boutons/listes mais aucune donnée accessible), on bloque donc l'accès entièrement.
async function enforceViewAccess() {
    let me = null;
    try {
        const r = await fetch('/api/auth/me');
        if (r.ok) {
            me = await r.json();
        } else if (r.status === 401) {
            window.location.href = '/login.html?reason=unauthenticated&redirect=' + encodeURIComponent(window.location.pathname);
            return false;
        }
    } catch (error) {
        console.warn('Impossible de vérifier les droits utilisateur:', error);
    }

    const hasView = !!(me && (me.builtin_rights || []).includes('schedulers.view'));
    if (!hasView) {
        const container = document.querySelector('.container');
        if (container) {
            container.innerHTML = `
                <div style="max-width:520px;margin:80px auto;text-align:center;padding:32px;
                    background:#fff;border-radius:8px;box-shadow:0 2px 10px rgba(0,0,0,0.1);">
                    <h1 style="margin-bottom:12px;">${schedulerText('scheduler.access.denied', 'Accès refusé')}</h1>
                    <p style="color:#666;">${schedulerText('scheduler.access.required', 'Vous n\'avez pas le droit de visualiser les StateSchedulers (droit requis : schedulers.view). Contactez un administrateur si vous pensez que c\'est une erreur.')}</p>
                    <p style="margin-top:20px;"><a href="/">${schedulerText('scheduler.access.home', 'Retour à l\'accueil')}</a></p>
                </div>
            `;
        }
        return false;
    }
    return true;
}

document.addEventListener('DOMContentLoaded', async () => {
    const allowed = await enforceViewAccess();
    if (!allowed) return;

    // Attacher les event listeners d'abord
    // Boutons toolbar
    document.getElementById('refreshBtn').addEventListener('click', async () => {
        if (window.schedulerDirectory) await loadSchedulersList();
        await loadSchedule();
        await refreshCurrentState();
    });
    
    document.getElementById('loadBacnetBtn').addEventListener('click', loadBacnetSchedule);
    document.getElementById('publishBacnetBtn').addEventListener('click', publishBacnetSchedule);
    document.getElementById('clearBtn').addEventListener('click', clearSchedule);

    // Fin de la création graphique d'intervalle (relâchement du clic n'importe où)
    document.addEventListener('mouseup', () => {
        finishGridSelection();
    });
    
    // Formulaire d'ajout d'état
    document.getElementById('addStateForm').addEventListener('submit', async (e) => {
        e.preventDefault();
        if (!currentSchedulerName) return;
        
        const value = parseInt(document.getElementById('stateValue').value);
        const name = document.getElementById('stateName').value.trim();
        const color = document.getElementById('stateColor').value;
        const isDefault = document.getElementById('stateDefault').checked;
        
        try {
            // Passer isDefault en 4ème argument (optionnel)
            await callSchedulerMethod(currentSchedulerName, 'add_state', [value, name, color, isDefault], true);
            await loadStates();
            showNotification(schedulerText('scheduler.state.added', 'État ajouté'));
            
            e.target.reset();
            document.getElementById('stateColor').value = '#667eea';
            document.getElementById('stateDefault').checked = false;
        } catch (error) {
            // L'erreur est déjà affichée par callSchedulerMethod
        }
    });
    
    // Gestion du checkbox pour dates
    document.getElementById('enableDates').addEventListener('change', (e) => {
        document.getElementById('dateFields').style.display = e.target.checked ? 'block' : 'none';
    });
    
    // Formulaire d'ajout d'intervalle
    document.getElementById('addIntervalForm').addEventListener('submit', (e) => {
        e.preventDefault();
        
        const day = parseInt(document.getElementById('day').value);
        const startHour = parseInt(document.getElementById('startHour').value);
        const startMinute = parseInt(document.getElementById('startMinute').value);
        const endHour = parseInt(document.getElementById('endHour').value);
        const endMinute = parseInt(document.getElementById('endMinute').value);
        const state = parseInt(document.getElementById('state').value);
        
        const enableDates = document.getElementById('enableDates').checked;
        const startDate = enableDates ? document.getElementById('startDate').value : null;
        const endDate = enableDates ? document.getElementById('endDate').value : null;
        
        addInterval(day, startHour, startMinute, endHour, endMinute, state, startDate, endDate);
        
        e.target.reset();
        document.getElementById('dateFields').style.display = 'none';
    });
    
    // Modal
    document.querySelector('.close').addEventListener('click', () => {
        document.getElementById('jsonModal').style.display = 'none';
    });
    
    document.getElementById('applyJsonBtn').addEventListener('click', applyJSON);
    document.getElementById('cancelJsonBtn').addEventListener('click', () => {
        document.getElementById('jsonModal').style.display = 'none';
    });
    
    window.addEventListener('click', (e) => {
        const modal = document.getElementById('jsonModal');
        if (e.target === modal) {
            modal.style.display = 'none';
        }
    });
    
    // Configurer le changement d'onglets
    setupTabSwitching();
    
    // Initialiser l'application après avoir attaché les event listeners
    initApp();
});

// Gestion du changement d'onglet pour la vue du planning
function setupTabSwitching() {
    const tabWeekly = document.getElementById('tabWeekly');
    const tabSpecial = document.getElementById('tabSpecial');

    if (!tabWeekly || !tabSpecial) {
        console.error('Tab buttons not found');
        return;
    }

    tabWeekly.addEventListener('click', () => {
        console.log('Weekly tab clicked');
        currentScheduleTab = 'weekly';
        renderSchedule();
        renderIntervalsList();
        updateTabsVisibility();
    });

    tabSpecial.addEventListener('click', () => {
        console.log('Special tab clicked');
        currentScheduleTab = 'special';
        renderSchedule();
        renderIntervalsList();
        updateTabsVisibility();
    });
}

function updateTabsVisibility() {
    const tabWeekly = document.getElementById('tabWeekly');
    const tabSpecial = document.getElementById('tabSpecial');
    
    if (!tabWeekly || !tabSpecial) return;

    // L'onglet "Périodes spéciales" n'a de sens que si un calendrier de jours fériés
    // (Holidays) est associé au scheduler sélectionné.
    const hasHolidays = !!(currentSchedule && currentSchedule.holidays_ref_name);
    tabSpecial.style.display = hasHolidays ? 'inline-block' : 'none';

    // Si l'onglet spécial était actif mais n'est plus disponible, revenir sur l'hebdomadaire
    if (!hasHolidays && currentScheduleTab === 'special') {
        currentScheduleTab = 'weekly';
        renderSchedule();
        renderIntervalsList();
    }

    // Indiquer visuellement si l'onglet spécial n'a pas d'intervalles date-limitées
    const hasSpecialIntervals = hasDateLimitedIntervals();
    if (!hasSpecialIntervals) {
        tabSpecial.classList.add('disabled-tab');
        tabSpecial.classList.remove('enabled-tab');
    } else {
        tabSpecial.classList.remove('disabled-tab');
        tabSpecial.classList.add('enabled-tab');
    }

    // Marquer l'onglet actif
    if (currentScheduleTab === 'weekly') {
        tabWeekly.classList.add('active-tab');
        tabSpecial.classList.remove('active-tab');
    } else {
        tabSpecial.classList.add('active-tab');
        tabWeekly.classList.remove('active-tab');
    }

    // Expliciter dans les titres quelle vue est actuellement éditée
    updateScheduleTitles();
}

// Met à jour les titres du panneau de planning et de la liste des intervalles
// pour indiquer explicitement si l'on édite le planning hebdomadaire ou les périodes spéciales.
function updateScheduleTitles() {
    const titleEl = document.getElementById('scheduleViewTitle');
    const scopeEl = document.getElementById('intervalsListScope');
    const isSpecial = currentScheduleTab === 'special';

    if (titleEl) {
        titleEl.textContent = isSpecial
            ? schedulerText('scheduler.schedule.specialTitle', 'Périodes spéciales')
            : schedulerText('scheduler.schedule.weeklyTitle', 'Planning hebdomadaire local');
    }
    if (scopeEl) {
        scopeEl.textContent = isSpecial
            ? schedulerText('scheduler.schedule.specialScope', '(Périodes spéciales)')
            : schedulerText('scheduler.schedule.weeklyScope', '(Hebdomadaire)');
    }
}

// Fonction d'initialisation async séparée
async function initApp() {
    try {
        console.log('Démarrage initialisation...');
        const config = await loadConfig();
        console.log('Config chargée:', config);
        console.log('CONFIG global:', CONFIG);
        console.log('CONFIG.api:', CONFIG ? CONFIG.api : 'CONFIG is null');
        console.log('CONFIG.api.baseUrl:', CONFIG && CONFIG.api ? CONFIG.api.baseUrl : 'undefined');
        await loadModulesConfig();
        await loadSchedulersList();
        console.log('Schedulers chargés');
        await loadStates();
        console.log('États chargés');
        await loadSchedule();
        console.log('Planning initialisé');
        updateTabsVisibility();
        
        // Rafraîchir l'état toutes les 30 secondes
        setInterval(() => {
            if (window.schedulerDirectory) refreshSchedulerDirectory();
            refreshCurrentState();
        }, 30000);
    } catch (error) {
        console.error('Erreur initialisation:', error);
        console.error('Stack trace:', error.stack);
        showNotification(schedulerText('scheduler.error.startup', 'Erreur au démarrage : {message}', { message: error.message }), true);
    }
}
