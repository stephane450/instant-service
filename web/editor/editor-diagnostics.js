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
window.installEditorDiagnostics = function installEditorDiagnostics(editor, monaco) {
    const owner = 'instantservice-diagnostics';
    const escape = value => value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    const clear = () => {
        const model = editor.getModel();
        if (model) monaco.editor.setModelMarkers(model, owner, []);
    };
    editor.onDidChangeModelContent(clear);
    window.showEditorDiagnostic = function showEditorDiagnostic(message, reveal = false) {
        const model = editor.getModel();
        if (!model) return;
        const source = model.getValue();
        const target = /\b(section globale|fonction|template) '([^'\r\n]+)'/i.exec(message);
        const current = window._currentEditedElement;
        const kind = target && { 'section globale': 'global', fonction: 'function', template: 'template' }[target[1].toLowerCase()];
        if (!target || current?.kind !== kind || current.name !== target[2]) return;
        let start = 0;
        const instance = /instance '([^'\r\n]+)'/i.exec(message);
        const field = /champ '([^'\r\n]+)'/i.exec(message);
        const method = /m[ée]thode '([^'\r\n]+)'/i.exec(message);
        for (const pattern of [
            instance && new RegExp(`\\b${escape(instance[1])}\\s*:`),
            method && new RegExp(`\\bfunction\\s+${escape(method[1])}\\s*\\(`),
            field && new RegExp(`\\b${escape(field[1])}\\s*:`)
        ]) {
            if (!pattern) continue;
            const match = pattern.exec(source.slice(start));
            if (match) start += match.index + match[0].length;
        }
        const symbol = /Variable '([^'\r\n]+)'/i.exec(message);
        const match = symbol && new RegExp(`\\b${escape(symbol[1])}\\b`).exec(source.slice(start));
        const startOffset = match ? start + match.index : start;
        const position = model.getPositionAt(startOffset);
        const end = model.getPositionAt(match ? startOffset + symbol[1].length : Math.min(startOffset + 1, source.length));
        const marker = {
            message,
            severity: monaco.MarkerSeverity.Error,
            startLineNumber: position.lineNumber,
            startColumn: position.column,
            endLineNumber: end.lineNumber,
            endColumn: end.column
        };
        monaco.editor.setModelMarkers(model, owner, [marker]);
        if (reveal) {
            editor.setSelection(marker);
            editor.revealRangeInCenter(marker);
            editor.focus();
        }
    };
};

window.renderEditorDiagnostic = function renderEditorDiagnostic(output, message) {
    const text = String(message)
        .replace(/\b(Erreur(?: d'exécution)?) ligne \d+\s*:/gi, '$1 :')
        .replace(/\bligne \d+, colonne \d+\s*:\s*/gi, '');
    const targets = /\b(section globale|fonction|template) '([^'\r\n]+)'/gi;
    const fragment = document.createDocumentFragment();
    let offset = 0;
    for (const match of text.matchAll(targets)) {
        fragment.append(document.createTextNode(text.slice(offset, match.index)));
        const kind = { 'section globale': 'global', fonction: 'function', template: 'template' }[match[1].toLowerCase()];
        const name = match[2];
        const link = document.createElement('a');
        link.href = '#';
        link.textContent = match[0];
        link.style.color = 'inherit';
        link.addEventListener('click', async event => {
            event.preventDefault();
            const loaded = await window.loadSourceCode(kind, name);
            if (loaded === true) window.showEditorDiagnostic?.(text, true);
        });
        fragment.append(link);
        offset = match.index + match[0].length;
    }
    fragment.append(document.createTextNode(text.slice(offset)));
    output.replaceChildren(fragment);
    window.showEditorDiagnostic?.(text);
};