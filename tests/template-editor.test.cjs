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
const test = require('node:test');
const assert = require('node:assert/strict');
const TemplateDocument = require('../web/editor/template-document.js');
const fs = require('node:fs');
const vm = require('node:vm');

function fixture(eol = '\n') {
    const code = ['// été 🦀', '@version(2, "2026-11-06")', 'template Pump extends Base {',
        '    // conserver ce commentaire', '    attribute published name: string = "pompe";',
        '    function run(x: int): int {', '        // corps intact', '        return x;', '    }',
        '    alarm valid when true;', '}'].join(eol);
    const range = (text, from = 0) => { const start = code.indexOf(text, from); assert.ok(start >= 0); return { start, end: start + text.length }; };
    const signature = 'function run(x: int): int ';
    const body = `${eol}        // corps intact${eol}        return x;${eol}    `;
    const doc = {
        name: 'Pump', parent: 'Base',
        header_range: range('template Pump extends Base '),
        insert_range: { start: code.lastIndexOf('}'), end: code.lastIndexOf('}') },
        fields: [{ name: 'name', field_type: 'string', default_value: '"pompe"', published: true,
            range: range('attribute published name: string = "pompe";') }],
        methods: [{ name: 'run', signature_range: range(signature), body_range: range(body), range: range(`${signature}{${body}}`) }],
    };
    let buffer = code;
    const model = new TemplateDocument(code, doc, (start, end, text) => { buffer = buffer.slice(0, start) + text + buffer.slice(end); });
    return { model, doc, getBuffer: () => buffer };
}

test('edits preserve unrelated source, annotations and Unicode while keeping later ranges aligned', () => {
    const { model, doc, getBuffer } = fixture();
    doc.fields[0].name = 'displayName';
    model.updateField(doc.fields[0]);
    model.replace(doc.methods[0].body_range, '\n        return x + 42;\n    ');
    model.replace(doc.methods[0].signature_range, 'function run(x: int): float ');
    model.updateParent('OtherParent');
    assert.equal(model.code, getBuffer());
    assert.match(model.code, /\/\/ été 🦀\n@version\(2/);
    assert.match(model.code, /\/\/ conserver ce commentaire\n    attribute published displayName/);
    assert.match(model.code, /function run\(x: int\): float \{\n        return x \+ 42;/);
    assert.match(model.code, /alarm valid when true;/);
    assert.equal(model.code.slice(doc.insert_range.start), '}');
});

test('empty bodies can grow repeatedly without corrupting enclosing method ranges', () => {
    const { model, doc } = fixture();
    const method = doc.methods[0];
    model.replace(method.body_range, '');
    model.replace(method.body_range, '\nreturn 1;\n');
    model.replace(method.body_range, '\nreturn 123;\n');
    assert.equal(model.code.slice(method.range.start, method.range.end), 'function run(x: int): int {\nreturn 123;\n}');
});

test('CRLF buffers keep consistent offsets when a body editor supplies LF text', () => {
    const { model, doc } = fixture('\r\n');
    model.replace(doc.methods[0].body_range, '\nreturn 2;\n');
    doc.fields[0].field_type = 'list<string>';
    model.updateField(doc.fields[0]);
    assert.match(model.code, /\{\r\nreturn 2;\r\n\}/);
    assert.equal(model.code.slice(doc.insert_range.start), '}');
});

test('formats inserted members and removes their full lines without touching nearby comments', () => {
    for (const eol of ['\n', '\r\n']) {
        const { model, doc } = fixture(eol);
        const original = model.code;
        const addition = model.insertMember('function retry() {\n}');
        model.replace(addition.range, addition.text);
        const method = `function retry() {${eol}    }`;
        assert.ok(model.code.endsWith(`    alarm valid when true;${eol}    ${method}${eol}}`));
        const start = model.code.lastIndexOf(method);
        model.replace(model.removeMember({ start, end: start + method.length }), '');
        assert.equal(model.code, original);
        const field = doc.fields[0].range;
        model.code = model.code.slice(0, field.end) + ' // note' + model.code.slice(field.end);
        assert.deepEqual(model.removeMember(field), field);
    }
    const code = 'template Inline {}';
    const close = code.indexOf('}');
    const model = new TemplateDocument(code, {
        header_range: { start: 0, end: code.indexOf('{') },
        insert_range: { start: close, end: close },
        fields: [], methods: [],
    });
    const addition = model.insertMember('attribute active: bool;');
    model.replace(addition.range, addition.text);
    assert.equal(model.code, 'template Inline {\n    attribute active: bool;\n}');
});

test('formats inline method bodies and maps the completion cursor to the formatted source', () => {
    for (const eol of ['\n', '\r\n']) {
        const { model, doc } = fixture(eol);
        const method = doc.methods[0];
        const input = 'running=true;\n    ';
        const body = model.formatMethodBody(method, input, 'running'.length);
        assert.equal(body.text, `${eol}        running=true;${eol}    `);
        assert.equal(body.text.slice(0, body.offset), `${eol}        running`);
        model.replace(method.body_range, body.text);
        assert.match(model.code, /function run\(x: int\): int \{\r?\n {8}running=true;\r?\n {4}\}/);
        const literal = 'return "line one\nline two";';
        assert.equal(model.formatMethodBody(method, literal).text,
            `${eol}        return "line one${eol}line two";${eol}    `);
        const alarm = model.code.indexOf('alarm valid');
        const addition = model.insertMember('function retry() {\n}', { start: alarm });
        model.replace(addition.range, addition.text);
        assert.ok(model.code.endsWith(`    function retry() {${eol}    }${eol}    alarm valid when true;${eol}}`));
    }
});

test('navigation protects an undeployed template draft and stops prompting after deployment', async () => {
    let confirmations = 0;
    const window = {
        location: { origin: 'http://localhost' },
        _currentEditedElement: { kind: 'template', name: 'Pump' },
        _deployedCode: 'template Pump {}',
        editorAPI: { getValue: () => 'template Pump { attribute value: int; }' },
    };
    const sandbox = { window, document: { addEventListener() {} }, uiConfirm: async () => { confirmations++; return false; } };
    vm.runInNewContext(fs.readFileSync('web/editor/code-files.js', 'utf8'), sandbox);
    assert.equal(await window.guardDirty('Ouvrir un autre template'), false);
    assert.equal(confirmations, 1);
    window._deployedCode = window.editorAPI.getValue();
    assert.equal(await window.guardDirty('Ouvrir un autre template'), true);
    assert.equal(confirmations, 1);
});

test('deployment submits the draft without a discard prompt and still respects impact analysis', async () => {
    const draft = 'template Pump { attribute value: int; }';
    for (const blocked of [false, true]) {
        const submitted = [];
        const output = {};
        const window = {
            location: { origin: 'http://localhost' }, currentCodeFile: null,
            _deployedCode: 'template Pump {}', addEventListener() {},
        };
        const sandbox = {
            window, document: { getElementById: () => output, addEventListener() {} },
            guardDirty() { throw new Error('Deployment must not ask to discard the draft'); },
        };
        vm.createContext(sandbox);
        vm.runInContext(fs.readFileSync('web/editor/editor.js', 'utf8'), sandbox);
        sandbox.testEditor = { getValue: () => draft };
        sandbox.testPreview = async code => { submitted.push(['preview', code]); return blocked; };
        sandbox.testExecute = async code => { submitted.push(['run', code]); };
        vm.runInContext('editor = testEditor; checkImpactBeforeRun = testPreview; executeContextIs = testExecute;', sandbox);
        await sandbox.runCode();
        assert.deepEqual(submitted, blocked ? [['preview', draft]] : [['preview', draft], ['run', draft]]);
        assert.notEqual(output.className, 'error');
    }
});

test('a late graphical response cannot reopen a view after navigating away', async () => {
    let resolveResponse;
    let signalStarted;
    const started = new Promise(resolve => { signalStarted = resolve; });
    let renders = 0;
    const listeners = {};
    const elements = {
        'template-editor-view': { hidden: true }, 'template-graph-btn': { hidden: false },
        editor: { style: {} }, output: {},
    };
    const window = {
        _currentEditedElement: { kind: 'template', name: 'Pump' },
        editorAPI: { getValue: () => 'template Pump {}', layout() {} },
        loadSourceCode: async () => true,
        addEventListener: (event, listener) => { listeners[event] = listener; },
        TemplateEditorView: class { render() { renders++; } },
    };
    vm.runInNewContext(fs.readFileSync('web/editor/template-editor.js', 'utf8'), {
        window, document: { getElementById: id => elements[id] },
        fetch: () => new Promise(resolve => { resolveResponse = resolve; signalStarted(); }),
    });
    const pending = window.openTemplateEditor('Pump');
    await started;
    window.closeTemplateEditorIfOpen();
    resolveResponse({ ok: true, json: async () => ({}) });
    await pending;
    assert.equal(renders, 0);
    assert.equal(elements['template-editor-view'].hidden, true);
});
