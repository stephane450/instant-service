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

const LibraryCatalogSearch = typeof module !== 'undefined' && module.exports
    ? require('./designer-catalog-search.js') : window.DesignerCatalogSearch;
const LibraryFaceplatesApi = typeof module !== 'undefined' && module.exports
    ? require('../faceplates.js') : window.Faceplates;

class DesignerLibraryPanel {
    constructor(designer) {
        this.designer = designer;
        this.entries = [];
    }

    initializeSearch() {
        if (this.search) return;
        const section = document.getElementById('explorer-graphics');
        if (section) {
            this.search = LibraryCatalogSearch.createInput('graphics-search', 'Rechercher un graphique', () => this.filterViews());
            section.insertBefore(this.search, document.getElementById('views-list'));
            const filterLabel = document.createElement('label');
            filterLabel.className = 'faceplate-only-filter';
            this.faceplatesOnly = document.createElement('input');
            this.faceplatesOnly.type = 'checkbox';
            this.faceplatesOnly.id = 'graphics-faceplates-only';
            this.faceplatesOnly.setAttribute('aria-label', 'Afficher uniquement les faceplates');
            this.faceplatesOnly.addEventListener('change', () => this.filterViews());
            const filterText = document.createElement('span');
            filterText.textContent = 'Faceplates uniquement';
            filterLabel.appendChild(this.faceplatesOnly);
            filterLabel.appendChild(filterText);
            section.insertBefore(filterLabel, document.getElementById('views-list'));
            this.empty = document.createElement('p');
            this.empty.className = 'catalog-search-empty';
            this.empty.textContent = 'Aucun graphique correspondant.';
            this.empty.hidden = true;
            this.empty.setAttribute('role', 'status');
            section.appendChild(this.empty);
        }
    }

    filterViews() {
        if (!this.search) return;
        const faceplatesOnly = Boolean(this.faceplatesOnly?.checked);
        const count = LibraryCatalogSearch.filterEntries(this.entries, this.search.value,
            view => !faceplatesOnly || Boolean(view.faceplate));
        LibraryCatalogSearch.filterFolders(document.getElementById('views-list'), !!this.search.value.trim() || faceplatesOnly);
        this.empty.textContent = faceplatesOnly ? 'Aucun faceplate correspondant.' : 'Aucun graphique correspondant.';
        this.empty.hidden = count > 0;
    }

    async updateViewsList() {
        const designer = this.designer;
        const viewsList = document.getElementById('views-list');
        if (!viewsList) return;
        this.initializeSearch();
        const generation = (designer.libraryGeneration || 0) + 1;
        designer.libraryGeneration = generation;
        
        try {
            const { views: catalogViews, folders, sharedFolders, toolsetsSupported } = await designer.getLibraryClient().getCatalog();
            if (generation !== designer.libraryGeneration) return;
            const faceplates = designer.getFaceplateClient ? await designer.getFaceplateClient().list() : [];
            if (generation !== designer.libraryGeneration) return;
            designer.availableFaceplates = faceplates;
            const views = LibraryFaceplatesApi.decorateViews(catalogViews || [], faceplates);
            
            // Stocker la liste des vues pour l'utiliser dans les actions
            designer.availableViews = views || [];
            designer.availableToolsets = folders;
            designer.availableSharedToolsets = sharedFolders;
            designer.toolsetsSupported = toolsetsSupported;
            const projectTree = designer.buildToolsetTree(views.filter(view => view.library !== 'shared'), folders);
            projectTree.name = 'Projet';
            projectTree.library = 'project';
            const sharedTree = designer.buildToolsetTree(views.filter(view => view.library === 'shared'), sharedFolders);
            sharedTree.name = 'Bibliothèque';
            sharedTree.library = 'shared';
            LibraryCatalogSearch.filterFolders(viewsList, false);
            const containers = designer.renderToolsetFolders(viewsList, [projectTree, sharedTree]);
            designer.refreshToolsetSelector();
            this.entries = [];
            
            views.forEach(view => {
                const item = document.createElement('div');
                item.className = 'view-item';
                item.dataset.filename = view.filename;
                item.draggable = view.name !== designer.viewName && !view.faceplate;
                item.addEventListener('dragstart', event => designer.startViewDrag(event, view));
                item.addEventListener('dragend', () => item.classList.remove('dragging'));
                if (view.thumbnail) {
                    const thumbnail = document.createElement('img');
                    thumbnail.className = 'view-thumbnail';
                    thumbnail.src = view.thumbnail;
                    thumbnail.alt = '';
                    thumbnail.loading = 'lazy';
                    item.appendChild(thumbnail);
                }
                
                const title = document.createElement('div');
                title.className = 'view-item-title';
                title.textContent = view.faceplateLabel || view.title;
                const heading = document.createElement('div');
                heading.className = 'view-item-heading';
                heading.appendChild(title);
                heading.appendChild(designer.toolsetButton('folder-input', `Déplacer la vue ${view.name} vers un toolset`, () => designer.moveView(view)));
                item.appendChild(heading);
                
                const name = document.createElement('div');
                name.className = 'view-item-name';
                name.textContent = view.name;
                item.appendChild(name);

                item.addEventListener('dblclick', () => designer.openListedView(view.filename));
                
                // Menu contextuel clic droit
                item.addEventListener('contextmenu', (e) => {
                    e.preventDefault();
                    designer.showViewContextMenu(e, view);
                });
                
                containers.get(`${view.library || 'project'}:${view.toolset || ''}`).appendChild(item);
                this.entries.push({ view, element: item });
            });
            this.filterViews();
        } catch (error) {
            if (generation !== designer.libraryGeneration) return;
            console.error('Erreur lors du chargement des vues:', error);
            viewsList.textContent = error.message;
        }
    }

    toolsetButton(icon, label, action) {
        const designer = this.designer;
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'toolset-command';
        button.title = label;
        button.setAttribute('aria-label', label);
        button.disabled = !designer.toolsetsSupported;
        const image = document.createElement('img');
        image.src = `icons/${icon}.svg`;
        image.alt = '';
        button.appendChild(image);
        button.addEventListener('click', event => {
            event.preventDefault();
            event.stopPropagation();
            action();
        });
        return button;
    }

    renderToolsetFolders(viewsList, root) {
        const designer = this.designer;
        const expanded = new Map(Array.from(viewsList.querySelectorAll('details[data-toolset]'), item => [`${item.dataset.library || 'project'}:${item.dataset.toolset}`, item.open]));
        const containers = new Map();
        viewsList.replaceChildren();
        const renderFolder = (node, library) => {
            const details = document.createElement('details');
            details.className = 'toolset-folder';
            details.dataset.toolset = node.path;
            details.dataset.library = library;
            details.open = expanded.get(`${library}:${node.path}`) ?? true;
            const summary = document.createElement('summary');
            const chevron = document.createElement('img');
            chevron.src = 'icons/chevron-right.svg';
            chevron.alt = '';
            chevron.className = 'toolset-chevron';
            summary.appendChild(chevron);
            const label = document.createElement('span');
            label.className = 'toolset-name';
            label.textContent = node.name;
            label.title = node.path || 'Racine';
            summary.appendChild(label);
            const commands = document.createElement('span');
            commands.className = 'toolset-commands';
            commands.appendChild(designer.toolsetButton('folder-plus', node.path ? `Créer un sous-toolset dans ${node.path}` : `Créer un toolset (${node.name})`, () => designer.createToolset(node.path, library)));
            if (node.path) {
                commands.appendChild(designer.toolsetButton('rename', `Renommer le toolset ${node.path}`, () => designer.renameToolset(node.path, library)));
                commands.appendChild(designer.toolsetButton('delete', `Supprimer le toolset ${node.path}`, () => designer.deleteToolset(node.path, library)));
            }
            summary.appendChild(commands);
            details.appendChild(summary);
            const content = document.createElement('div');
            content.className = 'toolset-content';
            containers.set(`${library}:${node.path}`, content);
            for (const child of node.folders) content.appendChild(renderFolder(child, library));
            details.appendChild(content);
            return details;
        };
        for (const tree of Array.isArray(root) ? root : [root]) viewsList.appendChild(renderFolder(tree, tree.library || 'project'));
        return containers;
    }

    refreshToolsetSelector() {
        const designer = this.designer;
        const select = document.getElementById('prop-viewToolset');
        if (!select) return;
        const folders = designer.viewLibrary === 'shared' ? designer.availableSharedToolsets : designer.availableToolsets;
        const paths = [...new Set(['', ...(folders || []), designer.viewToolset || ''])].sort((left, right) => left.localeCompare(right));
        select.replaceChildren();
        for (const path of paths) {
            const option = document.createElement('option');
            option.value = path;
            option.textContent = path || 'Racine';
            select.appendChild(option);
        }
        select.value = designer.viewToolset || '';
    }

    chooseViewToolset(view) {
        const designer = this.designer;
        return new Promise(resolve => {
            const dialog = modal.createModal();
            const content = modal.createContent('Déplacer vers un toolset');
            const field = document.createElement('div');
            field.className = 'toolset-destination';
            const libraryLabel = document.createElement('label');
            libraryLabel.textContent = 'Emplacement';
            libraryLabel.htmlFor = 'move-view-library';
            const librarySelect = document.createElement('select');
            librarySelect.id = 'move-view-library';
            for (const [value, text] of [['project', 'Projet'], ['shared', 'Bibliothèque partagée']]) {
                const option = document.createElement('option');
                option.value = value;
                option.textContent = text;
                librarySelect.appendChild(option);
            }
            librarySelect.value = view.library || 'project';
            const label = document.createElement('label');
            label.textContent = 'Toolset de destination';
            label.htmlFor = 'move-view-toolset';
            const select = document.createElement('select');
            select.id = 'move-view-toolset';
            const refreshFolders = () => {
                const folders = librarySelect.value === 'shared' ? designer.availableSharedToolsets : designer.availableToolsets;
                const current = librarySelect.value === (view.library || 'project') ? view.toolset || '' : '';
                select.replaceChildren();
                for (const path of [...new Set(['', ...(folders || []), current])]) {
                    const option = document.createElement('option');
                    option.value = path;
                    option.textContent = path || 'Racine';
                    select.appendChild(option);
                }
                select.value = current;
            };
            refreshFolders();
            librarySelect.addEventListener('change', refreshFolders);
            field.appendChild(libraryLabel);
            field.appendChild(librarySelect);
            field.appendChild(label);
            field.appendChild(select);
            content.appendChild(field);
            const buttons = document.createElement('div');
            buttons.className = 'toolset-dialog-buttons';
            for (const [text, value, color] of [['Annuler', null, '#7f8c8d'], ['Déplacer', true, '#3498db']]) {
                const button = modal.createButton(text, color);
                button.addEventListener('click', () => {
                    const selected = value ? { toolset: select.value, library: librarySelect.value } : null;
                    modal.closeModal(dialog);
                    resolve(selected);
                });
                buttons.appendChild(button);
            }
            content.appendChild(buttons);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            select.focus();
        });
    }

    showViewContextMenu(event, view) {
        const designer = this.designer;
        designer.closeContextMenus();
        
        // Créer le menu contextuel
        const menu = document.createElement('div');
        menu.id = 'view-context-menu';
        menu.style.cssText = `
            position: fixed;
            left: ${event.clientX}px;
            top: ${event.clientY}px;
            background: #2c3e50;
            border: 1px solid #34495e;
            border-radius: 6px;
            padding: 4px;
            box-shadow: 0 4px 12px rgba(0,0,0,0.3);
            z-index: 10000;
            min-width: 150px;
        `;
        
        // Menu items
        const items = view.faceplate ? [
            {
                label: 'Modifier le faceplate',
                icon: 'open',
                action: () => designer.openFaceplateDefinition(view.faceplate.id)
            },
            {
                label: 'Dissocier le faceplate',
                icon: 'delete',
                action: () => designer.disassociateFaceplate(view.faceplate)
            },
            {
                label: 'Supprimer le faceplate et son graphique',
                icon: 'delete',
                action: () => designer.getFaceplateEditor().remove(view.faceplate)
            }
        ] : [
            { label: 'Ouvrir', icon: 'open', action: () => designer.openListedView(view.filename) },
            { label: 'Associer un faceplate', icon: 'faceplate', action: () => designer.createFaceplateFromView(view) },
            { label: 'Déplacer vers un toolset', icon: 'folder-input', action: () => designer.moveView(view) },
            {
                label: view.library === 'shared' ? 'Déplacer vers le projet' : 'Publier dans la bibliothèque',
                icon: 'folder-input', action: () => designer.publishView(view)
            },
            { label: 'Renommer', icon: 'rename', action: () => designer.renameView(view) },
            { label: 'Supprimer', icon: 'delete', action: () => designer.deleteView(view) }
        ];
        
        items.forEach(itemConfig => {
            const menuItem = document.createElement('div');
            menuItem.style.cssText = `
                padding: 8px 12px;
                cursor: pointer;
                color: #ecf0f1;
                font-size: 13px;
                border-radius: 4px;
                display: flex;
                align-items: center;
                gap: 8px;
                transition: background 0.2s;
            `;
            const icon = document.createElement('img');
            icon.src = `icons/${itemConfig.icon}.svg`;
            icon.alt = '';
            icon.width = 14;
            icon.height = 14;
            const label = document.createElement('span');
            label.textContent = itemConfig.label;
            menuItem.appendChild(icon);
            menuItem.appendChild(label);
            
            menuItem.addEventListener('mouseenter', () => {
                menuItem.style.background = '#34495e';
            });
            menuItem.addEventListener('mouseleave', () => {
                menuItem.style.background = 'transparent';
            });
            menuItem.addEventListener('click', () => {
                designer.closeContextMenus();
                itemConfig.action();
            });
            
            menu.appendChild(menuItem);
        });
        
        document.body.appendChild(menu);
        
        designer.trackContextMenu(menu);
    }

    async openView() {
        const designer = this.designer;
        try {
            const response = await designer.getLibraryClient().listViews();
            const catalogViews = await response.json();
            const faceplates = await designer.getFaceplateClient().list();
            const views = LibraryFaceplatesApi.decorateViews(catalogViews || [], faceplates);
            designer.availableViews = views;
            designer.availableFaceplates = faceplates;
            
            if (!Array.isArray(views) || views.length === 0) {
                await modal.error('Aucune vue disponible');
                return;
            }
            
            // Créer une modale pour sélectionner la vue
            const dialog = document.createElement('div');
            dialog.style.cssText = 'position:fixed;top:0;left:0;right:0;bottom:0;background:rgba(0,0,0,0.5);display:flex;align-items:center;justify-content:center;z-index:10000;';
            
            const content = document.createElement('div');
            content.style.cssText = 'background:#2c3e50;color:#ecf0f1;padding:30px;border-radius:10px;max-width:500px;width:90%;max-height:80vh;overflow-y:auto;box-shadow:0 10px 40px rgba(0,0,0,0.5);';
            
            content.innerHTML = '<h2 style="margin:0 0 20px 0;color:#3498db;border-bottom:2px solid #3498db;padding-bottom:10px;">Ouvrir une vue</h2>';
            
            const list = document.createElement('div');
            list.style.cssText = 'margin-bottom:20px;';
            
            views.forEach(view => {
                const item = document.createElement('div');
                item.style.cssText = 'display:flex;align-items:center;gap:12px;padding:10px;margin-bottom:8px;background:#34495e;border-radius:6px;cursor:pointer;transition:all 0.2s;border-left:4px solid transparent;';
                if (view.thumbnail) {
                    const thumbnail = document.createElement('img');
                    thumbnail.src = view.thumbnail;
                    thumbnail.alt = '';
                    thumbnail.loading = 'lazy';
                    thumbnail.style.cssText = 'width:120px;height:80px;flex:0 0 120px;object-fit:contain;background:#ffffff;border-radius:3px;';
                    item.appendChild(thumbnail);
                } else {
                    const placeholder = document.createElement('div');
                    placeholder.textContent = 'Aperçu indisponible';
                    placeholder.style.cssText = 'width:120px;height:80px;flex:0 0 120px;display:flex;align-items:center;justify-content:center;background:#283747;color:#95a5a6;border-radius:3px;font-size:11px;text-align:center;';
                    item.appendChild(placeholder);
                }
                const details = document.createElement('div');
                details.style.cssText = 'min-width:0;overflow-wrap:anywhere;';
                const title = document.createElement('div');
                title.textContent = view.faceplateLabel || view.title;
                title.style.cssText = 'font-weight:bold;font-size:16px;margin-bottom:4px;';
                const name = document.createElement('div');
                name.textContent = [view.name, view.toolset].filter(Boolean).join(' · ');
                name.style.cssText = 'font-size:12px;color:#95a5a6;';
                details.append(title, name);
                item.appendChild(details);
                
                item.addEventListener('mouseenter', () => {
                    item.style.background = '#415a77';
                    item.style.borderLeftColor = '#3498db';
                    item.style.transform = 'translateX(4px)';
                });
                
                item.addEventListener('mouseleave', () => {
                    item.style.background = '#34495e';
                    item.style.borderLeftColor = 'transparent';
                    item.style.transform = 'translateX(0)';
                });
                
                item.addEventListener('click', async () => {
                    document.body.removeChild(dialog);
                    await designer.openListedView(view.filename);
                });
                
                list.appendChild(item);
            });
            
            content.appendChild(list);
            
            const btnCancel = document.createElement('button');
            btnCancel.textContent = 'Annuler';
            btnCancel.style.cssText = 'padding:10px 20px;background:#7f8c8d;color:white;border:none;border-radius:6px;cursor:pointer;font-size:14px;';
            btnCancel.addEventListener('click', () => document.body.removeChild(dialog));
            btnCancel.addEventListener('mouseenter', () => btnCancel.style.background = '#95a5a6');
            btnCancel.addEventListener('mouseleave', () => btnCancel.style.background = '#7f8c8d');
            
            content.appendChild(btnCancel);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            
        } catch (error) {
            console.error('Erreur lors du chargement des vues:', error);
            await modal.error(`Erreur lors du chargement des vues: ${error.message}`);
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerLibraryPanel;
if (typeof window !== 'undefined') window.DesignerLibraryPanel = DesignerLibraryPanel;