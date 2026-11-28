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
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

function page(schedulers, selected = null, search = '') {
    const nodes = new Map();
    function element() {
        return {
            children: [],
            listeners: {},
            set value(value) {
                this._value = value;
                this.children.forEach(child => { child.selected = child.value === value; });
            },
            get value() { return this._value; },
            appendChild(child) {
                this.children.push(child);
                if (child.id) nodes.set(child.id, child);
            },
            addEventListener(event, callback) { this.listeners[event] = callback; },
            append(...children) { children.forEach(child => this.appendChild(child)); },
            replaceChildren() { this.children = []; },
        };
    }
    const header = element();
    const context = vm.createContext({
        window: { location: { origin: 'http://localhost', search }, addEventListener() {} },
        document: {
            documentElement: { lang: 'fr' },
            querySelector: () => header,
            getElementById: id => nodes.get(id),
            createElement: element,
            addEventListener() {},
        },
        console,
        schedulers,
        selected,
        loads: [],
        notifications: [],
        URLSearchParams,
        fetch: async () => ({ ok: true, json: async () => schedulers }),
    });
    vm.runInContext(fs.readFileSync(path.join(__dirname, '..', 'web', 'schedulers', 'app.js'), 'utf8'), context);
    vm.runInContext(`
        availableSchedulers = schedulers;
        currentSchedulerName = selected;
        loadStates = async () => loads.push(['states', currentSchedulerName]);
        loadSchedule = async () => loads.push(['schedule', currentSchedulerName]);
        refreshCurrentState = async () => loads.push(['current', currentSchedulerName]);
        renderSchedule = () => {};
        renderIntervalsList = () => {};
        showNotification = (message, isError) => notifications.push({ message, isError });
    `, context);
    return {
        run: code => vm.runInContext(code, context),
        mount(id) {
            const node = element();
            nodes.set(id, node);
            return node;
        },
        options: () => nodes.get('schedulerSelect').children.map(option => ({
            name: option.value, label: option.textContent, selected: option.selected,
        })),
        change: name => nodes.get('schedulerSelect').listeners.change({ target: { value: name } }),
        notifications: () => Array.from(context.notifications),
    };
}

test('linked scheduler displays readable BACnet transitions and publishes only after confirmation', async () => {
    const view = page([], 'site.office');
    const panel = view.mount('bacnetSchedule');
    const button = view.mount('publishBacnetBtn');
    const load = view.mount('loadBacnetBtn');
    view.mount('bacnetActive');
    view.mount('bacnetDefault');
    const week = view.mount('bacnetWeek');
    view.run('renderBacnetSchedule(null)');
    assert.equal(panel.hidden, true);
    assert.equal(button.hidden, true);
    assert.equal(load.hidden, true);
    view.run(`renderBacnetSchedule({ active: 1, default: 0, weekly: [
        [{ time: '08:00:00.00', state: 1 }, { time: '18:30:15.10', state: 0 }], []
    ] })`);
    assert.equal(panel.hidden, false);
    assert.equal(button.hidden, false);
    assert.equal(load.hidden, false);
    assert.equal(week.children[1].children[0].children[0].textContent, '08:00');
    assert.equal(week.children[1].children[1].children[0].textContent, '18:30:15.10');
    assert.equal(week.children[3].textContent, 'Aucune transition');

    await view.run(`
        callSchedulerMethod = async (name, method) => loads.push([name, method]);
        refreshBacnetSchedule = async name => loads.push([name, 'refresh']);
        window.confirm = () => false;
        publishBacnetSchedule();
    `);
    assert.equal(view.run('loads.length'), 0);
    await view.run('window.confirm = () => true; publishBacnetSchedule();');
    assert.equal(view.run('JSON.stringify(loads)'), '[["site.office","publish_bacnet_schedule"],["site.office","refresh"]]');
    assert.match(view.notifications()[0].message, /vérifié par relecture/);
    assert.equal(button.disabled, false);
    await view.run('loads.length = 0; loadBacnetSchedule();');
    assert.equal(view.run('JSON.stringify(loads)'),
        '[["site.office","load_bacnet_schedule"],["states","site.office"],["schedule","site.office"]]');
    assert.match(view.notifications()[1].message, /chargé et sauvegardé localement/);
});

test('clearing local intervals requests persistence without publishing to BACnet', async () => {
    const view = page([], 'site.office');
    await view.run(`
        globalThis.confirm = () => true;
        callSchedulerMethod = async (...args) => loads.push(args);
        clearSchedule();
    `);
    assert.equal(view.run('JSON.stringify(loads)'),
        '[["site.office","clear",[],true],["schedule","site.office"]]');
    const html = fs.readFileSync(path.join(__dirname, '../web/schedulers/index.html'), 'utf8');
    assert.doesNotMatch(html, /id="saveBtn"/);
    assert.match(html, /id="publishBacnetBtn"/);
});

test('scheduler labels are sorted alphabetically with natural numeric ordering', () => {
    const view = page([
        { name: 'z', description: 'Zone 10' },
        { name: 'a', description: 'Zone 2' },
        { name: 'b', description: 'atelier' },
    ]);
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options().map(option => option.label), ['atelier', 'Zone 2', 'Zone 10']);
});

test('only ambiguous labels include the instance name, ordered by name', () => {
    const view = page([
        { name: 'rdc', description: 'Chauffage' },
        { name: 'ventilation', description: 'Ventilation' },
        { name: 'etage', description: 'Chauffage' },
    ]);
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options().map(({ name, label }) => ({ name, label })), [
        { name: 'etage', label: 'Chauffage (etage)' },
        { name: 'rdc', label: 'Chauffage (rdc)' },
        { name: 'ventilation', label: 'Ventilation' },
    ]);
});

test('missing and empty descriptions fall back to names and detect label collisions', () => {
    const view = page([
        { name: 'Chauffage', description: null },
        { name: 'rdc', description: 'Chauffage' },
        { name: 'Atelier', description: '' },
        { name: 'Bureau' },
    ]);
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options().map(option => option.label), [
        'Atelier', 'Bureau', 'Chauffage (Chauffage)', 'Chauffage (rdc)',
    ]);
});

test('sorting preserves selection and switching targets the instance name', async () => {
    const view = page([
        { name: 'rdc', description: 'Chauffage' },
        { name: 'etage', description: 'Chauffage' },
    ], 'rdc');
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options().map(option => option.selected), [false, true]);
    await view.change('etage');
    assert.equal(view.run('currentSchedulerName'), 'etage');
    assert.equal(view.run('loads.length'), 3);
    assert.equal(view.run("loads.every(([, name]) => name === 'etage')"), true);
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options().map(option => option.selected), [true, false]);
});

test('initial load selects the first scheduler in sorted order', async () => {
    const view = page([
        { name: 'z', description: 'Zone 10' },
        { name: 'a', description: 'Atelier' },
    ]);
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'a');
    assert.equal(view.run("loads.every(([, name]) => name === 'a')"), true);
    assert.equal(view.options()[0].name, 'a');
});

test('an empty scheduler list renders no options', () => {
    const view = page([]);
    view.run('renderSchedulerSelector()');
    assert.deepEqual(view.options(), []);
});

test('a direct link selects the exact instance despite duplicate descriptions', async () => {
    const view = page([
        { name: 'etage', description: 'Chauffage' },
        { name: 'rdc', description: 'Chauffage' },
    ], null, '?scheduler=rdc');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'rdc');
    assert.deepEqual(view.options().map(option => option.selected), [false, true]);
    assert.equal(view.run('loads.length'), 3);
    assert.equal(view.run("loads.every(([, name]) => name === 'rdc')"), true);
    assert.deepEqual(view.notifications(), []);
});

test('direct links decode URL parameters including qualified names and special characters', async () => {
    const name = 'schedules.chauffage étage+2';
    const view = page([
        { name: 'atelier', description: 'Atelier' },
        { name, description: 'Chauffage' },
    ], null, `?source=synoptique&scheduler=${encodeURIComponent(name)}`);
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), name);
    assert.equal(view.options().find(option => option.selected).name, name);
    assert.deepEqual(view.notifications(), []);
});

test('unknown names warn and fall back to the first sorted scheduler', async () => {
    const view = page([
        { name: 'rdc', description: 'Chauffage' },
        { name: 'atelier', description: 'Atelier' },
    ], null, '?scheduler=Chauffage');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'atelier');
    assert.equal(view.options().find(option => option.selected).name, 'atelier');
    assert.equal(view.run("loads.every(([, name]) => name === 'atelier')"), true);
    const [notification] = view.notifications();
    assert.equal(notification.isError, true);
    assert.match(notification.message, /"Chauffage" introuvable/);
    assert.match(notification.message, /sélectionné : atelier/);
});

test('scheduler names in direct links are case-sensitive', async () => {
    const view = page([
        { name: 'atelier', description: 'Atelier' },
        { name: 'rdc', description: 'Chauffage' },
    ], null, '?scheduler=RDC');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'atelier');
    assert.equal(view.notifications().length, 1);
});

test('an empty scheduler parameter keeps the default selection without warning', async () => {
    const view = page([{ name: 'atelier' }], null, '?scheduler=');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'atelier');
    assert.deepEqual(view.notifications(), []);
});

test('manual selection is not overridden by the URL when the list is reloaded', async () => {
    const view = page([{ name: 'atelier' }, { name: 'rdc' }], null, '?scheduler=rdc');
    await view.run('loadSchedulersList()');
    await view.change('atelier');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), 'atelier');
    assert.equal(view.options().find(option => option.selected).name, 'atelier');
});

test('a direct link with no schedulers keeps the unavailable notification', async () => {
    const view = page([], null, '?scheduler=rdc');
    await view.run('loadSchedulersList()');
    assert.equal(view.run('currentSchedulerName'), null);
    assert.deepEqual(view.options(), []);
    assert.equal(view.notifications().length, 1);
    assert.equal(view.notifications()[0].message, 'Aucun scheduler disponible');
});
