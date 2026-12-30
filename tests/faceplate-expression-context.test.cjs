const test = require('node:test');
const assert = require('node:assert/strict');
const Evaluator = require('../web/viewer/expression-evaluator.js');
const Properties = require('../web/viewer/symbol-properties.js');
const Runtime = require('../web/viewer/runtime-viewer.js');

test('Designer loads expression dependencies in working browser order', () => {
    const fs = require('node:fs');
    const vm = require('node:vm');
    const context = vm.createContext({ window: {} });
    const read = file => fs.readFileSync(require.resolve('../web/viewer/' + file), 'utf8');
    for (const [, file] of read('designer.html').matchAll(/src="((?:symbol-properties|expression-evaluator)\.js)(?:\?[^"]*)?"/g)) {
        vm.runInContext(read(file), context);
    }
    const evaluator = new context.window.ExpressionEvaluator();
    assert.equal(evaluator.evaluate('1 + 2', new Map()), 3);
    assert.deepEqual([...evaluator.extractVariables('a.b')], ['a.b']);
});

test('bindings skip inactive operands while validating syntax and tracking both branches', () => {
    const evaluator = new Evaluator();
    const evaluate = source => evaluator.evaluate(source, new Map());
    assert.equal(evaluate('0 && missing'), 0);
    assert.equal(evaluate('42 || max(missing, 1)'), 42);
    assert.equal(evaluate('false ? -missing : true ? 5 : missing'), 5);
    assert.equal(evaluate('true ? 7 : missing'), 7);
    assert.equal(evaluate('true && missing'), null);
    assert.equal(evaluate('true || (1 + )'), null);
    assert.deepEqual(evaluator.extractVariables('flag ? a : b'), ['flag', 'a', 'b']);
});

test('bindings limit input length and token count before evaluating or subscribing', () => {
    const evaluator = new Evaluator();
    const values = new Map([['x', 1]]);
    for (const expression of [' '.repeat(16384) + 'x', 'x+'.repeat(1024) + 'x']) {
        assert.equal(evaluator.evaluate(expression, values), null);
        assert.deepEqual(evaluator.extractVariables(expression), []);
    }
    assert.equal(evaluator.evaluate('x+'.repeat(1023) + 'x', values), 1024);
});

test('bindings only interpret allowed expressions and consume every token', () => {
    const evaluator = new Evaluator();
    const values = new Map([['a.b', 3], ['callback', () => 42]]);
    const evaluate = source => evaluator.evaluate(source, values);
    assert.equal(evaluate("!false && 2 + a.b * 4 === 14 ? 'ok' : 'error'"), 'ok');
    assert.equal(evaluate('max(-2, pow(2, 3))'), 8);
    for (const source of ['callback()', 'max.constructor', '("abc").length', '1; 2',
        '1 = 2', '1 +', 'false && callback()', 'true ? 1 : callback()', '('.repeat(200) + '1' + ')'.repeat(200)]) {
        assert.equal(evaluate(source), null, source);
    }
});

test('special values are strings, preserve quoted literals and do not become server subscriptions', () => {
    const evaluator = new Evaluator();
    assert.equal(evaluator.evaluate('$faceplate + ":" + $instance + ":" + $state', new Map([
        ['$faceplate', 'Valve'], ['$instance', 'plant.valve'], ['$state', 'Open'],
    ])), 'Valve:plant.valve:Open');
    assert.equal(evaluator.evaluate('"$state"', new Map()), '$state');
    const viewer = Object.create(Runtime.prototype);
    viewer.expressionEvaluator = evaluator;
    viewer.symbolEngine = { views: new Map([['valve', { tabs: [{ id: 'open', name: 'Open' }] }]]) };
    viewer.applyBindingToProperty = (shape, property, value) => { shape[property] = value; };
    const child = { bindings: { text: { expression: '$instance + ":" + $state' } } };
    const instance = { type: 'group', instanceType: 'symbol', sourceViewName: 'valve', sourceTabId: 'open',
        expressionContext: { $faceplate: 'Valve', $instance: 'plant.valve' }, shapes: [child] };
    viewer.applyBindingsToShapes([instance], new Map());
    assert.equal(child.text, 'plant.valve:Open');
    assert.deepEqual(viewer.collectVariablePaths([instance]), []);
    const warnings = [];
    const rules = Properties.bindings({ tabId: { type: 'stateRules', rules: [
        { state: 'open', expression: '$state == "Open"' },
    ] } }, new Map(), warning => warnings.push(warning));
    assert.equal(rules.tabId, undefined);
    assert.equal(warnings.length, 1);
    assert.match(warnings[0], /\$state/);
});

test('Designer proposal accepts this paths only in a faceplate source', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const sandbox = {
        window: { InstantServiceI18n: { tr: key => key } },
        SymbolProperties: Properties,
        ViewSymbolEngine: require('../web/viewer/symbol-engine.js'),
        ViewTabs: require('../web/viewer/view-tabs.js')
    };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-view.js'), 'utf8'), sandbox);
    const { prepare } = sandbox.window.DesignerAssistantView;
    const view = { name: 'disjoncteur', width: 300, height: 220, shapes: [
        { id: 'contact', type: 'line', x1: 0, y1: 0, x2: 1, y2: 1, bindings: {
            visibility: { type: 'expression', expression: 'this.Ferme == false' }
        } }
    ] };
    await assert.rejects(prepare(JSON.stringify(view), {}, shape => shape), /faceplateRelativeContext/);
    const { data } = await prepare(JSON.stringify(view), { faceplateTemplate: 'Disjoncteur' }, shape => shape);
    assert.equal(data.shapes[0].bindings.visibility.expression, 'this.Ferme == false');
    view.shapes[0].bindings.visibility = { type: 'direct', variable: 'this.Ferme' };
    await assert.rejects(prepare(JSON.stringify(view), {}, shape => shape), /faceplateRelativeContext/);
});

test('Designer assistant sends embedded background images by reference and restores them', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const sandbox = {
        window: { InstantServiceI18n: { tr: key => key } },
        SymbolProperties: Properties,
        ViewSymbolEngine: require('../web/viewer/symbol-engine.js'),
        ViewTabs: require('../web/viewer/view-tabs.js')
    };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-view.js'), 'utf8'), sandbox);
    const { prepare, compactRequest } = sandbox.window.DesignerAssistantView;
    const plan = 'data:image/svg+xml;base64,' + 'PHN2Zz4'.repeat(100000);
    const icon = 'data:image/png;base64,iVBORw0KGgo=';
    const before = { name: 'atelier', width: 800, height: 600, shapes: [
        { id: 'shape_1', type: 'image', x: 0, y: 0, width: 800, height: 600, imageData: plan, locked: true },
        { id: 'logo', type: 'image', x: 0, y: 0, width: 10, height: 10, imageData: icon }
    ] };
    const body = { instruction: 'ajoute un titre', view: before, revision: { code: JSON.stringify(before) },
        visual_review: { candidate: JSON.stringify(before), image: 'capture' } };
    const sent = compactRequest(body);
    assert.ok(JSON.stringify(sent).length < 4096);
    assert.equal(sent.view.shapes[0].imageData, 'asset:image/1');
    assert.equal(sent.view.shapes[1].imageData, icon);
    assert.equal(JSON.parse(sent.revision.code).shapes[0].imageData, 'asset:image/1');
    assert.equal(JSON.parse(sent.visual_review.candidate).shapes[0].imageData, 'asset:image/1');
    assert.equal(body.view.shapes[0].imageData, plan);

    const proposal = { ...sent.view, shapes: [...sent.view.shapes,
        { id: 'titre', type: 'text', x: 10, y: 10, text: 'Atelier' }] };
    const { data } = await prepare(JSON.stringify(proposal), { editing: true, before }, shape => shape);
    assert.equal(data.shapes[0].imageData, plan);
    const otherPlan = plan + 'AAAA';
    const plans = { name: 'site', shapes: [before.shapes[0]], tabs: [
        { id: 'n1', name: 'Niveau 1', shapes: [{ ...before.shapes[0], id: 'same_id' }] },
        { id: 'n2', name: 'Niveau 2', shapes: [{ id: 'g', type: 'group', shapes: [{ ...before.shapes[0], id: 'same_id', imageData: otherPlan }, before.shapes[1]] }] }
    ] };
    const found = sandbox.window.DesignerAssistantView.viewImages(plans);
    assert.deepEqual(JSON.parse(JSON.stringify(found.map(({ shape, tab }) => [shape.id, tab ?? null]))),
        [['shape_1', null], ['same_id', 'Niveau 1'], ['same_id', 'Niveau 2']]);
    const revision = { ...plans, tabs: [...plans.tabs].reverse() };
    const request = compactRequest({ view: plans, revision: { code: JSON.stringify(revision) } });
    const compactedPlans = request.view;
    assert.equal(compactedPlans.tabs[0].shapes[0].imageData, 'asset:image/2');
    assert.equal(compactedPlans.tabs[1].shapes[0].shapes[0].imageData, 'asset:image/3');
    assert.equal(JSON.parse(request.revision.code).tabs[0].shapes[0].shapes[0].imageData, 'asset:image/3');
    const restored = await prepare(JSON.stringify(compactedPlans), { editing: true, before: plans }, shape => shape);
    assert.equal(restored.data.tabs[0].shapes[0].imageData, plan);
    assert.equal(restored.data.tabs[1].shapes[0].shapes[0].imageData, otherPlan);
    proposal.shapes[0].imageData = 'asset:image/inconnue';
    await assert.rejects(prepare(JSON.stringify(proposal), { editing: true, before }, shape => shape), /invalidShape/);
});

test('Designer assistant renders slice, meet and stretch at the view frame ratio', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const draws = [];
    const sandbox = {
        window: { InstantServiceI18n: { tr: key => key } },
        Image: class {
            naturalWidth = 100;
            naturalHeight = 100;
            async decode() {}
        },
        FileReader: class {
            addEventListener(name, callback) { this[name] = callback; }
            readAsDataURL() {
                this.result = 'data:image/png;base64,AAAA';
                this.load();
            }
        },
        document: {
            createElement: () => ({
                getContext: () => ({ fillRect() {}, drawImage: (_, ...frame) => draws.push(frame) }),
                toBlob: callback => callback({ size: 3 })
            })
        }
    };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-view.js'), 'utf8'), sandbox);
    const { renderViewImages } = sandbox.window.DesignerAssistantView;
    const shape = { id: 'same_id', type: 'image', x: 10, y: 20, width: 200, height: 100,
        imageData: 'data:image/svg+xml;base64,' + 'A'.repeat(20 * 1024) };
    const tabs = ['xMidYMid slice', 'xMidYMid meet', 'none'].map((preserveAspectRatio, i) => ({
        id: 'tab_' + i, shapes: [{ ...shape, preserveAspectRatio }]
    }));
    const images = await renderViewImages({ tabs });
    assert.equal(images.length, 3);
    assert.deepEqual(Array.from(images, image => image.reference), ['asset:image/1', 'asset:image/2', 'asset:image/3']);
    assert.deepEqual(draws, [[0, -384, 1536, 1536], [384, 0, 768, 768], [0, 0, 1536, 768]]);
});

test('Designer assistant fits rendered images within the UTF-8 request and decoded image budgets', () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const sandbox = { window: { InstantServiceI18n: { tr: key => key } }, TextEncoder };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/assistant-view.js'), 'utf8'), sandbox);
    const { fitViewImages } = sandbox.window.DesignerAssistantView;
    const limit = 128 * 1024;
    const small = { reference: 'asset:image/1', data: 'AAA=' };
    const oversized = { reference: 'asset:image/2', data: 'AAAA'.repeat(19 * 1024 * 1024 / 4) };
    assert.deepEqual(Array.from(fitViewImages({}, [oversized, small], 48 * 1024 * 1024)), [small]);
    const body = { visual_review: { candidate: '\u00e9', image: '' } };
    const emptyLength = Buffer.byteLength(JSON.stringify({ ...body, view_images: [] }));
    body.visual_review.image = 'A'.repeat(limit - emptyLength - Buffer.byteLength(JSON.stringify(small)));
    const selected = fitViewImages(body, [small, small], limit);
    assert.deepEqual(Array.from(selected), [small]);
    assert.equal(Buffer.byteLength(JSON.stringify({ ...body, view_images: selected })), limit);
    body.visual_review.image += 'A';
    assert.equal(fitViewImages(body, [small], limit).length, 0);
    assert.equal(fitViewImages(body, [small], limit + 1).length, 1);
    assert.equal(fitViewImages(body, [small], undefined).length, 0);
});

test('Designer assistant applies the live HTTP budget to its proposal images', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const ins = { path: '/api/ai/designer/proposal', reads: 0 };
    const signal = new AbortController().signal;
    const i18n = { tr: key => key, translate() {} };
    let budget = 128;
    const sandbox = {
        window: { InstantServiceI18n: i18n },
        document: { getElementById: () => ({ dataset: {}, closest: () => ({}) }) },
        TextEncoder,
        fetch: async (path, options) => {
            assert.equal(path, ins.path);
            assert.equal(options.signal, signal);
            assert.equal(options.cache, 'no-store');
            ins.reads++;
            return { ok: true, json: async () => ({ max_body_bytes: budget }) };
        },
        DesignerAssistantLibrary: {
            request: (endpoint, body, signal, timeout, post) => post(endpoint, body, signal, timeout)
        }
    };
    for (const script of ['assistant-view.js', 'designer-assistant.js']) {
        vm.runInNewContext(fs.readFileSync(require.resolve('../web/viewer/designer/' + script), 'utf8'), sandbox);
    }
    const image = { reference: 'asset:image/1', data: 'AAAA'.repeat(30) };
    sandbox.DesignerAssistantView = {
        ...sandbox.window.DesignerAssistantView,
        renderViewImages: async () => [image]
    };
    const host = sandbox.window.AssistantHost;
    const send = async (path, body) => {
        assert.equal(path, ins.path);
        return body;
    };
    const proposal = { provider: 'chatgpt', view: {} };
    assert.equal((await host.request(proposal, signal, 1000, send, {})).view_images, undefined);
    budget = 1024;
    assert.deepEqual(Array.from((await host.request(proposal, signal, 1000, send, {})).view_images), [image]);
    assert.equal(ins.reads, 2);
});
