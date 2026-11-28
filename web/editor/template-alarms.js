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
    const tr = (key, fallback) => window.InstantServiceI18n?.tr('editor.template.' + key, {}, fallback) || fallback;
    const comparisons = ['==', '!=', '<', '<=', '>', '>='];
    const kinds = ['comparison', 'value', 'AND', 'OR', 'NOT'];
    const valueBlock = () => ({ kind: 'value', value: 'true' });

    function conditionSource(block) {
        switch (block.kind) {
            case 'logic': {
                const operator = block.operator === 'AND' ? '&&' : '||';
                return '(' + conditionSource(block.left) + ' ' + operator + ' ' + conditionSource(block.right) + ')';
            }
            case 'not': return '!(' + conditionSource(block.child) + ')';
            case 'comparison': return '(' + block.left.trim() + ' ' + block.operator + ' ' + block.right.trim() + ')';
            default: return block.value.trim();
        }
    }

    function createBlock(kind, previous = valueBlock()) {
        switch (kind) {
            case 'AND':
            case 'OR':
                return previous.kind === 'logic' ? { ...previous, operator: kind }
                    : { kind: 'logic', operator: kind, left: previous, right: valueBlock() };
            case 'NOT': return { kind: 'not', child: previous };
            case 'comparison': return { kind, operator: '==', left: '', right: 'true' };
            default: return valueBlock();
        }
    }

    function control(tag, text) {
        const element = document.createElement(tag);
        if (text !== undefined) element.textContent = text;
        return element;
    }

    function label(text, input) {
        const element = control('label', text);
        element.append(input);
        return element;
    }

    function select(options, current, change) {
        const input = control('select');
        for (const [value, text] of options) {
            const option = control('option', text);
            option.value = value;
            input.append(option);
        }
        input.value = current;
        input.onchange = () => change(input.value);
        return input;
    }

    function renderBlock(block, host, update, slot) {
        const group = control('fieldset');
        group.className = 'te-alarm-block';
        group.append(control('legend', slot));
        const row = control('div');
        row.className = 'te-alarm-controls';
        group.append(row);
        const kind = block.kind === 'logic' ? block.operator : block.kind === 'not' ? 'NOT' : block.kind;
        const names = { comparison: tr('comparison', 'Comparaison'), value: tr('booleanValue', 'Valeur booléenne') };
        row.append(label(tr('block', 'Bloc'), select(kinds.map(key => [key, names[key] || key]), kind, next => {
            const replacement = createBlock(next, block);
            const newGroup = control('div');
            renderBlock(replacement, newGroup, update, slot);
            group.replaceWith(newGroup.firstChild);
            update(replacement);
        })));
        const operand = (key, title) => {
            const input = control('input');
            input.value = block[key];
            input.required = true;
            input.setAttribute('list', 'te-alarm-operands');
            input.oninput = () => { block[key] = input.value; update(block); };
            row.append(label(title, input));
        };
        if (block.kind === 'comparison') {
            operand('left', tr('leftOperand', 'Opérande gauche'));
            row.append(label(tr('operator', 'Opérateur'), select(comparisons.map(op => [op, op]), block.operator, op => {
                block.operator = op;
                update(block);
            })));
            operand('right', tr('rightOperand', 'Opérande droite'));
        } else if (block.kind === 'value') {
            operand('value', tr('value', 'Valeur'));
        } else if (block.kind === 'not') {
            renderBlock(block.child, group, child => { block.child = child; update(block); }, tr('childBlock', 'Condition à inverser'));
        } else {
            renderBlock(block.left, group, left => { block.left = left; update(block); }, tr('firstBlock', 'Première condition'));
            renderBlock(block.right, group, right => { block.right = right; update(block); }, tr('secondBlock', 'Deuxième condition'));
        }
        host.append(group);
    }

    function displayOption(host, key, title, saved, refresh) {
        const group = control('fieldset');
        group.append(control('legend', title));
        const custom = control('input');
        custom.type = 'checkbox';
        custom.checked = Boolean(saved);
        custom.setAttribute('aria-label', title + ' — ' + tr('customOption', 'Personnaliser'));
        const input = control('textarea');
        input.rows = 1;
        input.name = key;
        input.setAttribute('aria-label', title);
        input.value = saved?.value ?? '';
        input.disabled = !custom.checked;
        let value = saved?.value ?? '';
        input.oninput = () => { value = input.value; refresh(); };
        custom.onchange = () => { input.disabled = !custom.checked; refresh(); };
        const toggle = label(tr('customOption', 'Personnaliser'), custom);
        toggle.className = 'te-alarm-toggle';
        group.append(input, toggle);
        host.append(group);
        return {
            input,
            value: () => custom.checked ? value : undefined,
            source: () => {
                if (!custom.checked) return null;
                if (value === saved?.value) return saved.source;
                const encoded = value.replaceAll('\\', '\\\\').replaceAll('"', '\\"')
                    .replaceAll('\n', '\\n').replaceAll('\t', '\\t');
                return key + ': "' + encoded + '"';
            },
        };
    }

    function openAlarm(host, state, alarm, save) {
        const dialog = host.querySelector('dialog');
        dialog.innerHTML = '';
        const form = control('form');
        const title = control('h4', alarm ? tr('editAlarm', 'Modifier l’alarme') : tr('addAlarm', 'Ajouter une alarme'));
        title.id = 'te-alarm-title';
        const name = control('input');
        name.name = 'name';
        name.pattern = '[a-zA-Z_][a-zA-Z0-9_]*';
        name.required = true;
        name.value = alarm?.name || '';
        const priority = control('input');
        priority.name = 'priority';
        priority.inputMode = 'numeric';
        priority.pattern = '[0-9]+';
        priority.placeholder = '0';
        priority.value = alarm?.priority ?? '';
        const details = control('div');
        details.className = 'te-alarm-controls';
        details.append(label(tr('name', 'Nom'), name), label(tr('priority', 'Priorité'), priority));
        const metadata = control('div');
        metadata.className = 'te-alarm-metadata';
        const definitions = [
            ['severity', tr('severity', 'Gravité')],
            ['label', tr('alarmLabel', 'Libellé général')],
            ['normal_label', tr('normalLabel', 'Libellé normal')],
            ['fault_label', tr('faultLabel', 'Libellé défaut')],
        ];
        const display = Object.fromEntries(definitions.map(([key, title]) => [
            key, displayOption(metadata, key, title, alarm?.display_options?.[key], () => updatePreview()),
        ]));
        const labels = control('div');
        labels.className = 'te-alarm-label-preview';
        labels.setAttribute('aria-live', 'polite');
        const normal = control('output');
        normal.dataset.labelPreview = 'normal';
        const active = control('output');
        active.dataset.labelPreview = 'active';
        labels.append(label(tr('normalPreview', 'Affiché à l’état normal'), normal),
            label(tr('activePreview', 'Affiché à l’état actif'), active));

        const conditionHost = control('div');
        const preview = control('pre');
        preview.className = 'te-alarm-preview';
        const error = control('p');
        error.className = 'te-error';
        error.setAttribute('role', 'alert');
        error.hidden = true;
        const actions = control('div');
        actions.className = 'te-alarm-controls';
        const cancel = control('button', tr('cancelAlarm', 'Annuler'));
        cancel.type = 'button';
        cancel.onclick = () => dialog.close();
        const submit = control('button', tr('saveAlarm', 'Enregistrer dans le brouillon'));
        submit.type = 'submit';
        dialog.oncancel = event => { if (submit.disabled) event.preventDefault(); };
        actions.append(cancel, submit);

        const options = control('datalist');
        options.id = 'te-alarm-operands';
        const fields = new Map();
        for (const document of [state.document, ...state.inherited]) {
            for (const field of document.fields) {
                if (!fields.has(field.name)) fields.set(field.name, field.field_type);
            }
        }
        for (const [field, type] of [...fields, ['true', 'bool'], ['false', 'bool']]) {
            const option = control('option');
            option.value = field;
            option.label = type;
            options.append(option);
        }

        let block = alarm ? structuredClone(alarm.blocks) : createBlock('comparison');
        let condition = alarm?.condition;
        function declaration() {
            const settings = [...(alarm?.other_options || [])];
            for (const option of Object.values(display)) {
                const source = option.source();
                if (source !== null) settings.push(source);
            }
            if (priority.value) settings.push('priority: ' + priority.value);
            return 'alarm ' + name.value + (settings.length ? '(' + settings.join(', ') + ')' : '')
                + ' when ' + (condition ?? conditionSource(block)) + ';';
        }
        const updatePreview = () => {
            const general = display.label.value() ?? name.value;
            display.severity.input.placeholder = 'medium';
            display.label.input.placeholder = name.value;
            display.normal_label.input.placeholder = general;
            display.fault_label.input.placeholder = general;
            for (const [output, value] of [
                [normal, display.normal_label.value() ?? general],
                [active, display.fault_label.value() ?? general],
            ]) {
                output.textContent = value || tr('emptyLabel', '(libellé vide)');
            }
            preview.textContent = declaration();
        };
        if (block) {
            renderBlock(block, conditionHost, next => {
                block = next;
                condition = undefined;
                updatePreview();
            }, tr('condition', 'Condition'));
        } else {
            const input = control('textarea');
            input.required = true;
            input.value = condition;
            input.oninput = () => { condition = input.value; updatePreview(); };
            conditionHost.append(label(tr('conditionCode', 'Condition en code Instant Service'), input));
        }
        name.oninput = priority.oninput = updatePreview;
        updatePreview();
        form.append(title, details, metadata, labels, options, conditionHost, preview, error, actions);
        form.onsubmit = async event => {
            event.preventDefault();
            error.hidden = true;
            if (state.document.alarms.some(entry => entry !== alarm && entry.name === name.value)) {
                error.textContent = tr('duplicateAlarm', 'Une alarme locale porte déjà ce nom.');
                error.hidden = false;
                return;
            }
            submit.disabled = cancel.disabled = true;
            try {
                const displayValues = Object.fromEntries(Object.entries(display).map(([key, option]) => [key, option.value()]));
                await save(alarm, name.value, declaration(), displayValues);
            } catch (failure) {
                error.textContent = failure.message;
                error.hidden = false;
            } finally {
                submit.disabled = cancel.disabled = false;
            }
        };
        dialog.append(form);
        dialog.showModal();
        name.focus();
    }

    window.renderTemplateAlarms = function (host, state, save, selected) {
        const title = control('h3', tr('alarms', 'Alarmes'));
        const add = control('button', tr('addAlarm', 'Ajouter une alarme'));
        add.type = 'button';
        add.disabled = state.document.locked;
        add.onclick = () => openAlarm(host, state, null, save);
        title.append(add);
        host.append(title);
        let selectedButton;
        const list = control('ul');
        list.className = 'te-alarm-list';
        for (const alarm of state.document.alarms) {
            const row = control('li');
            const button = control('button', alarm.name);
            button.type = 'button';
            button.disabled = state.document.locked;
            button.onclick = () => openAlarm(host, state, alarm, save);
            if (alarm.name === selected) selectedButton = button;
            const priority = control('span', tr('priority', 'Priorité') + ' ' + (alarm.priority ?? '0'));
            const code = control('code', alarm.condition);
            row.append(button, priority, code);
            list.append(row);
        }
        host.append(list);
        if (!state.document.alarms.length) host.append(control('p', tr('noAlarms', 'Aucune alarme locale.')));
        const dialog = control('dialog');
        dialog.className = 'te-alarm-dialog';
        dialog.setAttribute('aria-labelledby', 'te-alarm-title');
        host.append(dialog);
        selectedButton?.focus();
    };
})();
