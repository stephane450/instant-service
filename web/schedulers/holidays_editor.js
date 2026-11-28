let currentYear = new Date().getFullYear();
let holidays = new Set();
let selectedScheduler = '';
let hasHolidays = false;
// Origine de la page servie : suit dynamiquement config/server_config.json (host/port)
let apiBaseUrl = window.location.origin;
// Les endpoints sont fixés côté serveur; n'autoriser que la configuration de la baseUrl.
let apiEndpoints = {
    list_schedulers: '/api/schedulers',
    get_scheduler_holidays: '/api/scheduler',
    save_scheduler_holidays: '/api/scheduler'
};

function holidayText(key, fallback, params = {}) {
    return window.InstantServiceI18n
        ? window.InstantServiceI18n.tr(key, params, fallback)
        : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function holidayMonths() {
    const keys = [
        ['holidays.month.january', 'Janvier'], ['holidays.month.february', 'Février'],
        ['holidays.month.march', 'Mars'], ['holidays.month.april', 'Avril'],
        ['holidays.month.may', 'Mai'], ['holidays.month.june', 'Juin'],
        ['holidays.month.july', 'Juillet'], ['holidays.month.august', 'Août'],
        ['holidays.month.september', 'Septembre'], ['holidays.month.october', 'Octobre'],
        ['holidays.month.november', 'Novembre'], ['holidays.month.december', 'Décembre']
    ];
    return keys.map(([key, fallback]) => holidayText(key, fallback));
}

function holidayWeekdays() {
    const keys = [
        ['scheduler.day.monday', 'Lundi'], ['scheduler.day.tuesday', 'Mardi'],
        ['scheduler.day.wednesday', 'Mercredi'], ['scheduler.day.thursday', 'Jeudi'],
        ['scheduler.day.friday', 'Vendredi'], ['scheduler.day.saturday', 'Samedi'],
        ['scheduler.day.sunday', 'Dimanche']
    ];
    return keys.map(([key, fallback]) => holidayText(key, fallback));
}

function holidayWeekdayAbbreviations() {
    const keys = [
        ['holidays.day.mondayShort', 'L'], ['holidays.day.tuesdayShort', 'M'],
        ['holidays.day.wednesdayShort', 'M'], ['holidays.day.thursdayShort', 'J'],
        ['holidays.day.fridayShort', 'V'], ['holidays.day.saturdayShort', 'S'],
        ['holidays.day.sundayShort', 'D']
    ];
    return keys.map(([key, fallback]) => holidayText(key, fallback));
}

function holidayLocale() {
    return window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
}

function formatHolidayDate(dateValue, options = { day: 'numeric', month: 'long', year: 'numeric' }) {
    const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(String(dateValue));
    const date = match
        ? new Date(Number(match[1]), Number(match[2]) - 1, Number(match[3]))
        : new Date(dateValue);
    return new Intl.DateTimeFormat(holidayLocale(), options).format(date);
}

window.addEventListener('instantservice:languagechange', () => {
    renderEntriesList();
    renderCalendar();
    const schedulerSelect = document.getElementById('schedulerSelect');
    if (schedulerSelect && window.InstantServiceI18n) window.InstantServiceI18n.translate(schedulerSelect);
});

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

// Charger la configuration
async function loadConfig() {
    try {
        const response = await fetch('config.json');
        const config = await response.json();
        if (config.api && config.api.baseUrl) {
            apiBaseUrl = config.api.baseUrl;
            console.log('Configuration chargée, baseUrl:', apiBaseUrl);
        }
    } catch (error) {
        console.warn('Impossible de charger config.json, utilisation de', apiBaseUrl);
    }
}

// Charger la liste des schedulers
async function loadSchedulers() {
    try {
        const response = await fetch(`${apiBaseUrl}${apiEndpoints.list_schedulers}`);
        await checkResponse(response);
        
        const data = await response.json();
        const select = document.getElementById('schedulerSelect');
        select.innerHTML = `<option value="" data-i18n="holidays.scheduler.choose">${holidayText('holidays.scheduler.choose', '-- Sélectionnez un scheduler --')}</option>`;
        if (window.InstantServiceI18n) window.InstantServiceI18n.translate(select);
        
        data.forEach(scheduler => {
            const option = document.createElement('option');
            option.value = scheduler.name;
            option.textContent = scheduler.description || scheduler.name;
            select.appendChild(option);
        });

        select.onchange = function() {
            selectedScheduler = this.value;
            if (selectedScheduler) {
                loadHolidays();
            }
        };
    } catch (error) {
        showError(holidayText('holidays.error.loadSchedulers', 'Erreur lors du chargement des holidays : {message}', { message: error.message }));
    }
}

// Charger les holidays (entrées) depuis l'API
async function loadHolidays() {
    if (!selectedScheduler) {
        showError(holidayText('holidays.error.selectScheduler', 'Veuillez sélectionner un scheduler'));
        return;
    }

    try {
        const response = await fetch(`${apiBaseUrl}${apiEndpoints.get_scheduler_holidays}/${selectedScheduler}/holidays`);
        await checkResponse(response);
        
        const data = await response.json();
        holidays.clear();
        hasHolidays = data.has_holidays;
        setHolidaysControlsEnabled(hasHolidays);

        if (!hasHolidays) {
            entries = [];
            showError(holidayText('holidays.error.noneAssociated', 'Ce scheduler n\'a pas de holidays associés'));
            renderEntriesList();
            renderCalendar();
            return;
        }

        // Data.entries est attendu comme un tableau d'objets HolidayEntry
        if (data.entries && Array.isArray(data.entries)) {
            entries = data.entries.slice();
            // Développer les entrées pour l'année sélectionnée afin de remplir le calendrier
            const expanded = expandEntriesForYear(entries, currentYear);
            expanded.forEach(d => holidays.add(d));
        }

        renderCalendar();
        renderEntriesList();
        clearMessages();
    } catch (error) {
        showError(holidayText('holidays.error.load', 'Erreur lors du chargement des holidays : {message}', { message: error.message }));
    }
}

// Sauvegarder les holidays (entrées) via l'API
async function saveHolidays() {
    if (!selectedScheduler) {
        showError(holidayText('holidays.error.selectScheduler', 'Veuillez sélectionner un scheduler'));
        return;
    }
    if (!hasHolidays) {
        showError(holidayText('holidays.error.noneAssociated', 'Ce scheduler n\'a pas de holidays associés'));
        return;
    }
    
    try {
        // Envoyer le tableau des entrées actuelles au serveur
        const data = { entries: entries };

        const response = await fetch(`${apiBaseUrl}${apiEndpoints.save_scheduler_holidays}/${selectedScheduler}/holidays`, {
            method: 'PUT',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify(data)
        });

        await checkResponse(response);

        showInfo(holidayText('holidays.success.saved', 'Règles de jours fériés sauvegardées avec succès !'));
        setTimeout(clearMessages, 3000);
    } catch (error) {
        showError(holidayText('holidays.error.save', 'Erreur lors de la sauvegarde : {message}', { message: error.message }));
    }
}

// Active/désactive les contrôles d'édition (calendrier, formulaire d'ajout, sauvegarde) :
// aucun paramétrage de jour férié ne doit être possible sans Holidays associé au scheduler.
function setHolidaysControlsEnabled(enabled) {
    ['entryType', 'entryDate', 'entryMonth', 'entryDay', 'entryWeekday', 'entryNth', 'addEntryBtn', 'saveHolidaysBtn'].forEach(id => {
        const el = document.getElementById(id);
        if (el) el.disabled = !enabled;
    });
    const calendar = document.getElementById('calendar');
    if (calendar) calendar.classList.toggle('disabled', !enabled);
}

// --- Gestion des entrées côté client ---
let entries = [];

function renderEntriesList() {
    // Supprimer la liste existante si présente et créer une liste simple sous la barre d'outils
    let list = document.getElementById('entriesList');
    if (!list) {
        list = document.createElement('div');
        list.id = 'entriesList';
        list.style.padding = '12px 30px';
        document.querySelector('.content').insertBefore(list, document.querySelector('.year-selector').nextSibling);
    }
    list.innerHTML = '';
    if (entries.length === 0) {
        list.innerHTML = `<em>${holidayText('holidays.entry.none', 'Aucune règle définie')}</em>`;
        return;
    }
    const ul = document.createElement('ul');
    entries.forEach((e, idx) => {
        const li = document.createElement('li');
        li.style.margin = '6px 0';
        const text = document.createElement('span');
        text.textContent = entryToLabel(e);
        const btn = document.createElement('button');
        btn.textContent = holidayText('holidays.entry.delete', 'Supprimer');
        btn.style.marginLeft = '12px';
        btn.disabled = !hasHolidays;
        btn.onclick = () => {
            if (!hasHolidays) return;
            entries.splice(idx,1);
            // Recalculer les jours fériés depuis les entrées mises à jour pour l'année actuelle
            holidays.clear();
            if (entries && entries.length) {
                const expanded = expandEntriesForYear(entries, currentYear);
                expanded.forEach(d => holidays.add(d));
            }
            renderEntriesList();
            renderCalendar();
        };
        li.appendChild(text);
        li.appendChild(btn);
        ul.appendChild(li);
    });
    list.appendChild(ul);
}

function entryToLabel(e) {
    const t = (e.type || e.typeName || '').toString();
    const weekdays = holidayWeekdays();
    if (t.toLowerCase().includes('fixed')) {
        return holidayText('holidays.entry.fixedLabel', 'Date fixe : {date}', { date: formatHolidayDate(e.date) });
    } else if (t.toLowerCase().includes('annual')) {
        const recurringDate = new Date(2000, Number(e.month) - 1, Number(e.day));
        const date = new Intl.DateTimeFormat(holidayLocale(), { day: 'numeric', month: 'long' }).format(recurringDate);
        return holidayText('holidays.entry.annualLabel', 'Annuel : {date}', { date });
    } else if (t.toLowerCase().includes('weekly')) {
        return holidayText('holidays.entry.weeklyLabel', 'Hebdomadaire : {weekday}', { weekday: weekdays[e.weekday] || e.weekday });
    } else {
        const nth = e.nth === -1 ? holidayText('holidays.nth.last', 'dernier') : e.nth;
        const mon = e.month
            ? `/${new Intl.DateTimeFormat(holidayLocale(), { month: 'long' }).format(new Date(2000, Number(e.month) - 1, 1))}`
            : '';
        return holidayText('holidays.entry.nthLabel', 'Nième : {nth} {weekday}{month}', {
            nth, weekday: weekdays[e.weekday] || e.weekday, month: mon
        });
    }
}

function addEntryFromForm() {
    if (!hasHolidays) { showError(holidayText('holidays.error.noneAssociated', 'Ce scheduler n\'a pas de holidays associés')); return; }
    const type = document.getElementById('entryType').value;
    const date = document.getElementById('entryDate').value;
    const month = parseInt(document.getElementById('entryMonth').value || '0', 10);
    const day = parseInt(document.getElementById('entryDay').value || '0', 10);
    const weekday = parseInt(document.getElementById('entryWeekday').value || '0', 10);
    const nth = parseInt(document.getElementById('entryNth').value || '0', 10);

    let obj = null;
    if (type === 'fixedDate') {
        if (!date) { showError(holidayText('holidays.error.selectDate', 'Veuillez sélectionner une date')); return; }
        obj = { type: 'fixedDate', date: date };
    } else if (type === 'annual') {
        if (!month || !day) { showError(holidayText('holidays.error.monthDay', 'Veuillez remplir mois et jour')); return; }
        obj = { type: 'annual', month: month, day: day };
    } else if (type === 'weekly') {
        obj = { type: 'weekly', weekday: weekday };
    } else if (type === 'nthWeekday') {
        if (!nth || isNaN(nth)) { showError(holidayText('holidays.error.nth', 'Veuillez indiquer N (1..5 ou -1)')); return; }
        obj = { type: 'nthWeekday', nth: nth, weekday: weekday, month: month ? month : null };
    }
    entries.push(obj);
    // Recalculer l'ensemble des jours fériés pour le calendrier
    const expanded = expandEntriesForYear(entries, currentYear);
    holidays.clear();
    expanded.forEach(d => holidays.add(d));
    renderEntriesList();
    renderCalendar();
    clearMessages();
}

// Montrer/cacher champs du formulaire selon le type choisi
document.getElementById('entryType').addEventListener('change', (ev) => {
    const v = ev.target.value;
    document.getElementById('entryDate').style.display = v === 'fixedDate' ? 'inline-block' : 'none';
    document.getElementById('entryMonth').style.display = v === 'annual' || v === 'nthWeekday' ? 'inline-block' : 'none';
    document.getElementById('entryDay').style.display = v === 'annual' ? 'inline-block' : 'none';
    document.getElementById('entryWeekday').style.display = v === 'weekly' || v === 'nthWeekday' ? 'inline-block' : 'none';
    document.getElementById('entryNth').style.display = v === 'nthWeekday' ? 'inline-block' : 'none';
});

// Développer les entrées pour une année donnée (implémentation côté client miroir de la logique serveur)
function expandEntriesForYear(entriesList, year) {
    const set = new Set();
    entriesList.forEach(e => {
        const t = (e.type || '').toString().toLowerCase();
        if (t === 'fixeddate' || t === 'fixeddate' || t === 'fixed') {
            if (e.date) {
                const dYear = (new Date(e.date)).getFullYear();
                if (dYear === year) set.add(e.date);
            }
        } else if (t === 'annual') {
            const m = parseInt(e.month,10); const d = parseInt(e.day,10);
            try { 
                const dt = new Date(year, m-1, d); 
                if (dt.getFullYear()===year) {
                    const dateStr = `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, '0')}-${String(dt.getDate()).padStart(2, '0')}`;
                    set.add(dateStr);
                }
            } catch(_){ }
        } else if (t === 'weekly') {
            const wd = parseInt(e.weekday,10); // 0=Lundi, 1=Mardi, ..., 6=Dimanche
            // it\u00e9rer tous les jours de l'ann\u00e9e
            let dt = new Date(year,0,1);
            while (dt.getFullYear()===year) {
                const jsWd = (dt.getDay()+6)%7; // Convertir getDay (0=dim) en 0=lun
                if (jsWd === wd) {
                    const dateStr = `${dt.getFullYear()}-${String(dt.getMonth() + 1).padStart(2, '0')}-${String(dt.getDate()).padStart(2, '0')}`;
                    set.add(dateStr);
                }
                dt.setDate(dt.getDate()+1);
            }
        } else if (t === 'nthweekday' || t === 'nthweekday') {
            const nth = parseInt(e.nth,10);
            const wd = parseInt(e.weekday,10); // 0=Lundi, ..., 6=Dimanche
            const months = e.month ? [parseInt(e.month,10)] : Array.from({length:12},(_,i)=>i+1);
            months.forEach(m => {
                let occ = [];
                let dt = new Date(year, m-1, 1);
                while (dt.getMonth() === m-1 && dt.getFullYear()===year) {
                    const jsWd = (dt.getDay()+6)%7; // Convertir getDay (0=dim) en 0=lun
                    if (jsWd === wd) occ.push(new Date(dt));
                    dt.setDate(dt.getDate()+1);
                }
                if (nth === -1) {
                    if (occ.length>0) {
                        const lastDay = occ[occ.length-1];
                        const dateStr = `${lastDay.getFullYear()}-${String(lastDay.getMonth() + 1).padStart(2, '0')}-${String(lastDay.getDate()).padStart(2, '0')}`;
                        set.add(dateStr);
                    }
                } else if (nth>=1) {
                    const idx = nth-1;
                    if (idx < occ.length) {
                        const day = occ[idx];
                        const dateStr = `${day.getFullYear()}-${String(day.getMonth() + 1).padStart(2, '0')}-${String(day.getDate()).padStart(2, '0')}`;
                        set.add(dateStr);
                    }
                }
            });
        }
    });
    return set;
}

// Changer l'année
function changeYear(delta) {
    currentYear += delta;
    document.getElementById('currentYear').textContent = currentYear;
    // Recalculer les jours f\u00e9ri\u00e9s depuis les entr\u00e9es pour l'ann\u00e9e nouvellement s\u00e9lectionn\u00e9e
    holidays.clear();
    if (entries && entries.length) {
        const expanded = expandEntriesForYear(entries, currentYear);
        expanded.forEach(d => holidays.add(d));
    }
    renderCalendar();
}

// Toggle un jour férié
function toggleHoliday(dateStr) {
    if (!hasHolidays) return;
    // Un clic sur le calendrier doit se traduire par une entrée "date fixe" dans `entries`,
    // seul tableau réellement envoyé à saveHolidays() : sans ça, `holidays` (utilisé
    // uniquement pour l'affichage) était perdu au clic sur "Sauvegarder".
    if (holidays.has(dateStr)) {
        holidays.delete(dateStr);
        const idx = entries.findIndex(e => e.type === 'fixedDate' && e.date === dateStr);
        if (idx !== -1) entries.splice(idx, 1);
    } else {
        holidays.add(dateStr);
        if (!entries.some(e => e.type === 'fixedDate' && e.date === dateStr)) {
            entries.push({ type: 'fixedDate', date: dateStr });
        }
    }
    renderEntriesList();
    renderCalendar();
}

// Afficher le calendrier
function renderCalendar() {
    const calendar = document.getElementById('calendar');
    calendar.innerHTML = '';

    const today = new Date();
    // Utiliser la date locale au lieu de toISOString() qui convertit en UTC
    const todayStr = `${today.getFullYear()}-${String(today.getMonth() + 1).padStart(2, '0')}-${String(today.getDate()).padStart(2, '0')}`;

    for (let month = 0; month < 12; month++) {
        const monthCard = document.createElement('div');
        monthCard.className = 'month-card';

        const monthHeader = document.createElement('div');
        monthHeader.className = 'month-header';
        monthHeader.textContent = holidayMonths()[month];
        monthCard.appendChild(monthHeader);

        const weekdays = document.createElement('div');
        weekdays.className = 'weekdays';
        holidayWeekdayAbbreviations().forEach(name => {
            const weekday = document.createElement('div');
            weekday.className = 'weekday';
            weekday.textContent = name;
            weekdays.appendChild(weekday);
        });
        monthCard.appendChild(weekdays);

        const days = document.createElement('div');
        days.className = 'days';

        const firstDay = new Date(currentYear, month, 1);
        const lastDay = new Date(currentYear, month + 1, 0);
        const startDayOfWeek = (firstDay.getDay() + 6) % 7; // Lundi = 0

        // Jours vides avant le début du mois
        for (let i = 0; i < startDayOfWeek; i++) {
            const emptyDay = document.createElement('div');
            emptyDay.className = 'day empty';
            days.appendChild(emptyDay);
        }

        // Jours du mois
        for (let day = 1; day <= lastDay.getDate(); day++) {
            const date = new Date(currentYear, month, day);
            // Utiliser la date locale au lieu de toISOString()
            const dateStr = `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
            const dayOfWeek = (date.getDay() + 6) % 7;

            const dayEl = document.createElement('div');
            dayEl.className = 'day';
            dayEl.textContent = day;
            
            if (dayOfWeek >= 5) {
                dayEl.classList.add('weekend');
            }
            
            if (holidays.has(dateStr)) {
                dayEl.classList.add('holiday');
            }
            
            if (dateStr === todayStr) {
                dayEl.classList.add('today');
            }
            
            dayEl.onclick = () => toggleHoliday(dateStr);
            days.appendChild(dayEl);
        }

        monthCard.appendChild(days);
        calendar.appendChild(monthCard);
    }

    document.getElementById('holidayCount').textContent = holidays.size;
}

// Afficher un message d'erreur
function showError(message) {
    const errorDiv = document.getElementById('errorMessage');
    errorDiv.innerHTML = `<div class="error">${message}</div>`;
}

// Afficher un message d'information
function showInfo(message) {
    const infoDiv = document.getElementById('infoMessage');
    infoDiv.innerHTML = `<div class="info-message">${message}</div>`;
}

// Effacer les messages
function clearMessages() {
    document.getElementById('errorMessage').innerHTML = '';
    document.getElementById('infoMessage').innerHTML = '';
}

// Initialisation
// Vérifie le droit "schedulers.view" avant tout rendu : sans lui, la page serait à moitié
// vide (sélecteur/calendrier mais aucune donnée accessible), on bloque donc l'accès entièrement.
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
                    <h1 style="margin-bottom:12px;">Accès refusé</h1>
                    <p style="color:#666;">Vous n'avez pas le droit de visualiser les StateSchedulers
                        (droit requis : <code>schedulers.view</code>). Contactez un administrateur
                        si vous pensez que c'est une erreur.</p>
                    <p style="margin-top:20px;"><a href="/">Retour à l'accueil</a></p>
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

    document.getElementById('currentYear').textContent = currentYear;
    setHolidaysControlsEnabled(false); // Pas de scheduler sélectionné au départ
    await loadConfig();
    await loadSchedulers();
});
