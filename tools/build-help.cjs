// Compile uniquement les guides déclarés ; aucun contenu éditorial n'est dupliqué.
// Usage : node tools/build-help.cjs (Pandoc requis, ou variable PANDOC).
const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');
const root = path.resolve(__dirname, '..');
const windowsPandoc = 'C:/Program Files/Pandoc/pandoc.exe';
const pandoc = process.env.PANDOC || (fs.existsSync(windowsPandoc) ? windowsPandoc : 'pandoc');
// Options injectables pour vérifier plusieurs modules dans un dossier isolé.
function buildHelp({ guides, sourceRoot = root, outputRoot = path.join(root, 'web/help') }) {
    const catalogue = {};
    const pages = new Set();
    // Valider tout le manifeste avant de produire le moindre fichier.
    for (const guide of guides) {
        if (!/^[a-z][a-z0-9-]*\.[a-z][a-z0-9.-]*$/.test(guide.id) || Object.hasOwn(catalogue, guide.id)) {
            throw new Error(`Identifiant de guide invalide ou dupliqué : ${guide.id}`);
        }
        if (!/^[a-z0-9-]+\/[a-z0-9/-]+\.html$/.test(guide.page) || pages.has(guide.page)) {
            throw new Error(`Destination de guide invalide ou dupliquée : ${guide.page}`);
        }
        if (!guide.title || !fs.existsSync(path.join(sourceRoot, guide.source))) {
            throw new Error(`Titre ou source de guide manquant : ${guide.id}`);
        }
        catalogue[guide.id] = { title: guide.title, url: `/help/${guide.page}` };
        pages.add(guide.page);
    }
    for (const guide of guides) {
        const output = path.join(outputRoot, guide.page);
        fs.mkdirSync(path.dirname(output), { recursive: true });
        const result = spawnSync(pandoc, [path.join(sourceRoot, guide.source), '--from=gfm', '--to=html5',
            '--standalone', '--mathml', '--toc', '--toc-depth=3', '--metadata=lang:fr',
            `--metadata=pagetitle:${guide.title}`, '--css=/common/help-document.css'], { encoding: 'utf8' });
        if (result.error || result.status !== 0) {
            throw new Error(result.error?.message || result.stderr);
        }
        fs.writeFileSync(output, result.stdout, 'utf8');
        console.log(`${guide.source} -> web/help/${guide.page}`);
    }
    fs.mkdirSync(outputRoot, { recursive: true });
    fs.writeFileSync(path.join(outputRoot, 'guides.js'),
        '// Généré par tools/build-help.cjs ; ne pas modifier.\nwindow.ContextHelpGuides = '
        + JSON.stringify(catalogue, null, 2) + ';\n', 'utf8');
    return catalogue;
}

module.exports = { buildHelp };
if (require.main === module) {
    try { buildHelp({ guides: require('./help-guides.json') }); }
    catch (error) { console.error(error.message); process.exitCode = 1; }
}
