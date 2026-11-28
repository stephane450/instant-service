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
 * TreeView moderne pour l'éditeur Instant Service
 * Architecture prête pour le drag & drop en v2
 */

class TreeView {
    constructor(containerElement, contextMenu) {
        this.container = containerElement;
        this.contextMenu = contextMenu;
        this.data = {
            files: [],
            sections: [],
            templates: [],
            functions: []
        };
        this.expandedNodes = new Set(); // Mémoriser les nœuds ouverts
        this.selectedNode = null;
        this.searchQuery = '';
        this.impactedNodes = new Map(); // nodeId -> nombre de référents (voir docs/internals/editor-ux.md)
        
        this.init();
    }

    init() {
        // Créer la structure HTML
        this.container.innerHTML = `
            <div class="tree-toolbar">
                <div class="tree-search-box">
                    <img src="img/search.svg" alt="Rechercher" class="tree-search-icon" data-i18n-alt="editor.tree.search">
                    <input type="text" placeholder="Rechercher..." class="tree-search-input" data-i18n-placeholder="editor.tree.search">
                    <button class="tree-search-clear" title="Effacer la recherche" aria-label="Effacer la recherche" data-i18n-title="editor.tree.clearSearch" data-i18n-aria-label="editor.tree.clearSearch" style="display:none">&times;</button>
                </div>
                <button class="tree-toolbar-btn" data-action="new-file" title="Nouveau fichier" data-i18n-title="editor.toolbar.newFile" data-i18n-aria-label="editor.toolbar.newFile">
                    <img src="img/add.svg" alt="Nouveau" data-i18n-alt="editor.toolbar.newFile">
                </button>
                <button class="tree-toolbar-btn" data-action="refresh" title="Rafraîchir" data-i18n-title="editor.toolbar.refresh" data-i18n-aria-label="editor.toolbar.refresh">
                    <img src="img/refresh.svg" alt="Rafraîchir" data-i18n-alt="editor.toolbar.refresh">
                </button>
            </div>
            <div class="tree-content"></div>
        `;

        // Références DOM
        this.toolbarEl = this.container.querySelector('.tree-toolbar');
        if (window.InstantServiceI18n) window.InstantServiceI18n.translate(this.toolbarEl);
        this.searchInput = this.container.querySelector('.tree-search-input');
        this.searchClear = this.container.querySelector('.tree-search-clear');
        this.contentEl = this.container.querySelector('.tree-content');

        // Événements recherche
        this.searchInput.addEventListener('input', (e) => {
            this.searchQuery = e.target.value.toLowerCase();
            this.searchClear.style.display = this.searchQuery ? 'block' : 'none';
            this.render();
        });

        this.searchClear.addEventListener('click', () => {
            this.searchInput.value = '';
            this.searchQuery = '';
            this.searchClear.style.display = 'none';
            this.render();
        });

        // Événements toolbar
        this.toolbarEl.addEventListener('click', (e) => {
            const btn = e.target.closest('.tree-toolbar-btn');
            if (!btn) return;
            
            const action = btn.getAttribute('data-action');
            this.handleToolbarAction(action);
        });

        // Charger l'état sauvegardé
        this.loadState();
        
        // Rendu initial (même avec données vides)
        this.render();

        if (window.InstantServiceI18n) {
            const refreshLabels = () => {
                window.InstantServiceI18n.translate(this.toolbarEl);
                this.render();
            };
            window.addEventListener('instantservice:languagechange', refreshLabels);
            window.InstantServiceI18n.ready.then(refreshLabels);
        }
    }

    treeText(key, fallback, params = {}) {
        return window.InstantServiceI18n
            ? window.InstantServiceI18n.tr(key, params, fallback)
            : fallback;
    }

    /**
     * Met à jour les données du TreeView
     */
    updateData(data) {
        this.data = {
            files: data.files || [],
            sections: data.sections || [],
            templates: data.templates || [],
            functions: data.functions || []
        };
        this.render();
    }

    /**
     * Marque des nœuds comme impactés par une modification en attente de confirmation
     * (voir docs/internals/hot-reload-impact.md). `nodeIdCounts` : Map<nodeId, count>.
     */
    setImpactedNodes(nodeIdCounts) {
        this.impactedNodes = nodeIdCounts || new Map();
        this.render();
    }

    /**
     * Rendu complet de l'arbre
     */
    render() {
        const html = `
            ${this.renderSection(this.treeText('editor.tree.library', 'Bibliothèque'), 'files', this.data.files, this.renderFileNode.bind(this))}
            ${this.renderSection(this.treeText('editor.tree.sections', 'Sections'), 'sections', this.data.sections, this.renderSectionNode.bind(this))}
            ${this.renderSection(this.treeText('editor.tree.templates', 'Templates'), 'templates', this.data.templates, this.renderTemplateNode.bind(this))}
            ${this.renderSection(this.treeText('editor.tree.functions', 'Fonctions'), 'functions', this.data.functions, this.renderFunctionNode.bind(this))}
        `;
        
        this.contentEl.innerHTML = html;
        this.attachEventListeners();
    }

    /**
     * Rendu d'une section racine (Fichiers, Sections, Templates, Fonctions)
     */
    renderSection(title, key, items, renderItem) {
        const sectionId = `tree-section-${key}`;
        const isExpanded = this.expandedNodes.has(sectionId);
        const filteredItems = [...this.filterItems(items)].sort((a, b) =>
            (a.name || a.filename || '').localeCompare(b.name || b.filename || '', undefined, { sensitivity: 'base', numeric: true }));
        
        if (this.searchQuery && filteredItems.length === 0) {
            return ''; // Masquer la section si aucun résultat
        }

        const count = filteredItems.length;
        const icon = isExpanded ? 'chevron-down.svg' : 'chevron-right.svg';
        const addBtn = key === 'sections'
            ? `<button class="tree-section-add-btn" data-section-add="sections" title="${this.treeText('editor.tree.newSection', 'Nouvelle section')}">+</button>`
            : '';

        let html = `
            <div class="tree-section" data-section="${key}">
                <div class="tree-section-header" data-node-id="${sectionId}">
                    <img src="img/${icon}" alt="" class="tree-chevron">
                    <span class="tree-section-title">${title}</span>
                    <span class="tree-section-count">${count}</span>
                    ${addBtn}
                </div>
        `;

        if (isExpanded) {
            html += `<div class="tree-section-content">`;
            for (const item of filteredItems) {
                html += renderItem(item);
            }
            html += `</div>`;
        }

        html += `</div>`;
        return html;
    }

    /**
     * Filtre les items selon la recherche
     */
    filterItems(items) {
        if (!this.searchQuery) return items;
        
        return items.filter(item => {
            const name = item.name || item.filename || '';
            return name.toLowerCase().includes(this.searchQuery);
        });
    }

    /**
     * Rendu d'un fichier de bibliothèque
     */
    renderFileNode(file) {
        const nodeId = `file-${file.filename}`;
        const isSelected = this.selectedNode === nodeId;
        const startupLabel = this.treeText('editor.tree.startup', 'Chargé au démarrage');
        const startupIcon = file.loadAtStartup ? `<img src="img/check.svg" alt="${startupLabel}" class="tree-node-badge" title="${startupLabel}">` : '';
        
        return `
            <div class="tree-node ${isSelected ? 'selected' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="file"
                 data-node-name="${file.filename}">
                <div class="tree-node-content">
                    <span class="tree-node-spacer"></span>
                    <img src="img/file.svg" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(file.filename)}</span>
                    ${startupIcon}
                </div>
            </div>
        `;
    }

    /**
     * Rendu d'une section avec ses instances
     */
    renderSectionNode(section) {
        const nodeId = `section-${section.name}`;
        const isExpanded = this.expandedNodes.has(nodeId);
        const isSelected = this.selectedNode === nodeId;
        const hasInstances = section.instances && section.instances.length > 0;
        
        const icon = isExpanded ? 'chevron-down.svg' : 'chevron-right.svg';
        const folderIcon = isExpanded ? 'folder-open.svg' : 'folder.svg';
        const versionBadge = section.version ? `<span class="tree-node-version" data-history-kind="global" data-history-name="${section.name}" title="${this.treeText('editor.tree.versionHistory', 'Historique des versions')}">v${section.version}</span>` : '';
        const impactCount = this.impactedNodes.get(nodeId);
        const impactBadge = impactCount ? `<span class="tree-node-impact-count" title="${this.treeText('editor.tree.impactCount', 'Référence(s) impactée(s) : {count}', { count: impactCount })}">${impactCount}</span>` : '';
        
        let html = `
            <div class="tree-node ${isSelected ? 'selected' : ''} ${impactCount ? 'tree-node--impacted' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="section"
                 data-node-name="${section.name}">
                <div class="tree-node-content">
                    ${hasInstances ? `<img src="img/${icon}" alt="" class="tree-chevron">` : '<span class="tree-node-spacer"></span>'}
                    <img src="img/${folderIcon}" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(section.name)}</span>${section.is_builtin ? '<img src="img/lock.svg" alt="" class="tree-node-badge" title="Builtin">' : ''}
                    ${hasInstances ? `<span class="tree-node-count">${section.instances.length}</span>` : ''}
                    ${impactBadge}
                    ${versionBadge}
                </div>
        `;

        if (isExpanded && hasInstances) {
            html += `<div class="tree-node-children">`;
            for (const instance of [...section.instances].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }))) {
                html += this.renderInstanceNode(instance, section.name);
            }
            html += `</div>`;
        }

        html += `</div>`;
        return html;
    }

    /**
     * Rendu d'une instance
     */
    renderInstanceNode(instance, parentSection) {
        const nodeId = `instance-${parentSection}-${instance.name}`;
        const isSelected = this.selectedNode === nodeId;
        
        return `
            <div class="tree-node tree-node-child ${isSelected ? 'selected' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="instance"
                 data-node-name="${instance.name}"
                 data-parent-section="${parentSection}">
                <div class="tree-node-content">
                    <span class="tree-node-spacer"></span>
                    <img src="img/instance.svg" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(instance.name)}</span>
                    <span class="tree-node-type">${instance.template}</span>
                </div>
            </div>
        `;
    }

    /**
     * Rendu d'un template avec ses instances
     */
    renderTemplateNode(template) {
        const nodeId = `template-${template.name}`;
        const isExpanded = this.expandedNodes.has(nodeId);
        const isSelected = this.selectedNode === nodeId;
        
        // Compter les instances de ce template dans toutes les sections
        let instanceCount = 0;
        const instances = [];
        for (const section of this.data.sections) {
            for (const inst of section.instances || []) {
                if (inst.template === template.name) {
                    instanceCount++;
                    instances.push({ ...inst, section: section.name });
                }
            }
        }
        
        const hasInstances = instanceCount > 0;
        const icon = isExpanded ? 'chevron-down.svg' : 'chevron-right.svg';
        const lockLabel = this.treeText('editor.tree.lockedTemplate', 'Template verrouillé');
        const lockIcon = (template.is_builtin || template.locked) ? `<img src="img/lock.svg" alt="${lockLabel}" class="tree-node-badge" title="${lockLabel}">` : '';
        const versionBadge = template.version ? `<span class="tree-node-version" data-history-kind="template" data-history-name="${template.name}" title="${this.treeText('editor.tree.versionHistory', 'Historique des versions')}">v${template.version}</span>` : '';
        const impactCount = this.impactedNodes.get(nodeId);
        const impactBadge = impactCount ? `<span class="tree-node-impact-count" title="${this.treeText('editor.tree.impactCount', 'Référence(s) impactée(s) : {count}', { count: impactCount })}">${impactCount}</span>` : '';
        
        let html = `
            <div class="tree-node ${isSelected ? 'selected' : ''} ${impactCount ? 'tree-node--impacted' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="template"
                 data-node-name="${template.name}">
                <div class="tree-node-content">
                    ${hasInstances ? `<img src="img/${icon}" alt="" class="tree-chevron">` : '<span class="tree-node-spacer"></span>'}
                    <img src="img/template.svg" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(template.name)}</span>
                    ${hasInstances ? `<span class="tree-node-count">${instanceCount}</span>` : ''}
                    ${impactBadge}
                    ${versionBadge}
                    ${lockIcon}
                </div>
        `;

        if (isExpanded && hasInstances) {
            html += `<div class="tree-node-children">`;
            for (const instance of [...instances].sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base', numeric: true }) || a.section.localeCompare(b.section))) {
                html += this.renderTemplateInstanceNode(instance);
            }
            html += `</div>`;
        }

        html += `</div>`;
        return html;
    }

    /**
     * Rendu d'une instance sous un template (avec indication de la section)
     */
    renderTemplateInstanceNode(instance) {
        const nodeId = `template-instance-${instance.name}`;
        const isSelected = this.selectedNode === nodeId;
        
        return `
            <div class="tree-node tree-node-child ${isSelected ? 'selected' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="instance"
                 data-node-name="${instance.name}"
                 data-parent-section="${instance.section}">
                <div class="tree-node-content">
                    <span class="tree-node-spacer"></span>
                    <img src="img/instance.svg" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(instance.name)}</span>
                    <span class="tree-node-section">${this.treeText('editor.tree.inSection', 'dans {section}', { section: instance.section })}</span>
                </div>
            </div>
        `;
    }

    /**
     * Rendu d'une fonction
     */
    renderFunctionNode(fn) {
        const nodeId = `function-${fn.name}`;
        const isSelected = this.selectedNode === nodeId;
        const lockLabel = this.treeText('editor.tree.lockedFunction', 'Fonction verrouillée');
        const lockIcon = (fn.is_builtin || fn.locked) ? `<img src="img/lock.svg" alt="${lockLabel}" class="tree-node-badge" title="${lockLabel}">` : '';
        const versionBadge = fn.version ? `<span class="tree-node-version" data-history-kind="function" data-history-name="${fn.name}" title="${this.treeText('editor.tree.versionHistory', 'Historique des versions')}">v${fn.version}</span>` : '';
        const impactCount = this.impactedNodes.get(nodeId);
        const impactBadge = impactCount ? `<span class="tree-node-impact-count" title="${this.treeText('editor.tree.impactCount', 'Référence(s) impactée(s) : {count}', { count: impactCount })}">${impactCount}</span>` : '';
        
        return `
            <div class="tree-node ${isSelected ? 'selected' : ''} ${impactCount ? 'tree-node--impacted' : ''}" 
                 data-node-id="${nodeId}"
                 data-node-type="function"
                 data-node-name="${fn.name}">
                <div class="tree-node-content">
                    <span class="tree-node-spacer"></span>
                    <img src="img/function.svg" alt="" class="tree-node-icon">
                    <span class="tree-node-label">${this.highlightSearch(fn.name)}</span>
                    ${impactBadge}
                    ${versionBadge}
                    ${lockIcon}
                </div>
            </div>
        `;
    }

    /**
     * Surligne le texte de recherche
     */
    highlightSearch(text) {
        if (!this.searchQuery) return text;
        
        const regex = new RegExp(`(${this.searchQuery})`, 'gi');
        return text.replace(regex, '<mark>$1</mark>');
    }

    /**
     * Attache les événements aux nœuds
     */
    attachEventListeners() {
        // Headers de section (Fichiers, Sections, Templates, Fonctions)
        this.contentEl.querySelectorAll('.tree-section-header').forEach(header => {
            header.addEventListener('click', (e) => {
                if (e.target.closest('.tree-section-add-btn')) return;
                const nodeId = header.getAttribute('data-node-id');
                this.toggleNode(nodeId);
            });
        });

        // Bouton "+" d'ajout d'une nouvelle section (création graphique, voir section-table.js)
        this.contentEl.querySelectorAll('.tree-section-add-btn').forEach(btn => {
            btn.addEventListener('click', (e) => {
                e.stopPropagation();
                if (window.openSectionTable) window.openSectionTable(null);
            });
        });

        // Tous les nœuds
        this.contentEl.querySelectorAll('.tree-node').forEach(node => {
            const nodeId = node.getAttribute('data-node-id');
            const nodeType = node.getAttribute('data-node-type');
            const nodeName = node.getAttribute('data-node-name');

            // Simple clic : sélection
            node.addEventListener('click', (e) => {
                e.stopPropagation();
                
                // Clic sur le badge de version : ouvrir le panneau d'historique (pas de sélection)
                if (e.target.classList.contains('tree-node-version')) {
                    if (window.showHistoryPopover) {
                        window.showHistoryPopover(
                            e.target.getAttribute('data-history-kind'),
                            e.target.getAttribute('data-history-name'),
                            e.target
                        );
                    }
                    return;
                }

                // Si clic sur chevron, toggle
                if (e.target.classList.contains('tree-chevron')) {
                    this.toggleNode(nodeId);
                } else {
                    this.selectNode(nodeId);
                }
            });

            // Double clic : ouvrir/éditer
            node.addEventListener('dblclick', (e) => {
                e.stopPropagation();
                this.handleNodeDoubleClick(nodeType, nodeName, node);
            });

            // Clic droit : menu contextuel
            node.addEventListener('contextmenu', (e) => {
                e.preventDefault();
                e.stopPropagation();
                this.handleNodeContextMenu(e, nodeType, nodeName, node);
            });
        });
    }

    /**
     * Toggle un nœud (expand/collapse)
     */
    toggleNode(nodeId) {
        if (this.expandedNodes.has(nodeId)) {
            this.expandedNodes.delete(nodeId);
        } else {
            this.expandedNodes.add(nodeId);
        }
        this.saveState();
        this.render();
    }

    /**
     * Sélectionne un nœud
     */
    selectNode(nodeId) {
        this.selectedNode = nodeId;
        this.render();
    }

    /**
     * Gestion du double-clic sur un nœud
     */
    async handleNodeDoubleClick(nodeType, nodeName, node) {
        // Vue table (section) : uniquement pertinente pour les sections. Pour tout le reste,
        // revenir automatiquement à Monaco si la vue table était affichée, sans avoir à
        // cliquer manuellement sur "Voir le code".
        if (nodeType !== 'section' && window.closeSectionTableIfOpen) {
            window.closeSectionTableIfOpen();
        }

        switch (nodeType) {
            case 'file':
                if (window.openCodeFile) {
                    await window.openCodeFile(nodeName);
                }
                break;
            
            case 'section':
                // Vue par défaut d'une section : le tableau (Nom/Type + propriétés),
                // pas le code — "Voir le code" reste disponible depuis cette vue.
                if (window.openSectionTable) {
                    await window.openSectionTable(nodeName);
                }
                break;

            case 'instance':
                if (window.openSectionTable) {
                    const parentSection = node.getAttribute('data-parent-section');
                    await window.openSectionTable(parentSection);
                }
                break;
            
            case 'template':
                if (window.openTemplateEditor) {
                    await window.openTemplateEditor(nodeName);
                } else if (window.loadSourceCode) {
                    await window.loadSourceCode('template', nodeName);
                }
                break;
            
            case 'function':
                if (window.loadSourceCode) {
                    await window.loadSourceCode('function', nodeName);
                }
                break;
        }
    }

    /**
     * Gestion du clic droit (menu contextuel)
     */
    handleNodeContextMenu(e, nodeType, nodeName, node) {
        const nodeData = this.getNodeData(nodeType, nodeName, node);
        this.contextMenu.show(e.clientX, e.clientY, node, nodeType, nodeData);
    }

    /**
     * Récupère les données d'un nœud
     */
    getNodeData(nodeType, nodeName, node) {
        switch (nodeType) {
            case 'file':
                return this.data.files.find(f => f.filename === nodeName) || { filename: nodeName };
            
            case 'section':
                return this.data.sections.find(s => s.name === nodeName) || { name: nodeName };
            
            case 'template':
                return this.data.templates.find(t => t.name === nodeName) || { name: nodeName };
            
            case 'instance':
                const parentSection = node.getAttribute('data-parent-section');
                const section = this.data.sections.find(s => s.name === parentSection);
                const instance = section ? section.instances.find(i => i.name === nodeName) : null;
                return instance ? { ...instance, section: parentSection } : { name: nodeName, section: parentSection };
            
            case 'function':
                return this.data.functions.find(f => f.name === nodeName) || { name: nodeName };
            
            default:
                return {};
        }
    }

    /**
     * Gestion des actions de la toolbar
     */
    handleToolbarAction(action) {
        switch (action) {
            case 'new-file':
                this.createNewFile();
                break;
            
            case 'refresh':
                this.refresh();
                break;
        }
    }

    /**
     * Crée un nouveau fichier de bibliothèque
     */
    async createNewFile() {
        const filename = await uiPrompt({ key: 'editor.dialog.filename', fallback: 'Nom du fichier (avec extension .is) :' });
        if (!filename) return;
        
        // Ajouter .is si nécessaire
        const finalName = filename.endsWith('.is') ? filename : filename + '.is';
        
        // Créer le fichier via l'API
        if (window.createCodeFile) {
            await window.createCodeFile(finalName);
        }
    }

    /**
     * Rafraîchit l'arbre
     */
    refresh() {
        if (window.refreshContextSnapshot) {
            window.refreshContextSnapshot();
        }
    }

    /**
     * Sauvegarde l'état dans localStorage
     */
    saveState() {
        const state = {
            expandedNodes: Array.from(this.expandedNodes),
            selectedNode: this.selectedNode
        };
        localStorage.setItem('treeview-state', JSON.stringify(state));
    }

    /**
     * Charge l'état depuis localStorage
     */
    loadState() {
        try {
            const saved = localStorage.getItem('treeview-state');
            if (saved) {
                const state = JSON.parse(saved);
                this.expandedNodes = new Set(state.expandedNodes || []);
                this.selectedNode = state.selectedNode || null;
            } else {
                // Par défaut, ouvrir la section "Bibliothèque"
                this.expandedNodes.add('tree-section-files');
            }
        } catch (e) {
            console.error('Erreur chargement état TreeView:', e);
            // Par défaut, ouvrir la section "Bibliothèque"
            this.expandedNodes.add('tree-section-files');
        }
    }
}

// Export global
window.TreeView = TreeView;
