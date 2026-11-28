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
/* Recette UI avec API simulées, sans dépendance npm ni données du projet.
 * ENERGY_TEST_CHROME permet de choisir le binaire Chrome/Chromium. */
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const http = require('node:http');
const { spawn } = require('node:child_process');
const { once } = require('node:events');

const repository = path.resolve(__dirname, '..');
const chrome = [process.env.ENERGY_TEST_CHROME,
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    'C:/Program Files/Google/Chrome/Application/chrome.exe', '/usr/bin/chromium', '/usr/bin/google-chrome'].find((p) => p && fs.existsSync(p));
if (!chrome) throw new Error('Définir ENERGY_TEST_CHROME avec le chemin de Chrome/Chromium.');

const dashboards = [];
const requests = [];
let failRead = false;
let partialRead = false;
let comparisonRead = null;
let provisionalRead = false;
const scripts = ['i18n', 'model', 'api', 'render', 'editor', 'layout', 'list', 'app'];
const meter = { id: 'a', name: 'Électricité <test>', unit: 'kWh', usage_ids: ['u'], location_id: 'b', enabled: true };
const fixture = `<!DOCTYPE html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><link rel="stylesheet" href="/energy/style.css"><link rel="stylesheet" href="/energy/dashboards/style.css"></head>
<body><main class="container"><button data-tab="dashboards">Dashboards</button><div id="energyDashboards"></div></main>
<script src="/common/timezones.js"></script>
<script src="/common/lucide.min.js"></script>
${scripts.map((s) => `<script src="/energy/dashboards/${s}.js"></script>`).join('')}</body></html>`;

const server = http.createServer(async (req, res) => {
    try {
        const url = new URL(req.url, 'http://localhost');
        const chunks = []; for await (const chunk of req) chunks.push(chunk);
        const body = chunks.length ? JSON.parse(Buffer.concat(chunks).toString()) : null;
        res.setHeader('Content-Type', 'application/json');
        const json = (value) => res.end(JSON.stringify(value));
        if (url.pathname === '/api/energy/meters') return json([meter]);
        if (url.pathname === '/api/energy/locations') return json([{ id: 'b', name: 'Bâtiment', node_type: 'building' }]);
        if (url.pathname === '/api/energy/usages') return json([{ id: 'u', name: 'Électricité', color:'#4ade80' }, {id:'u2',name:'Chauffage',color:'#f59e0b'}]);
        if (url.pathname === '/api/kpi/trend-tags') return json([{ id: 'ratio', name: 'Ratio', unit: 'kWh/pièce', timezone: 'Europe/Paris', calculation_period: 'monthly' }]);
        if (url.pathname === '/api/energy/dashboards/evaluate') {
            requests.push(body);
            if (failRead) { res.statusCode = 503; return res.end('Lecture temporairement indisponible'); }
            const period = { from: 1704067200000, to: 1706745600000, adjusted: false };
            const row = { id: body.widget.grouping === 'usage' ? 'u' : 'a', name: meter.name, value: 120, unit: 'kWh', partial: false, reference: null, reference_partial: false,
                samples: [[period.from, 20], [period.from + 86400000, null], [period.from + 172800000, 100]],
                reference_samples: [], provisional: [], objective: null, calculation_period: 'daily', timezone: 'Europe/Paris' };
            if(comparisonRead) {
                row.reference=comparisonRead==='zero'?0:comparisonRead==='missing'?null:100;
                row.partial=comparisonRead==='current';row.reference_partial=comparisonRead==='reference';
            }
            if(provisionalRead)row.provisional=[period.from];
            // Une ancienne demande est volontairement plus lente pour vérifier la
            // protection contre les réponses arrivant dans le mauvais ordre.
            if (body.settings.comparison === 'previous') await new Promise((r) => setTimeout(r, 250));
            const rows = partialRead ? [{...row,partial:true}, {...row,id:'missing',name:'Usage sans relevés',value:null,partial:true,samples:[]}] : [row];
            return json({ period, reference_period: comparisonRead ? {...period,from:period.from-30*86400000,to:period.from} : null, rows, contributors: [['a', meter.name]], coverage: [], breakdown: [], updated_at: Date.now() });
        }
        if (url.pathname === '/api/energy/dashboards' && req.method === 'POST') {
            const item = { ...body, id: String(dashboards.length + 1), revision: 1, updated_at: Date.now() };
            dashboards.push(item); res.statusCode = 201; return json(item);
        }
        if (url.pathname === '/api/energy/dashboards' && req.method === 'GET') return json(dashboards);
        if (/^\/api\/energy\/dashboards\/\d+$/.test(url.pathname) && req.method === 'PUT') {
            const item = dashboards.find((d) => d.id === url.pathname.split('/').pop());
            if (body.revision !== item.revision) { res.statusCode = 409; return res.end('Conflit de révision'); }
            Object.assign(item, body.definition, { revision: item.revision + 1 }); return json(item);
        }
        if (/^\/api\/energy\/dashboards\/\d+$/.test(url.pathname) && req.method === 'DELETE') {
            dashboards.splice(dashboards.findIndex((d) => d.id === url.pathname.split('/').pop()), 1); res.statusCode = 204; return res.end();
        }
        if (url.pathname === '/') { res.setHeader('Content-Type', 'text/html'); return res.end(fixture); }
        if (!/^\/(energy|common)\/[a-zA-Z0-9/.-]+\.(js|css)$/.test(url.pathname)) { res.statusCode = 404; return res.end(); }
        const file = path.resolve(repository, 'web', url.pathname.slice(1));
        assert.ok(file.startsWith(path.join(repository, 'web') + path.sep));
        res.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : 'text/css');
        res.end(fs.readFileSync(file));
    } catch (error) { res.statusCode = 500; res.end(error.message); }
});

class DevTools {
    constructor(socket) {
        this.socket = socket; this.sequence = 0; this.pending = new Map(); this.errors = [];
        socket.addEventListener('message', (event) => {
            const message = JSON.parse(event.data);
            if (message.id) {
                const promise = this.pending.get(message.id); this.pending.delete(message.id);
                if (message.error) promise.reject(new Error(message.error.message)); else promise.resolve(message.result);
            } else if (message.method === 'Runtime.exceptionThrown') this.errors.push(message.params.exceptionDetails);
        });
    }
    send(method, params = {}, sessionId) {
        const id = ++this.sequence;
        return new Promise((resolve, reject) => {
            const timer = setTimeout(() => { this.pending.delete(id); reject(new Error(`DevTools : délai dépassé pour ${method}`)); }, 15000);
            this.pending.set(id, { resolve: (value) => { clearTimeout(timer); resolve(value); }, reject: (error) => { clearTimeout(timer); reject(error); } });
            this.socket.send(JSON.stringify({ id, method, params, sessionId }));
        });
    }
    async evaluate(expression) {
        const result = await this.send('Runtime.evaluate', { expression, returnByValue: true, awaitPromise: true }, this.session);
        if (result.exceptionDetails) throw new Error(JSON.stringify(result.exceptionDetails));
        return result.result.value;
    }
    async until(expression) {
        const end = Date.now() + 10000;
        while (Date.now() < end) {
            if (await this.evaluate(expression)) return;
            await new Promise((r) => setTimeout(r, 40));
        }
        throw new Error(`Délai dépassé : ${expression}`);
    }
}

(async () => {
    const profile = fs.mkdtempSync(path.join(os.tmpdir(), 'energy-dashboards-'));
    let processChrome, devtools;
    try {
        server.listen(0, '127.0.0.1'); await once(server, 'listening');
        console.log('Serveur de recette prêt.');
        const url = `http://127.0.0.1:${server.address().port}`;
        processChrome = spawn(chrome, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check', '--remote-debugging-port=0', `--user-data-dir=${profile}`, 'about:blank'], { windowsHide: true, stdio: ['ignore', 'ignore', 'pipe'] });
        const endpoint = await new Promise((resolve, reject) => {
            let output = '';
            const timer = setTimeout(() => reject(new Error('Chrome ne démarre pas')), 15000);
            processChrome.stderr.on('data', (data) => { output += data; const match = output.match(/DevTools listening on (ws:\/\/\S+)/); if (match) { clearTimeout(timer); resolve(match[1]); } });
            processChrome.on('error', (error) => { clearTimeout(timer); reject(error); });
            processChrome.on('exit', (code) => { clearTimeout(timer); reject(new Error(`Chrome arrêté (${code}) : ${output}`)); });
        });
        console.log('Chromium prêt.');
        const socket = new WebSocket(endpoint);
        await Promise.race([once(socket, 'open'), new Promise((_, reject) => setTimeout(() => reject(new Error('Connexion DevTools impossible')), 10000))]);
        console.log('Connexion DevTools ouverte.');
        devtools = new DevTools(socket);
        const target = await devtools.send('Target.createTarget', { url });
        const session = await devtools.send('Target.attachToTarget', { targetId: target.targetId, flatten: true }); devtools.session = session.sessionId;
        await devtools.send('Runtime.enable', {}, devtools.session);
        await devtools.send('Page.bringToFront', {}, devtools.session);
        await devtools.send('Emulation.setDeviceMetricsOverride', { width: 1440, height: 1100, deviceScaleFactor: 1, mobile: false }, devtools.session);
        await devtools.until('typeof EnergyDashboardModel !== "undefined"');
        console.log('Modules chargés.');
        await devtools.evaluate('document.querySelector("[data-tab=dashboards]").click()');
        await devtools.until('document.querySelector("#energyDashboards").textContent.includes("Créer un dashboard")');
        const clickText = (label, scope = '#energyDashboards') => devtools.evaluate(`Array.from(document.querySelectorAll(${JSON.stringify(scope + ' button')})).find(b=>b.textContent===${JSON.stringify(label)}).click()`);
        await clickText('Créer un dashboard');
        await devtools.evaluate(`const name = document.querySelector('[data-dashboard-name]'); name.value='Suivi bâtiment'; name.dispatchEvent(new Event('input',{bubbles:true}));`);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters .dashboard-advanced-filters").open'),false);
        assert.equal(await devtools.evaluate('!!document.querySelector(".dashboard-filters .dashboard-advanced-filters [data-dashboard-filter=descendants]")'),true);
        const beforeFilters=requests.length;
        await devtools.evaluate(`{
            const advanced=document.querySelector('.dashboard-filters .dashboard-advanced-filters');advanced.open=true;
            const timezone=advanced.querySelector('[data-dashboard-filter=timezone] .dashboard-field select');
            if(!timezone || !Array.from(timezone.options).some(o=>o.value==='Europe/Paris'))throw new Error('Catalogue de fuseaux absent');
            timezone.value='Asia/Tokyo';timezone.dispatchEvent(new Event('change',{bubbles:true}));
            advanced.querySelector('[data-dashboard-filter=include_disabled] input').click();
        }`);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters .dashboard-filter-pending").textContent.includes("appliquer")'),true);
        assert.equal(requests.length,beforeFilters,'Les filtres attendent Appliquer avant toute requête');
        await clickText('Réinitialiser');
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters [data-dashboard-filter=include_disabled] input").checked'),false);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters [data-dashboard-filter=descendants] input").checked'),true);
        // Les choix à cocher partagent les couleurs et les boutons d'Energy.
        await devtools.evaluate(`{
            const usage=document.querySelector('.dashboard-filters [data-dashboard-filter=usage_ids]');
            usage.querySelector('.dashboard-picker').open=true;
            usage.querySelector('input[value=u]').click();
            const search=usage.querySelector('input[type=search]');search.value='chauffage';search.dispatchEvent(new Event('input',{bubbles:true}));
        }`);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters input[value=u]").checked'),true);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters input[value=u]").closest("label").hidden'),true);
        await devtools.evaluate(`{
            const usage=document.querySelector('.dashboard-filters [data-dashboard-filter=usage_ids]');
            usage.querySelector('button').click();
            const search=usage.querySelector('input[type=search]');search.value='';search.dispatchEvent(new Event('input',{bubbles:true}));
            usage.querySelector('input[value=u]').click();
        }`);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filter-overview").textContent.includes("Électricité")'),true);
        await devtools.evaluate('document.querySelector(".dashboard-filter-overview .dashboard-chip-remove").click()');
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-filters input[value=u]").checked'),false);
        await devtools.evaluate('document.querySelector(".dashboard-filters input[value=u]").click()');
        for (const label of ['Carte KPI', 'Courbe', 'Barres', 'Donut', 'Tableau']) {
            console.log(`Widget : ${label}`);
            await clickText(label, '.dashboard-palette');
            await devtools.until('document.querySelector(".dashboard-dialog")?.open');
            assert.equal(await devtools.evaluate('!!document.querySelector(".dashboard-dialog [data-dashboard-filter=timezone] .dashboard-field select")'),true);
            if(label==='Courbe') assert.equal(await devtools.evaluate(`{
                const grouping=Array.from(document.querySelectorAll('.dashboard-dialog select')).find(s=>Array.from(s.options).some(o=>o.value==='usage'));
                grouping.value==='usage' && !grouping.closest('label').hidden;
            }`),true);
            assert.equal(await devtools.evaluate('Array.from(document.querySelectorAll(".dashboard-dialog button")).every(b=>b.classList.contains("btn"))'),true);
            if(label==='Donut') await devtools.evaluate(`{
                const grouping=Array.from(document.querySelectorAll('.dashboard-dialog select')).find(s=>Array.from(s.options).some(o=>o.value==='usage'));
                grouping.value='usage';grouping.dispatchEvent(new Event('change'));
            }`);
            if(label==='Donut') {
                for(const mode of ['none','legend','chart','both']) {
                    await devtools.evaluate(`{
                        const percentages=document.querySelector('[data-percentages]');percentages.value=${JSON.stringify(mode)};
                        percentages.dispatchEvent(new Event('change'));
                    }`);
                    await clickText('Aperçu','.dashboard-dialog');
                    await devtools.until('!!document.querySelector(".dashboard-preview .dashboard-period-summary") && document.querySelector(".dashboard-dialog .dashboard-error").textContent===""');
                    assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-preview .dashboard-slice-percent, .dashboard-preview .dashboard-bar-percent").length'),['chart','both'].includes(mode)?1:0);
                    assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-preview .dashboard-legend-percent").length'),['legend','both'].includes(mode)?1:0);
                }
                await devtools.evaluate('document.querySelector("[data-dashboard-legend]").click()');
                assert.equal(await devtools.evaluate('document.querySelector("[data-percentages]").value'),'chart');
                await devtools.evaluate(`{const control=document.querySelector('[data-percentages]');control.value='both';control.dispatchEvent(new Event('change'));}`);
                assert.equal(await devtools.evaluate('document.querySelector("[data-dashboard-legend]").checked'),true);
            }
            await clickText('Aperçu', '.dashboard-dialog');
            await devtools.until('!!document.querySelector(".dashboard-preview .dashboard-period-summary")');
            await devtools.evaluate('document.querySelector(".dashboard-dialog button[type=submit]").click()');
            await devtools.until('!document.querySelector(".dashboard-dialog")');
        }
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-widget").length'), 5);
        await clickText('Enregistrer');
        await devtools.until('!document.querySelector("[data-dashboard-name]")');
        assert.equal(dashboards.length, 1); assert.equal(dashboards[0].widgets.length, 5);
        assert.deepEqual(dashboards[0].settings.usage_ids,['u']);
        assert.equal(dashboards[0].widgets.find(w=>w.kind==='donut').percentages,'both');
        assert.ok(dashboards[0].widgets.every((w) => w.title));
        await devtools.until('!document.querySelector(".dashboard-pending")');
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-visual svg").length'), 3);
        assert.equal(await devtools.evaluate(`Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut').querySelector('.dashboard-visual circle').getAttribute('fill')`),'#4ade80');
        assert.equal(await devtools.evaluate(`Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut').querySelector('.dashboard-slice-percent').textContent`),'100 %');
        assert.equal(await devtools.evaluate('document.querySelector("#energyDashboards test")'), null);
        // Consultation : les réglages temporaires ne sont pas écrits dans le dashboard.
        await devtools.evaluate(`{const sel=Array.from(document.querySelectorAll('.dashboard-filters select')).find(s=>Array.from(s.options).some(o=>o.value==='previous'));sel.value='previous';}`);
        await clickText('Appliquer');
        await devtools.evaluate(`{const sel=Array.from(document.querySelectorAll('.dashboard-filters select')).find(s=>Array.from(s.options).some(o=>o.value==='previous'));sel.value='none';}`);
        await clickText('Appliquer');
        await devtools.until('!document.querySelector(".dashboard-pending")');
        assert.equal(dashboards[0].settings.comparison, 'none');
        assert.ok(requests.some((r) => r.settings.comparison === 'previous'));
        provisionalRead=true;await clickText('Actualiser');
        await devtools.until('!document.querySelector(".dashboard-pending")');
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-data-quality,.dashboard-warning").length'),0,'Une fenêtre simplement en cours ne produit pas d’alerte');
        provisionalRead=false;
        partialRead=true;await clickText('Actualiser');
        await devtools.until('!document.querySelector(".dashboard-pending")');
        assert.equal(await devtools.evaluate(`{
            const donut=Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut');
            !!donut.querySelector('.dashboard-visual svg') && donut.querySelector('.dashboard-data-quality').title.includes('valeurs mesurées')
        }`),true);
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-warning").length'),0);
        assert.ok(await devtools.evaluate('document.querySelector(".dashboard-data-quality").getBoundingClientRect().height <= 24'));
        await devtools.evaluate(`{
            const donut=Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut');
            donut.querySelector('.dashboard-data-quality').click();
        }`);
        assert.equal(await devtools.evaluate(`Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut').querySelector('.dashboard-source-details').open`),true);
        assert.deepEqual(await devtools.evaluate(`Array.from(Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Donut').querySelectorAll('.dashboard-legend-percent'),e=>e.textContent)`),['100 %','—']);
        partialRead=false;
        for(const mode of ['current','reference','zero','missing']) {
            comparisonRead=mode;await clickText('Actualiser');
            await devtools.until('!document.querySelector(".dashboard-pending")');
            const comparison=await devtools.evaluate(`{
                const card=Array.from(document.querySelectorAll('.dashboard-widget')).find(w=>w.querySelector('h3').textContent==='Carte KPI');
                const value=card.querySelector('.dashboard-change');({text:value.textContent,title:value.title,partial:!!card.querySelector('.dashboard-comparison-partial')});
            }`);
            if(['current','reference'].includes(mode)) {assert.ok(comparison.text.includes('20 %'));assert.equal(comparison.partial,true);}
            else {assert.ok(comparison.text.includes('— %'));assert.equal(comparison.partial,false);assert.ok(comparison.title.includes(mode==='zero'?'nulle':'absente'));}
        }
        comparisonRead=null;
        failRead = true; await clickText('Actualiser');
            await devtools.until('document.querySelector(".dashboard-widget-state").textContent.includes("Valeurs non actualisées")');
        failRead = false; await clickText('Actualiser');
        await devtools.until('!document.querySelector(".dashboard-pending")');
        await clickText('Modifier');
        assert.equal(await devtools.evaluate('Array.from(document.querySelectorAll(".dashboard-widget button")).some(b=>["Gauche","Droite","Haut","Bas","Déplacer"].includes(b.textContent))'), false);
        await devtools.until('!document.querySelector(".dashboard-pending")');
        const readLayout=()=>devtools.evaluate(`Array.from(document.querySelectorAll('.dashboard-grid > .dashboard-widget')).map(w=>({id:w.dataset.widgetId,column:w.style.gridColumn,row:w.style.gridRow}))`);
        let mouseHeld=false;
        const mouse=(type,x,y)=>{
            if(type==='mousePressed')mouseHeld=true;if(type==='mouseReleased')mouseHeld=false;
            return devtools.send('Input.dispatchMouseEvent',{type,x,y,button:type==='mouseMoved'?'none':'left',buttons:mouseHeld?1:0,clickCount:type==='mouseMoved'?0:1},devtools.session);
        };
        const geometry=()=>devtools.evaluate(`(async()=>{
            const widget=document.querySelector('.dashboard-grid > .dashboard-widget');widget.scrollIntoView({block:'center'});
            await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
            const header=widget.querySelector('header').getBoundingClientRect(), grid=document.querySelector('.dashboard-grid'), style=getComputedStyle(grid);
            return {id:widget.dataset.widgetId,x:header.left+header.width*.7,y:header.top+header.height/2,column:(grid.clientWidth+parseFloat(style.columnGap))/12,row:parseFloat(style.gridAutoRows)+parseFloat(style.rowGap)};
        })()`);
        const initialRequests=requests.length;
        const drag=await geometry();
        await mouse('mousePressed',drag.x,drag.y);
        await mouse('mouseMoved',drag.x+6*drag.column,drag.y);
        await devtools.until('!!document.querySelector(".dashboard-drop-target") && !!document.querySelector(".dashboard-drag-ghost")');
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-drop-target").style.gridColumn'),'7 / span 6');
        const dragShot=await devtools.send('Page.captureScreenshot',{format:'png'},devtools.session);
        fs.writeFileSync(path.join(os.tmpdir(),'energy-dashboards-drag.png'),Buffer.from(dragShot.data,'base64'));
        await mouse('mouseReleased',drag.x+6*drag.column,drag.y);
        assert.equal(await devtools.evaluate('!!document.querySelector(".dashboard-drag-ghost")'),false);
        assert.equal(requests.length,initialRequests,'Un déplacement ne recharge pas les graphiques');
        // Une annulation restaure également les voisins déplacés pendant l'aperçu.
        const beforeCancel=await readLayout(), cancel=await geometry();
        await mouse('mousePressed',cancel.x,cancel.y);
        await mouse('mouseMoved',cancel.x,cancel.y+cancel.row);
        await devtools.send('Input.dispatchKeyEvent',{type:'keyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27},devtools.session);
        await mouse('mouseReleased',cancel.x,cancel.y+cancel.row);
        assert.deepEqual(await readLayout(),beforeCancel);
        // Un clic ou une sortie latérale annulée ne déplacent aucun voisin.
        const click=await geometry(), beforeClick=await readLayout();
        await mouse('mousePressed',click.x,click.y);await mouse('mouseReleased',click.x,click.y);
        assert.deepEqual(await readLayout(),beforeClick);
        await mouse('mousePressed',click.x,click.y);await mouse('mouseMoved',1,click.y);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-drop-target").style.gridColumn'),'1 / span 6');
        await devtools.send('Input.dispatchKeyEvent',{type:'keyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27},devtools.session);
        await mouse('mouseReleased',1,click.y);
        assert.deepEqual(await readLayout(),beforeClick);
        // Le défilement automatique fonctionne tant que le bouton reste appuyé.
        const scroll=await geometry(), beforeScroll=await readLayout();
        const startScroll=await devtools.evaluate('window.scrollY');
        await mouse('mouseMoved',scroll.x,scroll.y);
        await mouse('mousePressed',scroll.x,scroll.y);
        await mouse('mouseMoved',scroll.x,1085);
        await devtools.until('!!document.querySelector(".dashboard-drag-ghost")');
        await devtools.until(`window.scrollY > ${startScroll + 30}`);
        await devtools.send('Input.dispatchKeyEvent',{type:'keyDown',key:'Escape',code:'Escape',windowsVirtualKeyCode:27},devtools.session);
        await mouse('mouseReleased',scroll.x,1085);
        assert.deepEqual(await readLayout(),beforeScroll);
        // Redimensionnement avec la même capture et le même aperçu de collision.
        const resize=await devtools.evaluate(`(async()=>{
            const w=Array.from(document.querySelectorAll('.dashboard-grid > .dashboard-widget')).find(w=>w.dataset.widgetId===${JSON.stringify(drag.id)});
            const handle=w.querySelector('.dashboard-resize');handle.scrollIntoView({block:'center'});
            await new Promise(resolve=>requestAnimationFrame(()=>requestAnimationFrame(resolve)));
            const r=handle.getBoundingClientRect();return {x:r.left+r.width/2,y:r.top+r.height/2};
        })()`);
        await mouse('mouseMoved',resize.x,resize.y);
        await mouse('mousePressed',resize.x,resize.y);
        await mouse('mouseMoved',resize.x,resize.y+drag.row);
        await devtools.until('!!document.querySelector(".dashboard-drop-target")');
        await mouse('mouseReleased',resize.x,resize.y+drag.row);
        assert.equal(requests.length,initialRequests,'Un redimensionnement ne recharge pas les graphiques');
        await clickText('Enregistrer');
        await devtools.until('!document.querySelector("[data-dashboard-name]")');
        assert.equal(dashboards[0].revision, 2);
        assert.equal(dashboards[0].widgets[0].layout.x, 6);
        assert.equal(dashboards[0].widgets[0].layout.y, 0);
        assert.equal(dashboards[0].widgets[0].layout.h, 3);
        // Un conflit conserve le formulaire et la copie de travail.
        await clickText('Modifier'); dashboards[0].revision++;
        await clickText('Enregistrer');
        await devtools.until('document.querySelector(".dashboard-error").textContent.includes("Conflit")');
        assert.equal(await devtools.evaluate('!!document.querySelector("[data-dashboard-name]")'), true);
        await clickText('Enregistrer une copie');
        await devtools.until('!document.querySelector("[data-dashboard-name]")');
        assert.equal(dashboards.length, 2);
        assert.ok(dashboards[1].widgets.every((w) => !dashboards[0].widgets.some((other) => other.id === w.id)));
        await devtools.until('!document.querySelector(".dashboard-pending")');
        // Capture facultative pour revue visuelle, dans le répertoire temporaire.
        const screenshot = await devtools.send('Page.captureScreenshot', { format: 'png' }, devtools.session);
        fs.writeFileSync(path.join(os.tmpdir(), 'energy-dashboards-browser.png'), Buffer.from(screenshot.data, 'base64'));
        // Capture de l'éditeur avec ses sélecteurs et couleurs, pour revue visuelle.
        await clickText('Modifier');await clickText('Configurer','.dashboard-widget');
        await devtools.evaluate(`{
            const mode=document.querySelector('.dashboard-dialog [data-dashboard-filter=usage_ids] > select');
            mode.value='custom';mode.dispatchEvent(new Event('change'));
            document.querySelector('.dashboard-dialog [data-dashboard-filter=usage_ids] .dashboard-picker').open=true;
        }`);
        const editorShot=await devtools.send('Page.captureScreenshot',{format:'png'},devtools.session);
        fs.writeFileSync(path.join(os.tmpdir(),'energy-dashboards-editor.png'),Buffer.from(editorShot.data,'base64'));
        await clickText('Annuler','.dashboard-dialog');await clickText('Annuler');
        await devtools.send('Emulation.setDeviceMetricsOverride', { width: 390, height: 844, deviceScaleFactor: 1, mobile: true }, devtools.session);
        assert.equal(await devtools.evaluate('getComputedStyle(document.querySelector(".dashboard-grid")).display'), 'flex');
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-widget").length'), 5);
        await devtools.send('Emulation.setDeviceMetricsOverride', { width:1440,height:1100,deviceScaleFactor:1,mobile:false },devtools.session);
        await clickText('Retour à la liste');
        await devtools.until('document.querySelectorAll(".dashboard-list-table tr[data-dashboard-id]").length===2');
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-list-icon svg").length'),8);
        await devtools.evaluate(`{const search=document.querySelector('[data-dashboard-search]');search.value='copie';search.dispatchEvent(new Event('input'));}`);
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-list-table tr[data-dashboard-id]").length'),1);
        await devtools.evaluate(`{const search=document.querySelector('[data-dashboard-search]');search.value='batiment';search.dispatchEvent(new Event('input'));}`);
        assert.equal(await devtools.evaluate('document.querySelectorAll(".dashboard-list-table tr[data-dashboard-id]").length'),2);
        const listShot=await devtools.send('Page.captureScreenshot',{format:'png'},devtools.session);
        fs.writeFileSync(path.join(os.tmpdir(),'energy-dashboards-list.png'),Buffer.from(listShot.data,'base64'));
        await devtools.evaluate(`{const search=document.querySelector('[data-dashboard-search]');search.value='introuvable';search.dispatchEvent(new Event('input'));}`);
        assert.equal(await devtools.evaluate('document.querySelector(".dashboard-list-empty strong").textContent'),'Aucun dashboard trouvé');
        await devtools.evaluate(`{const search=document.querySelector('[data-dashboard-search]');search.value='';search.dispatchEvent(new Event('input'));document.querySelector('[data-list-action=open]').click();}`);
        await devtools.until('document.querySelectorAll(".dashboard-widget").length===5');
        await clickText('Retour à la liste');await devtools.until('!!document.querySelector("[data-list-action=renamed]")');
        await devtools.evaluate('document.querySelector("[data-list-action=renamed]").click()');
        await devtools.until('!!document.querySelector("[data-dashboard-name]")');
        await clickText('Annuler');await clickText('Retour à la liste');
        await devtools.until('!!document.querySelector("[data-list-action=duplicate]")');
        await devtools.evaluate('document.querySelector("[data-list-action=duplicate]").click()');
        await devtools.until('document.querySelectorAll(".dashboard-list-table tr[data-dashboard-id]").length===3');
        await devtools.evaluate(`{
            const confirm=window.confirm;window.confirm=()=>true;
            try {document.querySelector('tr[data-dashboard-id="3"] [data-list-action=remove]').click();}finally{window.confirm=confirm;}
        }`);
        await devtools.until('document.querySelectorAll(".dashboard-list-table tr[data-dashboard-id]").length===2');
        assert.deepEqual(devtools.errors, []);
        console.log('Recette navigateur réussie : souris réelle, aperçu, collisions, Échap, bornes, défilement, redimensionnement sans requêtes, sauvegarde, filtres et lecture mobile.');
    } catch (error) {
        if (devtools) {
            console.error(await devtools.evaluate('document.body.innerText'));
            console.error('Champs invalides :', await devtools.evaluate('Array.from(document.querySelectorAll(":invalid")).map(e=>({tag:e.tagName,type:e.type,value:e.value,disabled:e.disabled,message:e.validationMessage}))'));
            const shot = await devtools.send('Page.captureScreenshot', { format: 'png' }, devtools.session);
            fs.writeFileSync(path.join(os.tmpdir(), 'energy-dashboards-browser.png'), Buffer.from(shot.data, 'base64'));
        }
        throw error;
    } finally {
        console.log('Fermeture de la recette.');
        devtools?.socket.close();
        if (processChrome?.pid && processChrome.exitCode == null && processChrome.kill()) {
            await Promise.race([once(processChrome, 'exit'), new Promise((r) => setTimeout(r, 3000))]);
        }
        server.closeAllConnections(); await new Promise((r) => server.close(r));
        // Le profil a été créé sous tmp exclusivement pour ce test ; Chrome peut
        // conserver brièvement un verrou Windows, ce qui ne doit pas masquer la recette.
        const resolvedProfile = path.resolve(profile);
        assert.ok(resolvedProfile.startsWith(path.resolve(os.tmpdir()) + path.sep + 'energy-dashboards-'));
        fs.rmSync(resolvedProfile, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
    }
})().catch((error) => { console.error(error); process.exitCode = 1; });
