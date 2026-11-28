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
/* Liste personnelle : table Energy, recherche locale et commandes de ligne.
 * La navigation et les mutations restent dans le contrôleur, via les callbacks. */
(function () {
    'use strict';
    const text = (key) => window.EnergyDashboardText(key);
    function node(tag, className, value) {
        const result = document.createElement(tag); result.className = className || '';
        if(value != null) result.textContent = value; return result;
    }
    function icon(name) {
        const result = node('i'); result.dataset.lucide = name; result.setAttribute('aria-hidden','true'); return result;
    }
    const normalize = (value) => value.normalize('NFD').replace(/[\u0300-\u036f]/g,'').toLocaleLowerCase();

    function render(container, dashboards, actions) {
        const panel = node('div','dashboard-list');
        const toolbar = node('div','dashboard-list-toolbar');
        const label = node('label','dashboard-list-search');
        const search = node('input'); search.type = 'search'; search.placeholder = text('searchDashboards');
        search.setAttribute('aria-label',text('searchDashboards')); search.dataset.dashboardSearch = '';
        label.append(icon('search'),search);
        const count = node('span','dashboard-list-count'); count.setAttribute('aria-live','polite');
        toolbar.append(label,count);
        const wrap = node('div','table-wrap'); const table = node('table','data-table dashboard-list-table');
        const head = node('thead'); const headings = node('tr');
        for(const key of ['dashboardSingular','widgets','lastModified','actions']) {
            const heading = node('th','',text(key)); heading.scope = 'col'; headings.append(heading);
        }
        head.append(headings);const body = node('tbody');table.append(head,body);wrap.append(table);panel.append(toolbar,wrap);container.append(panel);

        function draw() {
            const query = normalize(search.value.trim());
            const visible = dashboards.filter((item) => normalize(`${item.name} ${item.description}`).includes(query));
            body.replaceChildren();count.textContent = `${visible.length} ${text(visible.length === 1 ? 'dashboardSingular' : 'dashboardPlural')}`;
            for(const item of visible) {
                const row = node('tr'); row.dataset.dashboardId = item.id;
                const nameCell = node('td');const identity = node('div','dashboard-list-identity');
                const symbol = node('span','dashboard-list-symbol');symbol.append(icon('layout-dashboard'));
                const title = node('div','dashboard-list-title');
                const open = node('button','dashboard-list-name',item.name);open.type='button';open.title=`${text('open')} · ${item.name}`;open.onclick=()=>actions.open(item);
                title.append(open);if(item.description)title.append(node('p','dashboard-list-description',item.description));
                identity.append(symbol,title);nameCell.append(identity);
                const widgets = node('td','dashboard-list-widget-count');widgets.append(node('span','badge',item.widgets.length));
                const modified = node('td','dashboard-list-modified');
                const time = node('time','',window.EnergyDashboardRender.date(item.updated_at));time.dateTime=new Date(item.updated_at).toISOString();modified.append(time);
                const commandCell = node('td');const commands = node('div','dashboard-list-actions');
                for(const [key, callback, glyph] of [['open',actions.open,'arrow-up-right'],['renamed',actions.rename,'pencil'],['duplicate',actions.duplicate,'copy'],['remove',actions.remove,'trash-2']]) {
                    const button = node('button',`btn btn-secondary dashboard-list-icon${key==='remove'?' dashboard-list-delete':''}`);
                    button.type='button';button.title=`${text(key)} · ${item.name}`;button.setAttribute('aria-label',button.title);button.dataset.listAction=key;
                    if(['duplicate','remove'].includes(key)) { button.dataset.mutation='true';button.disabled=!!actions.isBusy?.(); }
                    button.append(icon(glyph),node('span','dashboard-list-action-label',text(key)));button.onclick=()=>callback(item);commands.append(button);
                }
                commandCell.append(commands);row.append(nameCell,widgets,modified,commandCell);body.append(row);
            }
            if(!visible.length) {
                const row=node('tr');const cell=node('td','dashboard-list-empty');cell.colSpan=4;
                cell.append(icon('layout-dashboard'),node('strong','',text(dashboards.length?'noDashboardResults':'noDashboards')),
                    node('p','',text(dashboards.length?'changeSearch':'empty')));row.append(cell);body.append(row);
            }
            // Même bibliothèque d'icônes que Compteurs et KPI ; les libellés
            // restent présents en secours si elle n'est pas disponible.
            window.lucide?.createIcons();
        }
        search.oninput=draw;draw();
    }
    window.EnergyDashboardList = { render };
})();
