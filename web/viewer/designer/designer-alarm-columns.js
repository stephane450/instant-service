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
/* Édition des colonnes d’un bandeau dans le panneau de propriétés. */
(function (root) {
    'use strict';

    function mount(container, shape, onChange) {
        const { definitions, normalize } = root.AlarmBannerColumns;
        const doc = container.ownerDocument;
        const columns = normalize(shape.alarmColumns);
        let expandedId;

        // Enregistre une copie pour que l’historique du designer garde les états précédents.
        function commit() {
            shape.alarmColumns = columns.map(column => ({ ...column }));
            onChange();
        }

        function render(focus) {
            let focusTarget;
            const visibleCount = columns.filter(column => column.visible).length;
            const list = doc.createElement('ol');
            list.className = 'alarm-column-list';
            for (const [index, column] of columns.entries()) {
                const { label, formats } = definitions.get(column.id);
                const row = doc.createElement('li');
                row.className = 'alarm-column-item';
                const name = doc.createElement('label');
                name.className = 'alarm-column-name';
                const checkbox = doc.createElement('input');
                checkbox.type = 'checkbox';
                checkbox.checked = column.visible;
                checkbox.disabled = column.visible && visibleCount === 1;
                checkbox.addEventListener('change', () => {
                    column.visible = checkbox.checked;
                    commit();
                    render({ index, control: 'visible' });
                });
                const nameText = doc.createElement('span');
                nameText.textContent = label;
                name.append(checkbox, nameText);
                row.append(name);
                if (focus?.index === index) {
                    row.tabIndex = -1;
                    focusTarget = focus.control === 'visible' && !checkbox.disabled ? checkbox : row;
                }

                for (const [step, symbol, action] of [[-1, '↑', 'Monter'], [1, '↓', 'Descendre']]) {
                    const move = doc.createElement('button');
                    move.type = 'button';
                    move.className = 'alarm-column-command';
                    move.textContent = symbol;
                    move.title = action + ' ' + label;
                    move.setAttribute('aria-label', move.title);
                    const target = index + step;
                    move.disabled = target < 0 || target >= columns.length;
                    move.addEventListener('click', () => {
                        [columns[index], columns[target]] = [columns[target], columns[index]];
                        commit();
                        render({ index: target, control: step });
                    });
                    row.append(move);
                    if (focus?.index === index && focus.control === step && !move.disabled) {
                        focusTarget = move;
                    }
                }

                const editor = doc.createElement('div');
                editor.className = 'alarm-column-editor';
                editor.id = 'alarm-column-editor-' + column.id;
                const toggle = doc.createElement('button');
                toggle.type = 'button';
                toggle.className = 'alarm-column-command alarm-column-toggle';
                toggle.textContent = '›';
                toggle.title = 'Réglages de la colonne ' + label;
                toggle.setAttribute('aria-label', toggle.title);
                toggle.setAttribute('aria-controls', editor.id);
                const updateExpanded = () => {
                    editor.hidden = expandedId !== column.id;
                    toggle.setAttribute('aria-expanded', String(!editor.hidden));
                };
                toggle.addEventListener('click', () => {
                    // Garder une seule fiche ouverte pour laisser les autres colonnes accessibles.
                    expandedId = expandedId === column.id ? undefined : column.id;
                    render({ index, control: 'toggle' });
                });
                updateExpanded();
                row.append(toggle, editor);
                if (focus?.index === index && focus.control === 'toggle') focusTarget = toggle;

                // Une valeur vide laisse le synoptique appliquer le titre ou la largeur par défaut.
                const fields = doc.createElement('div');
                fields.className = 'alarm-column-fields';
                for (const [key, caption, type, placeholder] of [
                    ['title', 'Titre', 'text', label],
                    ['widthPx', 'Largeur (px)', 'number', 'Auto'],
                ]) {
                    const field = doc.createElement('label');
                    const input = doc.createElement('input');
                    input.type = type;
                    input.value = column[key] ?? '';
                    input.placeholder = placeholder;
                    input.setAttribute('aria-label', caption + ' de la colonne ' + label);
                    if (type === 'number') {
                        input.min = '1';
                        input.step = '1';
                    }
                    input.addEventListener('change', () => {
                        const value = input.value.trim();
                        if (type === 'number' && value && (!Number.isSafeInteger(Number(value)) || Number(value) < 1)) {
                            input.value = column[key] ?? '';
                            return;
                        }
                        if (!value) delete column[key];
                        else column[key] = type === 'number' ? Number(value) : value;
                        input.value = column[key] ?? '';
                        commit();
                    });
                    field.append(caption, input);
                    fields.append(field);
                }
                editor.append(fields);

                if (formats) {
                    const select = doc.createElement('select');
                    select.setAttribute('aria-label', 'Format de la colonne ' + label);
                    for (const [format, description] of formats) {
                        const option = doc.createElement('option');
                        option.value = format;
                        option.textContent = description;
                        select.append(option);
                    }
                    select.value = column.format;
                    select.addEventListener('change', () => {
                        column.format = select.value;
                        commit();
                    });
                    const formatField = doc.createElement('label');
                    formatField.className = 'alarm-column-format';
                    formatField.append('Format', select);
                    editor.append(formatField);
                }
                list.append(row);
            }
            container.replaceChildren(list);
            // Replacer le focus sur la colonne manipulée après reconstruction de la liste.
            focusTarget?.focus();
        }

        render();
    }

    root.DesignerAlarmColumns = { mount };
})(window);
