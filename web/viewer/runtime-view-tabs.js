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

const RuntimeTabsModel = typeof module !== 'undefined' && module.exports ? require('./view-tabs.js') : window.ViewTabs;
const RuntimePropertiesModel = typeof module !== 'undefined' && module.exports ? require('./symbol-properties.js') : window.SymbolProperties;

class RuntimeViewTabs {
    constructor(viewer) {
        this.viewer = viewer;
    }

    load(data) {
        this.model = new RuntimeTabsModel(data);
        this.propertyScope = RuntimePropertiesModel.scope(data.propertyDefinitions);
        this.viewer.shapes = this.viewer.symbolEngine.expandShapes(this.model.active.shapes, { propertyScope: this.propertyScope });
        this.reportWarnings();
    }

    activate(id) {
        if (id === this.model.activeTabId) return false;
        const tab = this.model.tabs.find(item => item.id === id);
        if (!tab) return false;
        const shapes = this.viewer.symbolEngine.expandShapes(tab.shapes, { propertyScope: this.propertyScope });
        if (this.viewer.bindingsActive) this.viewer.pubSubManager.unsubscribeAll();
        this.model.activate(id);
        this.viewer.shapes = shapes;
        this.viewer.render();
        this.reportWarnings();
        this.viewer.startBindings();
        return true;
    }

    reportWarnings() {
        const engine = this.viewer.symbolEngine;
        if (engine.missingTabs.size || engine.getMissingSymbols().length || engine.propertyWarnings.size) {
            this.viewer.showDebugError?.(engine.getLoadStatus('Référence manquante'));
        }
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = RuntimeViewTabs;
else window.RuntimeViewTabs = RuntimeViewTabs;