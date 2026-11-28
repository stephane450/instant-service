/**
 * Vue table d'une section globale : remplace l'éditeur Monaco (dans le même panneau) par
 * une liste d'instances (Nom/Type) + une palette de propriétés éditable (natives, et
 * références vers d'autres instances globales via liste déroulante, ex.
 * StateScheduler.holidays -> Holidays). Permet aussi d'ajouter/supprimer une instance.
 *
 * Les modifications ne sont PAS envoyées directement au serveur : elles régénèrent le code
 * source de la section (via /api/context/preview_section_changes, pure prévisualisation)
 * et l'injectent dans le buffer Monaco caché. C'est le bouton "Exécuter" existant de la
 * toolbar qui applique réellement le changement — exactement comme pour du code tapé à la
 * main, avec la même analyse d'impact et la même persistance sur disque.
 *
 * Pour annuler les modifications en attente : rouvrir la vue table depuis l'arbre
 * réinitialise tout (pas de bouton "annuler" dédié).
 */

let sectionTableCurrentSection = null;
let sectionTableSelectedInstance = null;
let sectionTablePendingChanges = {}; // { instanceName: { field: value } }
let sectionTablePendingAdds = [];    // [{ name, template }]
let sectionTablePendingRemoves = new Set();

function sectionTableText(key, fallback, params = {}) {
    return window.InstantServiceI18n
        ? window.InstantServiceI18n.tr(key, params, fallback)
        : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

function updateSectionTableTitle() {
    const titleEl = document.getElementById('editor-panel-title');
    if (!titleEl) return;
    titleEl.textContent = sectionTableCurrentSection
        ? sectionTableText('editor.section.title', 'Section (vue tableau) — {name}', { name: sectionTableCurrentSection })
        : sectionTableText('editor.section.newTitle', 'Nouvelle section');
}

function refreshSectionTableLanguage() {
    const view = getSectionTableView();
    if (!view || view.style.display === 'none') return;

    const active = document.activeElement;
    const activeState = active && view.contains(active) && active.id ? {
        id: active.id,
        value: active.value,
        checked: active.checked,
        selectionStart: active.selectionStart,
        selectionEnd: active.selectionEnd,
    } : null;

    updateSectionTableTitle();
    renderSectionTable();

    if (activeState) {
        const replacement = document.getElementById(activeState.id);
        if (replacement) {
            if ('value' in replacement) replacement.value = activeState.value;
            if ('checked' in replacement) replacement.checked = activeState.checked;
            replacement.focus();
            if (activeState.selectionStart !== null && activeState.selectionStart !== undefined) {
                try { replacement.setSelectionRange(activeState.selectionStart, activeState.selectionEnd); } catch {}
            }
        }
    }
}

if (window.InstantServiceI18n) {
    window.addEventListener('instantservice:languagechange', refreshSectionTableLanguage);
}

function getSectionTableView() {
    return document.getElementById('section-table-view');
}

/**
 * Ouvre la vue table pour une section globale (déclenché depuis le menu contextuel ou le
 * clic sur une section de l'arbre). Bascule à l'intérieur du même panneau que Monaco (pas de
 * modal). `sectionName` peut être `null`/omis pour créer une nouvelle section : la vue
 * affiche alors un champ de saisie du nom au lieu du tableau, tant qu'aucun nom n'est confirmé.
 */
async function openSectionTable(sectionName = null) {
    const guardMessage = sectionName
        ? { key: 'editor.section.guardShow', params: { name: sectionName }, fallback: 'Afficher la section "{name}" en tableau' }
        : { key: 'editor.section.guardCreate', fallback: 'Créer une nouvelle section' };
    if (typeof guardDirty === 'function' && !(await guardDirty(guardMessage))) return;

    // Charge le code actuel de la section dans Monaco (caché) AVANT de positionner l'état de
    // la vue table : loadSourceCode() appelle elle-même closeSectionTableIfOpen() (garde
    // générique anti-état-périmé), ce qui réinitialiserait sectionTableCurrentSection à null
    // si la vue table était déjà affichée et qu'on l'appelait après l'avoir positionné (bug :
    // rouvrir une section depuis l'arbre pendant que le tableau est déjà ouvert retombait sur
    // la vue de création de section). C'est ce que "Voir le code" montrera tant qu'aucune
    // modification n'a été faite, et la base sur laquelle les modifications seront
    // prévisualisées/exécutées. Rien à charger pour une section nouvelle.
    if (sectionName && window.loadSourceCode) {
        await window.loadSourceCode('global', sectionName);
    }

    if (window.closeTemplateEditorIfOpen) window.closeTemplateEditorIfOpen();
    sectionTableCurrentSection = sectionName;
    sectionTableSelectedInstance = null;
    sectionTablePendingChanges = {};
    sectionTablePendingAdds = [];
    sectionTablePendingRemoves = new Set();

    document.getElementById('editor').style.display = 'none';
    const view = getSectionTableView();
    view.style.display = 'flex';

    updateSectionTableTitle();

    renderSectionTable();
}

/**
 * Appelé après une exécution réussie du bouton "Exécuter" (voir editor.js) : les
 * ajouts/suppressions/modifications en attente de la vue table ont été réellement appliqués
 * au contexte. On réinitialise entièrement la vue table (comme si on venait de la rouvrir
 * depuis l'arbre) plutôt que de simplement vider l'état en attente, pour éviter tout autre
 * résidu (buffer Monaco caché, instance sélectionnée, etc.) en plus des ajouts en double.
 * Ne fait rien si la vue table n'est pas actuellement ouverte sur une section.
 */
async function onSectionTableExecuted() {
    if (!sectionTableCurrentSection) return;
    if (getSectionTableView().style.display === 'none') return;
    await openSectionTable(sectionTableCurrentSection);
}

/** Revient à la vue code Monaco (le buffer contient déjà le code à jour, patché ou non). */
function closeSectionTable() {
    document.getElementById('editor').style.display = '';
    getSectionTableView().style.display = 'none';
    const titleEl = document.getElementById('editor-panel-title');
    if (titleEl) titleEl.textContent = sectionTableText('editor.panel.codeTitle', 'Code Instant Service');
    sectionTableCurrentSection = null;
    sectionTableSelectedInstance = null;
    sectionTablePendingChanges = {};
    sectionTablePendingAdds = [];
    sectionTablePendingRemoves = new Set();
}

/** Ferme la vue table si elle est actuellement affichée (utilisé avant d'afficher autre chose que Monaco). */
function closeSectionTableIfOpen() {
    const view = getSectionTableView();
    if (view && view.style.display !== 'none') {
        closeSectionTable();
    }
}

/** Instances effectivement affichées : existantes - suppressions en attente + ajouts en attente. */
function effectiveInstances() {
    const section = (window.treeView && window.treeView.data.sections || []).find(s => s.name === sectionTableCurrentSection);
    const existing = ((section && section.instances) || []).filter(i => !sectionTablePendingRemoves.has(i.name));
    return [...existing, ...sectionTablePendingAdds.map(a => ({ name: a.name, template: a.template, pendingAdd: true }))];
}

function availableTemplateNames() {
    const templates = (window.treeView && window.treeView.data.templates) || [];
    // StateSchedulerWrapper est un détail d'implémentation interne (type d'attribut pour un
    // autre template), pas un type à instancier directement dans une section globale.
    return templates.map(t => t.name).filter(name => name !== 'StateSchedulerWrapper')
        .sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true }));
}

function renderSectionTable() {
    const view = getSectionTableView();

    if (!sectionTableCurrentSection) {
        view.innerHTML = `
            <div class="st-header">
                <button id="st-view-code-btn" class="st-header-btn">&larr; ${sectionTableText('editor.section.viewCode', 'Voir le code')}</button>
                <span class="st-hint">${sectionTableText('editor.section.newHint', 'Saisissez un nom de section pour commencer.')}</span>
            </div>
            <div class="st-body">
                <div class="st-new-section">
                    <input id="st-new-section-name" type="text" placeholder="nom_de_la_section" autocomplete="off">
                    <button id="st-new-section-btn">${sectionTableText('editor.section.create', 'Créer')}</button>
                    <span class="st-prop-status" id="st-new-section-status"></span>
                </div>
            </div>
        `;
        view.querySelector('#st-view-code-btn').addEventListener('click', closeSectionTable);
        const nameInput = view.querySelector('#st-new-section-name');
        const confirmName = () => confirmNewSectionName(nameInput.value.trim());
        view.querySelector('#st-new-section-btn').addEventListener('click', confirmName);
        nameInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') confirmName(); });
        nameInput.focus();
        return;
    }

    const instances = effectiveInstances();

    view.innerHTML = `
        <div class="st-header">
            <button id="st-view-code-btn" class="st-header-btn">&larr; ${sectionTableText('editor.section.viewCode', 'Voir le code')}</button>
            <span class="st-hint">${sectionTableText('editor.section.tableHint', 'Modifiez, ajoutez ou supprimez des instances, puis cliquez sur "Déployer" dans la barre d\'outils pour appliquer.')}</span>
        </div>
        <div class="st-body">
            <div id="st-instance-list">
                <table class="st-table">
                    <thead><tr><th>${sectionTableText('editor.section.name', 'Nom')}</th><th>${sectionTableText('editor.section.type', 'Type')}</th><th></th></tr></thead>
                    <tbody>
                        ${instances.map(i => `
                            <tr class="st-row ${sectionTableSelectedInstance === i.name ? 'selected' : ''}" data-instance-name="${i.name}">
                                <td>${i.name}${sectionTablePendingChanges[i.name] || i.pendingAdd ? ` <span class="st-pending-dot" title="${sectionTableText('editor.section.pending', 'Modification en attente')}">&#9679;</span>` : ''}</td>
                                <td>${i.template}</td>
                                <td><button class="st-row-delete" data-instance-name="${i.name}" title="${sectionTableText('editor.section.delete', 'Supprimer')}">&times;</button></td>
                            </tr>
                        `).join('')}
                        <tr class="st-row-new">
                            <td><input id="st-new-name" type="text" placeholder="${sectionTableText('editor.section.newInstancePlaceholder', 'nouvelle instance...')}" autocomplete="off"></td>
                            <td>
                                <select id="st-new-template">
                                    ${availableTemplateNames().map(t => `<option value="${t}">${t}</option>`).join('')}
                                </select>
                            </td>
                            <td><button id="st-new-add-btn" title="${sectionTableText('editor.section.add', 'Ajouter')}">+</button></td>
                        </tr>
                    </tbody>
                </table>
            </div>
            <div id="st-properties-panel">
                <div class="st-properties-placeholder">${sectionTableText('editor.section.selectInstance', 'Sélectionnez une instance pour voir ses propriétés.')}</div>
            </div>
        </div>
    `;

    view.querySelector('#st-view-code-btn').addEventListener('click', closeSectionTable);

    view.querySelectorAll('.st-row').forEach(row => {
        row.addEventListener('click', (e) => {
            if (e.target.closest('.st-row-delete')) return;
            selectSectionTableInstance(row.getAttribute('data-instance-name'));
        });
    });
    view.querySelectorAll('.st-row-delete').forEach(btn => {
        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            removeInstanceInline(btn.getAttribute('data-instance-name'));
        });
    });

    const nameInput = view.querySelector('#st-new-name');
    const addBtn = view.querySelector('#st-new-add-btn');
    const triggerAdd = () => addInstanceInline(nameInput.value.trim(), view.querySelector('#st-new-template').value);
    addBtn.addEventListener('click', triggerAdd);
    nameInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') triggerAdd(); });
}

/** Confirme le nom d'une nouvelle section (saisi inline) et bascule vers le tableau normal. */
function confirmNewSectionName(name) {
    const statusEl = document.getElementById('st-new-section-status');
    if (!name) return;
    const alreadyExists = (window.treeView && window.treeView.data.sections || []).some(s => s.name === name);
    if (alreadyExists) {
        if (statusEl) { statusEl.textContent = sectionTableText('editor.section.nameExists', 'Ce nom existe déjà'); statusEl.className = 'st-prop-status error'; }
        return;
    }
    sectionTableCurrentSection = name;
    updateSectionTableTitle();
    window._currentEditedElement = { kind: 'global', name };
    renderSectionTable();
}

function addInstanceInline(name, template) {
    if (!name || !template) return;
    if (effectiveInstances().some(i => i.name === name)) {
        return; // nom déjà utilisé dans la section (silencieux, pas de modal)
    }
    sectionTablePendingAdds.push({ name, template });
    renderSectionTable();
    recomputePreview();
}

function removeInstanceInline(name) {
    const wasPendingAdd = sectionTablePendingAdds.some(a => a.name === name);
    sectionTablePendingAdds = sectionTablePendingAdds.filter(a => a.name !== name);
    if (!wasPendingAdd) sectionTablePendingRemoves.add(name);
    delete sectionTablePendingChanges[name];
    if (sectionTableSelectedInstance === name) {
        sectionTableSelectedInstance = null;
    }
    renderSectionTable();
    if (!wasPendingAdd) recomputePreview();
}

/** Toutes les instances globales (toutes sections confondues), pour peupler les listes de références. */
function allGlobalInstances() {
    const sections = (window.treeView && window.treeView.data.sections) || [];
    const result = [];
    for (const section of sections) {
        for (const inst of section.instances || []) {
            result.push({ name: inst.name, template: inst.template, section: section.name });
        }
    }
    return result;
}

async function selectSectionTableInstance(instanceName) {
    sectionTableSelectedInstance = instanceName;
    document.querySelectorAll('.st-row').forEach(r => r.classList.toggle('selected', r.getAttribute('data-instance-name') === instanceName));

    const view = getSectionTableView();
    const propsPanel = view.querySelector('#st-properties-panel');

    const pendingAdd = sectionTablePendingAdds.find(a => a.name === instanceName);
    if (pendingAdd) {
        propsPanel.innerHTML = `<div class="st-properties-placeholder">${sectionTableText('editor.section.pendingInstance', 'Instance pas encore créée : cliquez sur "Exécuter" pour pouvoir éditer ses propriétés.')}</div>`;
        return;
    }

    propsPanel.innerHTML = `<div class="st-properties-placeholder">${sectionTableText('editor.section.loading', 'Chargement...')}</div>`;
    try {
        const url = `${SERVER_URL}/api/context/instance_properties?section=${encodeURIComponent(sectionTableCurrentSection)}&name=${encodeURIComponent(instanceName)}`;
        const response = await fetch(url);
        await window.checkApiResponse(response);
        const properties = await response.json();
        // Superpose les modifications déjà en attente pour cette instance sur les valeurs lues.
        const pending = sectionTablePendingChanges[instanceName] || {};
        for (const prop of properties) {
            if (Object.prototype.hasOwnProperty.call(pending, prop.name)) {
                prop.value = pending[prop.name];
            }
        }
        renderSectionTableProperties(instanceName, properties);
    } catch (err) {
        propsPanel.innerHTML = `<div class="st-properties-placeholder">${sectionTableText('editor.references.error', 'Erreur: {message}', { message: err.message })}</div>`;
    }
}

function renderSectionTableProperties(instanceName, properties) {
    const view = getSectionTableView();
    const propsPanel = view.querySelector('#st-properties-panel');

    if (properties.length === 0) {
        propsPanel.innerHTML = `<div class="st-properties-placeholder">${sectionTableText('editor.section.noEditableProperties', '"{name}" n\'a aucune propriété éditable.', { name: instanceName })}</div>`;
        return;
    }

    const rows = properties.map(prop => {
        const fieldId = `st-prop-${prop.name}`;
        let control;
        if (!prop.settable) {
            control = `<span class="st-prop-readonly">${prop.value ?? ''}</span>`;
        } else if (prop.kind === 'reference') {
            const candidates = allGlobalInstances().filter(i => i.template === prop.target_template);
            const options = candidates.map(c => `<option value="${c.name}" ${c.name === prop.value ? 'selected' : ''}>${c.name}</option>`).join('');
            control = `<select id="${fieldId}" data-field="${prop.name}" data-kind="reference">
                <option value="">${sectionTableText('editor.section.noReference', '-- aucune --')}</option>
                ${options}
            </select>`;
        } else if (prop.field_type === 'bool') {
            control = `<input type="checkbox" id="${fieldId}" data-field="${prop.name}" data-kind="native" data-type="bool" ${prop.value ? 'checked' : ''}>`;
        } else if (prop.field_type === 'int' || prop.field_type === 'float') {
            control = `<input type="number" id="${fieldId}" data-field="${prop.name}" data-kind="native" data-type="${prop.field_type}" value="${prop.value ?? ''}" ${prop.field_type === 'float' ? 'step="any"' : ''}>`;
        } else {
            control = `<input type="text" id="${fieldId}" data-field="${prop.name}" data-kind="native" data-type="string" value="${prop.value ?? ''}">`;
        }

        return `
            <div class="st-prop-row">
                <label for="${fieldId}">${prop.name} <span class="st-prop-type">${prop.kind === 'reference' ? prop.target_template : prop.field_type}</span></label>
                ${control}
                <span class="st-prop-status" id="${fieldId}-status"></span>
            </div>
        `;
    }).join('');

    propsPanel.innerHTML = `<div class="st-properties-header">${instanceName}</div>${rows}`;

    propsPanel.querySelectorAll('[data-field]').forEach(input => {
        const eventName = input.tagName === 'SELECT' || input.type === 'checkbox' ? 'change' : 'blur';
        input.addEventListener(eventName, () => stageSectionTableProperty(instanceName, input));
    });
}

/** Enregistre une modification de propriété en attente (pas d'envoi immédiat) puis régénère l'aperçu. */
function stageSectionTableProperty(instanceName, input) {
    const field = input.getAttribute('data-field');
    const kind = input.getAttribute('data-kind');
    const type = input.getAttribute('data-type');
    const statusEl = document.getElementById(`${input.id}-status`);

    let value;
    if (kind === 'reference') {
        if (!input.value) {
            if (statusEl) { statusEl.textContent = sectionTableText('editor.section.clearReferenceUnsupported', 'Effacement non supporté'); statusEl.className = 'st-prop-status error'; }
            return;
        }
        value = input.value;
    } else if (type === 'bool') {
        value = input.checked;
    } else if (type === 'int') {
        value = parseInt(input.value, 10);
    } else if (type === 'float') {
        value = parseFloat(input.value);
    } else {
        value = input.value;
    }

    if (!sectionTablePendingChanges[instanceName]) sectionTablePendingChanges[instanceName] = {};
    sectionTablePendingChanges[instanceName][field] = value;

    const row = document.querySelector(`.st-row[data-instance-name="${instanceName}"] td`);
    if (row && !row.querySelector('.st-pending-dot')) {
        row.insertAdjacentHTML('beforeend', ` <span class="st-pending-dot" title="${sectionTableText('editor.section.pending', 'Modification en attente')}">&#9679;</span>`);
    }
    if (statusEl) { statusEl.textContent = sectionTableText('editor.section.valuePending', '● en attente'); statusEl.className = 'st-prop-status pending'; }

    recomputePreview();
}

/**
 * Régénère le code de la section (ajouts + suppressions + modifications de champs en
 * attente, tous accumulés côté client) et l'injecte dans Monaco caché. C'est le bouton
 * "Exécuter" de la toolbar qui applique réellement ce code au contexte et au disque.
 */
async function recomputePreview() {
    const add_instances = sectionTablePendingAdds.map(a => ({ name: a.name, template: a.template }));
    const remove_instances = Array.from(sectionTablePendingRemoves);
    const changes = [];
    for (const [instName, fields] of Object.entries(sectionTablePendingChanges)) {
        for (const [fieldName, fieldValue] of Object.entries(fields)) {
            changes.push({ name: instName, field: fieldName, value: fieldValue });
        }
    }

    try {
        const response = await fetch(`${SERVER_URL}/api/context/preview_section_changes`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ section: sectionTableCurrentSection, add_instances, remove_instances, changes })
        });
        if (response.ok) {
            const result = await response.json();
            if (window.editorAPI) window.editorAPI.setValue(result.code);
            window._currentEditedElement = { kind: 'global', name: sectionTableCurrentSection };
        } else {
            await window.handleApiError(response);
            const errorText = await response.text();
            console.error('Erreur de prévisualisation de la section:', errorText);
        }
    } catch (err) {
        console.error('Erreur de communication:', err.message);
    }
}

window.openSectionTable = openSectionTable;
window.closeSectionTableIfOpen = closeSectionTableIfOpen;
window.onSectionTableExecuted = onSectionTableExecuted;

