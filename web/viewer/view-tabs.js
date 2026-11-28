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

class ViewTabs {
    constructor(document = {}) {
        const tabs = document.tabs;
        if (tabs !== undefined && (!Array.isArray(tabs) || !tabs.length)) throw new Error('Liste des états invalide');
        this.explicit = tabs !== undefined;
        this.tabs = structuredClone(tabs || [{ id: 'main', name: 'Standard', shapes: document.shapes || [] }]);
        const ids = new Set();
        for (const tab of this.tabs) {
            if (!tab || typeof tab.id !== 'string' || !tab.id.trim() || ids.has(tab.id)
                || typeof tab.name !== 'string' || !tab.name.trim() || !Array.isArray(tab.shapes)) {
                throw new Error('État invalide ou identifiant duplique');
            }
            ids.add(tab.id);
        }
        this.defaultTabId = document.defaultTabId || this.tabs[0].id;
        if (!ids.has(this.defaultTabId)) throw new Error('État par defaut introuvable');
        this.activeTabId = this.defaultTabId;
    }

    get active() {
        return this.tabs.find(tab => tab.id === this.activeTabId);
    }

    resolve(id) {
        return this.tabs.find(tab => tab.id === id) || this.tabs.find(tab => tab.id === this.defaultTabId);
    }

    activate(id) {
        if (!this.tabs.some(tab => tab.id === id)) return false;
        this.activeTabId = id;
        return true;
    }

    validateName(name, exceptId) {
        const trimmed = String(name || '').trim();
        if (!trimmed || this.tabs.some(tab => tab.id !== exceptId && tab.name === trimmed)) {
            throw new Error('Le nom de l\'état doit etre renseigne et unique');
        }
        return trimmed;
    }

    add(name, duplicateId = null) {
        const label = this.validateName(name);
        const source = duplicateId === null ? null : this.tabs.find(tab => tab.id === duplicateId);
        if (duplicateId !== null && !source) throw new Error('État a dupliquer introuvable');
        const tab = { id: `tab_${globalThis.crypto.randomUUID()}`, name: label, shapes: structuredClone(source?.shapes || []) };
        this.tabs.push(tab);
        this.explicit = true;
        this.activeTabId = tab.id;
        return tab;
    }

    rename(id, name) {
        const tab = this.tabs.find(item => item.id === id);
        if (!tab) throw new Error('État introuvable');
        tab.name = this.validateName(name, id);
    }

    remove(id) {
        if (this.tabs.length === 1) throw new Error('Le dernier état ne peut pas etre supprime');
        const index = this.tabs.findIndex(tab => tab.id === id);
        if (index < 0) throw new Error('État introuvable');
        this.tabs.splice(index, 1);
        if (this.defaultTabId === id) this.defaultTabId = this.tabs[0].id;
        if (this.activeTabId === id) this.activeTabId = this.defaultTabId;
    }

    setDefault(id) {
        if (!this.tabs.some(tab => tab.id === id)) throw new Error('État introuvable');
        this.defaultTabId = id;
        this.explicit = true;
    }

    serialize() {
        return {
            shapes: this.resolve(this.defaultTabId).shapes,
            ...(this.explicit ? { tabs: this.tabs, defaultTabId: this.defaultTabId } : {})
        };
    }

    static resolveDocument(document, id) {
        const tabs = document.tabs || [{ id: 'main', name: 'Standard', shapes: document.shapes || [] }];
        const defaultId = document.defaultTabId || tabs[0].id;
        const selected = tabs.find(tab => tab.id === (id || defaultId));
        return { tab: selected || tabs.find(tab => tab.id === defaultId), missing: !!id && !selected };
    }

    static allShapes(document) {
        return document.tabs ? new ViewTabs(document).tabs.flatMap(tab => tab.shapes) : document.shapes || [];
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = ViewTabs;
else window.ViewTabs = ViewTabs;