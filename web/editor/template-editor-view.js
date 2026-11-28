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
(function () {
    'use strict';
    const tr = (key, fallback) => window.InstantServiceI18n?.tr(`editor.template.${key}`, {}, fallback) || fallback;
    const escape = value => String(value ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));

    const historyLabels = () => ({
        off: tr('historyOff', 'Désactivée'),
        change: tr('historyChange', 'Sur changement'),
        periodic: tr('historyPeriodic', 'Périodique'),
        hybrid: tr('historyHybrid', 'Hybride'),
    });
    const numericHistory = type => ['int', 'float', 'IoInt', 'IoFloat'].includes(type);
    const supportsHistory = type => numericHistory(type) || ['bool', 'string', 'IoBool', 'IoString'].includes(type);

    function readHistory(declaration) {
        const interval = /\bevery (\d+)(ms|s)/.exec(declaration || '');
        const threshold = /\bchange(?:,)? ([\d.]+)(%?)/.exec(declaration || '');
        return {
            mode: !declaration ? 'off' : interval ? (threshold ? 'hybrid' : 'periodic') : 'change',
            interval: interval?.[1] ?? '60',
            unit: interval?.[2] ?? 's',
            threshold: threshold?.[1] ?? '',
            scale: threshold?.[2] ?? '',
        };
    }

    /** DOM rendering only. Source edits and lifecycle belong to the controller. */
    class TemplateEditorView {
        constructor(container, actions) {
            this.container = container;
            this.actions = actions;
            this.bodyEditor = null;
            this.activeTab = 'attributes';
            this.templateName = null;
        }

        dispose() {
            const model = this.bodyEditor?.getModel();
            this.bodyEditor?.dispose();
            model?.dispose();
            this.bodyEditor = null;
        }

        render(state, model, selectedAlarm) {
            this.dispose();
            const doc = state.document;
            if (this.templateName !== doc.name) {
                this.templateName = doc.name;
                this.activeTab = 'attributes';
                this.container.scrollTop = 0;
            }
            const disabled = doc.locked ? 'disabled' : '';
            const tabs = [
                ['attributes', tr('attributes', 'Attributs')],
                ['methods', tr('methods', 'M\u00e9thodes')],
                ['alarms', tr('alarms', 'Alarmes')],
                ['inherited', tr('inherited', 'Membres h\u00e9rit\u00e9s')],
                ['faceplates', 'Faceplates'],
            ];
            const panel = key => `id="te-panel-${key}" role="tabpanel" aria-labelledby="te-tab-${key}" tabindex="0" hidden`;
            this.container.innerHTML = `
                <div class="te-workspace">
                <header class="te-header">
                <div class="te-toolbar"><strong>${escape(doc.name)}</strong>
                    <span>${doc.locked ? tr('locked', 'Verrouillé — lecture seule') : ''}</span>
                    <button type="button" data-action="code">${tr('code', 'Voir le code')}</button></div>
                <p class="te-hint">${tr('hint', 'Les modifications seront appliquées avec le bouton Déployer.')}</p>
                <div class="te-tabs" role="tablist" aria-label="${tr('sections', 'Sections du template')}">
                    ${tabs.map(([key, label]) => `<button type="button" id="te-tab-${key}" role="tab" aria-controls="te-panel-${key}" data-tab="${key}" aria-selected="false" tabindex="-1">${label}</button>`).join('')}
                </div>
                </header>
                <div class="te-error" role="alert" hidden></div>
                <datalist id="te-types">${[...new Set(['bool', 'int', 'float', 'string', 'list<string>', 'list<int>', 'map<string, int>', ...Object.keys(window.InstantServiceBuiltins?.templates() || {})])].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true })).map(type => `<option value="${escape(type)}"></option>`).join('')}</datalist>

                <section ${panel('attributes')}><h3>${tr('attributes', 'Attributs')} <button type="button" data-action="add-field" ${disabled}>${tr('add', 'Ajouter')}</button></h3>
                    <div class="te-table-wrap"><table><thead><tr><th>${tr('name', 'Nom')}</th><th>${tr('type', 'Type')}</th><th>${tr('default', 'Valeur initiale (expression)')}</th><th>Published</th><th>${tr('history', 'Historisation')}</th><th></th></tr></thead>
                    <tbody>${doc.fields.map((field, index) => this.fieldRow(field, index, disabled)).join('')}</tbody></table></div>
                    ${!doc.fields.length ? `<p>${tr('noAttributes', 'Aucun attribut local.')}</p>` : ''}
                </section>
                <section ${panel('methods')}><h3>${tr('methods', 'Méthodes')} <button type="button" data-action="add-method" ${disabled}>${tr('add', 'Ajouter')}</button></h3>
                    <div class="te-method-layout"><div class="te-methods">${doc.methods.map((method, index) => `<div class="te-method-row"><button type="button" data-method="${index}" aria-pressed="false">${escape(method.name)}</button>
                    <button type="button" data-remove-method="${index}" ${disabled} aria-label="${tr('remove', 'Supprimer')} ${escape(method.name)}">×</button></div>`).join('')}</div>
                    <div class="te-method-detail">
                    <label class="te-signature" ${doc.methods.length ? '' : 'hidden'}>${tr('signature', 'Signature')}<input id="te-signature" ${disabled}></label>
                    <p id="te-body-label">${tr('selectMethod', 'Sélectionnez une méthode pour modifier son corps.')}</p>
                    <div id="te-method-body" hidden></div>
                    </div></div></section>
                <div ${panel('alarms')}><section id="te-alarms"></section></div>
                <section ${panel('inherited')}><h3>${tr('inherited', 'Membres hérités')}</h3>
                <label class="te-parent">${tr('parent', 'Template parent')}
                    <select id="te-parent" ${disabled}><option value="">${tr('none', 'Aucun')}</option>
                    ${[...new Set([...state.parents, ...(doc.parent ? [doc.parent] : [])])].sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true })).map(name => `<option value="${escape(name)}" ${name === doc.parent ? 'selected' : ''}>${escape(name)}</option>`).join('')}</select></label>
                    ${state.inherited.map(parent => `<details open><summary>${escape(parent.name)}</summary>
                    <ul>${parent.fields.map(field => `<li>${escape(field.name)} : ${escape(field.field_type)}</li>`).join('')}
                    ${parent.methods.map(method => `<li><code>${escape(method.signature)}</code><pre>${escape(method.body)}</pre></li>`).join('')}</ul></details>`).join('') || `<p>${tr('noInherited', 'Aucun membre hérité.')}</p>`}</section>

                <section ${panel('faceplates')}><div id="te-faceplates"></div></section></div>`;

            this.container.querySelector('[data-action="code"]').onclick = () => this.actions.showCode();
            this.container.querySelector('#te-parent').onchange = event => this.actions.parent(event.target.value);
            this.container.querySelector('[data-action="add-field"]').onclick = () => this.actions.addField();
            this.container.querySelector('[data-action="add-method"]').onclick = () => this.actions.addMethod();
            const templateTypes = new Set([
                ...state.parents,
                ...Object.keys(window.InstantServiceBuiltins?.templates() || {}),
                ...Object.keys(window.InstantServiceBuiltins?.types?.() || {}),
                ...(window.treeView?.data?.templates || []).map(template => template.name),
            ]);
            // These types are instantiated by the runtime, or would recursively instantiate the current template.
            for (const name of [doc.name, 'Alarm', 'SystemCommunications', 'Communication',
                'bool', 'int', 'float', 'string', 'list', 'map', 'range', 'void']) {
                templateTypes.delete(name);
            }
            const templates = {
                ...window.InstantServiceBuiltins?.types?.(),
                ...window.InstantServiceBuiltins?.templates?.(),
                ...Object.fromEntries(state.inherited.map(template => [template.name, template])),
                [doc.name]: doc,
            };
            const fieldsOf = name => {
                const fields = new Map();
                const visited = new Set();
                while (templates[name] && !visited.has(name)) {
                    visited.add(name);
                    const template = templates[name];
                    for (const field of template.fields || []) {
                        const [fieldName, fieldType] = typeof field === 'string'
                            ? field.split(':').map(part => part.trim())
                            : [field.name, field.type || field.field_type];
                        if (!fields.has(fieldName)) fields.set(fieldName, fieldType);
                    }
                    name = template.parent;
                }
                return fields;
            };
            this.container.querySelectorAll('[data-field]').forEach(row => {
                const field = doc.fields[Number(row.dataset.field)];
                const type = row.querySelector('[data-property="field_type"]');
                const initial = row.querySelector('[data-property="default_value"]');
                const history = row.querySelector('[data-action="history"]');
                const showHistory = () => {
                    const policy = readHistory(field.historized);
                    const mode = historyLabels()[policy.mode];
                    const details = [];
                    if (policy.mode === 'periodic' || policy.mode === 'hybrid') {
                        details.push(`${policy.interval} ${policy.unit}`);
                    }
                    if (policy.threshold) {
                        const threshold = policy.scale === '%' ? `${policy.threshold} %` : policy.threshold;
                        details.push(`${tr('historyThreshold', 'Seuil')} ${threshold}`);
                    }
                    const summary = details.join(' · ');
                    history.querySelector('.te-history-mode').textContent = mode;
                    const description = history.querySelector('.te-history-summary');
                    description.textContent = summary;
                    description.hidden = !summary;
                    history.disabled = doc.locked || (!supportsHistory(field.field_type) && !field.historized);
                    history.setAttribute('aria-label', [tr('history', 'Historisation'), field.name, mode, summary].filter(Boolean).join(' · '));
                };
                history.onclick = () => this.editHistory(field, () => {
                    model.updateField(field);
                    showHistory();
                    history.focus();
                });
                showHistory();
                type.addEventListener('change', () => {
                    if (field.field_type === type.value) return;
                    field.field_type = type.value;
                    if (templateTypes.has(type.value)) {
                        field.block_initializer = true;
                        field.default_value = '{}';
                    } else if (field.block_initializer) {
                        field.block_initializer = false;
                        field.default_value = '';
                    }
                    initial.value = field.default_value;
                    showHistory();
                    model.updateField(field);
                });
                row.querySelectorAll('input').forEach(input => input.addEventListener('input', () => {
                    field[input.dataset.property] = input.type === 'checkbox' ? input.checked : input.value;
                    if (input.dataset.property === 'name') showHistory();
                    if (input === initial && initial.value.trimStart().startsWith('{')
                        && templateTypes.has(field.field_type)) {
                        field.block_initializer = true;
                    }
                    model.updateField(field);
                }));
                this.attachInitializerCompletion(initial, () => fieldsOf(field.field_type), row.dataset.field);
                row.querySelector('[data-action="remove-field"]').onclick = () => this.actions.remove(field.range);
            });
            this.container.querySelectorAll('[data-method]').forEach(button => button.onclick = () => this.selectMethod(Number(button.dataset.method), doc, model));
            this.container.querySelectorAll('[data-remove-method]').forEach(button => button.onclick = () => this.actions.remove(doc.methods[Number(button.dataset.removeMethod)].range));

            window.renderTemplateAlarms(this.container.querySelector('#te-alarms'), state, this.actions.saveAlarm, selectedAlarm);

            const buttons = [...this.container.querySelectorAll('[role="tab"]')];
            const activate = (button, focus = false) => {
                const switched = this.activeTab !== button.dataset.tab;
                this.activeTab = button.dataset.tab;
                for (const tab of buttons) {
                    const selected = tab === button;
                    tab.setAttribute('aria-selected', String(selected));
                    tab.tabIndex = selected ? 0 : -1;
                    this.container.querySelector('#' + tab.getAttribute('aria-controls')).hidden = !selected;
                }
                if (switched) this.container.scrollTop = 0;
                if (this.activeTab === 'methods' && doc.methods.length) {
                    if (this.bodyEditor) this.bodyEditor.layout();
                    else this.selectMethod(0, doc, model);
                }
                if (focus) button.focus();
            };
            buttons.forEach((button, index) => {
                button.onclick = () => activate(button);
                button.onkeydown = event => {
                    const next = {
                        ArrowLeft: (index + buttons.length - 1) % buttons.length,
                        ArrowRight: (index + 1) % buttons.length,
                        Home: 0,
                        End: buttons.length - 1,
                    }[event.key];
                    if (next === undefined) return;
                    event.preventDefault();
                    activate(buttons[next], true);
                };
            });
            activate(buttons.find(button => button.dataset.tab === this.activeTab));
        }

        editHistory(field, save) {
            const current = readHistory(field.historized);
            const numerical = numericHistory(field.field_type);
            const dialog = document.createElement('dialog');
            dialog.className = 'te-alarm-dialog te-history-dialog';
            dialog.setAttribute('aria-labelledby', 'te-history-title');
            dialog.innerHTML = `
                <h4 id="te-history-title">${tr('history', 'Historisation')} · ${escape(field.name)}</h4>
                <form>
                    <label>${tr('historyMode', 'Mode')}
                        <select name="mode">
                            ${Object.entries(historyLabels()).map(([key, label]) => {
                                const allowed = key === 'off' || (supportsHistory(field.field_type) && (key !== 'hybrid' || numerical));
                                return `<option value="${key}" ${key === current.mode ? 'selected' : ''} ${allowed ? '' : 'disabled'}>${label}</option>`;
                            }).join('')}
                        </select>
                    </label>
                    <div class="te-history-pair" data-history-interval>
                        <label>${tr('historyInterval', 'Intervalle')}
                            <input name="interval" type="number" min="1" step="1" value="${escape(current.interval)}">
                        </label>
                        <label>${tr('historyUnit', 'Unité')}
                            <select name="unit"><option value="s">s</option><option value="ms">ms</option></select>
                        </label>
                    </div>
                    <div class="te-history-pair" data-history-threshold>
                        <label>${tr('historyThreshold', 'Seuil')}
                            <input name="threshold" inputmode="decimal" pattern="[0-9]+([.,][0-9]+)?" value="${escape(current.threshold)}">
                        </label>
                        <label>${tr('historyThresholdType', 'Type de seuil')}
                            <select name="scale"><option value="">${tr('historyAbsolute', 'Absolu')}</option><option value="%">%</option></select>
                        </label>
                    </div>
                    <div class="te-alarm-controls">
                        <button type="button" data-cancel>${tr('cancel', 'Annuler')}</button>
                        <button type="submit">${tr('save', 'Enregistrer')}</button>
                    </div>
                </form>`;
            this.container.append(dialog);
            const form = dialog.querySelector('form');
            const { mode, interval, unit, threshold, scale } = form.elements;
            unit.value = current.unit;
            scale.value = current.scale;
            const update = () => {
                const periodic = mode.value === 'periodic' || mode.value === 'hybrid';
                const withThreshold = numerical && (mode.value === 'change' || mode.value === 'hybrid');
                dialog.querySelector('[data-history-interval]').hidden = !periodic;
                dialog.querySelector('[data-history-threshold]').hidden = !withThreshold;
                interval.disabled = unit.disabled = !periodic;
                interval.required = periodic;
                threshold.disabled = scale.disabled = !withThreshold;
                threshold.required = mode.value === 'hybrid';
                interval.setCustomValidity('');
            };
            mode.addEventListener('change', update);
            interval.addEventListener('input', () => interval.setCustomValidity(''));
            unit.addEventListener('change', () => interval.setCustomValidity(''));
            dialog.querySelector('[data-cancel]').onclick = () => dialog.close();
            dialog.addEventListener('close', () => dialog.remove());
            form.onsubmit = event => {
                event.preventDefault();
                if (mode.selectedOptions[0]?.disabled) return;
                const amount = Number(interval.value);
                if (!interval.disabled && !Number.isSafeInteger(amount * (unit.value === 's' ? 1000 : 1))) {
                    interval.setCustomValidity(tr('historyIntervalInvalid', 'Intervalle trop grand.'));
                    interval.reportValidity();
                    return;
                }
                const duration = `${amount}${unit.value}`;
                const limit = threshold.disabled ? '' : threshold.value.replace(',', '.');
                const deadband = limit ? limit + scale.value : '';
                field.historized = {
                    off: null,
                    change: deadband ? `historized(change, ${deadband})` : 'historized',
                    periodic: `historized(every ${duration})`,
                    hybrid: `historized(every ${duration} or change ${deadband})`,
                }[mode.value];
                dialog.close();
                save();
            };
            update();
            dialog.showModal();
        }

        attachInitializerCompletion(input, fields, id) {
            if (input.disabled) return;
            const list = document.createElement('div');
            list.id = `te-initializer-options-${id}`;
            list.className = 'te-initializer-options';
            list.setAttribute('role', 'listbox');
            list.setAttribute('popover', 'manual');
            this.container.append(list);
            input.setAttribute('role', 'combobox');
            input.setAttribute('aria-autocomplete', 'list');
            input.setAttribute('aria-controls', list.id);
            input.setAttribute('aria-expanded', 'false');

            let selected = 0;
            const close = () => {
                if (!list.matches(':popover-open')) return;
                list.hidePopover();
                input.setAttribute('aria-expanded', 'false');
                input.removeAttribute('aria-activedescendant');
            };
            const select = index => {
                selected = index;
                [...list.children].forEach((option, idx) => option.setAttribute('aria-selected', String(idx === index)));
                input.setAttribute('aria-activedescendant', list.children[index].id);
                list.children[index].scrollIntoView({ block: 'nearest' });
            };
            const refresh = () => {
                const context = window.TemplateDocument.initializerCompletion(input.value, input.selectionStart);
                const suggestions = context && [...fields()].filter(([name]) =>
                    name.toLowerCase().startsWith(context.prefix) && !context.provided.has(name));
                if (!suggestions?.length) { close(); return; }

                const rect = input.getBoundingClientRect();
                list.style.left = `${rect.left}px`;
                list.style.width = `${rect.width}px`;
                const showAbove = rect.bottom + 180 > window.innerHeight && rect.top > 180;
                list.style.top = showAbove ? 'auto' : `${rect.bottom}px`;
                list.style.bottom = showAbove ? `${window.innerHeight - rect.top}px` : 'auto';
                list.replaceChildren(...suggestions.map(([name, type], index) => {
                    const option = document.createElement('div');
                    option.id = `${list.id}-${index}`;
                    option.setAttribute('role', 'option');
                    option.textContent = type ? `${name} : ${type}` : name;
                    option.onpointerdown = event => event.preventDefault();
                    option.onclick = () => {
                        input.setRangeText(context.hasColon ? name : name + ': ', context.start, context.end, 'end');
                        close();
                        input.dispatchEvent(new Event('input', { bubbles: true }));
                    };
                    return option;
                }));
                if (!list.matches(':popover-open')) list.showPopover();
                input.setAttribute('aria-expanded', 'true');
                select(0);
            };
            input.addEventListener('input', refresh);
            input.addEventListener('click', refresh);
            input.addEventListener('blur', close);
            input.addEventListener('keydown', event => {
                if (event.ctrlKey && event.code === 'Space') {
                    event.preventDefault();
                    refresh();
                } else if (list.matches(':popover-open')) {
                    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
                        event.preventDefault();
                        const step = event.key === 'ArrowDown' ? 1 : -1;
                        select((selected + step + list.children.length) % list.children.length);
                    } else if (event.key === 'Enter') {
                        event.preventDefault();
                        list.children[selected].click();
                    } else if (event.key === 'Escape' || event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
                        close();
                    }
                }
            });
        }

        fieldRow(field, index, disabled) {
            const input = (property, label) => {
                if (property !== 'field_type') return `<input aria-label="${label}" data-property="${property}" value="${escape(field[property])}" ${disabled}>`;
                const types = [...new Set(['bool', 'int', 'float', 'string', 'list<string>', 'list<int>', 'map<string, int>',
                    ...Object.keys(window.InstantServiceBuiltins?.templates() || {}),
                    ...(window.treeView?.data?.templates || []).map(template => template.name), field.field_type])]
                    .filter(Boolean).sort((a, b) => a.localeCompare(b, undefined, { sensitivity: 'base', numeric: true }));
                return `<select aria-label="${label}" data-property="field_type" ${disabled}>${types.map(type => `<option value="${escape(type)}" ${type === field.field_type ? 'selected' : ''}>${escape(type)}</option>`).join('')}</select>`;
            };
            return `<tr data-field="${index}"><td>${input('name', tr('name', 'Nom'))}</td><td>${input('field_type', tr('type', 'Type'))}</td><td>${input('default_value', tr('default', 'Valeur initiale (expression)'))}</td>
                <td><input type="checkbox" aria-label="Published" data-property="published" ${field.published ? 'checked' : ''} ${disabled}></td>
                <td><button type="button" class="te-history-button" data-action="history" ${disabled}><span class="te-history-mode"></span><span class="te-history-summary" hidden></span></button></td>
                <td><button type="button" data-action="remove-field" ${disabled} aria-label="${tr('remove', 'Supprimer')} ${escape(field.name)}">×</button></td></tr>`;
        }

        selectMethod(index, doc, model) {
            this.dispose();
            const method = doc.methods[index];
            this.container.querySelectorAll('[data-method]').forEach(button => {
                button.setAttribute('aria-pressed', String(Number(button.dataset.method) === index));
            });
            const signature = this.container.querySelector('#te-signature');
            signature.value = method.signature;
            signature.oninput = () => {
                method.signature = signature.value;
                model.replace(method.signature_range, `${method.signature} `);
                this.container.querySelector('#te-body-label').textContent = `${tr('body', 'Corps de la méthode')} — ${method.signature}`;
            };
            const host = this.container.querySelector('#te-method-body');
            host.hidden = false;
            this.container.querySelector('#te-body-label').textContent = `${tr('body', 'Corps de la méthode')} — ${method.signature}`;
            // A dedicated Monaco instance keeps code authoring available inside the form.
            this.bodyEditor = window.monaco.editor.create(host, {
                value: method.body, language: 'instantservice', theme: 'instantservice-dark',
                automaticLayout: true, minimap: { enabled: false }, scrollBeyondLastLine: false,
                readOnly: doc.locked, ariaLabel: tr('body', 'Corps de la méthode'),
            });
            window.setInstantServiceCompletionContext?.(this.bodyEditor.getModel(), offset => ({
                source: model.code,
                offset: method.body_range.start + model.formatMethodBody(method, this.bodyEditor.getValue(), offset).offset,
            }));
            this.bodyEditor.onDidChangeModelContent(() => {
                const body = model.formatMethodBody(method, this.bodyEditor.getValue());
                method.body = body.text;
                model.replace(method.body_range, body.text);
            });
        }

        error(message) {
            const host = this.container.querySelector('.te-error');
            if (host) { host.hidden = !message; host.textContent = message; }
        }
    }
    window.TemplateEditorView = TemplateEditorView;
})();
