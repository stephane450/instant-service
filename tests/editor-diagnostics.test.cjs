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
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const test = require('node:test');

function diagnostic(message) {
    const calls = [];
    const document = {
        createDocumentFragment: () => ({ children: [], append(node) { this.children.push(node); } }),
        createTextNode: textContent => ({ textContent }),
        createElement: tagName => ({ tagName, style: {}, addEventListener(event, handler) { this[event] = handler; } })
    };
    const window = { loadSourceCode: async (...args) => { calls.push(args); } };
    vm.runInNewContext(fs.readFileSync('web/editor/editor-diagnostics.js', 'utf8'), { window, document });
    const output = { replaceChildren(fragment) { this.children = fragment.children; } };
    window.renderEditorDiagnostic(output, message);
    return { output, calls, links: output.children.filter(node => node.tagName === 'a') };
}

test('section diagnostics link to the normal guarded source loader', async () => {
    const message = "Erreur ligne 1: Section globale 'faceplate_demo', instance 'pump', champ 'motor' : Variable 'motor_demo' non definie";
    const { output, calls, links } = diagnostic(message);
    assert.equal(output.children.map(node => node.textContent).join(''), message.replace('Erreur ligne 1:', 'Erreur :'));
    assert.equal(links.length, 1);
    let prevented = false;
    await links[0].click({ preventDefault() { prevented = true; } });
    assert.equal(prevented, true);
    assert.deepEqual(calls, [['global', 'faceplate_demo']]);
});

test('function and template diagnostics open their respective sources', async () => {
    for (const [label, kind] of [['Fonction', 'function'], ['Template', 'template']]) {
        const { calls, links } = diagnostic(`${label} 'Motor' : erreur`);
        await links[0].click({ preventDefault() {} });
        assert.deepEqual(calls, [[kind, 'Motor']]);
    }
});

test('output hides diagnostic coordinates without removing numbers from the message', () => {
    const message = "Erreur d'exécution ligne 42: valeur 1450 invalide\nligne 12, colonne 3 : token inattendu";
    const { output } = diagnostic(message);
    assert.equal(output.children.map(node => node.textContent).join(''), "Erreur d'exécution : valeur 1450 invalide\ntoken inattendu");
});

test('diagnostics preserve text without interpreting HTML', () => {
    const message = '<img src=x onerror=alert(1)>\nErreur sans cible';
    const { output, links } = diagnostic(message);
    assert.equal(output.children.map(node => node.textContent).join(''), message);
    assert.equal(links.length, 0);
});

test('Monaco highlights the undefined symbol in the diagnostic instance and clears stale markers', () => {
    const source = 'global faceplate_demo {\n pump: Pump { motor: valid },\n pump2: Pump { motor: motor_demo }\n}';
    const markers = [];
    const selections = [];
    let changed;
    const model = {
        getValue: () => source,
        getPositionAt(offset) {
            const lines = source.slice(0, offset).split('\n');
            return { lineNumber: lines.length, column: lines.at(-1).length + 1 };
        }
    };
    const editor = {
        getModel: () => model,
        onDidChangeModelContent(handler) { changed = handler; },
        setSelection: range => selections.push(range),
        revealRangeInCenter() {},
        focus() {}
    };
    const monaco = { MarkerSeverity: { Error: 8 }, editor: { setModelMarkers: (_, owner, values) => markers.push({ owner, values }) } };
    const window = { _currentEditedElement: { kind: 'global', name: 'faceplate_demo' } };
    vm.runInNewContext(fs.readFileSync('web/editor/editor-diagnostics.js', 'utf8'), { window });
    window.installEditorDiagnostics(editor, monaco);
    window.showEditorDiagnostic("Erreur ligne 1: Section globale 'faceplate_demo', instance 'pump2', champ 'motor' : Variable 'motor_demo' non definie", true);
    const marker = markers.at(-1).values[0];
    assert.equal(marker.startLineNumber, 3);
    assert.equal(marker.startColumn, source.split('\n')[2].indexOf('motor_demo') + 1);
    assert.equal(marker.endColumn - marker.startColumn, 'motor_demo'.length);
    assert.equal(marker.severity, 8);
    assert.equal(selections.length, 1);
    changed();
    assert.equal(markers.at(-1).values.length, 0);
    window._currentEditedElement = { kind: 'function', name: 'other' };
    const count = markers.length;
    window.showEditorDiagnostic("Section globale 'faceplate_demo' : Variable 'motor_demo' non definie");
    assert.equal(markers.length, count);
});

test('cancelled source navigation does not highlight another document', async () => {
    let highlighted = false;
    const document = {
        createDocumentFragment: () => ({ children: [], append(node) { this.children.push(node); } }),
        createTextNode: textContent => ({ textContent }),
        createElement: () => ({ style: {}, addEventListener(event, handler) { this[event] = handler; } })
    };
    const window = { loadSourceCode: async () => undefined };
    vm.runInNewContext(fs.readFileSync('web/editor/editor-diagnostics.js', 'utf8'), { window, document });
    const output = { replaceChildren(fragment) { this.children = fragment.children; } };
    window.renderEditorDiagnostic(output, "Fonction 'broken' : erreur");
    window.showEditorDiagnostic = () => { highlighted = true; };
    await output.children.find(node => node.href).click({ preventDefault() {} });
    assert.equal(highlighted, false);
});

test('opening an empty draft clears the editor instead of treating it as a missing source', async () => {
    const values = [];
    const sandbox = {
        window: {
            location: { origin: 'https://localhost' },
            addEventListener() {},
            editorAPI: { setValue: value => values.push(value) }
        },
        document: { addEventListener() {}, getElementById: () => ({}) },
        fetch: async () => ({ ok: true, json: async () => ({ success: true, code: '' }) }),
        console
    };
    vm.runInNewContext(fs.readFileSync('web/editor/editor.js', 'utf8'), sandbox);
    assert.equal(await sandbox.window.loadSourceCode('function', 'edited'), true);
    assert.deepEqual(values, ['']);
});