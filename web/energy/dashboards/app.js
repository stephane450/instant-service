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
/* Contrôleur des dashboards : navigation, copie de travail et cycle des requêtes.
 * Le stockage, les formulaires, les calculs et les rendus ont leurs modules dédiés. */
(function () {
    'use strict';
    const model = window.EnergyDashboardModel, api = window.EnergyDashboardApi;
    const editor = window.EnergyDashboardEditor, renderer = window.EnergyDashboardRender;
    const text = (key) => window.EnergyDashboardText(key);
    const root = document.getElementById('energyDashboards');
    if (!root) return;
    let catalog, current = null, draft = null, editing = false, dirty = false, busy = false;
    let readFilters, status, grid, booted = false, navigation = 0, cycle = 0;
    let appliedFilters = null;
    let layoutInteraction = null;
    const requests = new Map(), cache = new Map();
    function node(tag, className, value) {
        const element = document.createElement(tag); if (className) element.className = className;
        if (value != null) element.textContent = value; return element;
    }
    function button(key, callback, className = 'btn btn-secondary') {
        const control = node('button', className, text(key)); control.type = 'button'; control.onclick = callback; return control;
    }
    function stop() { layoutInteraction?.cancel(); cycle++; requests.forEach((r) => r.abort()); requests.clear(); }
    function definition(value) {
        const { name, description, settings, widgets, public: published = false } = value;
        return model.clone({ name, description, settings, widgets, public: published });
    }
    function mayLeave() { return !editing || !dirty || window.confirm(text('confirmLeave')); }
    function error(message) { if (status) { status.textContent = message; status.focus(); } }
    async function mutate(callback) {
        if (busy) return;
        busy = true;
        root.querySelectorAll('[data-mutation]').forEach((b) => b.disabled = true);
        try { await callback(); } catch (e) {
            error(e.message);
            if (e.status === 409 && draft && editing) {
                status.append(button('saveCopy', () => mutate(async () => {
                    draft.settings = readFilters();
                    const copy = definition(draft); copy.name = `${text('copied')} ${copy.name}`.slice(0, 80);
                    copy.widgets.forEach((w) => w.id = model.id());
                    current = await api.create(copy); draft = definition(current); editing = dirty = false; showWorkspace();
                })), button('reload', () => mutate(async () => {
                    if (!mayLeave()) return;
                    const latest = (await api.list()).find((d) => d.id === current?.id);
                    if (!latest) throw new Error(text('unavailable'));
                    current = latest; draft = definition(latest); editing = dirty = false; showWorkspace();
                })));
            }
        }
        finally { busy = false; root.querySelectorAll('[data-mutation]').forEach((b) => b.disabled = false); }
    }
    function action(key, callback) {
        const style = key === 'save' ? 'btn btn-success' : key === 'remove' ? 'btn btn-danger' : 'btn btn-secondary';
        const control = button(key, () => mutate(callback), style); control.dataset.mutation = 'true'; return control;
    }
    function shell(title) {
        layoutInteraction?.destroy(); layoutInteraction = null;
        root.replaceChildren();
        const header = node('div', 'dashboard-toolbar'); header.append(node('h2', '', title)); root.append(header);
        status = node('p', 'dashboard-error'); status.setAttribute('role', 'alert'); status.tabIndex = -1; root.append(status);
        return header;
    }
    async function showList() {
        if (!mayLeave()) return;
        stop(); const token = ++navigation;
        current = draft = null; editing = dirty = false;
        const toolbar = shell(text('myDashboards'));
        toolbar.append(button('create', () => { draft = model.definition(text('title')); editing = true; dirty = false; showWorkspace(); }, 'btn btn-success'));
        status.textContent = text('loading');
        try {
            const dashboards = await api.list();
            if (token !== navigation) return;
            status.textContent = '';
            window.EnergyDashboardList.render(root,dashboards,{
                isBusy:()=>busy,
                open: (item) => { current = item; draft = definition(item); editing = dirty = false; cache.clear(); showWorkspace(); },
                rename: (item) => { current = item; draft = definition(item); editing = true; dirty = false; showWorkspace(); root.querySelector('[data-dashboard-name]').focus(); },
                duplicate: (item) => mutate(async () => {
                        const copy = definition(item); copy.name = `${text('copied')} ${item.name}`.slice(0, 80);
                        copy.widgets.forEach((w) => w.id = model.id());
                        await api.create(copy); await showList();
                    }), remove: (item) => mutate(async () => {
                        if (!window.confirm(`${text('confirmDelete')}\n${item.name}`)) return;
                        await api.remove(item); await showList();
                    }),
            });
        } catch (e) { if (token === navigation) { error(e.message); root.append(button('retry', showList)); } }
    }
    function showWorkspace() {
        stop(); ++navigation;
        appliedFilters=model.clone(draft.settings);
        const toolbar = shell(`${draft.name}${editing ? ` · ${text('editing')}` : ''}`);
        toolbar.append(button('back', showList));
        if (editing) {
            toolbar.append(action('save', async () => {
                const form = root.querySelector('.dashboard-definition');
                if (!form.checkValidity()) { form.reportValidity(); return; }
                draft.settings = readFilters();
                const saved = current ? await api.update(current, draft) : await api.create(draft);
                current = saved; draft = definition(saved); editing = dirty = false; showWorkspace();
            }), button('cancel', () => {
                if (!mayLeave()) return;
                dirty = false;
                if (!current) { showList(); return; }
                draft = definition(current); editing = false; showWorkspace();
            }));
        } else toolbar.append(button('edit', () => { draft = definition(current); editing = true; dirty = false; showWorkspace(); }),
            button('refresh', () => refreshGrid()));
        const form = node('form', 'dashboard-definition');
        form.onsubmit = (event) => { event.preventDefault(); applyFilters(); };
        if (editing) {
            const metadata = node('div', 'dashboard-form-grid');
            const name = editor.label(metadata, 'name', editor.input('text', draft.name, { required: true, maxLength: 80 }));
            name.dataset.dashboardName = 'true'; name.oninput = () => { draft.name = name.value; dirty = true; };
            const description = editor.label(metadata, 'description', editor.input('text', draft.description, { maxLength: 500 }));
            description.oninput = () => { draft.description = description.value; dirty = true; };
            const published = editor.label(metadata, 'published', editor.input('checkbox', !!draft.public));
            published.onchange = () => { draft.public = published.checked; dirty = true; };
            form.append(metadata);
        }
        const details = node('section', 'dashboard-filters');
        const heading = node('div', 'dashboard-filter-heading'); heading.append(node('strong', '', text('filters')),node('small','',text('scopeHelp')));
        const fields = node('div');
        const overview = node('div','dashboard-filter-overview'); overview.setAttribute('aria-live','polite');
        const pending = node('span','dashboard-filter-pending'); pending.setAttribute('role','status');
        details.append(heading, fields, overview);
        readFilters = editor.filters(fields, draft.settings, catalog);
        function updateOverview() {
            const settings=readFilters();overview.replaceChildren();
            for(const [key,title,items] of [['location_ids','locations',catalog.locations],['usage_ids','usages',catalog.usages],['meter_ids','meters',catalog.meters]]) {
                if(!settings[key].length)continue;
                const names=settings[key].map(id=>items.find(item=>item.id===id)?.name || id);
                const chip=node('span','dashboard-filter-chip');
                chip.append(node('span','',`${text(title)} : ${names.slice(0,2).join(', ')}${names.length>2 ? ` +${names.length-2}` : ''}`));
                chip.title=names.join(', ');
                const clear=button('clearSelection',()=>stageFilters({...readFilters(),[key]:[]}),'dashboard-chip-remove');
                clear.textContent='×';clear.setAttribute('aria-label',`${text('clearSelection')} · ${text(title)}`);chip.append(clear);overview.append(chip);
            }
            overview.hidden=!overview.childElementCount;
            const changed=JSON.stringify(settings)!==JSON.stringify(appliedFilters);
            pending.textContent=changed?text('filtersPending'):'';
            if(editing && changed)dirty=true;
        }
        function stageFilters(settings) {
            fields.replaceChildren();readFilters=editor.filters(fields,settings,catalog);updateOverview();
        }
        function applyFilters() {
            if (!form.checkValidity()) { form.reportValidity(); return; }
            draft.settings = readFilters(); if (editing) dirty = true;
            updateOverview();refreshGrid();
        }
        const filterActions=node('div','dashboard-filter-actions');
        filterActions.append(pending,button('resetFilters',()=>stageFilters(model.settings())),button('apply',applyFilters,'btn btn-primary'));
        details.append(filterActions);form.append(details);root.append(form);updateOverview();
        form.addEventListener('input', updateOverview);
        form.addEventListener('change', updateOverview);
        if (editing) {
            const palette = node('div', 'dashboard-palette'); palette.append(node('strong', '', text('palette')));
            for (const kind of ['card', 'line', 'bar', 'donut', 'table', 'usage_tree']) palette.append(button(kind, () => {
                if (draft.widgets.length >= 20) { error(text('limit')); return; }
                draft.settings = readFilters();
                editor.openWidget(model.widget(kind, text(kind)), draft.settings, catalog, (item) => {
                    model.append(draft.widgets, item); dirty = true; refreshGrid();
                });
            }));
            root.append(palette);
        }
        grid = node('div', 'dashboard-grid'); root.append(grid);
        if (editing) {
            layoutInteraction = window.EnergyDashboardLayout.create({ grid, widgets: () => draft.widgets, onCommit: (positions) => {
                const byId = new Map(positions.map((item) => [item.id, item.layout]));
                draft.widgets.forEach((widget) => widget.layout = { ...byId.get(widget.id) });
                dirty = true;
                // Conserve les graphiques et leurs requêtes : un déplacement ne
                // change que la disposition, jamais les données du widget.
                const nodes = new Map(Array.from(grid.querySelectorAll('.dashboard-widget'), (item) => [item.dataset.widgetId, item]));
                [...draft.widgets].sort((a,b) => a.layout.y - b.layout.y || a.layout.x - b.layout.x)
                    .forEach((widget) => grid.append(nodes.get(widget.id)));
            } });
        }
        refreshGrid();
    }
    function widgetCommands(widget, article) {
        const commands = node('div', 'dashboard-widget-actions');
        commands.append(button('configure', () => {
            draft.settings = readFilters();
            editor.openWidget(widget, draft.settings, catalog, (updated) => {
                draft.widgets[draft.widgets.findIndex((w) => w.id === widget.id)] = updated;
                dirty = true; cache.delete(widget.id); refreshGrid();
            });
        }), button('duplicate', () => {
            if (draft.widgets.length >= 20) { error(text('limit')); return; }
            const copy = model.clone(widget); copy.id = model.id(); model.append(draft.widgets, copy); dirty = true; refreshGrid();
        }), button('remove', () => {
            draft.widgets = draft.widgets.filter((w) => w.id !== widget.id); dirty = true; refreshGrid();
        }));
        article.append(commands);
        const handle = button('configure', () => {}); handle.className = 'dashboard-resize'; handle.textContent = '↘'; handle.setAttribute('aria-label', `${text('width')} / ${text('height')}`);
        article.append(handle);
    }
    async function loadWidget(widget, container, stale) {
        requests.get(widget.id)?.abort();
        const abort = new AbortController(); requests.set(widget.id, abort);
        const state = container.parentElement.querySelector('[data-state]'); state.textContent = text('loading');state.classList.remove('error');
        container.classList.add('dashboard-pending');
        try {
            const result = await api.evaluate(model.clone(draft.settings), model.clone(widget), abort.signal);
            if (requests.get(widget.id) !== abort || !container.isConnected) return;
            cache.set(widget.id, result); state.textContent = ''; renderer.render(container, result, widget, catalog);
            if (result.coverage?.some((source) => source.unavailable)) {
                container.querySelector('.dashboard-source-details')?.append(button('retry', () => loadWidget(widget, container, true)));
            }
        } catch (e) {
            if (e.name === 'AbortError' || !container.isConnected || requests.get(widget.id) !== abort) return;
            state.textContent = `${stale ? `${text('stale')} · ` : ''}${e.message}`;
            state.classList.add('error');
            state.append(' ', button('retry', () => loadWidget(widget, container, cache.has(widget.id))));
        } finally {
            if (requests.get(widget.id) === abort) { requests.delete(widget.id); container.classList.remove('dashboard-pending'); }
        }
    }
    function refreshGrid() {
        if (!grid) return;
        stop(); const token = cycle;
        // L'indicateur compare la saisie à la dernière sélection demandée,
        // même si un aperçu de widget a préparé d'autres réglages dans la copie.
        appliedFilters=model.clone(draft.settings);
        const pending=root.querySelector('.dashboard-filter-pending');
        if(pending && readFilters)pending.textContent=JSON.stringify(readFilters())===JSON.stringify(appliedFilters)?'':text('filtersPending');
        grid.replaceChildren();
        if (!draft.widgets.length) grid.append(node('p', '', text('noWidgets')));
        const jobs = [];
        for (const widget of [...draft.widgets].sort((a,b) => a.layout.y - b.layout.y || a.layout.x - b.layout.x)) {
            const article = node('article', 'dashboard-widget');
            article.dataset.widgetId = widget.id;
            article.style.gridColumn = `${widget.layout.x + 1} / span ${widget.layout.w}`;
            article.style.gridRow = `${widget.layout.y + 1} / span ${widget.layout.h}`;
            const header = node('header', 'dashboard-widget-header'); header.append(node('h3', '', widget.title));
            if (editing) { header.classList.add('dashboard-move-handle'); header.title = text('dragHint'); }
            article.append(header);
            const badges = node('div', 'dashboard-badges');
            if (Object.values(widget.overrides).some((v) => v != null)) badges.append(node('small', 'badge', text('local')));
            if (widget.source === 'kpi') badges.append(node('small', 'badge', text('fixed')));
            article.append(badges);
            if (editing) widgetCommands(widget, article);
            const state = node('p', 'dashboard-widget-state'); state.dataset.state = ''; state.setAttribute('role', 'status'); article.append(state);
            const content = node('div', 'dashboard-widget-content'); article.append(content); grid.append(article);
            if (cache.has(widget.id)) renderer.render(content, cache.get(widget.id), widget, catalog);
            jobs.push(() => loadWidget(widget, content, cache.has(widget.id)));
        }
        // Trois widgets au plus en parallèle pour ne pas saturer le pool Historian.
        let index = 0;
        const worker = async () => { while (token === cycle && index < jobs.length) await jobs[index++](); };
        void Promise.all(Array.from({ length: Math.min(3, jobs.length) }, worker));
    }
    async function boot() {
        if (booted) return; booted = true; shell(text('title')); status.textContent = text('loading');
        try { catalog = await api.catalog(); await showList(); }
        catch (e) { error(e.message); root.append(button('retry', () => { booted = false; boot(); })); }
    }
    document.querySelector('[data-tab="dashboards"]').addEventListener('click', boot);
    window.addEventListener('beforeunload', (event) => { if (editing && dirty) { event.preventDefault(); event.returnValue = ''; } });
    window.addEventListener('instantservice:languagechange', () => {
        // La copie de travail est conservée lors du changement de langue.
        if (!booted || !catalog) return;
        if (draft) { if (readFilters) draft.settings = readFilters(); showWorkspace(); }
        else showList();
    });
})();
