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
// Page d'administration Droits & Utilisateurs (web/admin/rights.html)

let allUsers = [];
let allProfiles = [];
let allCustomRights = [];
let allBuiltinRights = []; // [{module, rights: [{id, action, description}]}]

let editingUsername = null;   // null = création, sinon username en cours d'édition
let editingProfileName = null;
let editingCustomRightName = null;

let deleteTarget = null;          // { type: 'user'|'profile'|'customRight', id, name }
let resetPasswordTarget = null;   // username

function tr(key, fallback, params) {
    return window.InstantServiceI18n?.tr(key, params || {}, fallback) ?? fallback;
}

// Vérifie une réponse fetch : si échec, affiche la bannière d'erreur fixe en bas de l'écran
// (message adapté 401/403/autre, cf. /common/error-banner.js) puis stoppe l'appelant.
// Généralisable à n'importe quelle autre page en incluant error-banner.js + ce helper.
async function checkResponse(r) {
    if (!r.ok) {
        if (window.InstantServiceErrorBanner) {
            await window.InstantServiceErrorBanner.handleApiError(r);
        }
        throw new Error('request failed');
    }
    return r;
}

document.addEventListener('DOMContentLoaded', () => {
    if (window.InstantServiceI18n) {
        const selector = window.InstantServiceI18n.createLanguageSelector();
        selector.className = 'rights-language-selector';
        document.getElementById('navbar-actions').append(selector);
    }
    window.addEventListener('instantservice:languagechange', () => {
        renderUsers();
        renderProfiles();
        renderCustomRights();
        renderBuiltinRights();
        refreshOpenedForms();
    });
    window.InstantServiceAuthWidget?.mount('#navbar-actions');
    setupTabs();
    setupUserForm();
    setupProfileForm();
    setupCustomRightForm();
    setupDeleteModal();
    setupResetPasswordModal();
    loadAll();
});

async function loadAll() {
    await Promise.all([loadBuiltinRights(), loadCustomRights(), loadProfiles(), loadUsers()]);
}

// ── Tabs ─────────────────────────────────────────────────────────────────────
function setupTabs() {
    document.querySelectorAll('.tab-btn').forEach(btn => {
        btn.addEventListener('click', () => {
            document.querySelectorAll('.tab-btn').forEach(b => b.classList.remove('active'));
            document.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
            btn.classList.add('active');
            document.getElementById('tab-' + btn.dataset.tab).classList.add('active');
        });
    });
}

// ── Utilisateurs ─────────────────────────────────────────────────────────────
async function loadUsers() {
    try {
        const r = await fetch('/api/admin/users');
        await checkResponse(r);
        allUsers = await r.json();
        renderUsers();
    } catch {
        document.getElementById('users-tbody').innerHTML = `<tr><td colspan="5" class="loading-state">${escapeHtml(tr('rights.loadingError', 'Erreur de chargement'))}</td></tr>`;
    }
}

function renderUsers() {
    const tbody = document.getElementById('users-tbody');
    if (allUsers.length === 0) {
        tbody.innerHTML = `<tr><td colspan="5" class="loading-state">${escapeHtml(tr('rights.noUsers', 'Aucun utilisateur'))}</td></tr>`;
        return;
    }
    tbody.innerHTML = allUsers.map(u => `
        <tr>
            <td>${escapeHtml(u.username)}</td>
            <td>${renderChips(u.profiles, [])}</td>
            <td class="${u.active ? 'status-active' : 'status-inactive'}">${u.active ? escapeHtml(tr('rights.activeValue', 'Actif')) : escapeHtml(tr('rights.inactiveValue', 'Inactif'))}</td>
            <td>${u.totp_enabled ? escapeHtml(tr('rights.enabled', 'Activé')) : '—'}</td>
            <td>
                <button class="link-btn" onclick="startEditUser('${escapeHtml(u.username)}')">${escapeHtml(tr('rights.edit', 'Modifier'))}</button> ·
                <button class="link-btn" onclick="showResetPassword('${escapeHtml(u.username)}')">${escapeHtml(tr('rights.password', 'Mot de passe'))}</button> ·
                <button class="link-btn" onclick="showDeleteUser('${escapeHtml(u.username)}')">${escapeHtml(tr('rights.delete', 'Supprimer'))}</button>
            </td>
        </tr>
    `).join('');
}

function setupUserForm() {
    document.getElementById('btn-revoke-persistent').addEventListener('click', revokePersistent);
    document.getElementById('btn-new-user').addEventListener('click', () => openUserForm(null));
    document.getElementById('btn-cancel-user').addEventListener('click', closeUserForm);
    document.getElementById('btn-save-user').addEventListener('click', saveUser);
}

function openUserForm(username) {
    editingUsername = username;
    const user = username ? allUsers.find(u => u.username === username) : null;
    document.getElementById('btn-revoke-persistent').style.display = user ? '' : 'none';
    document.getElementById('user-form').style.display = 'flex';
    document.getElementById('user-username-input').value = user ? user.username : '';
    document.getElementById('user-username-input').disabled = !!user;
    document.getElementById('user-password-input').value = '';
    document.getElementById('user-password-input').style.display = user ? 'none' : '';
    document.getElementById('user-password-input').placeholder = user ? '' : tr('rights.passwordPlaceholder', 'Mot de passe *');
    document.getElementById('btn-save-user').textContent = user ? tr('rights.save', 'Enregistrer') : tr('rights.create', 'Créer');

    const checklist = document.getElementById('user-profiles-checklist');
    if (allProfiles.length === 0) {
        checklist.innerHTML = `<span class="checklist-empty">${escapeHtml(tr('rights.noProfilesDefined', 'Aucun profil défini'))}</span>`;
    } else {
        const selected = new Set(user ? user.profiles : []);
        checklist.innerHTML = allProfiles.map(p => `
            <label><input type="checkbox" value="${escapeHtml(p.name)}" ${selected.has(p.name) ? 'checked' : ''}> ${escapeHtml(p.name)}</label>
        `).join('');
    }
}

function startEditUser(username) {
    openUserForm(username);
}

async function revokePersistent() {
    const username = editingUsername;
    const button = document.getElementById('btn-revoke-persistent');
    if (!username || button.disabled) return;
    button.disabled = true;
    try {
        if (!await window.uiConfirm({
            key: 'rights.confirmRevokePersistent',
            fallback: 'Déconnecter toutes les connexions persistantes de ce compte, sans retirer son droit ?',
        })) return;
        const response = await fetch(`/api/admin/users/${encodeURIComponent(username)}/revoke_persistent`, { method: 'POST' });
        await checkResponse(response);
        await window.uiAlert({
            key: 'rights.persistentRevoked',
            fallback: 'Les connexions persistantes ont été révoquées.',
        });
    } catch (error) {
        if (error.message !== 'request failed') {
            const message = tr('rights.revokeNetworkError', 'Révocation impossible : serveur injoignable.');
            window.InstantServiceErrorBanner.show(message);
        }
    } finally {
        button.disabled = false;
    }
}

function closeUserForm() {
    editingUsername = null;
    document.getElementById('user-form').style.display = 'none';
    document.getElementById('user-username-input').disabled = false;
    document.getElementById('user-password-input').style.display = '';
}

async function saveUser() {
    const username = document.getElementById('user-username-input').value.trim();
    const password = document.getElementById('user-password-input').value;
    const profiles = [...document.querySelectorAll('#user-profiles-checklist input:checked')].map(i => i.value);

    if (!editingUsername && (!username || !password)) {
        window.InstantServiceErrorBanner.show(tr('rights.usernamePasswordRequired', "Nom d'utilisateur et mot de passe requis"));
        return;
    }

    try {
        let r;
        if (editingUsername) {
            r = await fetch(`/api/admin/users/${encodeURIComponent(editingUsername)}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ profiles }),
            });
        } else {
            r = await fetch('/api/admin/users', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ username, password, profiles }),
            });
        }
        await checkResponse(r);
        closeUserForm();
        await loadUsers();
    } catch {
        // erreur déjà affichée par la bannière fixe (checkResponse)
    }
}

function showResetPassword(username) {
    resetPasswordTarget = username;
    document.getElementById('reset-password-target-name').textContent = username;
    document.getElementById('reset-password-input').value = '';
    document.getElementById('reset-password-modal').classList.add('show');
}

function setupResetPasswordModal() {
    document.getElementById('cancel-reset-password').addEventListener('click', () => {
        resetPasswordTarget = null;
        document.getElementById('reset-password-modal').classList.remove('show');
    });
    document.getElementById('confirm-reset-password').addEventListener('click', async () => {
        const newPassword = document.getElementById('reset-password-input').value;
        if (!newPassword) { window.InstantServiceErrorBanner.show(tr('rights.passwordRequired', 'Mot de passe requis')); return; }
        try {
            const r = await fetch(`/api/admin/users/${encodeURIComponent(resetPasswordTarget)}/reset_password`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ new_password: newPassword }),
            });
            await checkResponse(r);
            document.getElementById('reset-password-modal').classList.remove('show');
            resetPasswordTarget = null;
        } catch {
            // erreur déjà affichée par la bannière fixe (checkResponse)
        }
    });
}

function showDeleteUser(username) {
    deleteTarget = { type: 'user', id: username, name: username };
    document.getElementById('delete-target-name').textContent = username;
    document.getElementById('delete-modal').classList.add('show');
}

// ── Profils ──────────────────────────────────────────────────────────────────
async function loadProfiles() {
    try {
        const r = await fetch('/api/admin/profiles');
        await checkResponse(r);
        allProfiles = await r.json();
        renderProfiles();
    } catch {
        document.getElementById('profiles-list').innerHTML = `<div class="loading-state">${escapeHtml(tr('rights.loadingError', 'Erreur de chargement'))}</div>`;
    }
}

function renderProfiles() {
    const container = document.getElementById('profiles-list');
    if (allProfiles.length === 0) {
        container.innerHTML = `<div class="loading-state">${escapeHtml(tr('rights.noProfiles', 'Aucun profil — créez-en un pour commencer'))}</div>`;
        return;
    }
    container.innerHTML = allProfiles.map(p => `
        <div class="profile-card">
            <div class="profile-card-header">
                <div>
                    <div class="profile-name">${escapeHtml(p.name)}</div>
                    <div class="profile-desc">${escapeHtml(p.description || '')}</div>
                </div>
                <div class="profile-actions">
                    <button class="btn btn-cancel btn-sm" onclick="startEditProfile('${escapeHtml(p.name)}')">${escapeHtml(tr('rights.edit', 'Modifier'))}</button>
                    <button class="btn btn-danger btn-sm" onclick="showDeleteProfile('${escapeHtml(p.name)}')">${escapeHtml(tr('rights.delete', 'Supprimer'))}</button>
                </div>
            </div>
            <div class="rights-chips">
                ${(p.builtin_rights || []).map(id => `<span class="rights-chip">${escapeHtml(id)}</span>`).join('')}
                ${(p.custom_rights || []).map(name => `<span class="rights-chip custom">${escapeHtml(name)}</span>`).join('')}
                ${(p.builtin_rights || []).length === 0 && (p.custom_rights || []).length === 0 ? `<span class="checklist-empty">${escapeHtml(tr('rights.noGrantedRights', 'Aucun droit accordé'))}</span>` : ''}
            </div>
        </div>
    `).join('');
}

function setupProfileForm() {
    document.getElementById('btn-new-profile').addEventListener('click', () => openProfileForm(null));
    document.getElementById('btn-cancel-profile').addEventListener('click', closeProfileForm);
    document.getElementById('btn-save-profile').addEventListener('click', saveProfile);
}

function openProfileForm(name) {
    editingProfileName = name;
    const profile = name ? allProfiles.find(p => p.name === name) : null;
    document.getElementById('profile-form').style.display = 'flex';
    document.getElementById('profile-name-input').value = profile ? profile.name : '';
    document.getElementById('profile-name-input').disabled = !!profile;
    document.getElementById('profile-desc-input').value = profile ? (profile.description || '') : '';
    document.getElementById('btn-save-profile').textContent = profile ? tr('rights.save', 'Enregistrer') : tr('rights.create', 'Créer');

    const selectedBuiltin = new Set(profile ? profile.builtin_rights : []);
    const builtinChecklist = document.getElementById('profile-builtin-checklist');
    builtinChecklist.innerHTML = allBuiltinRights.length === 0
        ? `<span class="checklist-empty">${escapeHtml(tr('rights.noBuiltinRights', 'Aucun droit builtin'))}</span>`
        : allBuiltinRights.map(group => `
            <div class="rights-checklist-group">
                <div class="rights-checklist-group-title">${escapeHtml(group.module)}</div>
                <div class="rights-checklist">
                    ${group.rights.map(r => `
                        <label><input type="checkbox" value="${escapeHtml(r.id)}" ${selectedBuiltin.has(r.id) ? 'checked' : ''}> <span class="right-action" title="${escapeHtml(r.id)}">${escapeHtml(r.action)}</span>${r.description ? `<span class="right-desc">${escapeHtml(r.description)}</span>` : ''}</label>
                    `).join('')}
                </div>
            </div>
        `).join('');

    const selectedCustom = new Set(profile ? profile.custom_rights : []);
    const customChecklist = document.getElementById('profile-custom-checklist');
    customChecklist.innerHTML = allCustomRights.length === 0
        ? `<span class="checklist-empty">${escapeHtml(tr('rights.noCustomRightDefined', 'Aucun droit personnalisé défini'))}</span>`
        : allCustomRights.map(r => `
            <label><input type="checkbox" value="${escapeHtml(r.name)}" ${selectedCustom.has(r.name) ? 'checked' : ''}> <span title="${escapeHtml(r.name)}">${escapeHtml(r.name)}</span></label>
        `).join('');
}

function startEditProfile(name) {
    openProfileForm(name);
}

function closeProfileForm() {
    editingProfileName = null;
    document.getElementById('profile-form').style.display = 'none';
    document.getElementById('profile-name-input').disabled = false;
}

async function saveProfile() {
    const name = document.getElementById('profile-name-input').value.trim();
    const description = document.getElementById('profile-desc-input').value.trim();
    const builtin_rights = [...document.querySelectorAll('#profile-builtin-checklist input:checked')].map(i => i.value);
    const custom_rights = [...document.querySelectorAll('#profile-custom-checklist input:checked')].map(i => i.value);

    if (!editingProfileName && !name) {
        window.InstantServiceErrorBanner.show(tr('rights.profileNameRequired', 'Le nom du profil est requis'));
        return;
    }

    try {
        let r;
        if (editingProfileName) {
            r = await fetch(`/api/admin/profiles/${encodeURIComponent(editingProfileName)}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ description, builtin_rights, custom_rights }),
            });
        } else {
            r = await fetch('/api/admin/profiles', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ name, description, builtin_rights, custom_rights }),
            });
        }
        await checkResponse(r);
        closeProfileForm();
        await loadProfiles();
    } catch {
        // erreur déjà affichée par la bannière fixe (checkResponse)
    }
}

function showDeleteProfile(name) {
    deleteTarget = { type: 'profile', id: name, name };
    document.getElementById('delete-target-name').textContent = name;
    document.getElementById('delete-modal').classList.add('show');
}

// ── Droits personnalisés ─────────────────────────────────────────────────────
async function loadCustomRights() {
    try {
        const r = await fetch('/api/admin/rights/custom');
        await checkResponse(r);
        allCustomRights = await r.json();
        renderCustomRights();
    } catch {
        document.getElementById('custom-rights-tbody').innerHTML = `<tr><td colspan="3" class="loading-state">${escapeHtml(tr('rights.loadingError', 'Erreur de chargement'))}</td></tr>`;
    }
}

function renderCustomRights() {
    const tbody = document.getElementById('custom-rights-tbody');
    if (allCustomRights.length === 0) {
        tbody.innerHTML = `<tr><td colspan="3" class="loading-state">${escapeHtml(tr('rights.noCustomRights', 'Aucun droit personnalisé'))}</td></tr>`;
        return;
    }
    tbody.innerHTML = allCustomRights.map(r => `
        <tr>
            <td>${escapeHtml(r.name)}</td>
            <td>${escapeHtml(r.description || '')}</td>
            <td>
                <button class="link-btn" onclick="startEditCustomRight('${escapeHtml(r.name)}')">${escapeHtml(tr('rights.edit', 'Modifier'))}</button> ·
                <button class="link-btn" onclick="showDeleteCustomRight('${escapeHtml(r.name)}')">${escapeHtml(tr('rights.delete', 'Supprimer'))}</button>
            </td>
        </tr>
    `).join('');
}

function setupCustomRightForm() {
    document.getElementById('btn-new-custom-right').addEventListener('click', () => openCustomRightForm(null));
    document.getElementById('btn-cancel-custom-right').addEventListener('click', closeCustomRightForm);
    document.getElementById('btn-save-custom-right').addEventListener('click', saveCustomRight);
}

function openCustomRightForm(name) {
    editingCustomRightName = name;
    const right = name ? allCustomRights.find(r => r.name === name) : null;
    document.getElementById('custom-right-form').style.display = 'flex';
    document.getElementById('custom-right-name-input').value = right ? right.name : '';
    document.getElementById('custom-right-name-input').disabled = !!right;
    document.getElementById('custom-right-desc-input').value = right ? (right.description || '') : '';
    document.getElementById('btn-save-custom-right').textContent = right ? tr('rights.save', 'Enregistrer') : tr('rights.create', 'Créer');
}

function startEditCustomRight(name) {
    openCustomRightForm(name);
}

function closeCustomRightForm() {
    editingCustomRightName = null;
    document.getElementById('custom-right-form').style.display = 'none';
    document.getElementById('custom-right-name-input').disabled = false;
}

async function saveCustomRight() {
    const name = document.getElementById('custom-right-name-input').value.trim();
    const description = document.getElementById('custom-right-desc-input').value.trim();

    if (!editingCustomRightName && !name) {
        window.InstantServiceErrorBanner.show(tr('rights.rightNameRequired', 'Le nom du droit est requis'));
        return;
    }

    try {
        let r;
        if (editingCustomRightName) {
            r = await fetch(`/api/admin/rights/custom/${encodeURIComponent(editingCustomRightName)}`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ description }),
            });
        } else {
            r = await fetch('/api/admin/rights/custom', {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ name, description }),
            });
        }
        await checkResponse(r);
        closeCustomRightForm();
        await loadCustomRights();
    } catch {
        // erreur déjà affichée par la bannière fixe (checkResponse)
    }
}

function showDeleteCustomRight(name) {
    deleteTarget = { type: 'customRight', id: name, name };
    document.getElementById('delete-target-name').textContent = name;
    document.getElementById('delete-modal').classList.add('show');
}

// ── Catalogue builtin (lecture seule) ───────────────────────────────────────
async function loadBuiltinRights() {
    try {
        const r = await fetch('/api/admin/rights/builtin');
        await checkResponse(r);
        allBuiltinRights = await r.json();
        renderBuiltinRights();
    } catch {
        document.getElementById('builtin-rights-list').innerHTML = `<div class="loading-state">${escapeHtml(tr('rights.loadingError', 'Erreur de chargement'))}</div>`;
    }
}

function renderBuiltinRights() {
    const container = document.getElementById('builtin-rights-list');
    if (allBuiltinRights.length === 0) {
        container.innerHTML = `<div class="loading-state">${escapeHtml(tr('rights.noBuiltinCatalogEntry', 'Aucun droit builtin'))}</div>`;
        return;
    }
    container.innerHTML = allBuiltinRights.map(group => `
        <div class="builtin-module-group">
            <div class="builtin-module-title">${escapeHtml(group.module)}</div>
            <div>${group.rights.map(r => `<span class="builtin-action-id" title="${escapeHtml(r.description || '')}">${escapeHtml(r.id)}</span>`).join('')}</div>
        </div>
    `).join('');
}

// ── Modale suppression (générique) ──────────────────────────────────────────
function setupDeleteModal() {
    document.getElementById('cancel-delete').addEventListener('click', hideDeleteModal);
    document.getElementById('confirm-delete').addEventListener('click', confirmDelete);
    document.getElementById('delete-modal').addEventListener('click', e => {
        if (e.target.id === 'delete-modal') hideDeleteModal();
    });
}

function hideDeleteModal() {
    deleteTarget = null;
    document.getElementById('delete-modal').classList.remove('show');
}

async function confirmDelete() {
    if (!deleteTarget) return;
    try {
        if (deleteTarget.type === 'user') {
            const r = await fetch(`/api/admin/users/${encodeURIComponent(deleteTarget.id)}`, { method: 'DELETE' });
            await checkResponse(r);
            await loadUsers();
        } else if (deleteTarget.type === 'profile') {
            const r = await fetch(`/api/admin/profiles/${encodeURIComponent(deleteTarget.id)}`, { method: 'DELETE' });
            await checkResponse(r);
            await loadProfiles();
        } else if (deleteTarget.type === 'customRight') {
            const r = await fetch(`/api/admin/rights/custom/${encodeURIComponent(deleteTarget.id)}`, { method: 'DELETE' });
            await checkResponse(r);
            await loadCustomRights();
        }
        hideDeleteModal();
    } catch {
        hideDeleteModal();
    }
}

// ── Helpers ──────────────────────────────────────────────────────────────────
function renderChips(items) {
    if (!items || items.length === 0) return '<span class="checklist-empty">—</span>';
    return items.map(i => `<span class="rights-chip">${escapeHtml(i)}</span>`).join(' ');
}

function refreshOpenedForms() {
    if (document.getElementById('user-form').style.display !== 'none') {
        openUserForm(editingUsername);
    }
    if (document.getElementById('profile-form').style.display !== 'none') {
        openProfileForm(editingProfileName);
    }
    if (document.getElementById('custom-right-form').style.display !== 'none') {
        openCustomRightForm(editingCustomRightName);
    }
}

function escapeHtml(text) {
    const d = document.createElement('div');
    d.textContent = String(text);
    return d.innerHTML;
}
