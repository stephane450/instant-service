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

class ViewTabsBar {
    static render(container, model, callbacks) {
        container.replaceChildren();
        const list = document.createElement('div');
        list.className = 'view-tabs-list';
        list.setAttribute('role', 'tablist');
        list.setAttribute('aria-label', 'États de la vue');
        for (const tab of model.tabs) {
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'view-tab';
            button.dataset.tabId = tab.id;
            button.textContent = tab.name;
            button.title = tab.name + (tab.id === model.defaultTabId ? ' (par défaut)' : '');
            button.setAttribute('role', 'tab');
            button.setAttribute('aria-selected', String(tab.id === model.activeTabId));
            button.tabIndex = tab.id === model.activeTabId ? 0 : -1;
            button.addEventListener('click', () => callbacks.select(tab.id));
            button.addEventListener('keydown', event => {
                const index = model.tabs.findIndex(item => item.id === tab.id);
                const positions = { ArrowRight: (index + 1) % model.tabs.length,
                    ArrowLeft: (index + model.tabs.length - 1) % model.tabs.length, Home: 0, End: model.tabs.length - 1 };
                if (!(event.key in positions)) return;
                event.preventDefault();
                callbacks.select(model.tabs[positions[event.key]].id);
                container.querySelector('[aria-selected="true"]')?.focus();
            });
            list.appendChild(button);
        }
        container.appendChild(list);
        const commands = document.createElement('div');
        commands.className = 'view-tab-commands';
        for (const [command, icon, label] of [
            ['add', 'new', 'Ajouter un état vide'], ['duplicate', 'copy', 'Dupliquer cet état'],
            ['rename', 'rename', 'Renommer cet état'], ['setDefault', 'default-tab', 'Définir comme état par défaut'],
            ['remove', 'delete', 'Supprimer cet état']
        ]) {
            if (!callbacks[command]) continue;
            const button = document.createElement('button');
            button.type = 'button';
            button.className = 'view-tab-command';
            button.title = label;
            button.setAttribute('aria-label', label);
            button.disabled = callbacks.busy || (command === 'remove' && model.tabs.length === 1)
                || (command === 'setDefault' && model.activeTabId === model.defaultTabId);
            const image = document.createElement('img');
            image.src = `icons/${icon}.svg`;
            image.alt = '';
            button.appendChild(image);
            button.addEventListener('click', callbacks[command]);
            commands.appendChild(button);
        }
        container.appendChild(commands);
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = ViewTabsBar;
else window.ViewTabsBar = ViewTabsBar;