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
    let view = null;
    let model = null;
    let generation = 0;
    const host = () => document.getElementById('template-editor-view');
    const tr = (key, fallback) => window.InstantServiceI18n?.tr(`editor.template.${key}`, {}, fallback) || fallback;

    function showCode() {
        generation++;
        view?.dispose();
        host().hidden = true;
        document.getElementById('editor').style.display = '';
        document.getElementById('template-graph-btn').hidden = window._currentEditedElement?.kind !== 'template';
        window.editorAPI?.layout();
    }

    async function refresh() {
        const ticket = ++generation;
        const code = window.editorAPI.getValue();
        try {
            const response = await fetch('/api/context/template_editor', {
                method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ code }),
            });
            if (!response.ok) throw new Error(await response.text());
            const state = await response.json();
            // A late response must never overwrite another element or more recent typing.
            if (ticket !== generation || window.editorAPI.getValue() !== code) return;
            render(state, code);
        } catch (error) {
            if (ticket !== generation) return;
            if (!host().hidden && view) view.error(error.message);
            else {
                const output = document.getElementById('output');
                output.className = 'error';
                output.textContent = `${tr('invalid', 'Impossible d’ouvrir la vue graphique. Corrigez le code puis réessayez.')}\n${error.message}`;
                document.getElementById('template-graph-btn').hidden = false;
            }
        }
    }

    function render(state, code, selectedAlarm) {
        model = new window.TemplateDocument(code, state.document,
            (start, end, text) => window.editorAPI.replaceRange(start, end, text));
        view ||= new window.TemplateEditorView(host(), {
            showCode,
            parent: value => changeStructure(model.description.header_range,
                `template ${model.description.name}${value ? ` extends ${value}` : ''} `),
            remove: range => changeStructure(model.removeMember(range), ''),
            addField: () => addMember('field'),
            addMethod: () => addMember('method'),
            saveAlarm: (alarm, name, declaration, displayValues) => {
                const { range, text } = alarm
                    ? { range: alarm.range, text: declaration }
                    : model.insertMember(declaration);
                return changeStructure(range, text, { name, declaration, displayValues });
            },
        });
        view.render(state, model, selectedAlarm);
        host().hidden = false;
        document.getElementById('editor').style.display = 'none';
        document.getElementById('template-graph-btn').hidden = true;
        window.renderTemplateFaceplates(host().querySelector('#te-faceplates'), state.document.name);
    }

    /** Structural operations replace the form only after parsing succeeds. A temporarily
     * invalid method body remains editable, with its draft preserved in the main buffer. */
    async function changeStructure(range, text, alarm = null) {
        text = model.normalize(text);
        const ticket = ++generation;
        const before = window.editorAPI.getValue();
        const { start, end } = range;
        const code = before.slice(0, start) + text + before.slice(end);
        try {
            const response = await fetch('/api/context/template_editor', {
                method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ code }),
            });
            if (!response.ok) throw new Error(await response.text());
            const state = await response.json();
            if (ticket !== generation || window.editorAPI.getValue() !== before) return;
            if (alarm) {
                const declaration = model.normalize(alarm.declaration);
                const declarationStart = start + text.indexOf(declaration);
                const parsed = state.document.alarms.find(entry => entry.name === alarm.name
                    && entry.range.start === declarationStart && entry.range.end === declarationStart + declaration.length);
                if (!parsed) throw new Error(tr('invalidAlarm', 'La modification doit contenir une seule déclaration d’alarme.'));
                for (const [key, value] of Object.entries(alarm.displayValues)) {
                    if (parsed.display_options?.[key]?.value !== value) {
                        throw new Error(tr('invalidAlarmText', 'Le langage ne peut pas conserver exactement un des libellés ou la gravité. Vérifiez les séquences avec une barre oblique inverse.'));
                    }
                }
            }
            window.editorAPI.replaceRange(start, end, text);
            render(state, code, alarm?.name);
        } catch (error) {
            if (alarm) throw error;
            if (ticket === generation) view.error(error.message);
        }
    }

    function addMember(kind) {
        const members = kind === 'field' ? model.description.fields : model.description.methods;
        const base = kind === 'field' ? 'attribute' : 'method';
        let index = 1;
        while (members.some(member => member.name === `${base}${index}`)) index++;
        const declaration = kind === 'field' ? `attribute ${base}${index}: string;`
            : `function ${base}${index}() {\n}`;
        const { methods, alarms } = model.description;
        const followingMembers = kind === 'field' ? [...methods, ...alarms] : alarms;
        const before = followingMembers.map(member => member.range)
            .reduce((first, range) => !first || range.start < first.start ? range : first, undefined);
        const { range, text } = model.insertMember(declaration, before);
        changeStructure(range, text);
    }

    window.openTemplateEditor = async function (name) {
        if (!(await window.loadSourceCode('template', name))) return;
        await refresh();
    };
    window.closeTemplateEditorIfOpen = function () {
        showCode();
        document.getElementById('template-graph-btn').hidden = true;
        model = null;
    };
    window.onTemplateEditorExecuted = async function () {
        if (!host().hidden) await refresh();
    };
    window.addEventListener('DOMContentLoaded', () => {
        document.getElementById('template-graph-btn').onclick = refresh;
    });
    window.addEventListener('instantservice:languagechange', () => { if (!host().hidden) refresh(); });
})();
