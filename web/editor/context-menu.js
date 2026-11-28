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
 * Menu contextuel moderne pour le TreeView
 * Gère les actions : créer, éditer, supprimer sur sections, templates, instances et fichiers
 */

class ContextMenu {
    constructor() {
        this.menu = null;
        this.currentNode = null;
        this.init();
    }

    init() {
        // Créer le menu contextuel
        this.menu = document.createElement('div');
        this.menu.id = 'context-menu';
        this.menu.className = 'context-menu';
        document.body.appendChild(this.menu);

        // Fermer le menu au clic extérieur
        document.addEventListener('click', (e) => {
            if (!this.menu.contains(e.target)) {
                this.hide();
            }
        });

        // Fermer au scroll
        document.addEventListener('scroll', () => this.hide(), true);

        // Fermer à Escape
        document.addEventListener('keydown', (e) => {
            if (e.key === 'Escape') this.hide();
        });
    }

    show(x, y, node, nodeType, nodeData) {
        this.currentNode = { node, nodeType, nodeData };
        
        // Générer les items du menu selon le type
        const items = this.getMenuItems(nodeType, nodeData);
        
        // Construire le HTML
        let html = '';
        for (const item of items) {
            if (item.separator) {
                html += '<div class="context-menu-separator"></div>';
            } else {
                const iconHtml = item.icon ? `<img src="img/${item.icon}" alt="" class="context-menu-icon">` : '';
                html += `<div class="context-menu-item" data-action="${item.action}">${iconHtml}<span data-i18n="${item.labelKey}">${item.label}</span></div>`;
            }
        }
        this.menu.innerHTML = html;
        if (window.InstantServiceI18n) window.InstantServiceI18n.translate(this.menu);

        // Positionner le menu
        this.menu.style.left = x + 'px';
        this.menu.style.top = y + 'px';
        this.menu.style.display = 'block';

        // Ajuster si déborde de l'écran
        const rect = this.menu.getBoundingClientRect();
        if (rect.right > window.innerWidth) {
            this.menu.style.left = (x - rect.width) + 'px';
        }
        if (rect.bottom > window.innerHeight) {
            this.menu.style.top = (y - rect.height) + 'px';
        }

        // Attacher les événements
        this.menu.querySelectorAll('.context-menu-item').forEach(item => {
            item.addEventListener('click', (e) => {
                e.stopPropagation();
                const action = item.getAttribute('data-action');
                this.handleAction(action);
                this.hide();
            });
        });
    }

    hide() {
        this.menu.style.display = 'none';
        this.currentNode = null;
    }

    getMenuItems(nodeType, nodeData) {
        switch (nodeType) {
            case 'section':
                if (nodeData.is_builtin || nodeData.name === 'system') return [];
                return [
                    { action: 'view-section-table', label: 'Voir en tableau', labelKey: 'editor.menu.section.table', icon: 'open.svg' },
                    { action: 'create-instance-in-section', label: 'Créer instance depuis template...', labelKey: 'editor.menu.section.createInstance', icon: 'add.svg' },
                    { action: 'commit-version', label: 'Créer une version...', labelKey: 'editor.menu.version', icon: 'save.svg' },
                    { separator: true },
                    { action: 'edit-section', label: 'Éditer la section', labelKey: 'editor.menu.section.edit', icon: 'edit.svg' },
                    { action: 'delete-section', label: 'Supprimer la section', labelKey: 'editor.menu.section.delete', icon: 'delete.svg' }
                ];
            
            case 'template':
                return [
                    { action: 'edit-template', label: 'Ouvrir l’éditeur', labelKey: 'editor.template.open', icon: 'edit.svg' },
                    { action: 'template-code', label: 'Voir le code', labelKey: 'editor.template.code', icon: 'open.svg' },
                    { action: 'create-instance-in-section', label: 'Créer instance dans section...', labelKey: 'editor.menu.template.createInstance', icon: 'add.svg' },
                    { action: 'find-references', label: 'Rechercher les références', labelKey: 'editor.menu.references', icon: 'search.svg' },
                    { action: 'commit-version', label: 'Créer une version...', labelKey: 'editor.menu.version', icon: 'save.svg' },
                    { separator: true },
                    { action: 'delete-template', label: 'Supprimer le template', labelKey: 'editor.menu.template.delete', icon: 'delete.svg' }
                ];
            
            case 'instance':
                if (nodeData.name === 'communications') return [];
                return [
                    { action: 'edit-instance', label: 'Éditer l\'instance', labelKey: 'editor.menu.instance.edit', icon: 'edit.svg' },
                    { action: 'find-references', label: 'Rechercher les références', labelKey: 'editor.menu.references', icon: 'search.svg' }
                ];
            
            case 'file':
                return [
                    { action: 'open-file', label: 'Ouvrir', labelKey: 'editor.menu.file.open', icon: 'open.svg' },
                    { separator: true },
                    { action: 'duplicate-file', label: 'Dupliquer', labelKey: 'editor.menu.file.duplicate', icon: 'copy.svg' },
                    { action: 'toggle-startup', label: nodeData.loadAtStartup ? 'Ne pas charger au démarrage' : 'Charger au démarrage', labelKey: nodeData.loadAtStartup ? 'editor.menu.file.noStartup' : 'editor.menu.file.startup', icon: 'check.svg' },
                    { separator: true },
                    { action: 'delete-file', label: 'Supprimer', labelKey: 'editor.menu.file.delete', icon: 'delete.svg' }
                ];
            
            case 'function':
                return [
                    { action: 'view-function', label: 'Voir la fonction', labelKey: 'editor.menu.function.view', icon: 'open.svg' },
                    { action: 'find-references', label: 'Rechercher les références', labelKey: 'editor.menu.references', icon: 'search.svg' },
                    { action: 'commit-version', label: 'Créer une version...', labelKey: 'editor.menu.version', icon: 'save.svg' }
                ];
            
            default:
                return [];
        }
    }

    async handleAction(action) {
        const { node, nodeType, nodeData } = this.currentNode;

        switch (action) {
            case 'edit-template':
                await window.openTemplateEditor(nodeData.name);
                break;
            case 'template-code':
                await window.loadSourceCode('template', nodeData.name);
                break;
            case 'view-section-table':
                if (window.openSectionTable) await window.openSectionTable(nodeData.name);
                break;

            case 'create-instance-in-section':
                await this.createInstanceInSection(nodeData);
                break;
            
            case 'edit-section':
                await this.editSection(nodeData);
                break;
            
            case 'delete-section':
                await this.deleteSection(nodeData);
                break;
            
            case 'delete-template':
                await this.deleteTemplate(nodeData);
                break;
            
            case 'edit-instance':
                await this.editInstance(nodeData);
                break;
            
            case 'open-file':
                await this.openFile(nodeData);
                break;
            
            case 'duplicate-file':
                await this.duplicateFile(nodeData);
                break;
            
            case 'toggle-startup':
                await this.toggleStartup(nodeData);
                break;
            
            case 'delete-file':
                await this.deleteFile(nodeData);
                break;
            
            case 'view-function':
                await this.viewFunction(nodeData);
                break;
            
            case 'find-references':
                await this.findReferences();
                break;
            
            case 'commit-version':
                await this.commitVersion();
                break;
        }
    }

    // Rechercher les référents actuels d'un symbole (voir docs/internals/find-references.md)
    async findReferences() {
        const { nodeType, nodeData } = this.currentNode;
        let kind, name, section;
        if (nodeType === 'template') { kind = 'template'; name = nodeData.name; }
        else if (nodeType === 'function') { kind = 'function'; name = nodeData.name; }
        else if (nodeType === 'instance') { kind = 'instance'; name = nodeData.name; section = nodeData.section; }
        else return;

        if (window.showReferencesPanel) {
            await window.showReferencesPanel(kind, name, section);
        }
    }

    // Commit explicite d'une nouvelle version archivée (voir docs/internals/versioning.md) :
    // jamais déclenché automatiquement par un hot reload.
    async commitVersion() {
        const { nodeType, nodeData } = this.currentNode;
        let kind, name;
        if (nodeType === 'template') { kind = 'template'; name = nodeData.name; }
        else if (nodeType === 'function') { kind = 'function'; name = nodeData.name; }
        else if (nodeType === 'section') { kind = 'global'; name = nodeData.name; }
        else return;

        const comment = await uiPrompt({ key: 'editor.dialog.versionComment', params: { name }, fallback: 'Commentaire pour cette nouvelle version de "{name}" (optionnel) :' });
        if (comment === null) return; // Annulé explicitement (Échap / bouton Annuler)
        if (window.commitVersion) {
            await window.commitVersion(kind, name, comment || null);
        }
    }

    // Actions pour les sections
    async createInstanceInSection(data) {
        // Demander le template
        const templateName = await uiPrompt({ key: 'editor.dialog.templateName', fallback: 'Nom du template :' });
        if (!templateName) return;

        // Demander le nom de l'instance
        const instanceName = await uiPrompt({ key: 'editor.dialog.instanceName', fallback: 'Nom de l\'instance :' });
        if (!instanceName) return;

        // Si data.name existe, c'est une section, sinon c'est depuis un template
        const sectionName = data.name || await uiPrompt({ key: 'editor.dialog.sectionName', fallback: 'Nom de la section :' });
        if (!sectionName) return;

        // Conserver les instances déjà présentes dans la section (une redéfinition
        // de "global" remplace tout le contenu de la section, pas seulement l'ajout)
        const existingInstances = (data.instances || [])
            .map(i => `    ${i.name}: ${i.template};`)
            .join('\n');
        const code = `global ${sectionName} {\n${existingInstances ? existingInstances + '\n' : ''}    ${instanceName}: ${templateName};\n}`;
        
        try {
            const response = await fetch(`${window.location.origin}/api/run`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ code, allow_redefinitions: true })
            });
            await window.checkApiResponse(response);
            
            const result = await response.json();
            if (result.success) {
                const output = document.getElementById('output');
                if (output) {
                    output.className = 'success';
                    output.textContent = `Instance "${instanceName}" créée dans la section "${sectionName}".`;
                }
                // Rafraîchir le TreeView
                if (window.refreshContextSnapshot) {
                    window.refreshContextSnapshot();
                }
            } else {
                await uiAlert({ key: 'editor.dialog.error', params: { error: result.error || { key: 'editor.dialog.instanceFailed', fallback: 'Impossible de créer l\'instance' } }, fallback: 'Erreur : {error}' });
            }
        } catch (err) {
            await uiAlert({ key: 'editor.dialog.networkError', params: { error: err.message }, fallback: 'Erreur de communication : {error}' });
        }
    }

    async editSection(data) {
        // Charger le code source de la section
        if (window.loadSourceCode) {
            await window.loadSourceCode('global', data.name);
        }
    }

    async deleteSection(data) {
        if (window.checkImpactBeforeDelete && window.deleteGlobalSection) {
            await window.checkImpactBeforeDelete('global', data.name, async () => {
                const confirmed = await uiConfirm({
                    key: 'editor.dialog.deleteSection',
                    params: { name: data.name },
                    fallback: 'Supprimer la section "{name}" et toutes ses instances ?'
                });
                if (confirmed) await window.deleteGlobalSection(data.name);
            });
            return;
        }

        if (!await uiConfirm({ key: 'editor.dialog.deleteSection', params: { name: data.name }, fallback: 'Supprimer la section "{name}" et toutes ses instances ?' })) return;
        if (window.deleteGlobalSection) await window.deleteGlobalSection(data.name);
    }

    // Actions pour les templates
    async deleteTemplate(data) {
        const name = data.name;
        await window.checkImpactBeforeDelete('template', name, async () => {
            if (!await uiConfirm({ key: 'editor.dialog.deleteTemplate', params: { name }, fallback: 'Supprimer le template "{name}" ?' })) return;
            await this.removeTemplate(name);
        });
    }

    async removeTemplate(name) {
        const output = document.getElementById('output');
        try {
            const response = await fetch('/api/context/template/' + encodeURIComponent(name), { method: 'DELETE' });
            if (!response.ok) {
                const message = await response.text();
                const showError = async () => {
                    output.className = 'error';
                    output.textContent = message || 'Impossible de supprimer le template.';
                };
                if (response.status === 409) await window.checkImpactBeforeDelete('template', name, showError);
                else await showError();
                return;
            }
            const result = await response.json();
            if (window._currentEditedElement?.kind === 'template' && window._currentEditedElement.name === name) {
                await newCodeArea();
            }
            await window.refreshContextSnapshot?.();
            output.className = 'success';
            output.textContent = result.message;
        } catch (error) {
            output.className = 'error';
            output.textContent = error.message;
        }
    }

    // Actions pour les instances
    async editInstance(data) {
        // Charger le code source de la section qui contient l'instance
        if (window.loadSourceCode) {
            await window.loadSourceCode('global', data.section);
        }
    }

    // Actions pour les fichiers
    async openFile(data) {
        if (window.openCodeFile) {
            await window.openCodeFile(data.filename);
        }
    }

    async duplicateFile(data) {
        const newName = await uiPrompt({ key: 'editor.dialog.duplicateFile', params: { filename: data.filename }, fallback: 'Nouveau nom pour la copie de "{filename}" :' });
        if (!newName) return;
        
        // Ajouter .is si nécessaire
        const finalName = newName.endsWith('.is') ? newName : newName + '.is';

        try {
            // Vérifier si le fichier existe déjà
            const checkResponse = await fetch(`${window.location.origin}/api/code/${encodeURIComponent(finalName)}`);
            if (checkResponse.ok) {
                if (!await uiConfirm({ key: 'editor.dialog.overwriteFile', params: { filename: finalName }, fallback: 'Le fichier "{filename}" existe déjà. Voulez-vous l’écraser ?' })) {
                    return;
                }
            } else if (checkResponse.status !== 404) {
                await window.checkApiResponse(checkResponse);
            }

            // Lire le contenu du fichier original
            const readResponse = await fetch(`${window.location.origin}/api/code/${encodeURIComponent(data.filename)}`);
            await window.checkApiResponse(readResponse);
            
            const readResult = await readResponse.json();
            const content = readResult.content;

            // Créer le nouveau fichier avec le même contenu
            const createResponse = await fetch(`${window.location.origin}/api/code/${encodeURIComponent(finalName)}`, {
                method: 'POST',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ content })
            });
            await window.checkApiResponse(createResponse);
            
            const createResult = await createResponse.json();
            if (createResult.success) {
                // Rafraîchir la liste des fichiers
                if (window.refreshTreeView) {
                    window.refreshTreeView();
                }
            } else {
                await uiAlert({ key: 'editor.dialog.error', params: { error: createResult.error || { key: 'editor.dialog.duplicateFailed', fallback: 'Impossible de dupliquer le fichier' } }, fallback: 'Erreur : {error}' });
            }
        } catch (err) {
            await uiAlert({ key: 'editor.dialog.error', params: { error: err.message }, fallback: 'Erreur : {error}' });
        }
    }

    async toggleStartup(data) {
        try {
            const response = await fetch(`${window.location.origin}/api/code/${encodeURIComponent(data.filename)}/active`, {
                method: 'PUT',
                headers: { 'Content-Type': 'application/json' },
                body: JSON.stringify({ active: !data.loadAtStartup })
            });
            
            await window.checkApiResponse(response);
            
            const result = await response.json();
            if (result.success) {
                // Rafraîchir le TreeView
                if (window.refreshTreeView) {
                    window.refreshTreeView();
                }
            } else {
                await uiAlert({ key: 'editor.dialog.error', params: { error: result.error || { key: 'editor.dialog.activationFailed', fallback: 'Impossible de modifier l’activation' } }, fallback: 'Erreur : {error}' });
            }
        } catch (err) {
            await uiAlert({ key: 'editor.dialog.error', params: { error: err.message }, fallback: 'Erreur : {error}' });
        }
    }

    async deleteFile(data) {
        if (!await uiConfirm({ key: 'editor.dialog.deleteFile', params: { filename: data.filename }, fallback: 'Supprimer le fichier "{filename}" ?' })) return;
        
        try {
            const response = await fetch(`${window.location.origin}/api/code/${encodeURIComponent(data.filename)}`, {
                method: 'DELETE'
            });
            
            await window.checkApiResponse(response);
            
            const result = await response.json();
            if (result.success) {
                // Rafraîchir le TreeView
                if (window.refreshTreeView) {
                    window.refreshTreeView();
                }
            } else {
                await uiAlert({ key: 'editor.dialog.error', params: { error: result.error || { key: 'editor.dialog.deleteFailed', fallback: 'Impossible de supprimer le fichier' } }, fallback: 'Erreur : {error}' });
            }
        } catch (err) {
            await uiAlert({ key: 'editor.dialog.error', params: { error: err.message }, fallback: 'Erreur : {error}' });
        }
    }

    // Actions pour les fonctions
    async viewFunction(data) {
        if (window.loadSourceCode) {
            await window.loadSourceCode('function', data.name);
        }
    }
}

// Export global
window.ContextMenu = ContextMenu;
