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
/* Formulaires de configuration : filtres globaux, héritage et propriétés de widget.
 * Le contrôleur reçoit une copie validée ; Annuler ne modifie jamais le dashboard. */
(function () {
    'use strict';
    const model = window.EnergyDashboardModel;
    const text = (key) => window.EnergyDashboardText(key);
    const escape = window.EnergyDashboardRender.escape;
    const element = (tag, className) => { const node = document.createElement(tag); if (className) node.className = className; return node; };
    function label(parent, key, control) {
        const wrapper = element('label', 'dashboard-field');
        if (control.type === 'checkbox') wrapper.classList.add('dashboard-check-field');
        const name = element('span'); name.textContent = text(key); wrapper.append(name, control); parent.append(wrapper); return control;
    }
    function input(type, value, attributes = {}) {
        const node = element('input'); node.type = type;
        if (type === 'checkbox') node.checked = !!value; else node.value = value ?? '';
        Object.assign(node, attributes); return node;
    }
    function select(items, value) {
        const node = element('select');
        for (const [id, name] of items) { const option = element('option'); option.value = id; option.textContent = name; node.append(option); }
        node.value = value; return node;
    }
    function choices(items, values, options = {}) {
        const box = element(options.compact ? 'details' : 'div', `dashboard-choices${options.compact ? ' dashboard-picker' : ''}`);
        const toggle = options.compact ? element('summary', 'dashboard-picker-toggle') : null;
        const content = element('div', 'dashboard-picker-body');
        const search = input('search', '', { placeholder: text('search') }); search.setAttribute('aria-label', text('search'));
        const list = element('div', 'dashboard-choice-list meter-usage-options');
        const summary = element('div', 'dashboard-choice-summary'); summary.setAttribute('aria-live', 'polite');
        const selected = new Set(values);
        // Une référence supprimée reste visible et sélectionnée, jusqu'à correction.
        const known = new Set(items.map(([id]) => id));
        const all = [...items, ...values.filter((id) => !known.has(id)).map((id) => [id, `${id} (${text('unavailable')})`])];
        const choices = [];
        function updateSummary() {
            summary.replaceChildren();
            const count = element('span', 'badge'); count.textContent = `${selected.size} / ${all.length}`;
            count.setAttribute('aria-label', `${text('selection')} : ${selected.size} / ${all.length}`); summary.append(count);
            const names = element('span'); names.textContent = selected.size
                ? all.filter(([id]) => selected.has(id)).slice(0, 3).map(([,name]) => name).join(', ') + (selected.size > 3 ? '…' : '')
                : text('all');
            summary.append(names);
            if (toggle) {
                toggle.replaceChildren();
                const label = element('span'); label.textContent = selected.size ? names.textContent : text(`all_${options.label}`);
                const badge = element('span', 'badge'); badge.textContent = selected.size || text('allShort');
                toggle.append(label, badge); toggle.title = label.textContent;
            }
        }
        for (const [id, name, metadata = {}] of all) {
            const row = element('label', 'dashboard-choice meter-usage-option');
            const check = input('checkbox', selected.has(id)); check.value = id;
            const swatch = element('span', 'color-swatch');
            const color = window.EnergyDashboardRender.color(metadata.color);
            if (color) { swatch.style.backgroundColor = color; swatch.setAttribute('aria-hidden', 'true'); }
            const caption = element('span', 'dashboard-choice-caption');
            const title = element('span'); title.textContent = name; caption.append(title);
            if (metadata.detail) { const detail = element('small'); detail.textContent = metadata.detail; caption.append(detail); }
            row.append(check); if (color) row.append(swatch); row.append(caption);
            check.onchange = () => { if (check.checked) selected.add(id); else selected.delete(id); updateSummary(); };
            list.append(row); choices.push({ row, check, search: `${name} ${metadata.detail || ''}` });
        }
        const empty = element('p', 'dashboard-choice-empty'); empty.textContent = text('noResults'); empty.hidden = all.length > 0; list.append(empty);
        const normalize = (value) => value.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLocaleLowerCase();
        search.oninput = () => {
            const query = normalize(search.value);
            choices.forEach((choice) => choice.row.hidden = !normalize(choice.search).includes(query));
            empty.hidden = choices.some((choice) => !choice.row.hidden);
        };
        const clear = element('button', 'btn btn-secondary'); clear.type = 'button'; clear.textContent = text('clearSelection');
        clear.onclick = () => {
            selected.clear(); choices.forEach((choice) => choice.check.checked = false); updateSummary();
            box.dispatchEvent(new Event('change', { bubbles: true }));
        };
        const footer = element('div', 'dashboard-choice-footer'); footer.append(summary, clear);
        content.append(search, list, footer);
        if (toggle) {
            box.append(toggle);
            box.addEventListener('toggle', () => {
                if (!box.open) return;
                document.querySelectorAll('.dashboard-picker[open]').forEach((other) => { if (other !== box) other.open = false; });
                search.focus();
            });
        }
        box.append(content); updateSummary();
        return { node: box, read: () => all.filter(([id]) => selected.has(id)).map(([id]) => id) };
    }
    function locationName(node, locations) {
        const parts = [node.name], seen = new Set([node.id]);
        let parent = node.parent_id;
        while (parent && !seen.has(parent)) {
            seen.add(parent);
            const next = locations.find((l) => l.id === parent);
            if (!next) break;
            parts.unshift(next.name); parent = next.parent_id;
        }
        return parts.join(' / ');
    }
    /** Un champ local remplace sa famille globale ; aucune intersection implicite.
     * Chaque lecteur retourne une valeur JSON, sans référence à l'état du contrôleur. */
    function filters(parent, defaults, catalog, overrides = null, kpi = false, circular = false) {
        const readers = {};
        const effective = model.resolve(defaults, overrides || {});
        // Le temps et le périmètre restent immédiatement accessibles ; les
        // exceptions historiques sont repliées sans perdre leurs valeurs.
        parent.classList.remove('dashboard-form-grid'); parent.classList.add('dashboard-filter-layout');
        const primary = element('div', 'dashboard-filter-primary dashboard-form-grid');
        const scope = element('div', 'dashboard-filter-scope dashboard-form-grid');
        const advanced = element('details', 'dashboard-advanced-filters');
        const advancedTitle = element('summary'); advancedTitle.append(document.createTextNode(text('advancedFilters')));
        const advancedBadge = element('span', 'badge'); advancedTitle.append(advancedBadge);
        const advancedFields = element('div', 'dashboard-form-grid'); advanced.append(advancedTitle, advancedFields);
        parent.append(primary, scope, advanced);
        function field(key, title, build) {
            const box = element('fieldset'); const legend = element('legend'); legend.textContent = text(title); box.append(legend);
            box.dataset.dashboardFilter = key;
            const content = element('div');
            const read = build(content, effective[key]);
            let mode;
            if (overrides) {
                mode = select([['inherit', text('inherit')], ['custom', text('override')]], overrides[key] == null ? 'inherit' : 'custom');
                mode.setAttribute('aria-label', `${text(title)} · ${text('inherit')}`);
                const update = () => {
                    content.hidden = mode.value === 'inherit';
                    content.querySelectorAll('input,select').forEach((c) => c.disabled = content.hidden);
                    if(content.hidden)content.querySelectorAll('.dashboard-picker').forEach((picker)=>picker.open=false);
                };
                mode.onchange = update; update(); box.append(mode);
            }
            box.append(content);
            const destination = ['period','comparison'].includes(key) ? primary
                : ['location_ids','usage_ids','meter_ids'].includes(key) ? scope : advancedFields;
            destination.append(box);
            readers[key] = () => mode?.value === 'inherit' ? null : read();
        }
        if (!kpi) {
            const scope = [
                ['location_ids', 'locations', catalog.locations.map((l) => [l.id, locationName(l, catalog.locations)])],
                ['usage_ids', 'usages', catalog.usages.map((u) => [u.id, u.name, { color: u.color }])],
                ['meter_ids', 'meters', catalog.meters.map((m) => [m.id, m.name, { detail: `${m.unit} · ${m.location_id ? locationName(catalog.locations.find((l) => l.id === m.location_id) || { name: '', id: '' }, catalog.locations) : ''}${!m.enabled ? ` (${text('disabled')})` : ''}` }])],
            ];
            for (const [key, title, items] of scope) field(key, title, (box, value) => { const control = choices(items, value, { compact: true, label: title }); box.append(control.node); return control.read; });
            for (const [key, title] of [['descendants', 'descendants'], ['include_disabled', 'disabled']]) field(key, title, (box, value) => {
                const control = label(box, title, input('checkbox', value)); return () => control.checked;
            });
        }
        field('period', 'period', (box, value) => {
            const mode = select(['month', 'year', '30d', 'custom'].map((v) => [v, text(v)]), value.mode);
            mode.setAttribute('aria-label',text('period')); box.append(mode);
            const dates = element('div'); box.append(dates);
            const from = label(dates, 'from', input('date', value.from));
            const to = label(dates, 'to', input('date', value.to));
            const update = () => { dates.hidden = mode.value !== 'custom'; from.required = to.required = !dates.hidden; };
            mode.onchange = update; update();
            return () => ({ mode: mode.value, from: from.value, to: to.value });
        });
        field('timezone', 'timezone', (box, value) => {
            // Le catalogue partagé conserve aussi le fuseau enregistré s'il est
            // un alias absent de la liste canonique du navigateur.
            const zones = window.InstantServiceTimezones.list([value]);
            const control = label(box, 'timezone', select(zones.map((zone) => [zone, zone]), value));
            control.required = true;
            return () => control.value.trim();
        });
        field('comparison', 'comparison', (box, value) => {
            const control = select([['none', text('none')], ...(!circular ? [['previous', text('previous')], ['year', text('previousYear')]] : [])], circular ? 'none' : value);
            control.setAttribute('aria-label',text('comparison'));box.append(control);
            return () => control.value;
        });
        if (kpi) scope.hidden = true;
        const read = () => {
            const result = overrides ? {} : model.clone(defaults);
            for (const [key, read] of Object.entries(readers)) { const value = read(); if (value != null) result[key] = value; }
            if (circular) result.comparison = 'none';
            return result;
        };
        const updateAdvanced = () => {
            const values = read();
            const resolved = overrides ? model.resolve(defaults, values) : values;
            const count = Number(resolved.include_disabled) + Number(!resolved.descendants)
                + Number(resolved.timezone !== (Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC'));
            advancedBadge.textContent = count ? `${count} · ${text('activeFilters')}` : resolved.timezone;
        };
        parent.onchange = updateAdvanced; updateAdvanced();
        return read;
    }

    // Un seul gestionnaire pour tous les sélecteurs, y compris ceux des dialogues.
    document.addEventListener('pointerdown', (event) => {
        document.querySelectorAll('.dashboard-picker[open]').forEach((picker) => { if (!picker.contains(event.target)) picker.open = false; });
    });
    document.addEventListener('keydown', (event) => {
        if (event.key !== 'Escape') return;
        const open = document.querySelectorAll('.dashboard-picker[open]');
        if (open.length) { event.preventDefault(); open.forEach((picker) => { picker.open = false; picker.querySelector('summary').focus(); }); }
    });
    document.addEventListener('invalid', (event) => {
        if (!event.target.closest('#energyDashboards, .dashboard-dialog')) return;
        for (let parent = event.target.parentElement; parent; parent = parent.parentElement) {
            if (parent.tagName === 'DETAILS') parent.open = true;
        }
    }, true);
    function openWidget(widget, defaults, catalog, onApply) {
        const draft = model.clone(widget);
        const dialog = element('dialog', 'dashboard-dialog');
        const form = element('form');
        const title = element('h2'); title.textContent = text('configure'); form.append(title);
        const help = element('button', 'btn btn-secondary');
        help.type = 'button';
        help.setAttribute('aria-controls', 'contextHelpPanel'); help.setAttribute('aria-expanded', 'false');
        help.innerHTML = '<i data-lucide="book-open" aria-hidden="true"></i><span>Aide</span>';
        form.append(help);
        const fields = element('div', 'dashboard-form-grid'); form.append(fields);
        const name = label(fields, 'name', input('text', draft.title, { required: true, maxLength: 80 }));
        const kind = label(fields, 'visualization', select(['card', 'line', 'bar', 'donut', 'pie', 'table', 'usage_tree'].map((v) => [v, text(v)]), draft.kind));
        const source = label(fields, 'source', select([['meters', text('meters')], ['kpi', text('kpi')]], draft.source));
        const decimals = label(fields, 'decimals', input('number', draft.decimals, { min: '0', max: '4', required: true }));
        const legend = label(fields, 'legend', input('checkbox', draft.legend));
        legend.dataset.dashboardLegend = '';
        const autoscale = label(fields, 'autoscale', input('checkbox', draft.autoscale !== false));
        autoscale.dataset.autoscale = '';
        const percentages = label(fields, 'percentages', select(['none', 'legend', 'chart', 'both'].map((v) => [v, text(`percentages_${v}`)]), draft.percentages || 'none'));
        percentages.dataset.percentages = '';
        const percentageHint = element('p', 'dashboard-percentage-help'); percentageHint.textContent = text(kind.value === 'bar' ? 'barPercentageHint' : 'percentageHint'); form.append(percentageHint);
        percentages.onchange = () => {
            if (['legend', 'both'].includes(percentages.value)) legend.checked = true;
            percentageHint.hidden = percentages.closest('label').hidden || !['chart','both'].includes(percentages.value);
        };
        legend.onchange = () => {
            if (!legend.checked && percentages.value === 'legend') percentages.value = 'none';
            if (!legend.checked && percentages.value === 'both') percentages.value = 'chart';
        };
        const grouping = label(fields, 'grouping', select(['meter', 'location', 'usage', 'time'].map((v) => [v, text(v)]), draft.grouping));
        const depth = label(fields, 'depth', input('number', draft.location_depth, { min: '0', max: '20', required: true }));
        const granularity = label(fields, 'granularity', select(['daily', 'monthly', 'yearly'].map((v) => [v, text(v)]), draft.calculation_period));
        const kpis = choices(catalog.kpis.map((k) => [k.id, k.name, { detail: `${k.unit} · ${text(k.calculation_period)} · ${k.timezone}` }]), draft.kpi_ids);
        const kpiBox = element('fieldset'); const kpiLegend = element('legend'); kpiLegend.textContent = text('kpi'); kpiBox.append(kpiLegend, kpis.node); form.append(kpiBox);
        const fixed = element('p'); fixed.textContent = text('fixed'); form.append(fixed);
        const local = element('div', 'dashboard-form-grid'); form.append(local);
        let readOverrides;
        let previousSource = source.value;
        function update() {
            help.dataset.helpGuide = `energy.dialog.widget-${kind.value.replaceAll('_', '-')}`;
            if (readOverrides) draft.overrides = readOverrides();
            // Le changement de type garde les réglages compatibles ; les KPI ne
            // sont proposés que dans leurs représentations prévues par la V1.
            const incompatible = source.value === 'kpi' && !['card', 'line', 'table'].includes(kind.value);
            if (incompatible) source.value = 'meters';
            const isKpi = source.value === 'kpi';
            source.closest('label').hidden = kind.value === 'usage_tree';
            autoscale.closest('label').hidden = kind.value !== 'line';
            percentageHint.textContent = text(kind.value === 'bar' ? 'barPercentageHint' : 'percentageHint');
            percentages.closest('label').hidden = !['bar','donut','pie'].includes(kind.value);
            percentageHint.hidden = percentages.closest('label').hidden || !['chart','both'].includes(percentages.value);
            if (previousSource !== source.value) { draft.overrides = {}; previousSource = source.value; }
            kpiBox.hidden = fixed.hidden = !isKpi;
            grouping.closest('label').hidden = isKpi || !['line', 'bar', 'donut', 'pie'].includes(kind.value);
            for (const option of grouping.options) option.hidden = option.value === 'time' && kind.value !== 'bar';
            depth.closest('label').hidden = isKpi || grouping.value !== 'location';
            granularity.closest('label').hidden = isKpi || !(kind.value === 'line' || kind.value === 'bar' && grouping.value === 'time');
            if (kind.value !== 'bar' && grouping.value === 'time') grouping.value = kind.value === 'line' ? 'usage' : 'meter';
            let hint = form.querySelector('[data-usage-tree-hint]');
            if (!hint) { hint = element('p'); hint.dataset.usageTreeHint = ''; form.insertBefore(hint, local); }
            hint.textContent = text('usageTreeHint'); hint.hidden = kind.value !== 'usage_tree';
            local.replaceChildren();
            readOverrides = filters(local, defaults, catalog, draft.overrides, isKpi, ['donut', 'pie'].includes(kind.value));
        }
        source.onchange = kind.onchange = grouping.onchange = update; update();
        const status = element('p', 'dashboard-error'); status.setAttribute('role', 'alert'); form.append(status);
        const previewArea = element('div', 'dashboard-preview'); form.append(previewArea);
        const actions = element('div', 'dialog-actions'); form.append(actions);
        const preview = element('button', 'btn btn-secondary'); preview.type = 'button'; preview.textContent = text('preview');
        const cancel = element('button', 'btn btn-secondary'); cancel.type = 'button'; cancel.textContent = text('cancel'); cancel.onclick = () => dialog.close();
        const apply = element('button'); apply.type = 'submit'; apply.className = 'btn btn-success'; apply.textContent = text('apply');
        actions.append(cancel, preview, apply);
        let generation = 0, abort;
        function read() {
            const result = { ...model.clone(draft), title: name.value.trim(), kind: kind.value, source: source.value,
                decimals: Number(decimals.value), legend: legend.checked, autoscale: autoscale.checked, percentages: percentages.value, grouping: grouping.value,
                location_depth: Number(depth.value), calculation_period: granularity.value,
                kpi_ids: source.value === 'kpi' ? kpis.read() : [], overrides: readOverrides() };
            if (!result.title) throw new Error(text('name'));
            if (result.source === 'kpi' && (!result.kpi_ids.length || result.kind === 'card' && result.kpi_ids.length !== 1)) throw new Error(text('kpi'));
            return result;
        }
        preview.onclick = async () => {
            if (!form.reportValidity()) return;
            const sequence = ++generation; abort?.abort(); abort = new AbortController();
            status.textContent = text('loading');
            try {
                const result = read();
                const data = await window.EnergyDashboardApi.evaluate(defaults, result, abort.signal);
                if (sequence !== generation) return;
                status.textContent = ''; window.EnergyDashboardRender.render(previewArea, data, result, catalog);
            } catch (error) { if (error.name !== 'AbortError' && sequence === generation) status.textContent = error.message; }
        };
        form.onsubmit = (event) => {
            event.preventDefault();
            try { const result = read(); onApply(result); dialog.close(); }
            catch (error) { status.textContent = error.message; }
        };
        dialog.append(form); document.body.append(dialog);
        dialog.addEventListener('close', () => { generation++; abort?.abort(); dialog.remove(); }, { once: true });
        dialog.showModal(); name.focus();
        window.lucide?.createIcons();
    }
    window.EnergyDashboardEditor = { filters, openWidget, input, label, select, locationName };
})();
