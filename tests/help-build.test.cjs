const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { buildHelp } = require('../tools/build-help.cjs');

test('chaque Markdown Energy est compilé et chaque contexte vise un guide et une section existants', () => {
    const root = path.resolve(__dirname, '..');
    const guides = require('../tools/help-guides.json');
    const energy = guides.filter(guide => guide.id.startsWith('energy.'));
    const files = fs.readdirSync(path.join(root, 'docs/energy'), { recursive: true }).filter(file => file.endsWith('.md')).map(file => file.replaceAll('\\', '/'));
    assert.deepEqual(energy.map(guide => guide.source.replace('docs/energy/', '')).sort(), files.sort());
    for (const guide of energy) assert.doesNotMatch(fs.readFileSync(path.join(root, guide.source), 'utf8'), /internals\//, guide.source);
    const used = new Set();
    for (const page of ['energy/index.html', 'energy/public.html', 'schedulers/index.html', 'schedulers/holidays_editor.html', 'acquisition/index.html']) {
        const html = fs.readFileSync(path.join(root, 'web', page), 'utf8');
        for (const [tag, id] of html.matchAll(/<button\b[^>]*data-help-guide="([^"]+)"[^>]*>/g)) {
            const guide = guides.find(guide => guide.id === id);
            assert.ok(guide, `Guide inconnu dans ${page} : ${id}`);
            used.add(id);
            const compiled = fs.readFileSync(path.join(root, 'web/help', guide.page), 'utf8');
            const anchor = tag.match(/data-help-anchor="([^"]+)"/)?.[1];
            if (anchor) assert.ok(compiled.includes(`id="${anchor}"`), `Section inconnue : ${id}#${anchor}`);
        }
    }
    for (const kind of ['card', 'line', 'bar', 'donut', 'pie', 'table', 'usage-tree']) {
        const guide = energy.find(guide => guide.id === `energy.dialog.widget-${kind}`);
        assert.ok(guide?.source.startsWith('docs/energy/dialogs/'), `Guide dédié manquant : ${kind}`);
        used.add(guide.id);
    }
    for (const guide of energy) assert.ok(used.has(guide.id), `Guide sans bouton : ${guide.id}`);
    assert.ok(used.has('schedulers.web'), 'Guide StateScheduler sans bouton');
    assert.ok(used.has('acquisition.overview'), 'Guide Acquisition sans bouton');
});

test('compile deux modules sans modifier le compilateur ou le panneau', t => {
    const sourceRoot = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'help-build-'));
    t.after(() => fs.rmSync(sourceRoot, { recursive: true, force: true }));
    fs.writeFileSync(path.join(sourceRoot, 'energy.md'), '# Relevés\n\n**Valeurs** et `qualité`.\n\n$$ E = \\int_0^T P(t)\\,dt = \\sum_{i=1}^n \\frac{x_i}{2} $$\n');
    fs.writeFileSync(path.join(sourceRoot, 'planning.md'), '# Planning\n\n| Jour | État |\n| --- | --- |\n| Lundi | Actif |');
    const outputRoot = path.join(sourceRoot, 'html');
    const guides = [
        { id: 'energy.readings', source: 'energy.md', page: 'energy/readings.html', title: 'Relevés' },
        { id: 'schedulers.holidays', source: 'planning.md', page: 'schedulers/holidays.html', title: 'Planning' },
    ];
    buildHelp({ guides, sourceRoot, outputRoot });
    const window = {};
    vm.runInNewContext(fs.readFileSync(path.join(outputRoot, 'guides.js'), 'utf8'), { window });
    assert.equal(window.ContextHelpGuides['schedulers.holidays'].url, '/help/schedulers/holidays.html');
    assert.match(fs.readFileSync(path.join(outputRoot, 'schedulers/holidays.html'), 'utf8'), /<table>/);
    assert.match(fs.readFileSync(path.join(outputRoot, 'energy/readings.html'), 'utf8'), /<strong>Valeurs<\/strong>/);
    const math = fs.readFileSync(path.join(outputRoot, 'energy/readings.html'), 'utf8');
    assert.match(math, /<math[^>]*display="block"/);
    assert.match(math, /<mfrac>/);
    assert.match(math, /∫/);
    assert.match(math, /∑/);
    for (const invalid of [
        [...guides, { ...guides[0] }],
        [...guides, { ...guides[0], id: 'designer.example' }],
        [{ ...guides[0], page: '../outside.html' }],
    ]) assert.throws(() => buildHelp({ guides: invalid, sourceRoot, outputRoot }));
});
