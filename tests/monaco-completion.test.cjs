const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const TemplateDocument = require('../web/editor/template-document.js');
const test = require('node:test');

function editor(templates = {}, instances = [], snapshotInstances = []) {
    const window = { TemplateDocument, InstantServiceBuiltins: {
        templates: () => templates, globalInstances: () => instances, types: () => ({})
    } };
    let provider;
    const languages = new Proxy({
        CompletionItemKind: {},
        CompletionItemInsertTextRule: {},
        registerCompletionItemProvider: (_, value) => { provider = value; }
    }, { get: (target, key) => target[key] || (() => {}) });
    const amdRequire = (_, callback) => callback();
    amdRequire.config = () => {};
    vm.runInNewContext(fs.readFileSync('web/editor/instant-service-lang.js', 'utf8'), {
        require: amdRequire,
        monaco: { languages, editor: { defineTheme() {} } },
        window,
        SERVER_URL: '', console,
        fetch: async () => ({ json: async () => ({ global_instances: snapshotInstances }) })
    });
    return async (code, line, surrounding, details = false) => {
        const model = {
            getValue: () => code,
            getOffsetAt: () => code.indexOf(line) + line.length,
            getLineContent: () => line,
            getWordUntilPosition: () => ({ startColumn: line.length + 1, endColumn: line.length + 1 })
        };
        if (surrounding) window.setInstantServiceCompletionContext(model, () => surrounding);
        const result = await provider.provideCompletionItems(model, { lineNumber: 1, column: line.length + 1 });
        return Array.from(result.suggestions, suggestion => details ? suggestion : suggestion.label);
    };
}

test('résout les champs locaux imbriqués, l’héritage et les méthodes des templates édités', async () => {
    const complete = editor();
    const code = `
        template Sensor { attribute value: integer; function read(): integer {} }
        template Base { attribute sensor: Sensor; }
        template Motor extends Base { attribute speed: integer; }
        template Machine { attribute motor: Motor; }
        var machine = new Machine {};
    `;
    assert.deepEqual(await complete(code, 'machine.'), ['motor']);
    assert.deepEqual(await complete(code, 'machine.motor.'), ['sensor', 'speed']);
    assert.deepEqual(await complete(code, 'machine.motor.sensor.'), ['value', 'read']);
    assert.deepEqual(await complete(code, 'machine.missing.'), []);
});

test('résout les instances globales en cache ou issues de l’instantané avec un préfixe de section', async () => {
    const templates = {
        Machine: { fields: [{ name: 'motor', type: 'Motor' }] },
        Motor: { fields: ['sensor: Sensor'] },
        Sensor: { fields: [{ name: 'value', type: 'integer' }] }
    };
    const instances = [{ name: 'plant.machine', template: 'Machine' }];
    for (const complete of [editor(templates, instances), editor(templates, [], instances)]) {
        assert.deepEqual(await complete('', 'plant.machine.motor.sensor.'), ['value']);
        assert.deepEqual(await complete('', 'machine.motor.sensor.'), ['value']);
    }
});

// Ce jeu de données est comparé aux métadonnées et à l’instantané du vrai contexte Rust.
const communicationContract = require('./fixtures/system-communications.json');

async function communicationEditor() {
    let provider;
    let metadata = structuredClone(communicationContract.metadata);
    const languages = new Proxy({
        CompletionItemKind: {}, CompletionItemInsertTextRule: {},
        registerCompletionItemProvider: (_, value) => { provider = value; }
    }, { get: (target, key) => target[key] || (() => {}) });
    const amdRequire = (_, callback) => callback();
    amdRequire.config = () => {};
    const window = { checkApiResponse: async response => assert.equal(response.ok, true) };
    const context = vm.createContext({
        window, console, SERVER_URL: '', require: amdRequire,
        monaco: { languages, editor: { defineTheme() {} } },
        fetch: async url => ({ ok: true, json: async () => url.endsWith('/metadata') ? metadata : communicationContract.snapshot })
    });
    for (const file of ['builtins.js', 'instant-service-lang.js']) {
        vm.runInContext(fs.readFileSync(`web/editor/${file}`, 'utf8'), context);
    }
    assert.equal(await window.InstantServiceBuiltins.loadMetadata(), true);
    return {
        async complete(line) {
            const word = line.match(/\w*$/)[0];
            const result = await provider.provideCompletionItems({
                getValue: () => '', getLineContent: () => line,
                getOffsetAt: () => line.length,
                getWordUntilPosition: () => ({ startColumn: line.length - word.length + 1, endColumn: line.length + 1 })
            }, { lineNumber: 1, column: line.length + 1 });
            return Array.from(result.suggestions);
        },
        async refresh(update) { update(metadata); assert.equal(await window.InstantServiceBuiltins.loadMetadata(), true); }
    };
}

test('Monaco complète l’instance système communications et tous les noms de connexion', async () => {
    const editor = await communicationEditor();
    assert.ok((await editor.complete('comm')).some(item => item.label === 'communications'));
    const expected = communicationContract.metadata.templates.find(t => t.name === 'SystemCommunications').fields.map(f => f.name);
    for (const path of ['communications.', 'system.communications.']) {
        assert.deepEqual((await editor.complete(path)).map(item => item.label), expected);
    }
    const partial = (await editor.complete('communications.te')).find(item => item.label === 'test');
    assert.ok(partial);
    assert.equal(partial.range.startColumn, 'communications.'.length + 1);
    assert.equal(partial.range.endColumn, 'communications.te'.length + 1);
});

test('Monaco complète tous les attributs typés de chaque objet de communication', async () => {
    const editor = await communicationEditor();
    const objects = communicationContract.metadata.templates.find(t => t.name === 'SystemCommunications').fields;
    const fields = communicationContract.metadata.templates.find(t => t.name === 'Communication').fields;
    for (const object of objects) {
        for (const root of ['communications', 'system.communications']) {
            const suggestions = await editor.complete(`${root}.${object.name}.`);
            assert.deepEqual(suggestions.map(item => item.label), fields.map(field => field.name));
            for (const field of fields) {
                const suggestion = suggestions.find(item => item.label === field.name);
                assert.equal(suggestion.insertText, field.name);
                assert.equal(suggestion.detail, `Communication.${field.name}: ${field.field_type}`);
            }
        }
    }
    assert.deepEqual(await editor.complete('communications.missing.'), []);
    const state = (await editor.complete('communications.test.st')).find(item => item.label === 'state');
    assert.ok(state);
    assert.equal(state.range.startColumn, 'communications.test.'.length + 1);
});

test('Monaco actualise les noms de connexion au rafraîchissement des métadonnées sans recréer l’éditeur', async () => {
    const editor = await communicationEditor();
    await editor.refresh(metadata => {
        const root = metadata.templates.find(t => t.name === 'SystemCommunications');
        root.fields = root.fields.filter(field => field.name !== 'ua');
        root.fields.push({ name: 'new_plc', field_type: 'Communication' });
    });
    const names = (await editor.complete('communications.')).map(item => item.label);
    assert.ok(names.includes('new_plc'));
    assert.ok(!names.includes('ua'));
    assert.ok((await editor.complete('communications.new_plc.')).some(item => item.label === 'state'));
    assert.deepEqual(await editor.complete('communications.ua.'), []);
});

test("Monaco complète les alarmes locales et héritées, y compris dans le corps d’une méthode", async () => {
    const alarmFields = ["active", "state", "label", "normal_label", "fault_label", "display_label", "severity", "timestamp", "activated_at", "cleared_at"];
    const metadata = {
        Alarm: { fields: alarmFields.map(name => ({ name })) },
        Base: { fields: [], alarms: ["defaut"] },
        Derived: { parent: "Base", fields: [] }
    };
    const complete = editor(metadata, [{ name: "demo.equipement", template: "Derived" }]);
    assert.deepEqual(await complete("", "demo.equipement."), ["defaut"]);
    assert.deepEqual(await complete("", "demo.equipement.defaut."), alarmFields);
    const source = fs.readFileSync("tests/fixtures/project/templates/FaceplatePump.is", "utf8");
    assert.deepEqual(await complete(source + "\nvar pompe = new FaceplatePump {};", "pompe.pompe_arretee."), alarmFields);
    const prefix = source.slice(0, source.lastIndexOf('}')) + 'function status() { ';
    for (const expression of ['self.pompe_arretee.', 'pompe_arretee.']) {
        assert.deepEqual(await complete(expression, expression, {
            source: prefix + expression + ' } }',
            offset: prefix.length + expression.length,
        }), alarmFields);
    }
    const declarations = await complete(source, "");
    assert.ok(declarations.includes("alarm"));
    assert.ok(!declarations.includes("new Alarm"));
});

test("Le chargeur des métadonnées conserve les alarmes et la chaîne d’héritage", async () => {
    const editor = await communicationEditor();
    await editor.refresh(metadata => {
        metadata.templates.push({ name: "Base", fields: [], methods: [], alarms: ["defaut"] });
        metadata.templates.push({ name: "Derived", parent: "Base", fields: [], methods: [] });
        metadata.templates.push({ name: "Alarm", is_builtin: true, fields: [{ name: "active", field_type: "bool" }], methods: [] });
        metadata.templates.find(template => template.name === "SystemCommunications").fields.push({ name: "motor", field_type: "Derived" });
    });
    assert.deepEqual((await editor.complete("communications.motor.defaut.")).map(item => item.label), ["active"]);
});

test('suggests only the current template fields inside a method body', async () => {
    const complete = editor({ Base: { fields: ['inheritedSpeed: int'] } });
    const source = `
        template Other { attribute unrelated: int; }
        template Pump extends Base {
            attribute running: bool;
            attribute pressure: float;
            function start(target: float) {
                if (true) { pres }
                // comment pres
            }
            attribute spare: int = outside;
        }
        function standalone(): int { return globalPrefix; }
    `;
    const method = await complete(source, 'if (true) { pres');
    for (const name of ['running', 'pressure', 'inheritedSpeed', 'target']) assert.ok(method.includes(name), name);
    assert.ok(!method.includes('unrelated'));
    for (const line of ['attribute spare: int = outside', 'return globalPrefix', '// comment pres']) {
        assert.ok(!(await complete(source, line)).includes('pressure'), line);
    }
    const body = 'pres';
    assert.ok((await complete(body, body, {
        source: source.replace('if (true) { pres', body),
        offset: source.indexOf('if (true) { pres') + body.length,
    })).includes('pressure'));
});

test('suggests callable methods with scoped receivers and parameter snippets', async () => {
    const complete = editor({ Base: { fields: [], methods: [
        { name: 'check', params: ['limit: float'], returnType: 'bool' },
        { name: 'reset', params: ['inheritedValue: int'], returnType: 'void' }
    ] } });
    const source = `
        template Other { function unrelated(): int { return 0; } }
        template Pump extends Base {
            function reset() {}
            function configure(values: map<string, int>, retry: bool) {}
            function start() { conf }
            attribute spare: int = outside;
        }
        function check(value: int): bool { return false; }
        function standalone() { confGlobal }
    `;
    const suggestions = await complete(source, 'function start() { conf', undefined, true);
    const calls = Array.from(suggestions, item => [item.label, item.insertText]);
    assert.ok(calls.some(([label, call]) => label === 'configure' && call === 'self.configure(${1:values}, ${2:retry})'));
    assert.ok(calls.some(([label, call]) => label === 'check' && call === 'self.check(${1:limit})'));
    assert.ok(calls.some(([label, call]) => label === 'reset' && call === 'self.reset()'));
    assert.ok(!calls.some(([label, call]) => label === 'unrelated' || call.includes('inheritedValue')));
    for (const line of ['attribute spare: int = outside', 'function standalone() { confGlobal']) {
        const outside = await complete(source, line);
        for (const name of ['configure', 'reset', 'unrelated']) assert.ok(!outside.includes(name), name);
        assert.ok(outside.includes('check'), 'global function is still visible');
    }
    const expression = 'self.conf';
    const prefix = source.slice(0, source.indexOf('conf }'));
    const members = await complete(expression, expression, {
        source: prefix + expression + source.slice(prefix.length + 4),
        offset: prefix.length + expression.length,
    }, true);
    assert.equal(members.find(item => item.label === 'configure').insertText, 'configure(${1:values}, ${2:retry})');
});

test('completes local and inherited fields inside attribute and global initializers', async () => {
    const complete = editor({ Base: {
        fields: [{ name: 'enabled', type: 'bool' }], alarms: ['hiddenAlarm']
    } });
    const definitions = 'template Drive extends Base { attribute speed: int; }\n';
    for (const line of [
        'template Pump { attribute published drive: Drive { ',
        'global plant { inverter: Drive { ',
        'template Pump { attribute drive: Drive = new Drive { ',
    ]) {
        const source = definitions + line + '}; }';
        const fields = await complete(source, line, undefined, true);
        assert.deepEqual(fields.map(field => field.label), ['enabled', 'speed']);
        assert.equal(fields[0].insertText, 'enabled: ');
        assert.equal(fields[0].detail, 'bool');
    }
    const partial = 'global plant { inverter: Drive { speed: max(1, 2), en';
    const [field] = await complete(definitions + partial + ': true }; }', partial, undefined, true);
    assert.equal(field.insertText, 'enabled');
    assert.equal(field.range.startColumn, partial.length - 1);
    const duplicate = 'global plant { inverter: Drive { speed: 3, ';
    assert.deepEqual(await complete(definitions + duplicate + '}; }', duplicate), ['enabled']);
    const outside = 'global plant { inverter: Drive {}; ';
    assert.ok(!(await complete(definitions + outside + '}', outside)).includes('enabled'));
});

test('propose les options d’historisation selon la position du curseur', async () => {
    const complete = editor();
    const prefix = 'template Probe { attribute published ';
    const at = (text, suffix = ') pressure: float; }') => complete(prefix + text + suffix, prefix + text, undefined, true);
    const labels = async text => (await at(text)).map(item => item.label);
    assert.deepEqual(await labels('his'), ['historized']);
    assert.deepEqual(await labels('historized('), ['change', 'every']);
    assert.deepEqual(await labels('historized(ch'), ['change']);
    assert.deepEqual(await labels('historized(every 60'), ['s', 'ms']);
    const [unit] = await at('historized(every 60m');
    assert.equal(unit.label, 'ms');
    assert.equal(unit.range.startColumn, (prefix + 'historized(every 60m').length);
    assert.deepEqual(await labels('historized(every 60s '), ['or']);
    assert.deepEqual(await labels('historized(every 60s or '), ['change']);
    assert.deepEqual(await labels('historized(change, 0.5'), ['%']);
    assert.deepEqual(await labels('historized(every 10s or change 2'), ['%']);
    assert.deepEqual(await labels('historized(change, 2%'), []);
    assert.deepEqual(await at('historized(change, 2', '%) pressure: float; }'), []);
    const outside = 'function run() { every';
    const suggestions = await complete(outside + ' }', outside);
    for (const label of ['historized', 'change', 'every', 's', 'ms', '%']) assert.ok(!suggestions.includes(label));
});
