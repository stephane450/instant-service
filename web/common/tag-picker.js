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
(function (global) {
    'use strict';

    class TagPicker {
        static buildTree(tags) {
            const root = { children: new Map(), tags: [] };
            const ids = new Set();
            for (const tag of tags) {
                if (!tag.id || ids.has(tag.id)) continue;
                ids.add(tag.id);
                let branch = root;
                for (const name of tag.group || []) {
                    if (!branch.children.has(name)) branch.children.set(name, { children: new Map(), tags: [] });
                    branch = branch.children.get(name);
                }
                branch.tags.push(tag);
            }
            return root;
        }

        constructor(options) {
            this.options = options;
            this.tags = [];
            this.pending = new Map();
            this.requestId = 0;
            this.dialog = document.createElement('dialog');
            this.dialog.className = 'tag-picker';
            this.dialog.setAttribute('aria-label', 'Sélection de tags');
            this.dialog.innerHTML = `
                <div class="tag-picker-heading"><h2>Sélection de tags</h2><button type="button" data-close title="Fermer" aria-label="Fermer"><i data-lucide="x"></i></button></div>
                <label class="tag-picker-search">Rechercher<input type="search" placeholder="Nom ou chemin" autocomplete="off"></label>
                <div class="tag-picker-status" role="status" aria-live="polite"></div>
                <div class="tag-picker-tree"></div>
                <div class="tag-picker-actions"><button type="button" data-cancel>Annuler</button><button type="button" data-confirm class="primary" disabled>Ajouter</button></div>`;
            if (options.title) {
                this.dialog.setAttribute('aria-label', options.title);
                this.dialog.querySelector('h2').textContent = options.title;
            }
            document.body.appendChild(this.dialog);
            this.search = this.dialog.querySelector('input');
            this.status = this.dialog.querySelector('.tag-picker-status');
            this.tree = this.dialog.querySelector('.tag-picker-tree');
            this.confirm = this.dialog.querySelector('[data-confirm]');
            this.dialog.querySelector('[data-close]').onclick = () => this.dialog.close();
            this.dialog.querySelector('[data-cancel]').onclick = () => this.dialog.close();
            this.search.addEventListener('input', () => this.render());
            this.confirm.onclick = () => {
                const selected = [...this.pending.values()];
                this.dialog.close();
                this.options.onSelect(selected);
            };
        }

        async open() {
            if (this.dialog.open) return;
            const requestId = ++this.requestId;
            this.pending.clear();
            this.tags = [];
            this.existing = new Set(this.options.selectedIds());
            this.limit = Math.max(0, (this.options.maxSelected || 8) - this.existing.size);
            this.search.value = '';
            this.tree.replaceChildren();
            this.confirm.disabled = true;
            this.status.textContent = 'Chargement des tags...';
            this.dialog.showModal();
            global.lucide?.createIcons();
            try {
                const tags = await this.options.loadTags();
                if (!this.dialog.open || requestId !== this.requestId) return;
                this.tags = tags;
                this.render();
            } catch (error) {
                if (!this.dialog.open || requestId !== this.requestId) return;
                this.status.textContent = error.message;
            }
        }

        render() {
            const search = this.search.value.trim().toLocaleLowerCase('fr-FR');
            const tags = this.tags.filter((tag) => [...(tag.group || []), tag.label].join(' / ').toLocaleLowerCase('fr-FR').includes(search));
            const root = TagPicker.buildTree(tags);
            this.tree.replaceChildren();
            const appendBranch = (branch, container, expanded = false) => {
                [...branch.children].sort(([left], [right]) => left.localeCompare(right, 'fr')).forEach(([name, child]) => {
                    const details = document.createElement('details');
                    const expand = expanded || (this.options.expandedGroups || []).includes(name);
                    details.open = Boolean(search) || expand;
                    const summary = document.createElement('summary');
                    summary.textContent = name;
                    const nested = document.createElement('div');
                    nested.className = 'tag-picker-branch';
                    appendBranch(child, nested, expand);
                    details.append(summary, nested);
                    container.appendChild(details);
                });
                branch.tags.forEach((tag) => {
                    const label = document.createElement('label');
                    label.className = 'tag-picker-choice';
                    label.title = [...(tag.group || []), tag.label].join(' / ');
                    const checkbox = document.createElement('input');
                    checkbox.type = 'checkbox';
                    checkbox.value = tag.id;
                    checkbox.checked = this.existing.has(tag.id) || this.pending.has(tag.id);
                    checkbox.addEventListener('change', () => {
                        if (checkbox.checked) this.pending.set(tag.id, tag);
                        else this.pending.delete(tag.id);
                        this.updateChoices();
                    });
                    const name = document.createElement('span');
                    name.textContent = tag.name || tag.label;
                    const unit = document.createElement('small');
                    unit.textContent = tag.unit || '';
                    label.append(checkbox, name, unit);
                    container.appendChild(label);
                });
            };
            appendBranch(root, this.tree);
            this.updateChoices(tags.length);
        }

        updateChoices(count) {
            if (count != null) this.visibleCount = count;
            this.tree.querySelectorAll('input').forEach((checkbox) => {
                checkbox.disabled = this.existing.has(checkbox.value) || (!checkbox.checked && this.pending.size >= this.limit);
            });
            this.confirm.disabled = this.pending.size === 0;
            this.confirm.textContent = this.pending.size ? `Ajouter (${this.pending.size})` : 'Ajouter';
            this.status.textContent = `${this.visibleCount || 0} tag(s) · ${this.pending.size} sélectionné(s) · ${this.limit} place(s) disponible(s)`;
        }

        destroy() {
            ++this.requestId;
            this.dialog.close();
            this.dialog.remove();
        }
    }

    global.TagPicker = TagPicker;
})(window);