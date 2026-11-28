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
// Vérifie le dialogue dans Chromium avec une API de persistance simulée.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const http = require('node:http');
const os = require('node:os');
const path = require('node:path');
const { spawn } = require('node:child_process');
const { once } = require('node:events');

const root = path.join(__dirname, '..', 'web', 'schedulers');
const chrome = [
    process.env.ENERGY_TEST_CHROME,
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    '/usr/bin/chromium'
].find(file => file && fs.existsSync(file));
assert.ok(chrome, 'Définir ENERGY_TEST_CHROME vers Chromium.');

const page = fs.readFileSync(path.join(root, 'index.html'), 'utf8');
const controls = page.match(/<div id="schedulerDirectoryActions"[\s\S]*?<\/div>/)[0] +
    page.match(/<dialog id="schedulerDirectory"[\s\S]*?<\/dialog>/)[0] +
    page.match(/<details id="bacnetSchedule"[\s\S]*?<\/details>/)[0] +
    page.match(/<section id="scheduleExceptions"[\s\S]*?<\/dialog>/)[0];

const exercise = async function () {
    const report = document.body.appendChild(document.createElement('pre'));
    report.id = 'test-result';
    const check = (condition, message) => { if (!condition) throw Error(message); };
    const byId = id => document.getElementById(id);
    try {
        schedulerExceptions.render(currentSchedulerName, schedule, false);
        check(byId('manageExceptions').hidden, 'Le mode lecture doit masquer les actions.');
        schedulerExceptions.render(currentSchedulerName, schedule, true);
        byId('manageExceptions').click();
        check(byId('exceptionsDialog').open, 'Le bouton ouvre le dialogue.');
        byId('addException').click();
        const field = byId('exceptionFields').lastElementChild;
        const dates = field.querySelectorAll('input[type=date]');
        dates[0].value = '2026-03-16';
        dates[1].value = '2026-03-16';
        field.querySelector('input[type=time]').value = '09:00:15.25';
        field.querySelector('.exception-transition select').value = '2';
        Array.from(field.querySelectorAll('button')).find(node => node.textContent === 'Ajouter une transition').click();
        field.querySelectorAll('input[type=time]')[1].value = '11:00';
        field.querySelector('.exception-up').click();
        byId('exceptionEffectiveStart').value = '2026-03-01';
        byId('exceptionsForm').requestSubmit();
        await new Promise(resolve => setTimeout(resolve, 50));
        check(!byId('exceptionsDialog').open, byId('exceptionFormError').textContent || 'Le dialogue doit se fermer.');
        check(saved?.method === 'configure_exceptions_json' && saved.persist, 'La modification doit être persistée.');
        const configuration = JSON.parse(saved.args[0]);
        check(configuration.effective_period.start === '2026-03-01' && configuration.effective_period.end === null, 'Conserver la borne ouverte.');
        const [first, second] = configuration.exceptions;
        check(first.calendar.start === '2026-03-16' && second.calendar.type === 'holidays', "L'ordre doit suivre la liste.");
        check(first.transitions[0].time === '09:00:15.25' && first.transitions[0].state === 2, 'Conserver la précision et la commande.');
        check(first.transitions[1].time === '11:00:00' && first.transitions[1].state === null, 'Enregistrer la restitution.');
        check(byId('exceptionsList').textContent.includes('Rendre la main'), 'Afficher les transitions sauvegardées.');
        schedulerExceptions.bacnet({
            active: 3, comparison: { local: 2, diverged: true, observed_at: '2026-03-16T10:00:00+01:00' }
        }, true);
        check(byId('bacnetComparison').textContent.includes('local 2 / automate 3'), 'Afficher les deux valeurs en divergence.');
        const entries = Array.from({ length: 1500 }, (_, index) => ({
            name: 'site.plan-' + index,
            label: index === 1499 ? 'Étages techniques' : 'Planning ' + index,
            bacnet_linked: index === 0 || index === 1499 || index === 1250,
            bacnet_schedule_mismatch: index === 0 ? null : index === 1499 || index === 1250,
        }));
        let openedPlan;
        const openPlan = name => { openedPlan = name; };
        schedulerDirectory.render(entries, 'site.plan-0', openPlan);
        const dialog = byId('schedulerDirectory');
        const trigger = byId('openSchedulerMismatches');
        const list = byId('schedulerDirectoryList');
        check(!dialog.open && byId('schedulerDirectoryCurrent').textContent === 'Planning 0', 'Garder la grille visible et identifier le planning ouvert.');
        check(trigger.textContent === 'Divergences (2)' && trigger.classList.contains('has-mismatches'), 'Afficher le nombre de divergences dans la barre.');
        const picker = byId('openSchedulerDirectory');
        check(picker.textContent.includes('Planning sélectionné') && picker.getAttribute('aria-label').includes('Changer de planning'), 'Identifier le nom et l’action du sélecteur.');
        picker.click();
        check(dialog.open && byId('schedulerScopeAll').getAttribute('aria-pressed') === 'true', 'Le sélecteur ouvre tous les plannings.');
        dialog.close();
        trigger.click();
        check(dialog.open && list.children.length === 2 && list.textContent.includes('Étages techniques'), 'Ouvrir directement les divergences.');
        byId('schedulerScopeAll').click();
        check(list.querySelector('.scheduler-directory-status')?.textContent === 'BACnet', 'Identifier un lien BACnet sans releve.');
        check(list.children.length < 25, 'Ne rendre que les lignes proches de la zone visible.');
        list.querySelector('button').dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }));
        check(document.activeElement.textContent.includes('Étages techniques'), 'Atteindre immédiatement le dernier planning au clavier.');
        const search = byId('schedulerSearch');
        search.value = 'etages techniques';
        search.dispatchEvent(new Event('input'));
        check(list.children.length === 1, 'Trouver un planning sans saisir les accents.');
        list.querySelector('button').click();
        check(openedPlan === 'site.plan-1499', 'Ouvrir directement le résultat.');
        entries[1499].bacnet_schedule_mismatch = false;
        schedulerDirectory.render(entries, openedPlan, openPlan);
        check(!dialog.open && trigger.textContent === 'Divergences (1)' && search.value === 'etages techniques', 'Actualiser l’état en conservant la recherche.');

        report.textContent = 'PASS';
    } catch (error) {
        report.textContent = error.message;
    }
};

const stub = `
let currentSchedulerName = 'local';
let saved;
const schedule = {
    states: [{ name: 'Maintenance', value: 2 }],
    exceptions: [{ calendar: { type: 'holidays' }, priority: 8, transitions: [{ time: '10:00:00', state: null }] }]
};
function schedulerText(key, fallback, vars) {
    return Object.entries(vars || {}).reduce((text, [key, value]) => text.replace('{' + key + '}', value), fallback);
}
async function callSchedulerMethod(name, method, args, persist) {
    saved = { name, method, args, persist };
    if (method === 'configure_exceptions_json') Object.assign(schedule, JSON.parse(args[0]));
}
async function loadSchedule() { schedulerExceptions.render(currentSchedulerName, schedule, true); }
async function refreshCurrentState() {}
async function loadStates() {}
function showNotification() {}
`;

const server = http.createServer((request, response) => {
    if (request.url === '/exceptions.js' || request.url === '/scheduler-directory.js') {
        response.setHeader('Content-Type', 'application/javascript; charset=utf-8');
        return response.end(fs.readFileSync(path.join(root, request.url.slice(1))));
    }
    if (request.url === '/style.css') {
        response.setHeader('Content-Type', 'text/css; charset=utf-8');
        return response.end(fs.readFileSync(path.join(root, 'style.css')));
    }
    response.setHeader('Content-Type', 'text/html; charset=utf-8');
    response.end(`<!doctype html><meta charset="utf-8"><link rel="stylesheet" href="/style.css">
        ${controls}<script>${stub}</script><script src="/exceptions.js"></script><script src="/scheduler-directory.js"></script><script>(${exercise})()</script>`);
});

(async () => {
    let browser;
    let profile;
    try {
        server.listen(0, '127.0.0.1');
        await once(server, 'listening');
        profile = fs.mkdtempSync(path.join(os.tmpdir(), 'scheduler-exceptions-'));
        browser = spawn(chrome, ['--headless=new', '--disable-gpu', '--no-first-run',
            '--no-default-browser-check', `--user-data-dir=${profile}`, '--dump-dom',
            '--window-size=3200,2000', '--virtual-time-budget=5000', `http://127.0.0.1:${server.address().port}`],
        { windowsHide: true });
        let output = '';
        let errors = '';
        browser.stdout.on('data', data => { output += data; });
        browser.stderr.on('data', data => { errors += data; });
        const timer = setTimeout(() => browser.kill(), 30000);
        try { await once(browser, 'close'); } finally { clearTimeout(timer); }
        const result = output.match(/<pre id="test-result">([\s\S]*?)<\/pre>/)?.[1];
        assert.equal(result, 'PASS', result || errors || output.slice(-2000));
        console.log('PASS : repertoire de 1500 plannings, droits, exceptions et enregistrement.');
    } finally {
        browser?.kill();
        server.close();
        if (profile) fs.rmSync(profile, { recursive: true, force: true, maxRetries: 5, retryDelay: 100 });
    }
})().catch(error => { console.error(error); process.exitCode = 1; });
