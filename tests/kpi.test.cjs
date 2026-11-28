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
const { periodBounds, buildInput } = require('../web/energy/kpi.js');
const { buildYearSamples } = require('../project/scripts/kpi-demo-year.cjs');
const { buildFleet, expandFleet, panelSamples } = require('../project/scripts/energy-demo-fleet.cjs');
const { filterMeters } = require('../web/energy/meter-filters.js');
const { historyQuery } = require('../web/energy/alerts.js');
const { serializeRule, timeMillis } = require('../web/energy/alert-rules.js');
const { list: listTimeZones } = require('../web/common/timezones.js');
const { buildDemo: buildAlertDemo, nextValue: nextAlertDemoValue } = require('../project/scripts/energy-alert-demo.cjs');

test('real alert demo isolates paths and supplies sustained quantities and an index decrease', () => {
    const fixture = buildAlertDemo(Date.parse('2026-10-14T12:00:00Z'));
    assert.equal(fixture.series.length, 6);
    const dayStart = Date.parse('2026-10-14T00:00:00Z');
    for (const series of fixture.series) {
        assert.match(series.path, /^energy_alert_demo\.[a-z_]+$/);
        assert.equal(series.meter.unit, 'L');
        assert.ok(series.points.every(([timestamp, value]) => Number.isFinite(value) && timestamp <= fixture.to));
    }
    const quantity = code => {
        const series = fixture.series.find(series => series.code === code);
        return series.points.at(-1)[1] - series.points.find(([timestamp]) => timestamp === dayStart)[1];
    };
    assert.equal(quantity('daily_max'), 12);
    assert.equal(quantity('daily_min'), 2);
    const rolling = code => {
        const points = fixture.series.find(series => series.code === code).points;
        return points.at(-1)[1] - points.at(-5)[1];
    };
    assert.equal(rolling('rolling_max'), 12);
    assert.ok(rolling('rolling_min') < 1);
    assert.equal(rolling('normal'), 3);
    const indexes = fixture.series.find(series => series.code === 'index_drop').points;
    assert.ok(indexes.some((point, index) => index > 0 && point[1] < indexes[index - 1][1]));
    assert.ok(nextAlertDemoValue('rolling_max', 10, 'recovery') < 11);
    assert.ok(nextAlertDemoValue('daily_min', 10, 'recovery') > 10);
    assert.throws(() => nextAlertDemoValue('real_meter', 10, 'recovery'));
});

test('meter alert rules serialize quantities, local check times and immediate index incidents', () => {
    const values = {
        id: 'rule-1', name: ' Water limit ', metric: 'consumption', threshold: '10', comparison: 'above',
        period: 'calendar_day', timezone: 'Europe/Paris', checkTime: '18:00', recovery: '',
        windowSeconds: '120', forSeconds: '60', cooldownSeconds: '300', enabled: true,
    };
    const rule = serializeRule(values);
    assert.equal(rule.name, 'Water limit');
    assert.deepEqual(rule.period, { kind: 'calendar_day', timezone: 'Europe/Paris', check_after_ms: 64800000 });
    assert.equal(rule.for_ms, 60000);
    assert.equal(rule.recovery_threshold, null);
    assert.equal(timeMillis('18:30:15'), 66615000);
    assert.throws(() => timeMillis('24:00'));
    const index = serializeRule({ ...values, metric: 'index_decrease', comparison: 'below', recovery: '12' });
    assert.equal(index.for_ms, 0);
    assert.equal(index.comparison, 'above');
    assert.equal(index.recovery_threshold, null);
    assert.deepEqual(index.period, { kind: 'rolling' });
});

test('time zone options include UTC, IANA zones and a previously configured value', () => {
    const zones = listTimeZones(['Europe/Paris', 'Legacy/Configured']);
    assert.equal(zones[0], 'UTC');
    assert.ok(zones.includes('Europe/Paris'));
    assert.ok(zones.includes('Legacy/Configured'));
    assert.equal(new Set(zones).size, zones.length);
});

test('browser meter alert quantities persist and index validation is independent from acknowledgement', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    let meter = { id: 'water', name: 'Eau', unit: 'L', usage_ids: ['water'], sampling_interval_ms: 60000, enabled: true,
        kind: { Cumulative: { context_path: 'isolated.water', unit_per_count: 1 } }, alert_rules: [] };
    const occurrence = { id: 'drop', meter_id: 'water', meter_name: 'Eau', rule_name: "Baisse d'index", metric: 'index_decrease',
        trigger_value: 98, current_value: 98, threshold: 0, unit: 'L', active: true, triggered_at_ms: Date.now(), detected_at_ms: Date.now(),
        acknowledged_at_ms: null, resolved_at_ms: null };
    let writes = 0;
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 } });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const request = route.request();
            const url = new URL(request.url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Operator', builtin_rights: ['energy.view', 'energy.edit_meters', 'energy.acknowledge_alerts'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/meters') data = [meter];
            if (url.pathname === '/api/energy/usages') data = [{ id: 'water', name: 'Eau' }];
            if (url.pathname === '/api/energy/meters/water' && request.method() === 'PUT') { meter = request.postDataJSON(); data = meter; writes++; }
            if (url.pathname === '/api/energy/alerts/health') data = { evaluation_enabled: true, last_evaluated_at_ms: Date.now(), unavailable_rules: [] };
            if (url.pathname === '/api/energy/alerts/history') data = [occurrence];
            if (url.pathname.endsWith('/journal')) data = [{ kind: 'triggered', timestamp_ms: occurrence.triggered_at_ms }];
            if (url.pathname.endsWith('/acknowledge')) { occurrence.acknowledged_at_ms = Date.now(); occurrence.acknowledged_by = 'Operator'; data = occurrence; }
            if (url.pathname.endsWith('/validate-index')) { occurrence.active = false; occurrence.resolved_at_ms = Date.now(); occurrence.resolution_reason = 'index_validated'; data = occurrence; }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/`);
        await page.locator('[data-tab="meters"]').click();
        await page.locator('#metersBody').getByRole('button', { name: 'Modifier', exact: true }).click();
        await page.locator('#addMeterAlertRuleBtn').click();
        const rule = page.locator('.meter-alert-rule');
        const field = name => rule.locator(`[data-rule-field="${name}"]`);
        await field('name').fill('Plus de 10 L dans la journée');
        await field('metric').selectOption('consumption');
        await field('threshold').fill('10');
        await field('period').selectOption('calendar_day');
        assert.equal(await field('timezone').evaluate(node => node.tagName), 'SELECT');
        await field('timezone').selectOption('Europe/Paris');
        await field('checkTime').fill('00:00:00');
        await field('forSeconds').fill('60');
        assert.equal(await field('windowSeconds').isVisible(), false);
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-alert-rules-desktop.png'), fullPage: true });
        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await rule.evaluate(node => node.scrollWidth <= node.clientWidth), true);
        await field('checkTime').scrollIntoViewIfNeeded();
        await page.screenshot({ path: path.join(directory, 'instant-service-alert-rules-mobile.png'), fullPage: true });
        await page.locator('#meterForm button[type="submit"]').click();
        await page.waitForFunction(() => !document.getElementById('meterDialog').classList.contains('show'));
        assert.equal(writes, 1);
        assert.equal(meter.alert_rules[0].threshold, 10);
        assert.equal(meter.alert_rules[0].metric, 'consumption');
        assert.equal(meter.alert_rules[0].period.timezone, 'Europe/Paris');
        await page.setViewportSize({ width: 1440, height: 1000 });
        await page.locator('[data-tab="alerts"]').click();
        await page.locator('#energyAlertRows button[aria-label="Acquitter"]').click();
        await page.locator('#energyAlertAcknowledgement button').click();
        await page.waitForFunction(() => document.getElementById('energyAlertAcknowledgement').hidden);
        assert.equal(occurrence.active, true);
        await page.locator('#energyAlertJournal button[aria-label="Valider le nouvel index"]').click();
        await page.waitForFunction(() => document.getElementById('energyAlertRows').textContent.includes('Nouvel index validé'));
        assert.equal(occurrence.active, false);
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});

test('occupant consumption retries after QuestDB recovery without blocking alerts', async () => {
    const vm = require('node:vm');
    const fs = require('node:fs');
    const nodes = new Map();
    const node = id => {
        if (!nodes.has(id)) nodes.set(id, {
            value: '', innerHTML: '', style: {}, dataset: { period: 'month' },
            classList: { add() {}, remove() {} },
            listeners: {}, addEventListener(type, listener) { this.listeners[type] = listener; },
        });
        return nodes.get(id);
    };
    let available = false;
    let consumptionCalls = 0;
    let alertCalls = 0;
    let interval;
    const queries = [];
    const events = [];
    const window = {
        addEventListener() {}, dispatchEvent(event) { events.push(event); },
        InstantServicePublicAlerts: () => ({ refresh: async () => { alertCalls++; } }),
        InstantServiceErrorBanner: { handleApiError: async () => {} },
    };
    vm.runInNewContext(fs.readFileSync(require.resolve('../web/energy/public.js'), 'utf8'), {
        window, document: {
            documentElement: { lang: 'fr' }, getElementById: node,
            querySelector: node, querySelectorAll: () => [node('month')],
        },
        URLSearchParams, CustomEvent: class { constructor(type, options) { this.type = type; this.detail = options.detail; } },
        setInterval(callback, delay) { assert.equal(delay, 30_000); interval = callback; },
        lucide: { createIcons() {} },
        fetch: async url => {
            if (url === '/api/energy/locations') return { ok: true, json: async () => [{ id: 'site-1', name: 'Site' }] };
            consumptionCalls++;
            queries.push(new URLSearchParams(url.split('?')[1]));
            return { ok: available, status: 503, json: async () => ({ historian_enabled: true, by_usage: [] }) };
        },
    });
    const settle = () => new Promise(resolve => setImmediate(resolve));
    await settle();
    assert.equal(consumptionCalls, 1);
    assert.equal(alertCalls, 1);
    interval();
    await settle();
    assert.equal(consumptionCalls, 2);
    assert.equal(alertCalls, 2);
    available = true;
    node('publicLocationSelect').value = 'site-1';
    interval();
    await settle();
    assert.equal(node('publicNoData').style.display, 'block');
    available = false;
    node('publicLocationSelect').listeners.change();
    await settle();
    available = true;
    interval();
    await settle();
    assert.equal(consumptionCalls, 5);
    assert.equal(queries.at(-1).get('location_id'), 'site-1');
    assert.equal(events.at(-1).detail.from, Number(queries.at(-1).get('from')) * 1000);
    interval();
    await settle();
    assert.equal(consumptionCalls, 5);
    assert.equal(alertCalls, 5);
});

test('alert history distinguishes ongoing conditions from pending acknowledgements', () => {
    assert.equal(new URLSearchParams(historyQuery()).get('active'), 'true');
    const pending = new URLSearchParams(historyQuery({ view: 'unacknowledged', meterId: 'meter & 1', offset: 50 }));
    assert.equal(pending.get('acknowledged'), 'false');
    assert.equal(pending.has('active'), false);
    assert.equal(pending.get('meter_id'), 'meter & 1');
    assert.equal(pending.get('offset'), '50');
    assert.equal(new URLSearchParams(historyQuery({ view: 'all' })).has('active'), false);
    assert.throws(() => historyQuery({ from: '2026-10-13T12:00', to: '2026-10-12T12:00' }), /invalide/);
    assert.throws(() => historyQuery({ from: 'invalid' }), /invalide/);
});

test('browser alert journal and acknowledgement preserve active condition and report failures', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    let writes = 0;
    const occurrence = {
        id: 'occurrence-1', meter_id: 'meter-1', meter_name: 'Compteur général', rule_id: 'rule-1', rule_name: 'Débit excessif',
        metric: 'consumption_rate', trigger_value: 12, current_value: 12, threshold: 10, unit: 'kWh/h',
        triggered_at_ms: 1791849600000, detected_at_ms: 1791849630000, updated_at_ms: 1791849600000,
        active: true, resolved_at_ms: null, acknowledged_at_ms: null, acknowledged_by: null,
    };
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 } });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const request = route.request();
            const url = new URL(request.url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Operator', builtin_rights: ['energy.view', 'energy.acknowledge_alerts'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/alerts/health') data = { evaluation_enabled: true, last_evaluated_at_ms: Date.now(), unavailable_rules: [] };
            if (url.pathname === '/api/energy/alerts/history') data = url.searchParams.get('acknowledged') === 'false' && occurrence.acknowledged_at_ms ? [] : [occurrence];
            if (url.pathname.endsWith('/journal')) data = [{ kind: 'triggered', timestamp_ms: occurrence.triggered_at_ms }, ...(writes === 2 ? [{ kind: 'acknowledged', timestamp_ms: occurrence.acknowledged_at_ms, actor: 'Operator', comment: occurrence.acknowledgement_comment }] : [])];
            if (url.pathname.endsWith('/acknowledge')) {
                writes += 1;
                if (writes === 1) return route.fulfill({ status: 503, body: 'Registre indisponible' });
                occurrence.acknowledged_at_ms = Date.now();
                occurrence.acknowledged_by = 'Operator';
                occurrence.acknowledgement_comment = request.postDataJSON().comment;
                data = occurrence;
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/`);
        await page.locator('[data-tab="alerts"]').click();
        await page.locator('#energyAlertRows button[aria-label="Acquitter"]').click();
        await page.locator('#energyAlertComment').fill('Contrôle effectué');
        await page.locator('#energyAlertAcknowledgement button').click();
        await page.waitForFunction(() => document.getElementById('energyAlertDialogStatus').textContent === 'Registre indisponible');
        assert.equal(occurrence.acknowledged_at_ms, null);
        await page.locator('#energyAlertAcknowledgement button').click();
        await page.waitForFunction(() => document.getElementById('energyAlertAcknowledgement').hidden);
        assert.equal(occurrence.active, true);
        assert.equal(occurrence.acknowledgement_comment, 'Contrôle effectué');
        assert.ok((await page.locator('#energyAlertJournal').innerText()).includes('Operator'));
        await page.locator('#energyAlertDialogClose').click();
        await page.waitForFunction(() => document.getElementById('energyAlertRows').textContent.includes('Operator'));
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-energy-alerts-desktop.png'), fullPage: true });
        await page.locator('#energyAlertView').selectOption('unacknowledged');
        await page.waitForFunction(() => document.getElementById('energyAlertRows').textContent === 'Aucune alerte');
        await page.locator('#energyAlertView').selectOption('all');
        await page.waitForFunction(() => document.getElementById('energyAlertRows').textContent.includes('Operator'));
        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await page.locator('.energy-alert-filters').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        await page.locator('#energyAlertRows button[aria-label="Journal"]').click();
        await page.locator('#energyAlertJournal ol').waitFor({ state: 'visible' });
        assert.equal(await page.locator('#energyAlertDialog').evaluate(node => node.getBoundingClientRect().right <= window.innerWidth), true);
        await page.screenshot({ path: path.join(directory, 'instant-service-energy-alerts-mobile.png'), fullPage: true });
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});

test('browser occupant alerts stay compact and expose read-only paged history', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    let unavailable = false;
    let writes = 0;
    const now = Date.now();
    const active = Array.from({ length: 31 }, (_, index) => ({
        id: `active-${index}`, meter_id: 'meter-1', meter_name: 'Compteur général', rule_name: `Débit excessif ${index + 1}`,
        current_rate: 12, threshold: 10, unit_per_hour: 'kWh/h', active: true, acknowledged: index === 0,
        triggered_at_ms: now - index * 60_000, detected_at_ms: now, resolved_at_ms: null,
    }));
    const ended = { ...active[0], id: 'ended', rule_name: 'Épisode terminé', active: false, acknowledged: true, resolved_at_ms: now, resolution_reason: 'returned_to_normal' };
    try {
        const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, ignoreHTTPSErrors: true });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const request = route.request();
            if (request.method() !== 'GET') writes += 1;
            const url = new URL(request.url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Occupant', builtin_rights: ['energy.view_public'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/consumption') data = { historian_enabled: false };
            if (url.pathname === '/api/kpi/public') data = { historian_enabled: false, categories: [], indicators: [] };
            if (url.pathname === '/api/energy/alerts/public') {
                if (unavailable) return route.fulfill({ status: 503, body: 'Unavailable' });
                const all = url.searchParams.get('active') === 'true' ? active : [ended, ...active];
                const offset = Number(url.searchParams.get('offset') || 0);
                const limit = Number(url.searchParams.get('limit') || 100);
                data = { events: all.slice(offset, offset + limit), total: all.length, active_count: active.length, health: { available: true, evaluation_enabled: true, last_evaluated_at_ms: now, unavailable_rule_count: 1 } };
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/public.html`);
        await page.waitForFunction(() => document.getElementById('publicAlertSummary').textContent === '31 alertes en cours · Certaines règles manquent de données pour être évaluées.');
        assert.equal(await page.locator('#publicAlertResults .public-alert-entry').count(), 0);
        assert.ok(await page.locator('#publicAlerts').evaluate(node => node.getBoundingClientRect().height < 80));
        await page.locator('#publicAlertsOpen').click();
        await page.waitForFunction(() => document.querySelectorAll('.public-alert-entry').length === 30);
        await page.locator('#publicAlertsNext').click();
        await page.waitForFunction(() => document.querySelectorAll('.public-alert-entry').length === 1);
        await page.locator('#publicAlertsActiveTab').focus();
        await page.keyboard.press('ArrowRight');
        await page.waitForFunction(() => document.getElementById('publicAlertsHistoryTab').getAttribute('aria-selected') === 'true' && document.querySelector('.public-alert-entry')?.textContent.includes('Épisode terminé'));
        await page.locator('.public-alert-entry summary').first().click();
        assert.ok((await page.locator('.public-alert-entry').first().innerText()).includes('Retour à la normale'));
        assert.ok((await page.locator('.public-alert-entry').first().innerText()).includes('Acquittée'));
        assert.equal(await page.locator('#publicAlertsDialog button[aria-label="Acquitter"]').count(), 0);
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-public-alerts-desktop.png'), fullPage: true });
        await page.setViewportSize({ width: 390, height: 844 });
        assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
        assert.ok(await page.locator('#publicAlertsDialog').evaluate(node => node.scrollWidth <= node.clientWidth && node.getBoundingClientRect().right <= window.innerWidth));
        await page.screenshot({ path: path.join(directory, 'instant-service-public-alerts-mobile.png'), fullPage: true });
        unavailable = true;
        await page.locator('#publicAlertsHistoryPeriod').selectOption('90');
        await page.waitForFunction(() => document.getElementById('publicAlertSummary').textContent === 'Alertes indisponibles');
        assert.ok((await page.locator('#publicAlertPanelStatus').innerText()).includes('indisponibles'));
        unavailable = false;
        await page.locator('#publicAlertsHistoryPeriod').selectOption('all');
        await page.waitForFunction(() => document.getElementById('publicAlertSummary').textContent === '31 alertes en cours · Certaines règles manquent de données pour être évaluées.');
        await page.keyboard.press('Escape');
        assert.equal(await page.locator('#publicAlertsDialog').evaluate(node => node.open), false);
        assert.equal(writes, 0);
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});

test('meter filters combine search, location descendants, usage, status and submetering', () => {
    const locations = [{ id: 'building' }, { id: 'floor', parent_id: 'building' }, { id: 'room', parent_id: 'floor' }];
    const meters = [
        { id: 'main', name: 'TD Général', kind: { Cumulative: { context_path: 'demo.main' } }, usage_ids: ['electricity'], location_id: 'floor', enabled: true },
        { id: 'light', name: 'TD Éclairage', kind: { Cumulative: { context_path: 'demo.light' } }, usage_ids: ['electricity', 'lighting'], location_id: 'room', parent_meter_id: 'main', enabled: true },
        { id: 'other', name: 'Autre', kind: { Power: { context_path: 'demo.power' } }, usage_id: 'electricity', location_id: 'elsewhere', enabled: false },
    ];
    assert.equal(filterMeters(meters, locations).length, 3);
    assert.deepEqual(filterMeters(meters, locations, { search: 'TD eclairage', location: 'building', usage: 'lighting', status: 'enabled', role: 'submeter' }).map(meter => meter.id), ['light']);
    assert.deepEqual(filterMeters(meters, locations, { location: 'floor', role: 'general' }).map(meter => meter.id), ['main']);
    assert.deepEqual(filterMeters(meters, locations, { search: 'demo.power', status: 'disabled', usage: 'electricity' }).map(meter => meter.id), ['other']);
    assert.equal(filterMeters(meters, locations, { search: 'absent' }).length, 0);
    assert.equal(meters.length, 3);
});

test('browser meter filters handle the expanded fleet, refreshes and mobile layout', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const fs = require('node:fs');
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    let meters = JSON.parse(fs.readFileSync('project/config/energy_meters.json', 'utf8')).meters;
    const locations = JSON.parse(fs.readFileSync('project/config/energy_locations.json', 'utf8')).locations;
    const usages = JSON.parse(fs.readFileSync('project/config/energy_usages.json', 'utf8')).usages;
    meters.find(meter => meter.id === 'demo-td-td001-lighting').enabled = false;
    const browser = await chromium.launch();
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 } });
        const page = await context.newPage();
        const errors = [];
        let writes = 0;
        page.on('pageerror', error => errors.push(error.message));
        await page.route('**/api/**', async route => {
            const request = route.request();
            const url = new URL(request.url());
            let data = [];
            if (url.pathname === '/api/auth/me') data = { username: 'Test', builtin_rights: ['energy.view', 'energy.edit_meters'] };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/locations') data = locations;
            if (url.pathname === '/api/energy/usages') data = usages;
            if (url.pathname === '/api/energy/meters') data = meters;
            if (url.pathname.startsWith('/api/energy/meters/') && request.method() === 'PUT') {
                data = request.postDataJSON();
                meters = meters.map(meter => meter.id === data.id ? data : meter);
                writes += 1;
            }
            await route.fulfill({ contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/`);
        await page.locator('[data-tab="meters"]').click();
        await page.waitForFunction(count => document.getElementById('meterFilterCount').textContent === `${count} / ${count} compteurs`, meters.length);
        const thirdBuilding = locations.find(location => location.name === 'T32' && !location.parent_id).id;
        await page.locator('#meterFilterLocationPicker > summary').click();
        await page.locator(`#meterFilterLocationOptions input[value="${thirdBuilding}"]`).check();
        assert.equal(await page.locator('#metersBody tr').count(), 278);
        await page.locator('#meterFiltersReset').click();
        const building = locations.find(location => location.name === 'T30' && !location.parent_id).id;
        await page.locator('#meterFilterLocationPicker > summary').click();
        const expand = page.locator(`[data-location-expand="${building}"]`);
        assert.equal(await expand.getAttribute('aria-expanded'), 'false');
        await expand.focus();
        await page.keyboard.press('Enter');
        assert.equal(await expand.getAttribute('aria-expanded'), 'true');
        const floor = locations.find(location => location.parent_id === building).id;
        await page.locator(`#meterFilterLocationOptions input[value="${floor}"]`).check();
        assert.equal(await page.locator('#metersBody tr').count(), filterMeters(meters, locations, { location: floor }).length);
        await page.locator('#meterFilterLocationPicker > summary').click();
        await page.locator(`#meterFilterLocationOptions input[value="${building}"]`).check();
        assert.equal(await page.locator('#metersBody tr').count(), filterMeters(meters, locations, { location: building }).length);
        await page.locator('#meterFilterSearch').fill('td001 eclairage');
        await page.locator('#meterFilterUsagePicker > summary').click();
        const usageColor = await page.locator('#meterFilterUsageOptions label').filter({ has: page.locator('input[value="demo-lighting"]') }).locator('.meter-filter-swatch').evaluate(node => getComputedStyle(node).backgroundColor);
        await page.locator('#meterFilterUsageOptions input[value="demo-lighting"]').check();
        assert.equal(await page.locator('#meterFilterUsageColor').evaluate(node => getComputedStyle(node).backgroundColor), usageColor);
        assert.equal(usageColor, 'rgb(234, 179, 8)');
        assert.equal(await page.locator('#meterFilterUsageLabel').textContent(), usages.find(usage => usage.id === 'demo-lighting').name);
        await page.locator('#meterFilterRole').selectOption('submeter');
        await page.locator('#meterFilterStatus').selectOption('disabled');
        assert.equal(await page.locator('#metersBody tr').count(), 1);
        assert.ok((await page.locator('#metersBody').innerText()).includes('TD001 eclairage'));
        await page.locator('#meterFilterStatus').selectOption('enabled');
        assert.equal(await page.locator('#metersBody').innerText(), 'Aucun compteur ne correspond aux filtres');
        await page.locator('#meterFiltersReset').click();
        assert.equal(await page.locator('#metersBody tr').count(), meters.length);
        assert.equal(await page.locator('#meterFilterSearch').inputValue(), '');
        await page.locator('#meterFilterSearch').fill('energy_demo.td001');
        assert.equal(await page.locator('#metersBody tr').count(), 5);
        await page.locator('#meterFilterRole').selectOption('general');
        await page.locator('#metersBody').getByRole('button', { name: 'Modifier', exact: true }).click();
        await page.locator('#meterNameInput').fill('TD001 general modifie');
        await page.locator('#meterForm button[type="submit"]').click();
        await page.waitForFunction(() => !document.getElementById('meterDialog').classList.contains('show'));
        assert.equal(writes, 1);
        assert.equal(await page.locator('#meterFilterSearch').inputValue(), 'energy_demo.td001');
        assert.equal(await page.locator('#meterFilterRole').inputValue(), 'general');
        assert.equal(await page.locator('#metersBody tr').count(), 1);
        assert.ok((await page.locator('#metersBody').innerText()).includes('general modifie'));
        const directory = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(directory, 'instant-service-meter-filters-desktop.png'), fullPage: true });
        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await page.locator('.meter-filters').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        await page.locator('#meterFilterLocationPicker > summary').click();
        assert.equal(await page.locator('#meterFilterLocationOptions').evaluate(node => node.getBoundingClientRect().right <= window.innerWidth), true);
        await page.keyboard.press('Escape');
        assert.equal(await page.locator('#meterFilterLocationPicker').getAttribute('open'), null);
        await page.locator('#meterFilterUsagePicker > summary').click();
        assert.equal(await page.locator('#meterFilterUsageOptions .meter-filter-swatch').count(), usages.length + 1);
        await page.screenshot({ path: path.join(directory, 'instant-service-meter-filters-mobile.png'), fullPage: true });
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});

test('period bounds use milliseconds and reject invalid custom dates', () => {
    const now = new Date(2026, 9, 12, 12).getTime();
    assert.deepEqual(periodBounds('day', now), { from: now - 86400000, to: now });
    assert.equal(periodBounds('week', now).from, now - 7 * 86400000);
    assert.equal(periodBounds('month', now).from, new Date(2026, 9, 1).getTime());
    assert.equal(periodBounds('year', now).from, new Date(2026, 0, 1).getTime());
    assert.throws(() => periodBounds('custom', now, '', ''));
    assert.throws(() => periodBounds('custom', now, '2026-10-12', '2026-10-11'));
});

test('sources preserve casing and generate only fields of the selected type', () => {
    assert.deepEqual(buildInput({ name: ' energie ', type: 'constant', value: '120' }), { name: 'energie', type: 'constant', value: 120 });
    assert.deepEqual(buildInput({ name: 'temperature', type: 'context', path: ' Meteo.Temp ', aggregation: 'integral_hours', factor: '0.041666666666666664', sample_formula: ' max(18 - value, 0) ' }), {
        name: 'temperature', type: 'context', path: 'Meteo.Temp', aggregation: 'integral_hours', factor: 1 / 24, sample_formula: 'max(18 - value, 0)',
    });
    assert.deepEqual(buildInput({ name: 'production', type: 'meter', meter_id: 'meter-1', value: 99 }), { name: 'production', type: 'meter', meter_id: 'meter-1' });
    assert.deepEqual(buildInput({ name: 'ratio', type: 'kpi', kpi_id: 'ratio-1' }), { name: 'ratio', type: 'kpi', kpi_id: 'ratio-1' });
});

test('invalid source values are rejected before sending a preview', () => {
    for (const name of ['pi', 'e', '1source', 'source with spaces']) assert.throws(() => buildInput({ name, type: 'constant', value: '1' }));
    for (const value of ['', 'NaN', 'Infinity']) assert.throws(() => buildInput({ name: 'x', type: 'constant', value }));
    assert.throws(() => buildInput({ name: 'x', type: 'meter', meter_id: '' }));
    assert.throws(() => buildInput({ name: 'x', type: 'unknown' }));
});

test('browser KPI creation, preview, persistence, errors and mobile layout', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const fs = require('node:fs');
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 }, timezoneId: 'UTC' });
        const page = await context.newPage();
        const errors = [];
        page.on('pageerror', (error) => errors.push(error.message));
        let configuration = JSON.parse(fs.readFileSync('project/config/kpis.json', 'utf8'));
        const initialCount = configuration.indicators.length;
        let writes = 0;
        await page.route('**/api/**', async (route) => {
            const request = route.request();
            const url = new URL(request.url());
            let result = [];
            let status = 200;
            if (url.pathname === '/api/auth/me') result = { username: 'KPI test', builtin_rights: ['energy.view', 'energy.edit_meters', 'context.read_variables'] };
            if (url.pathname === '/api/modules') result = { energy_manager: true };
            if (url.pathname === '/api/config/ui') result = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/meters') result = JSON.parse(fs.readFileSync('project/config/energy_meters.json', 'utf8')).meters;
            if (url.pathname === '/api/kpi/config') {
                if (request.method() === 'PUT') {
                    const candidate = request.postDataJSON();
                    const ids = new Set(candidate.indicators.map((indicator) => indicator.id));
                    if (candidate.indicators.some((indicator) => indicator.inputs.some((input) => input.type === 'kpi' && !ids.has(input.kpi_id)))) {
                        status = 400;
                        result = 'KPI inconnu : demo-energy';
                    } else { configuration = candidate; writes += 1; }
                }
                if (status === 200) result = configuration;
            }
            if (url.pathname === '/api/kpi/evaluate') {
                const candidate = request.method() === 'POST' ? request.postDataJSON() : configuration;
                const from = Number(url.searchParams.get('from'));
                const to = Number(url.searchParams.get('to'));
                result = {
                    from, to, results: candidate.indicators.map((indicator) => ({
                        id: indicator.id,
                        value: indicator.id === 'demo-zero-denominator' ? null : 3,
                        error: indicator.id === 'demo-zero-denominator' ? 'Division par zero' : null,
                    })),
                    coverage: [{ path: 'test.energy', samples: 8761, from, to, error: null }],
                };
            }
            await route.fulfill({ status, contentType: status === 200 ? 'application/json' : 'text/plain', body: status === 200 ? JSON.stringify(result) : result });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/`);
        await page.locator('[data-tab="kpi"]').click();
        await page.waitForFunction((count) => document.querySelectorAll('.kpi-card').length === count && document.getElementById('kpiStatus').textContent === 'Calcul terminé', initialCount);
        assert.equal(await page.locator('.kpi-card svg').count(), initialCount * 3);
        assert.equal(await page.locator('.kpi-card a[aria-label="Courbe"]').count(), initialCount);
        assert.equal(await page.locator('#kpiCoverageBody tr').first().locator('td').nth(1).textContent(), (8761).toLocaleString('fr'));
        await page.locator('#kpiPeriod').selectOption('custom');
        await page.locator('#kpiFrom').fill('2026-10-11T00:00');
        await page.locator('#kpiTo').fill('2026-10-12T00:00');
        await page.locator('#kpiRefresh').click();
        await page.waitForFunction(() => document.getElementById('kpiStatus').textContent === 'Calcul terminé');
        const screenshotDir = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(screenshotDir, 'instant-service-kpi-desktop.png'), fullPage: true });

        await page.locator('#kpiNew').click();
        const formulaHelp = page.locator('#kpiFormulaHelp');
        assert.equal(await formulaHelp.getAttribute('open'), null);
        await formulaHelp.locator('summary').click();
        assert.ok((await formulaHelp.innerText()).includes('max(18 - value, 0)'));
        assert.ok((await formulaHelp.innerText()).includes('1/24'));
        assert.ok((await formulaHelp.innerText()).includes('sqrt(x), exp(x), ln(x)'));
        await page.locator('#kpiName').fill('Ratio navigateur');
        await page.locator('#kpiUnit').fill('L/pièce');
        await page.locator('#kpiCalculationPeriod').selectOption('monthly');
        assert.equal(await page.locator('#kpiTimezone').evaluate(node => node.tagName), 'SELECT');
        await page.locator('#kpiTimezone').selectOption('Europe/Paris');
        await page.locator('#kpiFormula').fill('water / count');
        for (const [name, value] of [['water', '120'], ['count', '40']]) {
            await page.locator('#kpiAddSource').click();
            const row = page.locator('.kpi-source').last();
            await row.locator('[data-field="name"]').fill(name);
            await row.locator('[data-field="value"]').fill(value);
        }
        await page.locator('#kpiPreview').click();
        await page.waitForFunction(() => document.getElementById('kpiPreviewResult').textContent === '3 L/pièce');
        assert.equal(writes, 0);
        await page.locator('#kpiForm button[type="submit"]').click();
        await page.waitForFunction((count) => !document.getElementById('kpiDialog').open && document.querySelectorAll('.kpi-card').length === count + 1, initialCount);
        assert.equal(writes, 1);
        const created = configuration.indicators.find((indicator) => indicator.name === 'Ratio navigateur');
        assert.equal(created.calculation_period, 'monthly');
        assert.equal(created.timezone, 'Europe/Paris');
        assert.deepEqual(created.inputs, [{ name: 'water', type: 'constant', value: 120 }, { name: 'count', type: 'constant', value: 40 }]);

        page.on('dialog', (dialog) => dialog.accept());
        await page.locator('.kpi-card').filter({ has: page.locator('h3', { hasText: /^Consommation d'essai$/ }) }).locator('[data-action="delete"]').click();
        await page.waitForFunction(() => document.getElementById('kpiStatus').textContent.includes('KPI inconnu'));
        assert.equal(await page.locator('.kpi-card').count(), initialCount + 1);

        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await page.locator('#tab-kpi').evaluate((node) => node.scrollWidth <= node.clientWidth), true);
        await page.screenshot({ path: path.join(screenshotDir, 'instant-service-kpi-mobile.png'), fullPage: true });
        await page.locator('#kpiNew').click();
        await page.locator('#kpiAddSource').click();
        await page.locator('.kpi-source [data-field="type"]').selectOption('context');
        await page.locator('.kpi-source [data-field="name"]').fill('temperature');
        await page.locator('.kpi-source [data-field="path"]').fill('kpi_demo.mesures.temperature');
        await page.locator('#kpiFormulaHelp').evaluate(node => { node.open = true; });
        assert.ok((await page.locator('.kpi-expression-hint').innerText()).includes('value'));
        assert.equal(await page.locator('#kpiFormulaHelp').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        assert.equal(await page.locator('#kpiDialog').evaluate((node) => node.scrollWidth <= node.clientWidth), true);
        await page.screenshot({ path: path.join(screenshotDir, 'instant-service-kpi-editor-mobile.png'), fullPage: true });
        await page.locator('#kpiCancel').click();
        assert.equal(writes, 1);
        assert.deepEqual(errors, []);
        console.log(`KPI screenshots: ${screenshotDir}`);
    } finally { await browser.close(); }
});

test('browser occupant KPIs are read-only, period-aware and responsive', { skip: !process.env.KPI_PLAYWRIGHT }, async () => {
    const fs = require('node:fs');
    const path = require('node:path');
    const { chromium } = require(process.env.KPI_PLAYWRIGHT);
    const browser = await chromium.launch();
    try {
        const context = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1440, height: 1000 }, timezoneId: 'UTC' });
        const page = await context.newPage();
        const errors = [];
        const forbiddenRequests = [];
        const periods = [];
        let failed = false;
        let empty = false;
        page.on('pageerror', error => errors.push(error.message));
        const config = JSON.parse(fs.readFileSync('project/config/kpis.json', 'utf8'));
        await page.route('**/api/**', async route => {
            const request = route.request();
            const url = new URL(request.url());
            let data = [];
            let status = 200;
            if (request.method() !== 'GET' || ['/api/kpi/config', '/api/kpi/evaluate', '/api/energy/meters'].includes(url.pathname)) forbiddenRequests.push(url.pathname);
            if (url.pathname === '/api/auth/me') data = { username: 'Occupant', builtin_rights: ['energy.view_public'] };
            if (url.pathname === '/api/config/modules') data = { energy_manager: true };
            if (url.pathname === '/api/config/ui') data = { default_language: 'fr', allow_language_selection: true };
            if (url.pathname === '/api/energy/alerts') data = [];
            if (url.pathname === '/api/energy/consumption') data = { historian_enabled: true, by_usage: [{
                usage_id: 'demo-electricity', usage_name: 'Electricité', unit: 'kWh', total: 1234567.8, meters: [
                    { meter_id: 'main', meter_name: 'Général', total: 987654.24, counted_in_total: true },
                    { meter_id: 'child', meter_name: 'Éclairage', parent_meter_id: 'main', total: 246913.56, counted_in_total: false },
                    { meter_id: 'zero', meter_name: 'Arrêté', parent_meter_id: 'main', total: 0, counted_in_total: false },
                    { meter_id: 'small', meter_name: 'Petit usage', parent_meter_id: 'main', total: 987.65424, counted_in_total: false },
                ],
            }, {
                usage_id: 'demo-water', usage_name: 'Eau', unit: 'L', total: 50, meters: [
                    { meter_id: 'water', meter_name: 'Eau générale', total: 50, counted_in_total: true },
                ],
            }, {
                usage_id: 'demo-empty', usage_name: 'Production', unit: 'pièce', total: 0, meters: [
                    { meter_id: 'empty', meter_name: 'Production arrêtée', total: 0, counted_in_total: true },
                ],
            }] };
            if (url.pathname === '/api/kpi/public') {
                const from = Number(url.searchParams.get('from'));
                const to = Number(url.searchParams.get('to'));
                periods.push({ from, to });
                if (failed) status = 503;
                data = {
                    from, to, partial: false, categories: config.categories,
                    indicators: empty ? [] : config.indicators.map(indicator => ({
                        id: indicator.id, name: indicator.name, category_id: indicator.category_id, unit: indicator.unit,
                        value: indicator.id === 'demo-energy' ? 1234567.8 : indicator.id === 'demo-zero-denominator' ? null : 3,
                    })),
                };
            }
            await route.fulfill({ status, contentType: 'application/json', body: JSON.stringify(data) });
        });
        await page.goto(`${process.env.KPI_BASE_URL || 'https://127.0.0.1:3030'}/energy/public.html`);
        await page.waitForFunction(count => document.querySelectorAll('#publicKpiResults .kpi-card').length === count
            && document.getElementById('publicKpiStatus').textContent === 'Calcul terminé', config.indicators.length);
        assert.equal(await page.locator('#publicKpiResults button').count(), 0);
        assert.equal(await page.locator('.usage-row-total').first().textContent(), `${(1234567.8).toLocaleString('fr', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} kWh`);
        assert.deepEqual(await page.locator('.usage-row-bar-fill').evaluateAll(nodes => nodes.map(node => node.style.width)), ['100%', '100%', '100%']);
        assert.deepEqual(await page.locator('.meter-node-bar-fill').evaluateAll(nodes => nodes.map(node => parseFloat(node.style.width))), [80, 25, 0, 0.1, 100, 0]);
        await page.locator('.usage-toggle').first().click();
        await page.locator('.meter-toggle').first().click();
        assert.ok(await page.locator('.meter-node-bar-fill').nth(1).isVisible());
        const consumptionName = config.indicators.find(indicator => indicator.id === 'demo-energy').name;
        const amount = page.locator('#publicKpiResults .kpi-card').filter({ has: page.getByRole('heading', { name: consumptionName, exact: true }) }).locator('.kpi-value');
        assert.equal(await amount.evaluate(node => node.firstChild.textContent), (1234567.8).toLocaleString('fr', { maximumFractionDigits: 4 }));
        assert.equal(await page.locator('.instant-nav-link').count(), 0);
        assert.equal(await page.locator('#publicKpiResults .kpi-error').textContent(), 'Indisponible pour cette période');
        assert.ok(periods[0].from > 1e12);
        assert.ok(periods[0].from < periods[0].to);
        const screenshotDir = process.env.KPI_SCREENSHOT_DIR || require('node:os').tmpdir();
        await page.screenshot({ path: path.join(screenshotDir, 'instant-service-kpi-occupant-desktop.png'), fullPage: true });

        const category = config.categories[0].id;
        await page.locator('#publicKpiCategoryFilter').selectOption(category);
        assert.equal(await page.locator('#publicKpiResults .kpi-card').count(), config.indicators.filter(indicator => indicator.category_id === category).length);
        await page.locator('#publicKpiCategoryFilter').selectOption('');
        await page.locator('[data-period="custom"]').click();
        await page.locator('#publicCustomFrom').fill('2026-10-11');
        await page.locator('#publicCustomTo').fill('2026-10-12');
        await page.locator('#publicCustomApply').click();
        await page.waitForFunction(() => document.getElementById('publicKpiStatus').textContent === 'Calcul terminé'
            && document.getElementById('publicKpiResults').getAttribute('aria-busy') === 'false');
        assert.deepEqual(periods.at(-1), { from: Date.parse('2026-10-11T00:00:00Z'), to: Date.parse('2026-10-12T23:59:59Z') });

        await page.setViewportSize({ width: 390, height: 844 });
        assert.equal(await page.locator('#publicKpiPanel').evaluate(node => node.scrollWidth <= node.clientWidth), true);
        await page.screenshot({ path: path.join(screenshotDir, 'instant-service-kpi-occupant-mobile.png'), fullPage: true });
        await page.evaluate(() => window.InstantServiceI18n.setLanguage('en'));
        await page.waitForFunction(() => document.getElementById('publicKpiStatus').textContent === 'Calculation complete');
        await page.waitForFunction(() => document.querySelector('.usage-row-total').textContent === '1,234,567.8 kWh');
        assert.equal(await amount.evaluate(node => node.firstChild.textContent), '1,234,567.8');
        await page.evaluate(() => window.InstantServiceI18n.setLanguage('fr'));
        await page.waitForFunction(() => document.getElementById('publicKpiStatus').textContent === 'Calcul terminé');
        failed = true;
        await page.locator('#publicKpiRefresh').click();
        await page.waitForFunction(() => document.getElementById('publicKpiStatus').textContent === 'Impossible de charger les KPI');
        assert.equal(await page.locator('#publicKpiResults').getAttribute('aria-busy'), 'false');
        failed = false;
        empty = true;
        await page.locator('#publicKpiRefresh').click();
        await page.waitForFunction(() => document.getElementById('publicKpiResults').textContent === 'Aucun KPI');
        assert.deepEqual(forbiddenRequests, []);
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});
