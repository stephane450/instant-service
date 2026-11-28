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
/**
 * Panneau de gestion de la bibliothèque dans project/code/
 * CRUD + cases a cocher pour le chargement au demarrage
 */
const SERVER_URL_FILES = window.location.origin;

let codeFilesPanelOpen = false;

// Dirty bit
window.currentCodeFile = null;
let currentCodeFile = null;
let codeFileDirty = false;

function markDirty() {
    if (!currentCodeFile) return;
    codeFileDirty = true;
    const el = document.getElementById('current-file');
    if (el) el.textContent = currentCodeFile + ' *';
}

function clearDirty() {
    codeFileDirty = false;
    currentCodeFile = null;
    window.currentCodeFile = null;
    const el = document.getElementById('current-file');
    if (el) el.textContent = 'context';
}

function guardDirty(action) {
    if (codeFileDirty && currentCodeFile) {
        return uiConfirm({
            key: 'editor.dialog.discardFile', params: { filename: currentCodeFile, action },
            fallback: 'Le fichier "{filename}" contient des modifications non enregistrées.\n{action} ? Les modifications seront perdues.'
        });
    }
    if (window._currentEditedElement && window.editorAPI && window.editorAPI.getValue() !== window._deployedCode) {
        return uiConfirm({
            key: 'editor.template.discard',
            fallback: 'Des modifications ne sont pas déployées. Les abandonner ?',
        });
    }
    return Promise.resolve(true);
}

// Exposer globalement
window.markDirty = markDirty;
window.clearDirty = clearDirty;
window.guardDirty = guardDirty;

// Helper pour synchroniser depuis l'extérieur
window.code_files_js_updateCurrentFile = function(filename, dirty) {
    currentCodeFile = filename;
    codeFileDirty = dirty;
};

// Ouvrir / fermer le panneau
function openCodeFilesPanel() {
    codeFilesPanelOpen = true;
    document.getElementById('code-files-overlay').style.display = 'flex';
    loadCodeFilesList();
}

function closeCodeFilesPanel() {
    codeFilesPanelOpen = false;
    document.getElementById('code-files-overlay').style.display = 'none';
}

// Charger la liste
async function loadCodeFilesList() {
    const list = document.getElementById('code-files-list');
    if (list) {
        list.innerHTML = '<div class="cf-loading">Chargement...</div>';
    }
    
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code');
        await window.checkApiResponse(resp);
        const files = await resp.json();
        
        // Mettre à jour l'overlay
        if (list) {
            renderCodeFilesList(files);
        }
        
        // Mettre à jour le TreeView
        if (window.treeView && window.treeView.data) {
            window.treeView.data.files = files.map(f => ({
                filename: f.filename,
                loadAtStartup: f.active_on_startup || false
            }));
            window.treeView.render();
        }
    } catch (e) {
        console.error('Erreur chargement bibliothèque:', e);
        if (list) {
            list.innerHTML = '<div class="cf-error">Erreur : ' + e.message + '</div>';
        }
    }
}

function renderCodeFilesList(files) {
    const list = document.getElementById('code-files-list');
    list.innerHTML = '';
    if (!files.length) {
        list.innerHTML = '<div class="cf-empty">Aucun fichier .is dans project/code/</div>';
        return;
    }
    files.forEach(function(f) {
        const item = document.createElement('div');
        item.className = 'cf-item' + (currentCodeFile === f.filename ? ' cf-item-active' : '');
        item.dataset.filename = f.filename;

        const checkbox = document.createElement('input');
        checkbox.type = 'checkbox';
        checkbox.checked = f.active_on_startup;
        checkbox.title = 'Activer au demarrage';
        checkbox.className = 'cf-checkbox';
        checkbox.addEventListener('change', async function() {
            await setCodeFileActive(f.filename, checkbox.checked);
        });

        const name = document.createElement('span');
        name.className = 'cf-filename';
        name.textContent = f.filename;
        name.title = 'Ouvrir dans editeur';
        name.addEventListener('click', async function() {
            if (!await guardDirty({ key: 'editor.dialog.openAnotherFile', fallback: 'Ouvrir un autre fichier' })) return;
            openCodeFileInEditor(f.filename);
        });

        const delBtn = document.createElement('button');
        delBtn.className = 'cf-delete-btn';
        delBtn.title = 'Supprimer';
        delBtn.innerHTML = '&#x1F5D1;';
        delBtn.addEventListener('click', async function(e) {
            e.stopPropagation();
            await confirmDeleteCodeFile(f.filename);
        });

        item.appendChild(checkbox);
        item.appendChild(name);
        item.appendChild(delBtn);
        list.appendChild(item);
    });
}

// Creer un nouveau fichier
async function createNewCodeFile() {
    if (!await guardDirty({ key: 'editor.dialog.createFile', fallback: 'Créer un nouveau fichier' })) return;
    const input = document.getElementById('cf-new-filename');
    let filename = input.value.trim();
    if (!filename) return;
    if (!filename.endsWith('.is')) filename += '.is';
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code/' + encodeURIComponent(filename), {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ content: '' })
        });
        await window.checkApiResponse(resp);
        const data = await resp.json();
        if (data.success) {
            input.value = '';
            await loadCodeFilesList();
            openCodeFileInEditor(filename);
        } else {
            await uiAlert({ key: 'editor.dialog.error', params: { error: data.error || { key: 'editor.dialog.unknownError', fallback: 'Erreur inconnue' } }, fallback: 'Erreur : {error}' });
        }
    } catch (e) {
        await uiAlert({ key: 'editor.dialog.networkError', params: { error: e.message }, fallback: 'Erreur de communication : {error}' });
    }
}

// Ouvrir un fichier dans l editeur
async function openCodeFileInEditor(filename) {
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code/' + encodeURIComponent(filename));
        await window.checkApiResponse(resp);
        const data = await resp.json();
        if (data.content !== undefined) {
            if (window.closeSectionTableIfOpen) window.closeSectionTableIfOpen();
            if (window.closeTemplateEditorIfOpen) window.closeTemplateEditorIfOpen();
            window._currentEditedElement = null;
            currentCodeFile = filename;
            window.currentCodeFile = filename;
            codeFileDirty = false;
            if (window.editorAPI && window.editorAPI.setValue) {
                window.editorAPI.setValue(data.content);
            }
            const el = document.getElementById('current-file');
            if (el) el.textContent = filename;
            closeCodeFilesPanel();
        } else {
            await uiAlert({ key: 'editor.dialog.error', params: { error: data.error || { key: 'editor.dialog.unknownError', fallback: 'Erreur inconnue' } }, fallback: 'Erreur : {error}' });
        }
    } catch (e) {
        await uiAlert({ key: 'editor.dialog.networkError', params: { error: e.message }, fallback: 'Erreur de communication : {error}' });
    }
}

// Sauvegarder le fichier courant
async function saveCurrentCodeFile() {
    if (!currentCodeFile) return false;
    const content = (window.editorAPI && window.editorAPI.getValue) ? window.editorAPI.getValue() : '';
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code/' + encodeURIComponent(currentCodeFile), {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ content: content })
        });
        await window.checkApiResponse(resp);
        const data = await resp.json();
        if (data.success) { clearDirty(); return true; }
        return false;
    } catch (e) { return false; }
}

// Exposer globalement
window.saveCurrentCodeFile = saveCurrentCodeFile;

// Activer / desactiver au demarrage
async function setCodeFileActive(filename, active) {
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code/' + encodeURIComponent(filename) + '/active', {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ active: active })
        });
        await window.checkApiResponse(resp);
    } catch (e) { await uiAlert({ key: 'editor.dialog.networkError', params: { error: e.message }, fallback: 'Erreur de communication : {error}' }); }
}

// Supprimer un fichier
async function confirmDeleteCodeFile(filename) {
    if (!await uiConfirm({ key: 'editor.dialog.deleteFile', params: { filename }, fallback: 'Supprimer le fichier "{filename}" ?' })) return;
    await deleteCodeFile(filename);
}

async function deleteCodeFile(filename) {
    try {
        const resp = await fetch(SERVER_URL_FILES + '/api/code/' + encodeURIComponent(filename), { method: 'DELETE' });
        await window.checkApiResponse(resp);
        const data = await resp.json();
        if (data.success) {
            if (currentCodeFile === filename) {
                currentCodeFile = null;
                window.currentCodeFile = null;
                codeFileDirty = false;
                const el = document.getElementById('current-file');
                if (el) el.textContent = 'context';
            }
            await loadCodeFilesList();
        } else {
            await uiAlert({ key: 'editor.dialog.error', params: { error: data.error || { key: 'editor.dialog.unknownError', fallback: 'Erreur inconnue' } }, fallback: 'Erreur : {error}' });
        }
    } catch (e) { await uiAlert({ key: 'editor.dialog.networkError', params: { error: e.message }, fallback: 'Erreur de communication : {error}' }); }
}

// Init
document.addEventListener('DOMContentLoaded', function() {
    // Label initial
    const el = document.getElementById('current-file');
    if (el && !currentCodeFile) el.textContent = 'context';

    const openBtn = document.getElementById('open-code-files-btn');
    if (openBtn) openBtn.addEventListener('click', openCodeFilesPanel);

    const overlay = document.getElementById('code-files-overlay');
    if (overlay) {
        overlay.addEventListener('click', function(e) {
            if (e.target === overlay) closeCodeFilesPanel();
        });
    }
    const closeBtn = document.getElementById('cf-close-btn');
    if (closeBtn) closeBtn.addEventListener('click', closeCodeFilesPanel);

    const createBtn = document.getElementById('cf-create-btn');
    if (createBtn) createBtn.addEventListener('click', createNewCodeFile);
    const newInput = document.getElementById('cf-new-filename');
    if (newInput) newInput.addEventListener('keydown', function(e) {
        if (e.key === 'Enter') createNewCodeFile();
    });
});
