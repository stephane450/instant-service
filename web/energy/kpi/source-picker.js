/* Guided source selection shared by all rows of the KPI editor. */
(function (root) {
    'use strict';
    root.InstantServiceKpiSourcePicker = { open({ type, state, text, current, onSelect }) {
        const dialog = document.createElement('dialog');
        dialog.className = 'readings-dialog kpi-source-picker';
        dialog.setAttribute('aria-labelledby', 'kpiSourcePickerTitle');
        const title = document.createElement('h2');
        title.id = 'kpiSourcePickerTitle';
        title.textContent = text(type === 'meter' ? 'kpi.pickMeter' : 'kpi.pickKpi', type === 'meter' ? 'Choisir un compteur' : 'Choisir un KPI');
        const label = document.createElement('label');
        const searchField = document.createElement('div'); searchField.className = 'schema-form-field';
        label.htmlFor = 'kpiSourcePickerSearch';
        label.textContent = text('kpi.searchSource', 'Rechercher par nom, description ou référence');
        const search = document.createElement('input');
        search.type = 'search'; search.autocomplete = 'off';
        search.id = 'kpiSourcePickerSearch';
        searchField.append(label, search);
        const count = document.createElement('p'); count.className = 'readings-hint'; count.setAttribute('role', 'status');
        const choices = document.createElement('div'); choices.className = 'readings-meter-choices';
        const close = document.createElement('button'); close.type = 'button'; close.className = 'btn btn-secondary';
        close.textContent = text('energy.action.close', 'Fermer');
        close.addEventListener('click', () => dialog.close());
        const actions = document.createElement('div'); actions.className = 'dialog-actions'; actions.appendChild(close);
        dialog.append(title, searchField, count, choices, actions);
        const config = state.config();
        const meters = state.meters();
        const expanded = new Set(meters.filter(m => !m.parent_meter_id).map(m => m.id));
        // A KPI depending on the edited KPI would introduce a dependency cycle.
        const blocked = new Set([state.editingId()]);
        let changed = true;
        while (changed) {
            changed = false;
            for (const kpi of config.indicators) {
                if (!blocked.has(kpi.id) && (kpi.inputs || []).some(input => input.type === 'kpi' && blocked.has(input.kpi_id))) {
                    blocked.add(kpi.id); changed = true;
                }
            }
        }
        const available = item => type === 'meter' ? item.enabled !== false && !item.kind.Estimated : !blocked.has(item.id);
        const normalize = value => String(value || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLocaleLowerCase();
        function choose(item, target, selectable = true) {
            const button = document.createElement('button');
            button.type = 'button'; button.className = 'readings-meter-select kpi-source-choice';
            button.disabled = !selectable;
            button.setAttribute('aria-pressed', String(item.id === current));
            const name = document.createElement('span'); name.textContent = `${item.name}${item.unit ? ` (${item.unit})` : ''}`;
            const detail = document.createElement('small');
            detail.textContent = [item.description, item.kind?.PeriodConsumption?.context_path || item.kind?.Cumulative?.context_path || item.kind?.Power?.context_path,
                type === 'kpi' ? item.formula : null].filter(Boolean).join(' · ');
            button.append(name, detail);
            button.addEventListener('click', () => { dialog.close(); onSelect(item); });
            target.appendChild(button);
        }
        function draw() {
            choices.replaceChildren();
            const query = normalize(search.value.trim());
            const items = type === 'meter' ? meters : config.indicators;
            const matches = items.filter(item => normalize([item.name, item.description, item.id, item.unit,
                item.kind?.PeriodConsumption?.context_path || item.kind?.Cumulative?.context_path, item.kind?.Power?.context_path,
                config.categories.find(category => category.id === item.category_id)?.name].join(' ')).includes(query));
            const selectable = matches.filter(available);
            count.textContent = text('kpi.sourceMatches', '{count} source(s) disponible(s)', { count: selectable.length });
            if (!selectable.length) {
                const empty = document.createElement('p'); empty.textContent = text('kpi.noSource', 'Aucune source disponible pour cette recherche.'); choices.appendChild(empty);
            }
            if (type === 'meter') {
                const api = root.InstantServiceMeterTreeModel;
                const model = api.build(meters, selectable);
                const open = query ? new Set(meters.map(m => m.id)) : expanded;
                for (const row of api.flatten(model, open)) {
                    const item = row.meter;
                    const line = document.createElement('div'); line.className = 'readings-meter-choice';
                    const indent = root.InstantServiceMeterTreeGuides.draw(line, row, open.has(item.id));
                    line.style.paddingLeft = `${12 + indent}px`;
                    {
                        const toggle = document.createElement('button'); toggle.type = 'button'; toggle.className = 'readings-meter-expand';
                        toggle.textContent = row.branch ? (open.has(item.id) ? '−' : '+') : '';
                        toggle.disabled = !row.branch || Boolean(query);
                        toggle.setAttribute('aria-expanded', String(open.has(item.id)));
                        toggle.setAttribute('aria-label', text('kpi.toggleSource', 'Déplier ou replier {name}', { name: item.name }));
                        toggle.addEventListener('click', () => { expanded.has(item.id) ? expanded.delete(item.id) : expanded.add(item.id); draw(); });
                        line.appendChild(toggle);
                    }
                    choose(item, line, available(item)); choices.appendChild(line);
                }
            } else {
                const categories = new Map();
                for (const item of selectable) {
                    const category = config.categories.find(c => c.id === item.category_id)?.name || text('kpi.uncategorized', 'Sans catégorie');
                    if (!categories.has(category)) categories.set(category, []);
                    categories.get(category).push(item);
                }
                for (const [name, entries] of categories) {
                    const section = document.createElement('details'); section.open = true;
                    const summary = document.createElement('summary'); summary.textContent = name;
                    section.appendChild(summary);
                    entries.sort((a, b) => a.name.localeCompare(b.name)).forEach(item => choose(item, section)); choices.appendChild(section);
                }
            }
        }
        search.addEventListener('input', draw);
        dialog.addEventListener('close', () => dialog.remove(), { once: true });
        document.body.appendChild(dialog); draw(); dialog.showModal(); search.focus();
    }};
})(window);
