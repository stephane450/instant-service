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

const DesignerTabsModel = typeof module !== 'undefined' && module.exports ? require('../view-tabs.js') : window.ViewTabs;
const DesignerTabsBar = typeof module !== 'undefined' && module.exports ? require('../view-tabs-bar.js') : window.ViewTabsBar;
const DesignerDocumentProperties = typeof module !== 'undefined' && module.exports ? require('../symbol-properties.js') : window.SymbolProperties;

class DesignerViewTabs {
    constructor(designer) {
        this.designer = designer;
        this.model = new DesignerTabsModel({ shapes: designer.shapes });
        designer.propertyDefinitions ||= [];
        this.busy = false;
    }

    capture() {
        this.model.active.shapes = this.designer.shapes;
    }

    serialize() {
        this.capture();
        return { ...this.model.serialize(), ...(this.designer.propertyDefinitions.length
            ? { propertyDefinitions: structuredClone(this.designer.propertyDefinitions) } : {}) };
    }

    snapshot() {
        this.capture();
        return structuredClone({ tabs: this.model.tabs, defaultTabId: this.model.defaultTabId,
            activeTabId: this.model.activeTabId, tabsExplicit: this.model.explicit, shapes: this.designer.shapes,
            propertyDefinitions: this.designer.propertyDefinitions });
    }

    load(data, activeTabId, normalize = false) {
        const model = new DesignerTabsModel(data);
        const definitions = DesignerDocumentProperties.definitions(data.propertyDefinitions);
        if (data.tabsExplicit !== undefined) model.explicit = data.tabsExplicit;
        if (normalize) for (const tab of model.tabs) tab.shapes = tab.shapes.map(shape => this.designer.normalizeShape(shape));
        if (activeTabId) model.activate(activeTabId);
        this.model = model;
        this.designer.propertyDefinitions = structuredClone(definitions);
        this.syncActive();
    }

    syncActive() {
        const designer = this.designer;
        designer.shapes = this.model.active.shapes;
        designer.selectedShape = null;
        designer.selectedShapes = [];
        designer.rebuildNameCounters();
        for (const shape of designer.shapes) {
            const match = shape.id?.match(/^shape_(\d+)$/);
            if (match) designer.shapeCounter = Math.max(designer.shapeCounter || 0, Number(match[1]) + 1);
        }
        this.renderBar();
    }

    activate(id) {
        if (id === this.model.activeTabId || !this.model.tabs.some(tab => tab.id === id)) return false;
        this.designer.selectTool('select');
        this.capture();
        this.model.activate(id);
        this.syncActive();
        this.refresh();
        return true;
    }

    refresh() {
        this.designer.render();
        this.designer.updatePropertiesPanel();
        this.designer.updateExplorer();
        this.designer.updateGroupButtons();
    }

    renderBar() {
        const container = typeof document !== 'undefined' ? document.getElementById?.('view-tabs-bar') : null;
        if (!container) return;
        const callbacks = { select: id => this.activate(id), busy: this.busy };
        for (const command of ['add', 'duplicate', 'rename', 'remove', 'setDefault']) callbacks[command] = () => this.command(command);
        DesignerTabsBar.render(container, this.model, callbacks);
    }

    async command(command) {
        if (this.busy || this.designer.isReplacingView) return false;
        this.busy = true;
        this.renderBar();
        const model = this.model;
        const tab = model.active;
        try {
            this.capture();
            let name;
            if (['add', 'duplicate', 'rename'].includes(command)) {
                name = await modal.prompt('Nom de l\'état', command === 'rename' ? tab.name
                    : command === 'duplicate' ? `${tab.name} copie` : 'Nouvel état');
                if (name === null || model !== this.model) return false;
                if (command === 'rename' && name.trim() === tab.name) return false;
            }
            if (command === 'remove' && !await modal.confirm(`Supprimer l'état « ${tab.name} » et son contenu ?`)) return false;
            if (model !== this.model) return false;
            this.designer.selectTool('select');
            if (command === 'add') model.add(name);
            else if (command === 'duplicate') model.add(name, tab.id);
            else if (command === 'rename') model.rename(tab.id, name);
            else if (command === 'remove') model.remove(tab.id);
            else if (command === 'setDefault') model.setDefault(tab.id);
            else return false;
            this.syncActive();
            this.designer.saveState();
            this.refresh();
            return true;
        } catch (error) {
            await modal.error(error.message);
            return false;
        } finally {
            this.busy = false;
            this.renderBar();
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerViewTabs;
else window.DesignerViewTabs = DesignerViewTabs;