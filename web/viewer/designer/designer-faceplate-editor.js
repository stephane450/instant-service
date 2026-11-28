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

const FaceplateEditorApi = typeof module !== 'undefined' && module.exports
    ? require('../faceplates.js') : window.Faceplates;

class DesignerFaceplateEditor {
    constructor(designer) {
        this.designer = designer;
        this.definition = null;
        this.fields = [];
    }

    get api() {
        return this.designer.getFaceplateClient();
    }

    async createFromView(view = null) {
        try {
            const templates = (await this.api.metadata()).filter(template => !template.is_builtin);
            if (!templates.length) {
                await modal.error('Aucun template IS utilisateur n’est disponible.');
                return false;
            }
            await this.designer.updateViewsList();
            const views = (this.designer.availableViews || []).filter(item => !item.faceplate && item.library !== 'shared');
            const definition = await this.requestDefinition(view, templates, views);
            if (!definition) return false;
            if (definition.openId) return this.open(definition.openId);
            const source = views.find(item => item.name === definition.symbolName);
            let createdSymbol = false;
            if (!source) {
                const content = { name: definition.symbolName, title: definition.name,
                    library: 'project', toolset: '', width: 400, height: 300,
                    background: '#ffffff', referencePoint: { x: 0, y: 0 }, shapes: [] };
                const response = await this.designer.getLibraryClient().saveView(`${definition.symbolName}.json`, content, false);
                const result = await response.json();
                if (!response.ok || !result.success) throw new Error(result.error || result.message || 'Création du graphique impossible.');
                createdSymbol = true;
            }
            try {
                await this.api.save(definition);
            } catch (error) {
                if (createdSymbol) await this.designer.getLibraryClient().deleteView(`${definition.symbolName}.json`);
                throw error;
            }
            await this.designer.updateViewsList();
            return this.open(definition.id);
        } catch (error) {
            await modal.error(error.message);
            return false;
        }
    }

    static creationGroups(templates, definitions) {
        return (templates || []).filter(template => !template.is_builtin)
            .map(template => ({ template, faceplates: (definitions || []).filter(item => item.template === template.name) }))
            .sort((left, right) => left.template.name.localeCompare(right.template.name));
    }

    requestDefinition(view, templates, views = []) {
        return new Promise(resolve => {
            const dialog = modal.createModal();
            const content = modal.createContent('Faceplates des templates');
            content.classList.add('faceplate-create-dialog', 'faceplate-explorer-dialog');
            content.setAttribute('role', 'dialog');
            content.setAttribute('aria-modal', 'true');
            content.setAttribute('aria-label', 'Faceplates des templates');
            Object.assign(content.style, { width: 'min(1000px, calc(100vw - 24px))', minWidth: '0',
                maxWidth: 'calc(100vw - 24px)', height: 'min(760px, calc(100vh - 24px))',
                maxHeight: 'calc(100vh - 24px)', display: 'flex', flexDirection: 'column', overflow: 'hidden' });
            const body = content._bodyDiv || content;
            Object.assign(body.style, { padding: '16px', flex: '1', minHeight: '0', display: 'flex', flexDirection: 'column' });
            const explorer = document.createElement('div');
            explorer.className = 'faceplate-explorer';
            const tree = document.createElement('div');
            tree.className = 'faceplate-instance-tree';
            tree.setAttribute('aria-label', 'Templates IS');
            const root = document.createElement('details');
            root.open = true;
            const rootTitle = document.createElement('summary');
            rootTitle.textContent = 'Templates IS';
            root.appendChild(rootTitle);
            tree.appendChild(root);
            const detail = document.createElement('div');
            detail.className = 'faceplate-template-detail';
            const heading = document.createElement('h3');
            heading.textContent = 'Sélectionnez un template';
            const attachedHeading = document.createElement('h4');
            attachedHeading.textContent = 'Faceplates associés';
            const attached = document.createElement('div');
            attached.className = 'symbol-choice-list faceplate-gallery faceplate-attached-gallery';
            const add = modal.createButton('Nouveau faceplate', '#2878a0');
            add.disabled = true;
            const form = document.createElement('div');
            form.className = 'faceplate-create-form';
            form.hidden = true;
            const modeLabel = document.createElement('label');
            modeLabel.textContent = 'Source graphique';
            modeLabel.htmlFor = 'faceplate-source-mode';
            const mode = document.createElement('select');
            mode.id = 'faceplate-source-mode';
            for (const [value, text] of [['blank', 'Faceplate vierge'], ['view', 'Depuis une vue existante']]) {
                const option = document.createElement('option');
                option.value = value;
                option.textContent = text;
                option.disabled = value === 'view' && !views.length;
                mode.appendChild(option);
            }
            mode.value = view ? 'view' : 'blank';
            const sourceLabel = document.createElement('label');
            sourceLabel.textContent = 'Vue';
            sourceLabel.htmlFor = 'faceplate-source-view';
            const sourceSelect = document.createElement('select');
            sourceSelect.id = 'faceplate-source-view';
            for (const source of views) {
                const option = document.createElement('option');
                option.value = source.name;
                option.textContent = `${source.title || source.name} (${source.name})`;
                sourceSelect.appendChild(option);
            }
            if (view) sourceSelect.value = view.name;
            const refreshSource = () => {
                sourceLabel.hidden = sourceSelect.hidden = mode.value !== 'view';
            };
            mode.addEventListener('change', refreshSource);
            refreshSource();
            const nameLabel = document.createElement('label');
            nameLabel.textContent = 'Nom du faceplate';
            nameLabel.htmlFor = 'faceplate-name';
            const nameInput = document.createElement('input');
            nameInput.id = 'faceplate-name';
            nameInput.type = 'text';
            nameInput.value = view ? `${view.title || view.name} Faceplate` : '';
            nameInput.maxLength = 100;
            const error = document.createElement('p');
            error.className = 'faceplate-form-error';
            error.setAttribute('role', 'alert');
            error.hidden = true;
            form.append(nameLabel, nameInput, modeLabel, mode, sourceLabel, sourceSelect, error);
            detail.append(heading, attachedHeading, attached, add, form);
            explorer.append(tree, detail);
            body.appendChild(explorer);
            const buttons = document.createElement('div');
            buttons.className = 'faceplate-dialog-buttons';
            let settled = false;
            const finish = value => {
                if (settled) return;
                settled = true;
                modal.closeModal(dialog);
                resolve(value);
            };
            const cancel = modal.createButton('Annuler', '#7f8c8d');
            cancel.addEventListener('click', () => finish(null));
            const confirm = modal.createButton('Créer', '#2878a0');
            confirm.hidden = true;
            let selectedTemplate = null;
            add.addEventListener('click', () => {
                if (!selectedTemplate) return;
                form.hidden = false;
                confirm.hidden = false;
                add.hidden = true;
                nameInput.value = view ? `${view.title || view.name} Faceplate` : `${selectedTemplate.name} Faceplate`;
                nameInput.focus();
                nameInput.select();
            });
            for (const group of DesignerFaceplateEditor.creationGroups(templates, this.designer.availableFaceplates)) {
                const button = document.createElement('button');
                button.type = 'button';
                button.textContent = group.template.name;
                button.setAttribute('aria-pressed', 'false');
                button.addEventListener('click', () => {
                    selectedTemplate = group.template;
                    for (const item of root.querySelectorAll('button')) item.setAttribute('aria-pressed', String(item === button));
                    heading.textContent = group.template.name;
                    form.hidden = true;
                    confirm.hidden = true;
                    error.hidden = true;
                    add.hidden = false;
                    add.disabled = false;
                    attached.replaceChildren();
                    for (const faceplate of group.faceplates) {
                        const item = document.createElement('button');
                        item.type = 'button';
                        item.className = 'symbol-choice';
                        item.title = `Ouvrir ${faceplate.name}`;
                        const graphic = (this.designer.availableViews || []).find(candidate => candidate.name === faceplate.symbolName
                            && (candidate.library || 'project') === faceplate.symbolLibrary);
                        if (graphic?.thumbnail) {
                            const image = document.createElement('img');
                            image.src = graphic.thumbnail;
                            image.alt = '';
                            image.className = 'symbol-choice-thumbnail';
                            item.appendChild(image);
                        }
                        const title = document.createElement('span');
                        title.className = 'symbol-choice-title';
                        title.textContent = faceplate.name;
                        item.appendChild(title);
                        item.addEventListener('click', () => finish({ openId: faceplate.id }));
                        attached.appendChild(item);
                    }
                    if (!group.faceplates.length) {
                        const empty = document.createElement('p');
                        empty.className = 'symbol-picker-empty';
                        empty.textContent = 'Aucun faceplate associé.';
                        empty.setAttribute('role', 'status');
                        attached.appendChild(empty);
                    }
                });
                root.appendChild(button);
            }
            confirm.addEventListener('click', () => {
                if (!selectedTemplate || form.hidden) return;
                const name = nameInput.value.trim();
                const id = name.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
                    .replace(/[^a-z0-9_-]+/g, '-').replace(/^-+|-+$/g, '');
                if (!name || !id) {
                    error.textContent = 'Saisissez un nom valide.';
                    error.hidden = false;
                    nameInput.focus();
                    return;
                }
                if ((this.designer.availableFaceplates || []).some(item => item.id === id)
                    || (mode.value === 'blank' && (this.designer.availableViews || []).some(item => item.name === id))) {
                    error.textContent = 'Ce nom est déjà utilisé. Choisissez un autre nom.';
                    error.hidden = false;
                    nameInput.focus();
                    return;
                }
                const source = mode.value === 'view' ? views.find(item => item.name === sourceSelect.value) : null;
                if (mode.value === 'view' && !source) return;
                finish({ id, name, template: selectedTemplate.name, symbolName: source ? source.name : id,
                    symbolLibrary: source?.library || 'project', mappings: [] });
            });
            buttons.append(cancel, confirm);
            content.appendChild(buttons);
            dialog.addEventListener('keydown', event => {
                if (event.key === 'Escape') { event.preventDefault(); finish(null); }
                event.stopPropagation();
            });
            document.removeEventListener('keydown', dialog._escHandler);
            dialog._escHandler = () => {};
            dialog.addEventListener('click', event => {
                if (event.target === dialog) { event.stopImmediatePropagation(); finish(null); }
            }, true);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            root.querySelector('button')?.focus();
        });
    }

    async open(id) {
        try {
            const definition = await this.api.get(id);
            const templates = await this.api.metadata();
            this.fields = FaceplateEditorApi.fieldsForTemplate(templates, definition.template);
            const loaded = await this.designer.loadViewFromServer(`${definition.symbolName}.json`, definition);
            if (!loaded) return false;
            this.definition = definition;
            this.designer.activeFaceplate = definition;
            this.designer.updateFaceplateModeIndicator();
            this.designer.updatePropertiesPanel();
            return true;
        } catch (error) {
            await modal.error(error.message);
            return false;
        }
    }

    static placementGroups(views, snapshot, currentView) {
        const groups = new Map();
        for (const view of views || []) {
            if (!view.faceplate || view.name === currentView) continue;
            const template = view.faceplate.template;
            if (!groups.has(template)) groups.set(template, { template,
                instances: FaceplateEditorApi.templateInstances(snapshot, template), views: [] });
            groups.get(template).views.push(view);
        }
        return [...groups.values()].sort((left, right) => left.template.localeCompare(right.template));
    }

    async choosePlacement() {
        await this.designer.updateViewsList();
        const snapshot = await this.api.snapshot();
        const groups = DesignerFaceplateEditor.placementGroups(this.designer.availableViews, snapshot, this.designer.viewName);
        if (!groups.length) {
            await modal.error('Aucun faceplate disponible pour ce projet.');
            return null;
        }
        return new Promise(resolve => {
            const dialog = modal.createModal();
            const content = modal.createContent('Insérer un faceplate');
            content.classList.add('faceplate-explorer-dialog');
            Object.assign(content.style, { width: 'min(1000px, calc(100vw - 24px))',
                minWidth: '0', maxWidth: 'calc(100vw - 24px)', height: 'min(680px, calc(100vh - 24px))',
                maxHeight: 'calc(100vh - 24px)', display: 'flex', flexDirection: 'column',
                overflow: 'hidden', borderRadius: '6px' });
            content.setAttribute('role', 'dialog');
            content.setAttribute('aria-modal', 'true');
            content.setAttribute('aria-label', 'Insérer un faceplate');
            const body = content._bodyDiv || content;
            body.classList.add('faceplate-explorer-body');
            Object.assign(body.style, { padding: '16px', flex: '1', minHeight: '0', display: 'flex', flexDirection: 'column' });
            const explorer = document.createElement('div');
            explorer.className = 'faceplate-explorer';
            const tree = document.createElement('div');
            tree.className = 'faceplate-instance-tree';
            tree.setAttribute('aria-label', 'Templates et instances');
            const gallery = document.createElement('div');
            gallery.className = 'symbol-choice-list faceplate-gallery';
            gallery.setAttribute('aria-label', 'Faceplates compatibles');
            const empty = document.createElement('p');
            empty.className = 'symbol-picker-empty';
            empty.textContent = 'Sélectionnez une instance.';
            empty.setAttribute('role', 'status');
            gallery.appendChild(empty);
            let selection = null;
            let settled = false;
            const confirm = modal.createButton('Insérer', '#2878a0');
            confirm.disabled = true;
            const finish = value => {
                if (settled) return;
                settled = true;
                modal.closeModal(dialog);
                resolve(value);
            };
            const selectInstance = (group, instance, instanceButton) => {
                selection = null;
                confirm.disabled = true;
                for (const button of tree.querySelectorAll('button')) {
                    button.setAttribute('aria-pressed', String(button === instanceButton));
                }
                gallery.replaceChildren();
                for (const view of group.views) {
                    const button = document.createElement('button');
                    button.type = 'button';
                    button.className = `symbol-choice${view.thumbnail ? '' : ' without-thumbnail'}`;
                    button.setAttribute('aria-pressed', 'false');
                    if (view.thumbnail) {
                        const image = document.createElement('img');
                        image.src = view.thumbnail;
                        image.alt = '';
                        image.className = 'symbol-choice-thumbnail';
                        button.appendChild(image);
                    }
                    const title = document.createElement('span');
                    title.className = 'symbol-choice-title';
                    title.textContent = view.faceplate.name;
                    const name = document.createElement('span');
                    name.className = 'symbol-choice-name';
                    name.textContent = [view.name, view.toolset].filter(Boolean).join(' / ');
                    button.append(title, name);
                    const select = () => {
                        selection = { view, instancePath: instance.path };
                        for (const item of gallery.querySelectorAll('button')) {
                            item.classList.toggle('selected', item === button);
                            item.setAttribute('aria-pressed', String(item === button));
                        }
                        confirm.disabled = false;
                    };
                    button.addEventListener('click', select);
                    button.addEventListener('dblclick', () => { select(); finish(selection); });
                    gallery.appendChild(button);
                }
            };
            for (const group of groups) {
                const folder = document.createElement('details');
                folder.open = true;
                const summary = document.createElement('summary');
                summary.textContent = `${group.template} (${group.instances.length})`;
                folder.appendChild(summary);
                for (const instance of group.instances) {
                    const button = document.createElement('button');
                    button.type = 'button';
                    button.textContent = instance.path;
                    button.setAttribute('aria-pressed', 'false');
                    button.addEventListener('click', () => selectInstance(group, instance, button));
                    folder.appendChild(button);
                }
                if (!group.instances.length) {
                    const message = document.createElement('p');
                    message.textContent = 'Aucune instance disponible.';
                    folder.appendChild(message);
                }
                tree.appendChild(folder);
            }
            const cancel = modal.createButton('Annuler', '#7f8c8d');
            cancel.addEventListener('click', () => finish(null));
            confirm.addEventListener('click', () => { if (selection) finish(selection); });
            dialog.addEventListener('keydown', event => {
                if (event.key === 'Escape') { event.preventDefault(); finish(null); }
                event.stopPropagation();
            });
            document.removeEventListener('keydown', dialog._escHandler);
            dialog._escHandler = () => {};
            dialog.addEventListener('click', event => {
                if (event.target === dialog) { event.stopImmediatePropagation(); finish(null); }
            }, true);
            const buttons = document.createElement('div');
            buttons.className = 'faceplate-dialog-buttons';
            buttons.append(cancel, confirm);
            explorer.append(tree, gallery);
            body.append(explorer, buttons);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            tree.querySelector('button')?.focus();
        });
    }

    chooseInstance(definition) {
        return this.api.snapshot().then(snapshot => {
            const instances = FaceplateEditorApi.templateInstances(snapshot, definition.template);
            if (!instances.length) throw new Error(`Aucune instance du template ${definition.template} n’est disponible.`);
            return new Promise(resolve => {
                const dialog = modal.createModal();
                const content = modal.createContent(`Choisir une instance : ${definition.template}`);
                const select = document.createElement('select');
                select.id = 'faceplate-instance-select';
                for (const instance of instances) {
                    const option = document.createElement('option');
                    option.value = instance.path;
                    option.textContent = instance.path;
                    select.appendChild(option);
                }
                content.appendChild(select);
                const buttons = document.createElement('div');
                buttons.className = 'faceplate-dialog-buttons';
                const finish = path => {
                    modal.closeModal(dialog);
                    resolve(path);
                };
                const cancel = modal.createButton('Annuler', '#7f8c8d');
                cancel.addEventListener('click', () => finish(null));
                const confirm = modal.createButton('Choisir', '#2878a0');
                confirm.addEventListener('click', () => finish(select.value));
                buttons.append(cancel, confirm);
                content.appendChild(buttons);
                dialog.appendChild(content);
                document.body.appendChild(dialog);
                select.focus();
            });
        });
    }

    async changeInstance(shape) {
        try {
            const definition = this.designer.availableFaceplates?.find(item => item.id === shape.faceplateId)
                || await this.api.get(shape.faceplateId);
            const instancePath = await this.chooseInstance(definition);
            if (!instancePath || instancePath === shape.faceplateInstancePath) return false;
            shape.faceplateInstancePath = instancePath;
            this.designer.saveState();
            this.designer.render();
            this.designer.updatePropertiesPanel();
            this.designer.updateStatus(`Faceplate lié à ${instancePath}`);
            return true;
        } catch (error) {
            await modal.error(error.message);
            return false;
        }
    }

    mappingEditor(shape, properties) {
        if (!this.definition || !shape || !this.fields.length) return '';
        const options = this.fields.map(field => `<option value="${this.escape(field.path)}">${this.escape(field.path)} : ${this.escape(field.fieldType)}</option>`).join('');
        const mappings = this.definition.mappings.map((mapping, index) => ({ mapping, index }))
            .filter(({ mapping }) => mapping.shapeId === shape.id)
            .map(({ mapping, index }) => `<div class="faceplate-mapping"><span>${this.escape(mapping.templateField)} → ${this.escape(mapping.property)}</span><button type="button" data-faceplate-edit="${index}" title="Modifier ce mapping" aria-label="Modifier le mapping ${this.escape(mapping.templateField)}">Modifier</button><button type="button" data-faceplate-unmap="${index}" title="Retirer ce mapping" aria-label="Retirer le mapping ${this.escape(mapping.templateField)}">×</button></div>`).join('');
        const props = properties.map(property => `<option value="${this.escape(property)}">${this.escape(property)}</option>`).join('');
        return `<div class="property-group faceplate-mapping-editor"><h4>Faceplate : ${this.escape(this.definition.template)}</h4>
            <div class="property-row"><label for="faceplate-field">Champ IS</label><select id="faceplate-field">${options}</select></div>
            <div class="property-row"><label for="faceplate-property">Propriété graphique</label><select id="faceplate-property">${props}</select></div>
            <button type="button" id="faceplate-add-mapping">Associer</button>
            <button type="button" id="faceplate-cancel-mapping" hidden>Annuler la modification</button>
            <div class="faceplate-mappings">${mappings || '<p>Aucun mapping pour cette forme.</p>'}</div></div>`;
    }

    setupMappingEditor(panel, shape, properties) {
        if (!this.definition) return;
        const fieldSelect = panel.querySelector('#faceplate-field');
        const propertySelect = panel.querySelector('#faceplate-property');
        const addButton = panel.querySelector('#faceplate-add-mapping');
        const cancelButton = panel.querySelector('#faceplate-cancel-mapping');
        if (!fieldSelect || !propertySelect || !addButton) return;
        let editingIndex = null;
        const resetEditing = () => {
            editingIndex = null;
            addButton.textContent = 'Associer';
            if (cancelButton) cancelButton.hidden = true;
        };
        const refreshProperties = () => {
            const field = this.fields.find(item => item.path === fieldSelect.value);
            const compatible = FaceplateEditorApi.compatibleProperties(field?.fieldType, properties);
            propertySelect.replaceChildren(...compatible.map(property => {
                const option = document.createElement('option');
                option.value = property;
                option.textContent = property;
                return option;
            }));
            addButton.disabled = compatible.length === 0;
        };
        fieldSelect.addEventListener('change', refreshProperties);
        refreshProperties();
        addButton.addEventListener('click', () => this.addMapping(shape, fieldSelect.value, propertySelect.value, editingIndex));
        cancelButton?.addEventListener('click', resetEditing);
        for (const button of panel.querySelectorAll('[data-faceplate-edit]')) {
            button.addEventListener('click', () => {
                editingIndex = Number(button.dataset.faceplateEdit);
                const mapping = this.definition.mappings[editingIndex];
                if (!mapping || mapping.shapeId !== shape.id) return resetEditing();
                fieldSelect.value = mapping.templateField;
                refreshProperties();
                propertySelect.value = mapping.property;
                addButton.textContent = 'Mettre à jour';
                if (cancelButton) cancelButton.hidden = false;
            });
        }
        for (const button of panel.querySelectorAll('[data-faceplate-unmap]')) {
            button.addEventListener('click', () => this.removeMapping(Number(button.dataset.faceplateUnmap)));
        }
    }

    async addMapping(shape, templateField, property, editingIndex = null) {
        const field = this.fields.find(item => item.path === templateField);
        if (!field || !FaceplateEditorApi.compatibleProperties(field.fieldType,
            this.designer.getBindableProperties(shape)).includes(property)) return;
        const mappings = this.definition.mappings.filter((mapping, index) => index !== editingIndex
            && !(mapping.shapeId === shape.id && mapping.property === property));
        mappings.push({ templateField, shapeId: shape.id, property });
        await this.persistMappings(mappings);
    }

    async removeMapping(index) {
        if (!Number.isInteger(index) || !this.definition.mappings[index]) return;
        const mappings = this.definition.mappings.filter((_, mappingIndex) => mappingIndex !== index);
        await this.persistMappings(mappings);
    }

    async persistMappings(mappings) {
        try {
            const definition = { ...this.definition, mappings };
            await this.api.save(definition);
            this.definition = definition;
            this.designer.activeFaceplate = definition;
            await this.designer.updateViewsList();
            this.designer.updatePropertiesPanel();
            this.designer.updateStatus('Mapping de faceplate enregistré');
        } catch (error) {
            await modal.error(error.message);
        }
    }

    async disassociate(definition) {
        return this.remove(definition, false);
    }

    async remove(definition, deleteSource = true) {
        const title = deleteSource ? 'Supprimer le faceplate' : 'Dissocier le faceplate';
        const detail = deleteSource
            ? 'La définition et son graphique source seront supprimés. Les instances déjà placées dépendant de ce faceplate pourront être affectées.'
            : 'Le graphique source sera conservé. Ses chemins this.* nécessiteront une nouvelle association à un template IS.';
        if (!await modal.confirm(title + ' « ' + definition.name + ' » ? ' + detail, title)) return false;
        const wasOpen = this.definition?.id === definition.id;
        if (wasOpen && !await this.designer.newView()) return false;
        try {
            await this.api.remove(definition.id, { deleteSource });
            await this.designer.updateViewsList();
            if (wasOpen && !deleteSource) {
                await this.designer.loadViewFromServer(definition.symbolName + '.json');
            }
            this.designer.updateStatus(deleteSource ? 'Faceplate supprimé' : 'Faceplate dissocié');
            return true;
        } catch (error) {
            await modal.error(error.message);
            return false;
        }
    }

    escape(value) {
        return String(value ?? '').replace(/[&<>"']/g, character => ({
            '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;'
        })[character]);
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerFaceplateEditor;
if (typeof window !== 'undefined') window.DesignerFaceplateEditor = DesignerFaceplateEditor;