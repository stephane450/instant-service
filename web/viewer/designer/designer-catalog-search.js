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

class DesignerCatalogSearch {
    static folderStates = new WeakMap();

    static normalize(value) {
        return String(value || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLocaleLowerCase('fr');
    }

    static matches(view, query) {
        const text = this.normalize([view.title, view.name, view.toolset, view.faceplateLabel,
            view.faceplate?.name, view.faceplate?.template].filter(Boolean).join(' '));
        return this.normalize(query).trim().split(/\s+/).every(term => text.includes(term));
    }

    static createInput(id, label, onInput) {
        const input = document.createElement('input');
        input.type = 'search';
        input.id = id;
        input.className = 'catalog-search';
        input.placeholder = label;
        input.setAttribute('aria-label', label);
        input.addEventListener('input', onInput);
        return input;
    }

    static filterEntries(entries, query, predicate = () => true) {
        let visible = 0;
        for (const { view, element } of entries) {
            element.hidden = !this.matches(view, query) || !predicate(view);
            if (!element.hidden) visible++;
        }
        return visible;
    }

    static filterFolders(list, searching) {
        for (const folder of list.querySelectorAll('details[data-toolset]')) {
            if (searching) {
                if (!this.folderStates.has(folder)) this.folderStates.set(folder, folder.open);
                folder.hidden = !Array.from(folder.querySelectorAll('.view-item')).some(item => !item.hidden);
                if (!folder.hidden) folder.open = true;
            } else {
                folder.hidden = false;
                if (this.folderStates.has(folder)) {
                    folder.open = this.folderStates.get(folder);
                    this.folderStates.delete(folder);
                }
            }
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerCatalogSearch;
else window.DesignerCatalogSearch = DesignerCatalogSearch;