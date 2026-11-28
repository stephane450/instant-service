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
/* Recette HTTP réelle : application temporaire + historiques QuestDB existants.
 * Aucune insertion, suppression ou modification SQL ; aucun compte du projet
 * courant n'est utilisé. L'oracle lit les relevés par HTTP indépendamment du
 * lecteur PostgreSQL et du moteur Energy de l'application.
 * Prérequis : cargo build, QuestDB et séries energy_demo.td001.* disponibles.
 */
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');
const https = require('node:https');
const net = require('node:net');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const { randomUUID } = require('node:crypto');

const repository = path.resolve(__dirname, '..');
const questdb = process.env.ENERGY_TEST_QUESTDB || 'http://127.0.0.1:9000';
const binary = process.env.ENERGY_TEST_SERVER || path.join(repository, 'target/debug', process.platform === 'win32' ? 'instant-service.exe' : 'instant-service');
const read = (file) => JSON.parse(fs.readFileSync(path.join(repository, file), 'utf8'));
const near = (actual, expected, label) => assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= Math.max(1e-7, Math.abs(expected) * 1e-9), `${label}: reçu ${actual}, attendu ${expected}`);
const report = { questdb, checks: [] };

async function sql(query) {
    assert.match(query, /^select\s/i); // Ce banc n'accepte que des lectures.
    const response = await fetch(`${questdb}/exec?query=${encodeURIComponent(query)}`, { signal: AbortSignal.timeout(30000) });
    const result = await response.json();
    if (!response.ok || result.error) throw new Error(result.error || `QuestDB HTTP ${response.status}`);
    return result.dataset;
}
function check(name, details = {}) { report.checks.push({ name, ...details }); console.log(`OK ${name}`); }

// Lecteur oracle borné, indépendant des calculateurs Rust : interpolation linéaire
// aux bornes, puis différences d'index et traitement des remises à zéro.
const histories = new Map();
async function consumption(meter, from, to) {
    const source = meter.kind.Cumulative;
    assert.ok(source, 'Cette recette attend des compteurs à index cumulés');
    const key = `${source.context_path}:${from}:${to}`;
    if (!histories.has(key)) {
        const quote = (s) => s.replaceAll("'", "''");
        histories.set(key, await sql(`select timestamp,value,quality from historian_data where path='${quote(source.context_path)}' and timestamp >= '${new Date(from - 2 * 86400000).toISOString()}' and timestamp <= '${new Date(to + 2 * 86400000).toISOString()}' order by timestamp`));
    }
    const samples = histories.get(key).map(([t,v,q]) => [Date.parse(t),v,q]);
    function boundary(t) {
        const right = samples.findIndex((p) => p[0] >= t); assert.ok(right >= 0, 'Fin non couverte par les données réelles');
        if (samples[right][0] === t) return [t, samples[right][1]];
        assert.ok(right > 0, 'Début non couvert par les données réelles');
        const a = samples[right - 1], b = samples[right];
        return [t, a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0])];
    }
    const points = [boundary(from), ...samples.filter((p) => p[0] > from && p[0] < to), boundary(to)];
    return points.slice(1).reduce((sum,p,i) => sum + (p[1] >= points[i][1] ? p[1] - points[i][1] : p[1]), 0) * source.unit_per_count;
}

async function main() {
    report.build = (await sql('select build'))[0][0];
    const meterConfig = read('project/config/energy_meters.json');
    const meters = meterConfig.meters.filter((m) => m.id.startsWith('demo-td-td001-'));
    assert.equal(meters.length, 5, 'Charger le jeu Energy de démonstration avant cette recette');
    // Les chemins restent ceux de la vraie base ; seuls les référentiels temporaires
    // isolent une hiérarchie et attribuent un usage unique à chaque enfant.
    meters.forEach((m) => { m.source = 'questdb'; m.alert_rules = []; m.usage_ids = [m.id]; });
    const general = meters.find((m) => m.id.endsWith('-general'));
    const lighting = meters.find((m) => m.id.endsWith('-lighting'));
    const children = meters.filter((m) => m !== general);
    const missingMeter = { ...structuredClone(general), id:'missing-source', name:'Compteur sans relevés', parent_meter_id:null,
        location_id:'missing-source-scope', usage_ids:['missing-usage'],
        kind:{ Cumulative:{ context_path:'dashboard_test.absent_source', unit_per_count:1 } } };
    // Plus de 256 sources réelles indépendantes : ce cas dépasse à la fois
    // l'ancienne limite du widget et celle d'un catalogue KPI évalué en un bloc.
    const large = meterConfig.meters.filter((m) => m.id.startsWith('demo-td-') && /-(lighting|sockets)$/.test(m.id)).slice(0, 260)
        .map((m,i) => ({ ...structuredClone(m), id: `large-${m.id}`, parent_meter_id: null,
            location_id: 'large-meter-scope', usage_ids: [i % 2 ? 'large-lighting' : 'large-sockets','large-all'], source: 'questdb', alert_rules: [] }));
    assert.equal(large.length,260,'260 historiques de démonstration sont requis pour la recette grand parc');
    const directory = fs.mkdtempSync(path.join(os.tmpdir(), 'energy-questdb-'));
    let child, output = '', cookie = '', port;
    function write(file, value) { const target = path.join(directory, file); fs.mkdirSync(path.dirname(target), { recursive: true }); fs.writeFileSync(target, JSON.stringify(value)); }
    function request(route, method = 'GET', body) {
        return new Promise((resolve, reject) => {
            const req = https.request({ hostname: '127.0.0.1', port, path: route, method, rejectUnauthorized: false,
                headers: { 'Content-Type': 'application/json', Cookie: cookie } }, (res) => {
                let data = ''; res.on('data', (part) => data += part);
                res.on('end', () => {
                    if (res.headers['set-cookie']) cookie = res.headers['set-cookie'].map((c) => c.split(';')[0]).join('; ');
                    let value; try { value = JSON.parse(data); } catch { value = data; }
                    resolve({ status: res.statusCode, body: value });
                });
            });
            req.setTimeout(60000, () => req.destroy(new Error('Délai de réponse application dépassé')));
            req.on('error', reject); if (body !== undefined) req.write(JSON.stringify(body)); req.end();
        });
    }
    try {
        const probe = net.createServer(); probe.listen(0, '127.0.0.1'); await once(probe, 'listening'); port = probe.address().port; await new Promise((r) => probe.close(r));
        const server = read('config/server_config.json'); server.server.port = port;
        for (const key of Object.keys(server.modules)) server.modules[key] = key === 'energy_manager';
        write('config/server_config.json', server);
        // Le démarrage initialise actuellement le tokeniseur même quand le module
        // Assistant est désactivé ; sa ressource est copiée sans charger ses données.
        fs.mkdirSync(path.join(directory, 'data/ai'), { recursive: true });
        fs.copyFileSync(path.join(repository, 'data/ai/tokenizer.json'), path.join(directory, 'data/ai/tokenizer.json'));
        for (const file of [server.security.certificate_path, server.security.private_key_path]) {
            const destination = path.join(directory, 'pki', file); fs.mkdirSync(path.dirname(destination), { recursive: true });
            fs.copyFileSync(path.join(repository, 'pki', file), destination);
        }
        const historian = read('config/historian_config.json'); historian.subscriptions = []; historian.retention.enabled = false;
        historian.questdb.rest_url = questdb;
        if (process.env.ENERGY_TEST_PG) historian.questdb.pg_address = process.env.ENERGY_TEST_PG;
        write('config/historian_config.json', historian);
        write('project/config/energy_meters.json', { meters: [...meters,...large,missingMeter] });
        const locations = read('project/config/energy_locations.json');
        locations.locations.push({ id: 'large-meter-scope', name: 'Grand parc de recette', node_type: 'site' });
        locations.locations.push({ id:'missing-source-scope', name:'Source absente',node_type:'site' });
        write('project/config/energy_locations.json', locations);
        write('project/config/energy_usages.json', { usages: [...meters.map((m) => ({ id: m.id, name: m.name })),
            {id:'large-lighting',name:'Usage A'},{id:'large-sockets',name:'Usage B'},{id:'large-all',name:'Étiquette générale'}, {id:'missing-usage',name:'Usage sans relevés'}] });
        write('project/config/kpis.json', { indicators: [
            { id: 'ratio', name: 'Ratio réel général / éclairage', unit: 'ratio', calculation_period: 'daily', timezone: 'Europe/Paris', formula: 'energy / base',
                inputs: [{ name: 'energy', type: 'meter', meter_id: general.id }, { name: 'base', type: 'meter', meter_id: lighting.id }] },
            { id: 'dependent', name: 'Dépendance du ratio', unit: 'ratio', calculation_period: 'daily', timezone: 'Europe/Paris', formula: 'ratio', inputs: [{ name: 'ratio', type: 'kpi', kpi_id: 'ratio' }] },
            { id: 'zero', name: 'Zéro', unit: 'ratio', formula: '0', inputs: [] },
        ] });
        // Le chargement normal du projet initialise aussi ses comptes et profils.
        fs.writeFileSync(path.join(directory, 'project/context.is'), '');
        child = spawn(binary, [], { cwd: directory, windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'] });
        child.stdout.on('data', (d) => output += d); child.stderr.on('data', (d) => output += d);
        let ready = false;
        for (let i = 0; i < 100; i++) {
            if (child.exitCode != null) throw new Error(`Serveur arrêté : ${output}`);
            try { if ((await request('/api/auth/me')).status === 401) { ready = true; break; } } catch {}
            await new Promise((r) => setTimeout(r, 200));
        }
        assert.ok(ready, `Serveur non disponible : ${output}`);
        assert.equal((await request('/api/auth/login', 'POST', { username: 'admin', password: 'admin' })).status, 200);
        assert.equal((await request('/api/auth/change_password', 'POST', { current_password: 'admin', new_password: randomUUID() })).status, 200);
        assert.equal((await request('/api/energy/dashboards')).status, 200);
        check('Session réelle et API dashboards accessibles sur le serveur isolé');

        const settings = { location_ids: [], usage_ids: [], meter_ids: [general.id], descendants: true, include_disabled: false,
            timezone: 'Europe/Paris', comparison: 'previous', period: { mode: 'custom', from: '2026-03-28', to: '2026-03-30' } };
        const widget = { id: 'integration', title: 'Recette réelle', kind: 'card', source: 'meters', kpi_ids: [], grouping: 'meter', location_depth: 0,
            calculation_period: 'daily', decimals: 2, legend: true, layout: { x: 0, y: 0, w: 6, h: 4 }, overrides: {} };
        async function evaluate(changes = {}, filters = {}, expected = 200) {
            const response = await request('/api/energy/dashboards/evaluate', 'POST', { settings: { ...settings, ...filters }, widget: { ...widget, ...changes } });
            assert.equal(response.status, expected, JSON.stringify(response.body)); return response.body;
        }
        const card = await evaluate();
        assert.equal(card.period.from, Date.parse('2026-03-27T23:00:00Z'));
        assert.equal(card.period.to, Date.parse('2026-03-30T22:00:00Z'));
        assert.equal(card.period.to - card.period.from, 71 * 3600000);
        const total = await consumption(general, card.period.from, card.period.to);
        near(card.rows[0].value, total, 'Carte'); assert.equal(card.rows[0].partial, false);
        near(card.rows[0].reference, await consumption(general, card.reference_period.from, card.reference_period.to), 'Référence précédente');
        check('Carte, référence précédente et changement d’heure (71 heures)', { value: total, unit: 'kWh' });

        const line = await evaluate({ kind: 'line' }); assert.equal(line.rows[0].samples.length, 3);
        const times = [...line.rows[0].samples.map((p) => p[0]), line.period.to];
        assert.deepEqual(times.slice(1).map((t,i) => (t - times[i]) / 3600000), [24, 23, 24]);
        for (let i = 0; i < 3; i++) near(line.rows[0].samples[i][1], await consumption(general, times[i], times[i+1]), `Courbe jour ${i}`);
        near(line.rows[0].samples.reduce((sum,p) => sum+p[1], 0), total, 'Somme des jours');
        check('Courbe journalière réelle avec journée de 23 heures');

        for (const kind of ['bar', 'donut', 'pie', 'table']) {
            const data = await evaluate({ kind }, { meter_ids: children.map((m) => m.id), comparison: 'none' });
            assert.equal(data.rows.length, 4);
            for (const row of data.rows) near(row.value, await consumption(children.find((m) => m.id === row.id), data.period.from, data.period.to), kind);
            check(`Widget ${kind} : quatre sous-compteurs réels`);
        }
        const grouped = await evaluate({ kind: 'bar', grouping: 'time' }, { meter_ids: children.map((m) => m.id), comparison: 'none' });
        for (let i=0;i<3;i++) near(grouped.rows[0].samples[i][1], (await Promise.all(children.map((m) => consumption(m,times[i],times[i+1])))).reduce((a,b)=>a+b,0), 'Barres temporelles');
        check('Agrégation temporelle de plusieurs compteurs');

        const automatic = await evaluate({}, { meter_ids: [], comparison: 'none', location_ids:[general.location_id], descendants:false });
        assert.equal(automatic.contributors.length, 1); near(automatic.rows[0].value, total, 'Total hiérarchique');
        await evaluate({}, { meter_ids: [general.id, lighting.id] }, 400);
        check('Double comptage évité : sélection automatique et rejet parent/enfant explicites');

        const kpi = await evaluate({ source: 'kpi', kpi_ids: ['dependent'] }, { location_ids: ['hors-perimetre'], comparison: 'none' });
        const base = await consumption(lighting, card.period.from, card.period.to);
        near(kpi.rows[0].value, total / base, 'Ratio global');
        const kpiLine = await evaluate({ kind: 'line', source: 'kpi', kpi_ids: ['dependent'] }, { comparison: 'none' });
        for (let i=0;i<3;i++) near(kpiLine.rows[0].samples[i][1], await consumption(general,times[i],times[i+1]) / await consumption(lighting,times[i],times[i+1]), 'Ratio par jour');
        check('KPI, dépendances et recalcul des ratios par intervalle, périmètre fixe');
        const zero = await evaluate({ source: 'kpi', kpi_ids: ['zero'] });
        assert.equal(zero.rows[0].value, 0); assert.equal(zero.rows[0].reference, 0);
        const missing = await evaluate({}, { comparison: 'none', period: { mode: 'custom', from: '2020-01-01', to: '2020-01-02' } });
        assert.equal(missing.rows[0].value, null);
        check('Zéro et absence réelle de données distingués');
        const n1 = await evaluate({}, { comparison: 'year', period: { mode: 'custom', from: '2026-10-11', to: '2026-10-11' } });
        assert.equal(n1.rows[0].reference, null); assert.ok(n1.rows[0].value > 0);
        check('Référence N−1 absente sans perte de la valeur courante');
        const knownN1 = await evaluate({}, { comparison: 'year', period: { mode: 'custom', from: '2026-10-14', to: '2026-10-14' } });
        assert.equal(knownN1.rows[0].value, null);
        near(knownN1.rows[0].reference, await consumption(general, knownN1.reference_period.from, knownN1.reference_period.to), 'Référence N−1 réelle');
        check('Référence N−1 disponible et conforme au SQL, même si la valeur courante manque');
        const partialFilters = { comparison: 'none', period: { mode: 'custom', from: '2026-10-11', to: '2026-10-12' } };
        const partial = await evaluate({}, partialFilters);
        assert.equal(partial.rows[0].partial, true); assert.ok(partial.rows[0].value > 0);
        near(partial.rows[0].value, await consumption(general, partial.period.from, Date.parse('2026-10-12T00:00:00Z')), 'Partie mesurée de la période');
        const partialDonut=await evaluate({kind:'donut'},partialFilters);
        near(partialDonut.rows[0].value,partial.rows[0].value,'Donut sur la partie mesurée');
        assert.equal(partialDonut.rows[0].partial,true);
        check('Couverture réellement partielle signalée et donut conservant les valeurs mesurées');
        const mixed=await evaluate({kind:'donut',grouping:'usage'}, {
            ...partialFilters, usage_ids:[children[0].usage_ids[0],children[1].usage_ids[0],'missing-usage'],
            meter_ids:[children[0].id,children[1].id,missingMeter.id] });
        assert.equal(mixed.rows.length,3);
        const absent=mixed.rows.find(r=>r.id==='missing-usage');
        assert.equal(absent.value,null);assert.equal(absent.partial,true);
        assert.ok(mixed.rows.filter(r=>r.value!=null).every(r=>r.value>0 && r.partial));
        check('Plusieurs usages : valeurs partielles affichées et usage sans mesure conservé sans faux zéro');

        const largeFilters = { meter_ids: [], usage_ids:['large-lighting','large-sockets'], location_ids: ['large-meter-scope'], comparison: 'none' };
        const largeDonut = await evaluate({ kind: 'donut', grouping: 'usage' }, largeFilters);
        assert.equal(largeDonut.contributors.length,260); assert.equal(largeDonut.rows.length,2);
        const expected = new Map();
        // Lectures SQL HTTP en petits groupes pour ne pas saturer QuestDB.
        for(let offset=0;offset<large.length;offset+=8) {
            for(const [usage,value] of await Promise.all(large.slice(offset,offset+8).map(async m=>[
                m.usage_ids[0],await consumption(m,largeDonut.period.from,largeDonut.period.to)]))) {
                expected.set(usage,(expected.get(usage)||0)+value);
            }
        }
        for(const row of largeDonut.rows) near(row.value,expected.get(row.id),'Donut 260 compteurs');
        const largeBar=await evaluate({kind:'bar',grouping:'usage'},largeFilters);
        for(const row of largeBar.rows) near(row.value,expected.get(row.id),'Barres 260 compteurs');
        const largeCard=await evaluate({},largeFilters);
        near(largeCard.rows[0].value,[...expected.values()].reduce((a,b)=>a+b,0),'Carte 260 compteurs');
        check('Donut, barres par usage et carte sur 260 compteurs réels sans troncature',
            { meters:260, usages:2, total_kwh:[...expected.values()].reduce((a,b)=>a+b,0) });
        const largeTable=await evaluate({kind:'table'},largeFilters);
        assert.equal(largeTable.rows.length,260);
        near(largeTable.rows.reduce((sum,r)=>sum+r.value,0),[...expected.values()].reduce((a,b)=>a+b,0),'Tableau complet 260 compteurs');
        check('Tableau paginé sur 260 compteurs : toutes les lignes conservées');
        const largeLines=await evaluate({kind:'line',grouping:'usage'},largeFilters);
        assert.equal(largeLines.rows.length,2);assert.equal(largeLines.contributors.length,260);
        for(const row of largeLines.rows) {
            assert.equal(row.samples.length,3);
            near(row.samples.reduce((sum,p)=>sum+p[1],0),expected.get(row.id),'Courbe par usage 260 compteurs');
        }
        const firstDay=new Map();
        for(let offset=0;offset<large.length;offset+=8) {
            for(const [usage,value] of await Promise.all(large.slice(offset,offset+8).map(async m=>[
                m.usage_ids[0],await consumption(m,times[0],times[1])]))){firstDay.set(usage,(firstDay.get(usage)||0)+value);}
        }
        for(const row of largeLines.rows) near(row.samples[0][1],firstDay.get(row.id),'Premier jour par usage comparé au SQL');
        const manySeries=await evaluate({kind:'line',grouping:'meter'},largeFilters,400);
        assert.match(manySeries,/8 séries affichées/);
        check('260 compteurs agrégés en deux courbes d’usage ; limite appliquée aux seules séries affichées');
        const largeTime=await evaluate({kind:'bar',grouping:'time'},largeFilters);
        assert.equal(largeTime.rows.length,1);
        near(largeTime.rows[0].samples[0][1],[...firstDay.values()].reduce((a,b)=>a+b,0),'Barres temporelles 260 compteurs');
        check('Barres temporelles sur 260 compteurs sans plafond de sources');

        const definition = { name: 'Validation QuestDB réelle', description: '', settings,
            widgets: [{...widget,kind:'donut',percentages:'both',overrides:{comparison:'none'}}] };
        const created = await request('/api/energy/dashboards', 'POST', definition); assert.equal(created.status, 201);
        assert.equal(created.body.widgets[0].percentages,'both');
        assert.equal((await request('/api/energy/dashboards')).body[0].widgets[0].percentages,'both');
        assert.equal((await request(`/api/energy/dashboards/${created.body.id}`, 'PUT', { revision: 1, definition })).status, 200);
        assert.equal((await request(`/api/energy/dashboards/${created.body.id}`, 'PUT', { revision: 1, definition })).status, 409);
        assert.equal((await request(`/api/energy/dashboards/${created.body.id}?revision=2`, 'DELETE')).status, 204);
        assert.deepEqual((await request('/api/energy/dashboards')).body, []);
        check('CRUD et conflit de sauvegarde via HTTP réel');
        report.completed_at = new Date().toISOString();
        const reportPath = path.join(repository, 'target/energy-dashboards-questdb-report.json');
        fs.writeFileSync(reportPath, JSON.stringify(report, null, 2));
        console.log(`${report.checks.length} contrôles réussis. Rapport : ${reportPath}`);
    } catch (error) { console.error(output.slice(-7000)); throw error; }
    finally {
        if (child?.pid && child.exitCode == null && child.kill()) await Promise.race([once(child, 'exit'), new Promise((r) => setTimeout(r, 3000))]);
        const resolved = path.resolve(directory);
        assert.ok(resolved.startsWith(path.resolve(os.tmpdir()) + path.sep + 'energy-questdb-'));
        fs.rmSync(resolved, { recursive: true, force: true, maxRetries: 10, retryDelay: 100 });
    }
}
main().catch((error) => { console.error(error); process.exitCode = 1; });
