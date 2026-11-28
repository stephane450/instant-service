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
// ═══════════════════════════════════════════════════════════════════════════
// ÉDITEUR INSTANT SERVICE - Version TreeView Moderne
// ═══════════════════════════════════════════════════════════════════════════

let editor = null;
// Toujours la même origine que la page servie : suit dynamiquement config/server_config.json
// (host/port), pas besoin de dupliquer sa valeur ici.
const SERVER_URL = window.location.origin;
let currentFileName = 'Sans titre';

// Élément (kind, name) actuellement chargé dans l'éditeur, transmis au serveur pour la
// détection de renommage/suppression dans l'analyse d'impact (voir docs/internals/hot-reload-impact.md).
// Aucune analyse n'est faite ici : on se contente de mémoriser ce qu'on a chargé.
window._currentEditedElement = null;

// Instances globales du TreeView et du ContextMenu
let treeView = null;
let contextMenu = null;
let activeReferencesPanel = null;
let lastProjectErrors = '';

function editorText(key, fallback, params = {}) {
    return window.InstantServiceI18n
        ? window.InstantServiceI18n.tr(key, params, fallback)
        : fallback.replace(/\{([a-zA-Z][a-zA-Z0-9_]*)\}/g, (token, name) =>
            Object.prototype.hasOwnProperty.call(params, name) ? String(params[name]) : token);
}

window.addEventListener('instantservice:languagechange', () => {
    if (activeReferencesPanel) renderReferencesPanel(activeReferencesPanel);
});

// ═══════════════════════════════════════════════════════════════════════════
// INITIALISATION
// ═══════════════════════════════════════════════════════════════════════════

window.addEventListener('load', () => {
    setTimeout(async () => {
        if (window.initMonaco) {
            // Charger les métadonnées depuis l'API avant d'initialiser Monaco
            if (window.InstantServiceBuiltins && window.InstantServiceBuiltins.loadMetadata) {
                await window.InstantServiceBuiltins.loadMetadata();
            }
            
            const monaco = window.initMonaco();
            initEditor(monaco);
            await initTreeView();
            await loadCodeFilesList();
            startContextPolling();
            startMetadataPolling();
        }
    }, 500);
});

async function initTreeView() {
    const container = document.getElementById('context-tree');
    if (!container) return;
    
    contextMenu = new window.ContextMenu();
    treeView = new window.TreeView(container, contextMenu);
    
    // Exposer globalement pour code-files.js
    window.treeView = treeView;
}

// Exposer les fonctions globalement pour le TreeView et le ContextMenu
window.loadSourceCode = loadSourceCode;
window.openCodeFile = openCodeFile;
window.createCodeFile = createCodeFile;
window.refreshContextSnapshot = refreshContextSnapshot;
window.refreshTreeView = refreshTreeView;

function initEditor(monaco) {
    window._deployedCode = '';
    editor = monaco.editor.create(document.getElementById('editor'), {
        value: '',
        language: 'instantservice',
        theme: 'instantservice-dark',
        automaticLayout: true,
        matchBrackets: 'always',
        bracketPairColorization: {
            enabled: true
        },
        autoClosingBrackets: 'always',
        autoClosingQuotes: 'always',
    });
    window.installEditorDiagnostics(editor, monaco);

    // Dirty bit
    editor.onDidChangeModelContent(() => {
        if (!window._suppressDirty && typeof markDirty === 'function') markDirty();
        queueMicrotask(() => document.dispatchEvent(new Event('editor-assistant-buffer-change')));
    });

    // Événements pour les boutons de la toolbar
    document.getElementById('new-code-btn').addEventListener('click', () => newCodeArea());
    document.getElementById('run-btn').addEventListener('click', runCode);
    document.getElementById('restart-btn').addEventListener('click', restartContext);
    document.getElementById('clear-output-btn').addEventListener('click', () => {
        const output = document.getElementById('output');
        output.textContent = '';
        output.className = '';
    });

    // Position curseur
    editor.onDidChangeCursorPosition((e) => {
        document.getElementById('cursor-position').textContent =
            `Ln ${e.position.lineNumber}, Col ${e.position.column}`;
    });

    // API globale
    window.editorAPI = {
        setValue: (value) => {
            window._suppressDirty = true;
            editor.setValue(value);
            window._deployedCode = value;
            setTimeout(() => { window._suppressDirty = false; }, 100);
        },
        getValue: () => editor.getValue(),
        assistantDraft: () => {
            const model = editor.getModel();
            if (!model) return null;
            return {
                ...window._currentEditedElement,
                file: window.currentCodeFile,
                code: model.getValue(),
                version: model.getVersionId(),
                uri: model.uri.toString()
            };
        },
        matchesAssistantDraft: (draft) => {
            const current = window.editorAPI.assistantDraft();
            return Boolean(current && current.kind === draft.kind && current.name === draft.name
                && current.file === draft.file && current.uri === draft.uri
                && current.version === draft.version && current.code === draft.code);
        },
        focus: () => editor.focus(),
        applyAssistantEdit: (target, code) => {
            if (!window.editorAPI.matchesAssistantDraft(target)) return false;
            window.closeSectionTableIfOpen?.();
            window.closeTemplateEditorIfOpen?.();
            editor.pushUndoStop();
            editor.executeEdits('editor-assistant', [{ range: editor.getModel().getFullModelRange(), text: code }]);
            editor.pushUndoStop();
            if (typeof markDirty === 'function') markDirty();
            editor.focus();
            return true;
        },
        layout: () => editor.layout(),
        // Graphical edits are ordinary edits, not a new deployed baseline.
        replaceRange: (start, end, text) => {
            const model = editor.getModel();
            const from = model.getPositionAt(start);
            const to = model.getPositionAt(end);
            editor.executeEdits('template-editor', [{
                range: new monaco.Range(from.lineNumber, from.column, to.lineNumber, to.column), text,
            }]);
        }
    };
}

// ═══════════════════════════════════════════════════════════════════════════
// POLLING CONTEXTE
// ═══════════════════════════════════════════════════════════════════════════

function startContextPolling(intervalMs = 2000) {
    async function fetchContextSnapshot() {
        try {
            const response = await fetch(`${SERVER_URL}/api/context/snapshot`);
            await window.checkApiResponse(response);
            const snapshot = await response.json();
            updateContextPanel(snapshot);
        } catch (err) {
            console.error('Erreur contexte:', err);
        }
    }
    fetchContextSnapshot();
    setInterval(fetchContextSnapshot, intervalMs);
}

function startMetadataPolling(intervalMs = 5000) {
    async function refreshMetadata() {
        if (window.InstantServiceBuiltins && window.InstantServiceBuiltins.loadMetadata) {
            await window.InstantServiceBuiltins.loadMetadata();
        }
    }
    setInterval(refreshMetadata, intervalMs);
}

function refreshContextSnapshot() {
    return fetch(`${SERVER_URL}/api/context/snapshot`)
        .then(response => window.checkApiResponse(response).then(() => response.json()))
        .then(snapshot => updateContextPanel(snapshot))
        .catch(err => console.error('Erreur rafraîchissement contexte:', err));
}

async function refreshTreeView() {
    await loadCodeFilesList();
    await refreshContextSnapshot();
}

function updateContextPanel(snapshot) {
    if (!treeView) return;

    const projectErrors = (snapshot.errors || []).join('\n\n');
    if (projectErrors && projectErrors !== lastProjectErrors) {
        const output = document.getElementById('output');
        if (output) {
            output.className = 'error';
            window.renderEditorDiagnostic(output, projectErrors);
        }
    }
    lastProjectErrors = projectErrors;
    
    if (snapshot.error) {
        console.error('Erreur contexte:', snapshot.error);
        return;
    }

    // Les fichiers sont gérés séparément par loadCodeFilesList()
    // On met à jour UNIQUEMENT sections, templates et functions
    const data = {
        files: treeView.data.files || [], // Conserver les fichiers déjà chargés
        sections: (snapshot.global_sections || []).map(s => ({
            name: s.name,
            is_builtin: !!s.is_builtin,
            version: s.version,
            instances: (s.instances || []).map(i => ({
                name: i.name,
                template: i.template
            }))
        })),
        templates: (snapshot.templates || []).map(t => ({
            name: t.name,
            is_builtin: !!t.is_builtin,
            locked: !!t.locked,
            version: t.version
        })),
        functions: (snapshot.functions || []).map(f => ({
            name: f.name,
            is_builtin: !!f.is_builtin,
            locked: !!f.locked,
            version: f.version
        }))
    };

    treeView.updateData(data);
}

// ═══════════════════════════════════════════════════════════════════════════
// GESTION BIBLIOTHÈQUE
// ═══════════════════════════════════════════════════════════════════════════

async function loadCodeFilesList() {
    try {
        const response = await fetch(`${SERVER_URL}/api/code`);
        await window.checkApiResponse(response);
        
        const files = await response.json();
        
        if (treeView && treeView.data) {
            treeView.data.files = files.map(f => ({
                filename: f.filename,
                loadAtStartup: f.active_on_startup || false
            }));
            treeView.render();
        }
    } catch (err) {
        console.error('Erreur chargement bibliothèque:', err);
    }
}

async function openCodeFile(filename) {
    if (typeof guardDirty === 'function' && !(await guardDirty({ key: 'editor.dialog.openFile', params: { filename }, fallback: 'Ouvrir le fichier "{filename}"' }))) return;
    if (window.closeSectionTableIfOpen) window.closeSectionTableIfOpen();
    if (window.closeTemplateEditorIfOpen) window.closeTemplateEditorIfOpen();
    window._currentEditedElement = null;

    try {
        const response = await fetch(`${SERVER_URL}/api/code/${encodeURIComponent(filename)}`);
        await window.checkApiResponse(response);
        
        const result = await response.json();
        if (result.content !== undefined) {
            // Mettre à jour le fichier courant et le dirty bit
            window.currentCodeFile = filename;
            if (window.code_files_js_updateCurrentFile) {
                window.code_files_js_updateCurrentFile(filename, false);
            }
            
            if (window.editorAPI && window.editorAPI.setValue) {
                window.editorAPI.setValue(result.content);
            }
            
            // Mettre à jour l'affichage après setValue pour éviter de déclencher markDirty
            currentFileName = filename;
            const el = document.getElementById('current-file');
            if (el) el.textContent = filename;
        } else {
            await uiAlert({ key: 'editor.dialog.error', params: { error: result.error || { key: 'editor.dialog.readFailed', fallback: 'Impossible de lire le fichier' } }, fallback: 'Erreur : {error}' });
        }
    } catch (err) {
        await uiAlert({ key: 'editor.dialog.networkError', params: { error: err.message }, fallback: 'Erreur de communication : {error}' });
    }
}

async function createCodeFile(filename) {
    try {
        const response = await fetch(`${SERVER_URL}/api/code/${encodeURIComponent(filename)}`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ content: '' })
        });
        
        await window.checkApiResponse(response);
        
        const result = await response.json();
        if (result.success) {
            await loadCodeFilesList();
            await openCodeFile(filename);
        } else {
            await uiAlert({ key: 'editor.dialog.error', params: { error: result.error || { key: 'editor.dialog.createFailed', fallback: 'Impossible de créer le fichier' } }, fallback: 'Erreur : {error}' });
        }
    } catch (err) {
        await uiAlert({ key: 'editor.dialog.networkError', params: { error: err.message }, fallback: 'Erreur de communication : {error}' });
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// CHARGEMENT CODE SOURCE DEPUIS CONTEXTE
// ═══════════════════════════════════════════════════════════════════════════

async function loadSourceCode(kind, name) {
    if (typeof guardDirty === 'function' && !(await guardDirty({ key: 'editor.dialog.loadSource', params: { name }, fallback: 'Charger le code source de "{name}"' }))) return;
    if (window.closeSectionTableIfOpen) window.closeSectionTableIfOpen();
    if (window.closeTemplateEditorIfOpen) window.closeTemplateEditorIfOpen();

    try {
        const response = await fetch(`${SERVER_URL}/api/context/source_code?kind=${encodeURIComponent(kind)}&name=${encodeURIComponent(name)}`);
        const output = document.getElementById('output');
        
        if (!response.ok) {
            await window.handleApiError(response);
            output.className = 'error';
            output.textContent = `Erreur HTTP: ${response.status}\nImpossible de charger le code source.`;
            return;
        }
        
        const result = await response.json();
        if (result.success && typeof result.code === 'string') {
            window.currentCodeFile = null;
            window._currentEditedElement = { kind, name };
            if (typeof clearDirty === 'function') clearDirty();
            
            if (window.editorAPI && window.editorAPI.setValue) {
                window.editorAPI.setValue(result.code);
            }
            currentFileName = `${name} (context)`;
            updateFileName();
            document.getElementById('template-graph-btn').hidden = kind !== 'template';
            return true;
        } else {
            output.className = 'error';
            output.textContent = result.error || 'Impossible de charger le code source.';
        }
    } catch (err) {
        const output = document.getElementById('output');
        output.className = 'error';
        output.textContent = `Erreur de communication: ${err.message}`;
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// ACTIONS ÉDITEUR
// ═══════════════════════════════════════════════════════════════════════════

function updateFileName() {
    document.getElementById('current-file').textContent = currentFileName;
}

// Initialise une nouvelle zone de code vierge (détachée de tout fichier de bibliothèque),
// en confirmant l'abandon si la zone actuelle contient des modifications non déployées.
async function newCodeArea(code = '', expectedDraft = null) {
    const current = editor.getValue();
    if (current !== window._deployedCode) {
        const confirmed = await uiConfirm({
            key: 'editor.dialog.newCode',
            fallback: 'La zone de code actuelle contient des modifications non déployées.\nLes abandonner et créer une nouvelle zone de code vierge ?'
        });
        if (!confirmed) return false;
    }
    if (expectedDraft) {
        if (!window.editorAPI.applyAssistantEdit(expectedDraft, code)) return false;
    } else {
        window.closeSectionTableIfOpen?.();
        window.closeTemplateEditorIfOpen?.();
    }
    window._currentEditedElement = null;
    if (typeof clearDirty === 'function') clearDirty();

    if (expectedDraft) {
        window._deployedCode = '';
    } else {
        window.editorAPI?.setValue?.('');
    }
    window.currentCodeFile = null;
    currentFileName = 'context';
    updateFileName();

    if (code) {
        if (!expectedDraft) window.editorAPI.replaceRange(0, 0, code);
        if (typeof markDirty === 'function') markDirty();
        editor.focus();
    }
    return true;
}

async function restartContext() {
    const output = document.getElementById('output');
    const restartBtn = document.getElementById('restart-btn');
    const restartLabel = restartBtn.querySelector('span');
    function updateRestartLabel(key, fallback) {
        restartLabel.setAttribute('data-i18n', key);
        restartLabel.textContent = window.InstantServiceI18n ? window.InstantServiceI18n.tr(key, {}, fallback) : fallback;
    }

    restartBtn.disabled = true;
    updateRestartLabel('editor.toolbar.restarting', 'Relancement...');
    output.textContent = 'Relancement du contexte en cours...\n';
    output.className = '';

    try {
        const response = await fetch(`${SERVER_URL}/api/context/restart`, { method: 'POST' });
        await window.checkApiResponse(response);
        const result = await response.json();

        if (result.success) {
            output.className = result.errors.length > 0 ? 'warning' : 'success';
            output.textContent = `=== ${result.message} ===\n`;
            if (result.errors.length > 0) {
                output.textContent += '\nErreurs rencontrées :\n';
                result.errors.forEach(e => { output.textContent += `  • ${e}\n`; });
                window.renderEditorDiagnostic(output, output.textContent);
            }
        } else {
            output.className = 'error';
            window.renderEditorDiagnostic(output, `Échec du relancement :\n${result.errors.join('\n')}`);
        }
    } catch (err) {
        output.className = 'error';
        output.textContent = `Erreur de communication : ${err.message}`;
    } finally {
        restartBtn.disabled = false;
        updateRestartLabel('editor.toolbar.restart', 'Relancer');
    }
}

async function runCode() {
    if (window.EditorAssistantDiff?.isOpen()) {
        document.getElementById('editor-assistant-draft').focus();
        return;
    }
    const code = editor.getValue();
    const output = document.getElementById('output');

    output.textContent = 'Exécution en cours...\n';
    output.className = '';

    try {
        // Détecter si on édite un fichier de bibliothèque ou context.is
        const isLibraryFile = window.currentCodeFile && window.currentCodeFile !== null;
        
        if (isLibraryFile) {
            // Fichier bibliothèque : Sauvegarder puis relancer le contexte complet (pas de confirmation)
            output.textContent = `Sauvegarde de ${window.currentCodeFile}...\n`;
            
            // 1. Sauvegarder le fichier
            const saveResponse = await fetch(`${SERVER_URL}/api/code/${window.currentCodeFile}`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ content: code })
            });
            
            await window.checkApiResponse(saveResponse);
            
            output.textContent += 'Fichier sauvegardé.\nRelancement du contexte...\n';
            
            // 2. Relancer le contexte complet (bibliothèques + context.is)
            const restartResponse = await fetch(`${SERVER_URL}/api/context/restart`, {
                method: 'POST'
            });
            
            await window.checkApiResponse(restartResponse);
            const restartResult = await restartResponse.json();
            
            if (restartResult.errors && restartResult.errors.length > 0) {
                output.className = 'error';
                window.renderEditorDiagnostic(output, '=== ERREURS AU RELANCEMENT ===\n' + restartResult.errors.join('\n\n'));
            } else {
                output.className = 'success';
                output.textContent = '=== SUCCÈS ===\n';
                output.textContent += `Fichier ${window.currentCodeFile} exécuté et contexte rechargé.\n`;
                output.textContent += restartResult.message || '';
                
                // Marquer comme sauvegardé
                if (typeof clearDirty === 'function') {
                    codeFileDirty = false;
                    const el = document.getElementById('current-file');
                    if (el) el.textContent = window.currentCodeFile;
                }
                window._deployedCode = code;
            }
        } else {
            // Deploy the current draft. The discard guard belongs to navigation;
            // invoking it here would ask to abandon the very changes being deployed.

            // Analyse d'impact préalable (voir docs/internals/hot-reload-impact.md)
            // checkImpactBeforeRun appelle elle-même executeContextIs après confirmation :
            // pas de flag persistant ici, pour éviter qu'il ne s'applique par erreur à un
            // clic Exécuter ultérieur sans rapport (bug précédent).
            const impactHandled = await checkImpactBeforeRun(code);
            if (impactHandled) return; // Panneau d'impact affiché, exécution différée à la confirmation

            await executeContextIs(code);
        }
    } catch (error) {
        output.className = 'error';
        output.textContent = `Erreur de communication:\n${error.message}`;
    }
}

// ═══════════════════════════════════════════════════════════════════════════
// IMPACT DES RÉFÉRENCES CROISÉES (voir docs/internals/hot-reload-impact.md)
// ═══════════════════════════════════════════════════════════════════════════

/** Convertit un SymbolId (JSON sérialisé depuis xref.rs) en nodeId de l'arbre */
function symbolToNodeId(symbol) {
    if (symbol.Function !== undefined) return `function-${symbol.Function}`;
    if (symbol.Template !== undefined) return `template-${symbol.Template}`;
    if (symbol.Method !== undefined) return `template-${symbol.Method.template}`;
    if (symbol.GlobalInstance !== undefined) return `section-${symbol.GlobalInstance.section}`;
    return null;
}

/** Libellé lisible d'un SymbolId pour l'affichage dans le panneau d'impact */
function describeSymbol(symbol) {
    if (symbol.Function !== undefined) return editorText('editor.symbol.function', 'fonction {name}', { name: symbol.Function });
    if (symbol.Template !== undefined) return editorText('editor.symbol.template', 'template {name}', { name: symbol.Template });
    if (symbol.Method !== undefined) return editorText('editor.symbol.method', 'méthode {name}', { name: `${symbol.Method.template}.${symbol.Method.name}` });
    if (symbol.GlobalInstance !== undefined) return editorText('editor.symbol.instance', 'instance {name}', { name: `${symbol.GlobalInstance.section}.${symbol.GlobalInstance.name}` });
    return editorText('editor.symbol.unknown', 'symbole inconnu');
}

/**
 * Appelle /api/preview et, si des référents existent, affiche le panneau d'impact
 * au lieu d'exécuter directement. Retourne true si l'exécution doit être différée.
 */
async function checkImpactBeforeRun(code) {
    const impactPanel = document.getElementById('impact-panel');
    activeReferencesPanel = null;
    try {
        const response = await fetch(`${SERVER_URL}/api/preview`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                code,
                allow_redefinitions: true,
                original_kind: window._currentEditedElement?.kind || null,
                original_name: window._currentEditedElement?.name || null,
            })
        });
        if (!response.ok) {
            // En cas d'échec d'authentification/droits, avertir tout de suite (sinon /api/run
            // échouera de toute façon avec la même cause) ; sinon on laisse /api/run remonter l'erreur.
            if (response.status === 401 || response.status === 403) {
                await window.handleApiError(response);
            }
            return false;
        }
        const result = await response.json();
        const impact = result.impact || [];

        if (impact.length === 0) {
            impactPanel.style.display = 'none';
            treeView?.setImpactedNodes(new Map());
            return false;
        }

        // Construire la carte nodeId -> nombre de référents, pour les badges d'arbre
        const nodeCounts = new Map();
        impact.forEach(entry => {
            entry.referrers.forEach(ref => {
                const nodeId = symbolToNodeId(ref.from);
                if (nodeId) nodeCounts.set(nodeId, (nodeCounts.get(nodeId) || 0) + 1);
            });
        });
        treeView?.setImpactedNodes(nodeCounts);

        // Rendu du panneau d'impact
        let html = `<div class="impact-title"><img src="img/refresh.svg" class="impact-icon" alt=""> ${editorText('editor.impact.runTitle', 'Exécution refusée : {count} symbole(s) supprimé(s) ou renommé(s) sont encore référencés. Supprimez ou corrigez ces références avant de réessayer.', { count: impact.length })}</div>`;
        impact.forEach(entry => {
            html += `<div class="impact-entry"><span class="impact-symbol">${describeSymbol(entry.changed_symbol)}</span> — ${editorText('editor.impact.referencedBy', 'référencé par :')} `;
            const seen = new Set();
            entry.referrers.forEach(ref => {
                const label = describeSymbol(ref.from);
                if (seen.has(label)) return;
                seen.add(label);
                const nodeId = symbolToNodeId(ref.from);
                html += `<span class="impact-referrer" data-node-id="${nodeId || ''}">${label}</span>`;
            });
            html += `</div>`;
        });
        html += `<div class="impact-actions">
            <button id="impact-cancel-btn">${editorText('editor.impact.cancel', 'Annuler')}</button>
        </div>`;
        impactPanel.innerHTML = html;
        impactPanel.style.display = 'block';

        impactPanel.querySelectorAll('.impact-referrer').forEach(el => {
            el.addEventListener('click', () => {
                const nodeId = el.getAttribute('data-node-id');
                if (nodeId && treeView) {
                    treeView.selectNode(nodeId);
                    const node = treeView.contentEl.querySelector(`[data-node-id="${nodeId}"]`);
                    if (node) treeView.handleNodeDoubleClick(node.getAttribute('data-node-type'), node.getAttribute('data-node-name'), node);
                }
            });
        });
        document.getElementById('impact-cancel-btn').addEventListener('click', () => {
            impactPanel.style.display = 'none';
            treeView?.setImpactedNodes(new Map());
        });

        return true;
    } catch (err) {
        console.error('Erreur analyse d\'impact:', err);
        return false; // On ne bloque pas l'exécution si l'analyse d'impact échoue
    }
}

/** Exécute réellement le code de context.is (hot reload), sans re-vérifier l'impact */
async function executeContextIs(code) {
    const output = document.getElementById('output');
    try {
        const allowRedefinitions = document.getElementById('allow-redefinitions')?.checked || false;

        const response = await fetch(`${SERVER_URL}/api/run`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                code,
                allow_redefinitions: allowRedefinitions,
                original_kind: window._currentEditedElement?.kind || null,
                original_name: window._currentEditedElement?.name || null,
            })
        });

        if (!response.ok) {
            await window.checkApiResponse(response);
        }
        const result = await response.json();

        // Debug: afficher la réponse complète dans la console
        console.log('Réponse /api/run:', result);

        if (result.error) {
            // Il y a une erreur explicite
            output.className = 'error';
            window.renderEditorDiagnostic(output, '=== ERREUR ===\n' + result.error);
        } else if (result.success) {
            // Succès
            output.className = 'success';
            output.textContent = '=== SUCCÈS ===\n';
            output.textContent += 'Code exécuté et contexte rechargé.\n';
            window._deployedCode = code;
            if (result.output && result.output.trim()) {
                output.textContent += '\n=== SORTIE ===\n' + result.output;
            }
            if (result.execution_time_ms) {
                output.textContent += `\nTemps: ${result.execution_time_ms.toFixed(2)} ms`;
            }
            if (result.redefinitions) {
                output.textContent += '\n\n=== REDÉFINITIONS ===\n';
                if (result.redefinitions.templates?.length) {
                    output.textContent += 'Templates: ' + result.redefinitions.templates.map(t => t.name).join(', ') + '\n';
                }
                if (result.redefinitions.functions?.length) {
                    output.textContent += 'Fonctions: ' + result.redefinitions.functions.map(f => f.name).join(', ') + '\n';
                }
            }

            // La vue table (si ouverte) a des ajouts/suppressions/modifications qui viennent
            // d'être réellement appliqués : rafraîchir l'arbre puis réinitialiser entièrement
            // la vue table, sinon une instance déjà ajoutée réapparaît en double au prochain
            // ajout (état en attente jamais vidé).
            if (window.refreshTreeView) {
                await window.refreshTreeView();
            }
            if (window.onSectionTableExecuted) {
                await window.onSectionTableExecuted();
            }
            if (window.onTemplateEditorExecuted) await window.onTemplateEditorExecuted();
        } else {
            // Cas ambigu - afficher toute l'info disponible
            output.className = 'warning';
            output.textContent = '=== AVERTISSEMENT ===\n';
            output.textContent += 'Statut: ' + (result.success ? 'succès' : 'échec') + '\n';
            if (result.output) output.textContent += '\n' + result.output;
            if (result.message) output.textContent += '\n' + result.message;
            output.textContent += '\n\n(Voir console pour détails complets)';
        }
    } catch (error) {
        output.className = 'error';
        output.textContent = `Erreur de communication:\n${error.message}`;
    }
}

/**
 * Vérifie l'impact d'une suppression complète (section/template/fonction — pas juste une
 * redéfinition) avant de l'appliquer réellement. Réutilise le panneau d'impact du hot
 * reload : POST /api/preview avec un code vide détecte que le symbole d'origine
 * (original_kind/original_name) a disparu du code soumis (voir xref::compute_impact).
 * `performDelete` est appelé une fois l'impact confirmé (ou absent).
 */
async function checkImpactBeforeDelete(kind, name, performDelete) {
    const impactPanel = document.getElementById('impact-panel');
    activeReferencesPanel = null;
    try {
        const response = await fetch(`${SERVER_URL}/api/preview`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                code: '',
                allow_redefinitions: true,
                original_kind: kind,
                original_name: name,
            })
        });
        const result = response.ok ? await response.json() : {};
        if (response.status === 401 || response.status === 403) {
            await window.handleApiError(response);
            return;
        }
        const impact = result.impact || [];

        if (impact.length === 0) {
            impactPanel.style.display = 'none';
            treeView?.setImpactedNodes(new Map());
            await performDelete();
            return;
        }

        const nodeCounts = new Map();
        impact.forEach(entry => {
            entry.referrers.forEach(ref => {
                const nodeId = symbolToNodeId(ref.from);
                if (nodeId) nodeCounts.set(nodeId, (nodeCounts.get(nodeId) || 0) + 1);
            });
        });
        treeView?.setImpactedNodes(nodeCounts);

        let html = `<div class="impact-title"><img src="img/refresh.svg" class="impact-icon" alt=""> ${editorText('editor.impact.deleteTitle', 'Suppression refusée : "{name}" est encore référencé. Supprimez ou corrigez ses références avant de réessayer.', { name })}</div>`;
        impact.forEach(entry => {
            html += `<div class="impact-entry"><span class="impact-symbol">${describeSymbol(entry.changed_symbol)}</span> — ${editorText('editor.impact.referencedBy', 'référencé par :')} `;
            const seen = new Set();
            entry.referrers.forEach(ref => {
                const label = describeSymbol(ref.from);
                if (seen.has(label)) return;
                seen.add(label);
                const nodeId = symbolToNodeId(ref.from);
                html += `<span class="impact-referrer" data-node-id="${nodeId || ''}">${label}</span>`;
            });
            html += `</div>`;
        });
        html += `<div class="impact-actions">
            <button id="impact-cancel-btn">${editorText('editor.impact.cancel', 'Annuler')}</button>
        </div>`;
        impactPanel.innerHTML = html;
        impactPanel.style.display = 'block';

        impactPanel.querySelectorAll('.impact-referrer').forEach(el => {
            el.addEventListener('click', () => {
                const nodeId = el.getAttribute('data-node-id');
                if (nodeId && treeView) {
                    treeView.selectNode(nodeId);
                    const node = treeView.contentEl.querySelector(`[data-node-id="${nodeId}"]`);
                    if (node) treeView.handleNodeDoubleClick(node.getAttribute('data-node-type'), node.getAttribute('data-node-name'), node);
                }
            });
        });
        document.getElementById('impact-cancel-btn').addEventListener('click', () => {
            impactPanel.style.display = 'none';
            treeView?.setImpactedNodes(new Map());
        });
    } catch (err) {
        const output = document.getElementById('output');
        output.className = 'error';
        output.textContent = `Erreur d'analyse d'impact: ${err.message}`;
    }
}

/** Supprime réellement une section globale côté serveur (après validation de l'impact). */
window.deleteGlobalSection = async function deleteGlobalSection(sectionName) {
    const output = document.getElementById('output');
    try {
        const response = await fetch(`${SERVER_URL}/api/context/section/${encodeURIComponent(sectionName)}`, { method: 'DELETE' });
        if (response.ok) {
            const result = await response.json();
            output.className = 'success';
            output.textContent = result.message;
            if (window.closeSectionTableIfOpen) window.closeSectionTableIfOpen();
            if (window.closeTemplateEditorIfOpen) window.closeTemplateEditorIfOpen();
            if (window.refreshContextSnapshot) window.refreshContextSnapshot();
        } else {
            await window.handleApiError(response);
            const errorText = await response.text();
            output.className = 'error';
            output.textContent = errorText || 'Impossible de supprimer la section.';
        }
    } catch (err) {
        output.className = 'error';
        output.textContent = `Erreur de communication: ${err.message}`;
    }
};

window.checkImpactBeforeDelete = checkImpactBeforeDelete;

/**
 * Affiche les référents actuels d'un symbole (« Rechercher les références », indépendant
 * du hot reload — voir docs/internals/find-references.md). Réutilise le panneau d'impact
 * et les helpers symbolToNodeId/describeSymbol déjà utilisés pour l'analyse d'impact.
 */
function renderReferencesPanel(state) {
    const impactPanel = document.getElementById('impact-panel');
    impactPanel.style.display = 'block';
    impactPanel.dataset.panelKind = 'references';

    const closeBtnHtml = `<div class="impact-actions"><button id="refs-close-btn">${editorText('editor.references.close', 'Fermer')}</button></div>`;
    if (state.status === 'loading') {
        impactPanel.innerHTML = `<div class="impact-title">${editorText('editor.references.searching', 'Recherche des références...')}</div>`;
        return;
    }
    if (state.status === 'error') {
        impactPanel.innerHTML = `<div class="impact-title">${editorText('editor.references.error', 'Erreur : {message}', { message: state.error })}</div>${closeBtnHtml}`;
    } else if (!state.result.success) {
        impactPanel.innerHTML = `<div class="impact-title">${editorText('editor.references.error', 'Erreur : {message}', { message: state.result.error || editorText('editor.references.invalidRequest', 'requête invalide') })}</div>${closeBtnHtml}`;
    } else if (!state.result.references || state.result.references.length === 0) {
        impactPanel.innerHTML = `<div class="impact-title">${editorText('editor.references.noneFound', 'Aucune référence trouvée pour "{name}".', { name: state.name })}</div>${closeBtnHtml}`;
    } else {
        let html = `<div class="impact-title"><img src="img/search.svg" class="impact-icon" alt=""> ${editorText('editor.references.count', '{count} référence(s) à "{name}"', { count: state.result.references.length, name: state.name })}</div>`;
        const seen = new Set();
        state.result.references.forEach(ref => {
            const label = describeSymbol(ref.from);
            if (seen.has(label)) return;
            seen.add(label);
            const nodeId = symbolToNodeId(ref.from);
            html += `<div class="impact-entry"><span class="impact-referrer" data-node-id="${nodeId || ''}">${label}</span></div>`;
        });
        impactPanel.innerHTML = html + closeBtnHtml;

        impactPanel.querySelectorAll('.impact-referrer').forEach(el => {
            el.addEventListener('click', () => {
                const nodeId = el.getAttribute('data-node-id');
                if (nodeId && treeView) {
                    treeView.selectNode(nodeId);
                    const node = treeView.contentEl.querySelector(`[data-node-id="${nodeId}"]`);
                    if (node) treeView.handleNodeDoubleClick(node.getAttribute('data-node-type'), node.getAttribute('data-node-name'), node);
                }
            });
        });
    }

    document.getElementById('refs-close-btn')?.addEventListener('click', () => {
        activeReferencesPanel = null;
        impactPanel.style.display = 'none';
    });
}

window.showReferencesPanel = async function showReferencesPanel(kind, name, section) {
    const state = { kind, name, section, status: 'loading', result: null, error: null };
    activeReferencesPanel = state;
    renderReferencesPanel(state);

    try {
        const params = new URLSearchParams({ kind, name });
        if (section) params.set('section', section);
        const response = await fetch(`${SERVER_URL}/api/context/references?${params}`);
        await window.checkApiResponse(response);
        state.result = await response.json();
        state.status = 'result';
    } catch (err) {
        state.status = 'error';
        state.error = err.message;
    }
    if (activeReferencesPanel === state) renderReferencesPanel(state);
};

/**
 * Commit explicite d'une nouvelle version archivée (voir docs/internals/versioning.md) :
 * jamais déclenché automatiquement par un hot reload, uniquement via cette action.
 */
window.commitVersion = async function commitVersion(kind, name, comment) {
    const output = document.getElementById('output');
    try {
        const response = await fetch(`${SERVER_URL}/api/context/commit-version`, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ kind, name, comment: comment || null })
        });
        await window.checkApiResponse(response);
        const result = await response.json();
        if (result.success) {
            output.className = 'success';
            output.textContent = `=== VERSION CRÉÉE ===\nv${result.version.version} de "${name}" archivée${comment ? ` (« ${comment} »)` : ''}.`;
            if (window.refreshContextSnapshot) window.refreshContextSnapshot();
        } else {
            output.className = 'error';
            output.textContent = `=== ERREUR ===\n${result.error || 'Impossible de créer la version.'}`;
        }
    } catch (err) {
        output.className = 'error';
        output.textContent = `Erreur de communication:\n${err.message}`;
    }
};

// ═══════════════════════════════════════════════════════════════════════════
// HISTORIQUE DES VERSIONS (voir docs/internals/versioning.md)
// ═══════════════════════════════════════════════════════════════════════════

window.showHistoryPopover = async function showHistoryPopover(kind, name, anchorEl) {
    const popover = document.getElementById('history-popover');
    const rect = anchorEl.getBoundingClientRect();
    popover.style.left = `${rect.left}px`;
    popover.style.top = `${rect.bottom + 4}px`;
    popover.innerHTML = '<div class="history-empty">Chargement...</div>';
    popover.style.display = 'block';

    try {
        const response = await fetch(`${SERVER_URL}/api/context/history?kind=${encodeURIComponent(kind)}&name=${encodeURIComponent(name)}`);
        await window.checkApiResponse(response);
        const result = await response.json();
        const versions = (result.versions || []).slice().reverse(); // plus récent d'abord

        if (versions.length === 0) {
            popover.innerHTML = '<div class="history-empty">Aucun historique disponible</div>';
            return;
        }

        popover.innerHTML = `<div class="history-hint">Cliquer sur une version pour la charger dans l'éditeur (restauration)</div>` + versions.map(v => `
            <div class="history-item" data-version="${v.version}">
                <span class="hv-version">v${v.version}</span>
                <span class="hv-timestamp">${v.timestamp}</span>
                ${v.comment ? `<div class="hv-comment">${v.comment}</div>` : ''}
            </div>
        `).join('');

        popover.querySelectorAll('.history-item').forEach(item => {
            item.addEventListener('click', async () => {
                const version = item.getAttribute('data-version');
                const srcResponse = await fetch(`${SERVER_URL}/api/context/history/source?kind=${encodeURIComponent(kind)}&name=${encodeURIComponent(name)}&version=${version}`);
                await window.checkApiResponse(srcResponse);
                const srcResult = await srcResponse.json();
                popover.style.display = 'none';
                if (srcResult.success && window.editorAPI) {
                    window.editorAPI.setValue(srcResult.code);
                    window._currentEditedElement = { kind, name };
                    const output = document.getElementById('output');
                    output.className = 'warning';
                    output.textContent = `=== HISTORIQUE ===\nVersion ${version} de '${name}' chargée dans l'éditeur pour relecture.\nElle n'est pas encore appliquée : cliquez sur Déployer pour la charger (hot reload), puis « Créer une version... » si vous voulez l'archiver explicitement.`;
                }
            });
        });
    } catch (err) {
        popover.innerHTML = '<div class="history-empty">Erreur de chargement</div>';
    }
};

document.addEventListener('click', (e) => {
    const popover = document.getElementById('history-popover');
    if (popover && popover.style.display !== 'none' && !popover.contains(e.target) && !e.target.classList.contains('tree-node-version')) {
        popover.style.display = 'none';
    }
});

