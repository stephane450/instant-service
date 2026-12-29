// Parcours réel dans Chromium, servi localement sans serveur métier ni base.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const root = path.resolve(__dirname, '..');
const chrome = [process.env.ENERGY_TEST_CHROME,
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', '/usr/bin/chromium',
].find(file => file && fs.existsSync(file));
if (!chrome) throw Error('Définir ENERGY_TEST_CHROME vers Chromium.');
const index = fs.readFileSync(path.join(root, 'web/energy/index.html'), 'utf8');
const button = index.match(/<button id="readingsHelp"[^>]*>.*?<\/button>/)[0];
const contexts = [index, ...['energy/public.html', 'acquisition/index.html'].map(page =>
    fs.readFileSync(path.join(root, 'web', page), 'utf8'))]
    .flatMap(html => [...html.matchAll(/<button\b[^>]*data-help-guide="[^"]+"[^>]*>.*?<\/button>/g)].map(match => match[0]))
    .filter(html => !html.includes('id="readingsHelp"')).join('\n');
let fail = false;
let requests = 0;
const checks = async function () {
    const check = (condition, message) => { if (!condition) throw Error(message); };
    const wait = async predicate => {
        for (let i = 0; i < 100; i++) {
            if (predicate()) return;
            await new Promise(resolve => setTimeout(resolve, 20));
        }
        throw Error('Délai de chargement dépassé');
    };
    const result = document.createElement('pre'); result.id = 'test-result'; document.body.append(result);
    try {
        const button = document.getElementById('readingsHelp');
        const panel = document.getElementById('contextHelpPanel');
        const frame = panel.querySelector('iframe');
        check(button.querySelector('svg') && button.textContent.trim() === 'Aide', 'Bouton Aide avec icône Lucide');
        check(panel.hidden, 'Panneau fermé initialement');
        const loaded = new Promise(resolve => frame.addEventListener('load', () => {
            if (frame.contentDocument?.querySelector('h1')) resolve();
        }));
        button.click();
        await wait(() => !frame.hidden && frame.contentDocument?.querySelector('h1'));
        await loaded;
        const doc = frame.contentDocument;
        const guideUrl = doc.URL.split('#')[0];
        check(guideUrl.startsWith('blob:'), "Document d’aide isolé");
        const external = [...doc.querySelectorAll('[data-test-external]')];
        check(external.length === 4 && external.every(link => !link.hasAttribute('href') && link.getAttribute('aria-disabled') === 'true'), 'Destinations externes désactivées');
        const entries = [...doc.querySelectorAll('nav a[href^="#"]')].filter(link => link.getClientRects().length);
        check(entries.length > 1, 'Sommaire présent');
        for (const entry of entries) {
            const id = decodeURIComponent(entry.getAttribute('href').slice(1));
            entry.click();
            await wait(() => decodeURIComponent(frame.contentWindow.location.hash) === '#' + id);
            check(frame.contentDocument === doc && doc.URL.split('#')[0] === guideUrl, 'Le sommaire reste dans le document d’aide');
        }
        check(frame.contentWindow.scrollY > 0, 'Le sommaire a fait défiler le guide');
        check(frame.contentDocument.querySelector('h1').textContent === 'Données des compteurs', 'Guide compilé affiché');
        check(frame.contentDocument.querySelectorAll('h2').length >= 4, 'Guide structuré en sections');
        check(button.getAttribute('aria-expanded') === 'true', 'État accessible ouvert');
        check(getComputedStyle(panel).position === 'fixed', 'Panneau latéral');
        check(getComputedStyle(frame.contentDocument.body).fontFamily.includes('Segoe UI'), 'Police sans serif appliquée au corps du guide');
        check(getComputedStyle(frame.contentDocument.querySelector('code')).backgroundColor === 'rgba(0, 0, 0, 0)', 'Identifiants sans surlignage sombre');
        frame.contentDocument.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
        check(panel.hidden && document.activeElement === button, 'Échap dans le guide et retour du focus');
        for (const context of document.querySelectorAll('[data-help-guide]:not(#readingsHelp)')) {
            const previous = frame.contentDocument;
            const loaded = new Promise(resolve => frame.addEventListener('load', function onLoad() {
                if (frame.contentDocument !== previous && frame.contentDocument?.querySelector('h1')) {
                    frame.removeEventListener('load', onLoad);
                    resolve();
                }
            }));
            context.click();
            await loaded;
            const guide = window.ContextHelpGuides[context.dataset.helpGuide];
            check(panel.querySelector('h2').textContent === `Aide — ${guide.title}`, 'Guide du contexte : ' + context.dataset.helpGuide);
            check(frame.contentWindow.location.protocol === 'blob:', 'Aucun écran application dans le panneau');
            if (context.dataset.helpAnchor) {
                check(frame.contentDocument.getElementById(context.dataset.helpAnchor), 'Section contextuelle présente');
                check(frame.contentWindow.scrollY > 0, 'Défilement vers la section contextuelle');
            }
            panel.querySelector('button').click();
        }
        // Un autre module peut ajouter son bouton après l'initialisation.
        window.EnergyDashboardEditor.openWidget(window.EnergyDashboardModel.widget('card', 'Saisie conservée'),
            window.EnergyDashboardModel.settings(), { locations: [], usages: [], meters: [], kpis: [] }, () => {});
        const widgetDialog = document.querySelector('dialog.dashboard-dialog');
        const visualization = widgetDialog.querySelectorAll('select')[0];
        for (const kind of ['card', 'line', 'bar', 'donut', 'pie', 'table', 'usage_tree']) {
            visualization.value = kind;
            visualization.dispatchEvent(new Event('change'));
            const help = widgetDialog.querySelector('[data-help-guide]');
            check(help.dataset.helpGuide === `energy.dialog.widget-${kind.replaceAll('_', '-')}`, 'Aide adaptée au type : ' + kind);
            const previous = frame.contentDocument;
            help.click();
            await wait(() => !frame.hidden && frame.contentDocument !== previous && frame.contentDocument?.querySelector('h1'));
            check(panel.matches(':popover-open') && widgetDialog.contains(panel), 'Aide au-dessus du dialogue modal');
            const rect = panel.getBoundingClientRect();
            check(document.elementFromPoint(rect.x + 30, rect.y + 20)?.closest('.help-panel'), 'Aide accessible dans la couche supérieure');
            document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
            check(panel.hidden && widgetDialog.open && document.activeElement === help, 'Échap ferme seulement l’aide');
            check(widgetDialog.querySelector('input').value === 'Saisie conservée', 'Formulaire conservé');
        }
        // Libérer le panneau avant la suppression du dialogue dynamique.
        document.body.append(panel);
        widgetDialog.close();
        const actualKpi = document.createElement('div');
        actualKpi.innerHTML = await (await fetch('/kpi-dialog')).text();
        document.body.append(actualKpi);
        const actualKpiDialog = actualKpi.querySelector('dialog');
        actualKpiDialog.showModal();
        const actualKpiHelp = actualKpiDialog.querySelector('#kpiHelp');
        check(actualKpiHelp && actualKpiHelp.textContent.trim() === 'Aide', 'Aide dans le vrai dialogue Nouveau KPI');
        actualKpiDialog.scrollTop = actualKpiDialog.scrollHeight;
        const helpRect = actualKpiHelp.getBoundingClientRect();
        check(helpRect.top >= 0 && helpRect.bottom <= innerHeight, 'Aide KPI visible après défilement');
        const previousActualKpiDoc = frame.contentDocument;
        actualKpiHelp.click();
        await wait(() => !frame.hidden && frame.contentDocument !== previousActualKpiDoc && frame.contentDocument?.querySelector('h1'));
        check(panel.querySelector('h2').textContent === 'Aide — Créer ou modifier un KPI', 'Guide du dialogue KPI');
        const formula = frame.contentDocument.querySelector('math[display="block"]');
        check(formula && formula.getBoundingClientRect().height > 15, 'Formule MathML rendue dans le guide KPI');
        const mathText = [...frame.contentDocument.querySelectorAll('math')].map(node => node.textContent).join('');
        check(mathText.includes('∑') && mathText.includes('∫'), 'Sommes et intégrales dans le rendu mathématique');
        check(frame.contentDocument.querySelector('mfrac'), 'Fractions mathématiques structurées');
        panel.querySelector('button').click();
        check(actualKpiDialog.open && document.activeElement === actualKpiHelp, 'Retour au formulaire KPI');
        document.body.append(panel); actualKpiDialog.close(); actualKpi.remove();
        const kpiDialog = document.createElement('dialog');
        const sources = document.createElement('div'); kpiDialog.append(sources); document.body.append(kpiDialog);
        const sourceEditor = window.InstantServiceKpiSourceEditor(sources, {}, {
            text: (key, fallback) => fallback,
            escapeHtml: value => String(value).replaceAll('&', '&amp;').replaceAll('"', '&quot;').replaceAll('<', '&lt;'),
            option: (value, title, selected) => `<option value="${value}" ${value === selected ? 'selected' : ''}>${title}</option>`,
            iconButton: (icon, label, action) => `<button type="button" data-action="${action}">${label}</button>`,
            icons: () => window.lucide.createIcons(),
        });
        sourceEditor.add({ name: 'energie', type: 'context', path: 'building.power', aggregation: 'last', factor: 1 });
        kpiDialog.showModal();
        const aggregation = sources.querySelector('[data-field="aggregation"]');
        const hints = new Set();
        for (const mode of ['last', 'delta', 'sum', 'mean', 'min', 'max', 'integral_hours']) {
            aggregation.value = mode; aggregation.dispatchEvent(new Event('change'));
            hints.add(sources.querySelector('[data-aggregation-hint]').textContent);
        }
        check(hints.size === 7 && !hints.has(''), 'Explication spécifique à chaque agrégation');
        check(sourceEditor.values()[0].path === 'building.power', 'Changer l’agrégation conserve la source');
        const aggregationHelp = sources.querySelector('[data-help-guide]');
        const previousKpiDoc = frame.contentDocument;
        aggregationHelp.click();
        await wait(() => !frame.hidden && frame.contentDocument !== previousKpiDoc && frame.contentDocument?.getElementById(aggregationHelp.dataset.helpAnchor));
        check(kpiDialog.contains(panel) && panel.matches(':popover-open'), 'Aide agrégation dans le dialogue KPI');
        panel.querySelector('button').click(); document.body.append(panel); kpiDialog.close(); kpiDialog.remove();
        const other = document.createElement('button');
        other.dataset.helpGuide = 'schedulers.holidays';
        other.innerHTML = '<span>? Aide Planning</span>';
        document.body.append(other);
        other.querySelector('span').click();
        await wait(() => !frame.hidden && frame.contentDocument?.body.textContent.includes('Guide Planning'));
        check(panel.querySelector('h2').textContent === 'Aide — Planning', 'Titre issu du catalogue du second module');
        check(document.querySelectorAll('.help-panel').length === 1, 'Un seul panneau partagé');
        panel.querySelector('button').click();
        check(document.activeElement === other, 'Focus rendu au bouton dynamique du second module');
        await fetch('/fail');
        button.click();
        await wait(() => panel.querySelector('[role="status"]').textContent.includes('Impossible'));
        check(frame.hidden, 'Pas de guide ancien lors d’une erreur');
        panel.querySelector('button').click();
        check(panel.hidden && button.getAttribute('aria-expanded') === 'false', 'Fermeture par bouton');
        result.textContent = 'PASS';
    } catch (error) { result.textContent = error.stack; }
};
const server = http.createServer((request, response) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/') {
        response.setHeader('Content-Type', 'text/html; charset=utf-8');
        return response.end(`<!doctype html><html lang="fr"><head><link rel="stylesheet" href="/common/help-panel.css"><link rel="stylesheet" href="/energy/kpi.css"></head><body>${button}${contexts}
            <script src="/common/lucide.min.js"></script><script src="/common/help-panel.js"></script><script src="/help/guides.js"></script>
            <script src="/common/help-bindings.js"></script>
            <script src="/common/timezones.js"></script><script src="/energy/dashboards/i18n.js"></script>
            <script src="/energy/dashboards/model.js"></script>
            <script>window.EnergyDashboardRender = { escape: value => value, color: () => null };</script>
            <script src="/energy/dashboards/editor.js"></script>
            <script src="/energy/kpi/source-editor.js"></script>
            <script src="/checks.js"></script></body></html>`);
    }
    if (url.pathname === '/checks.js') {
        response.setHeader('Content-Type', 'application/javascript'); return response.end(`(${checks})();`);
    }
    if (url.pathname === '/fail') { fail = true; return response.end(); }
    if (url.pathname === '/kpi-dialog') {
        response.setHeader('Content-Type', 'text/html; charset=utf-8');
        return response.end(index.match(/<dialog id="kpiDialog"[\s\S]*?<\/dialog>/)[0]);
    }
    if (url.pathname === '/help/guides.js') {
        response.setHeader('Content-Type', 'application/javascript');
        return response.end(fs.readFileSync(path.join(root, 'web/help/guides.js'), 'utf8')
            + '\nwindow.ContextHelpGuides["schedulers.holidays"] = { title: "Planning", url: "/help/schedulers/holidays.html" };');
    }
    if (url.pathname === '/help/schedulers/holidays.html') {
        response.setHeader('Content-Type', 'text/html; charset=utf-8');
        return response.end('<h1>Guide Planning</h1>');
    }
    if (url.pathname === '/help/energy/readings.html') {
        requests++;
        if (fail) { response.statusCode = 404; return response.end(); }
        response.setHeader('Content-Type', 'text/html; charset=utf-8');
        const links = ['/energy/', '/trends/', 'https://example.com/', 'other.html']
            .map(href => `<a data-test-external href="${href}">Lien hors du guide</a>`).join('');
        const html = fs.readFileSync(path.join(root, 'web/help/energy/readings.html'), 'utf8');
        return response.end(html.replace('</body>', links + '</body>'));
    }
    const web = path.join(root, 'web');
    const file = path.resolve(web, '.' + url.pathname);
    if (!file.startsWith(web + path.sep) || !fs.existsSync(file)) { response.statusCode = 404; return response.end(); }
    response.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : file.endsWith('.css') ? 'text/css' : 'text/html; charset=utf-8');
    response.end(fs.readFileSync(file));
});
(async () => {
    let browser;
    try {
        server.listen(0, '127.0.0.1'); await once(server, 'listening');
        fs.mkdirSync(path.join(root, 'target'), { recursive: true });
        const profile = fs.mkdtempSync(path.join(root, 'target', 'context-help-browser-'));
        browser = spawn(chrome, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
            `--user-data-dir=${profile}`, '--dump-dom', '--virtual-time-budget=10000',
            `http://127.0.0.1:${server.address().port}`], { windowsHide: true });
        let output = ''; browser.stdout.on('data', data => { output += data; });
        let errors = ''; browser.stderr.on('data', data => { errors += data; });
        const timer = setTimeout(() => browser.kill(), 30000);
        try { await once(browser, 'close'); } finally { clearTimeout(timer); }
        assert.match(output, /id="test-result">PASS<\/pre>/, output.slice(-4000) || errors);
        assert.equal(requests, 2);
        console.log('PASS: guide HTML, panneau, Échap, focus, fermeture et erreur HTTP.');
    } finally { browser?.kill(); server.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
