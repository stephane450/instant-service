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
const assert = require('node:assert/strict');
const { test } = require('node:test');
const fs = require('node:fs');
const vm = require('node:vm');
const { createLayer, defaults, filterRows } = require('../web/viewer/alarm-banner.js');
const { normalize, createFormatter } = require('../web/viewer/alarm-banner-columns.js');

test('les colonnes conservent leur ordre, leur visibilité et un format valide', () => {
    const columns = normalize([
        { id: 'cleared_at', format: 'iso' },
        { id: 'state', visible: false },
        { id: 'invalid' },
        { id: 'cleared_at', visible: false },
        { id: 'timestamp', format: 'invalid' },
    ]);
    assert.deepEqual(columns.slice(0, 3), [
        { id: 'cleared_at', visible: true, format: 'iso' },
        { id: 'state', visible: false },
        { id: 'timestamp', visible: true, format: 'dateTime' },
    ]);
    const formatDate = createFormatter(columns[0], 'fr');
    assert.equal(formatDate({ alarm: { cleared_at: 1700000000123456 } }), '2023-11-14T22:13:20.123Z');
    assert.equal(formatDate({ alarm: { cleared_at: null } }), '—');
});

test('le panneau enregistre le déplacement, la visibilité et le format', () => {
    const window = { AlarmBannerColumns: require('../web/viewer/alarm-banner-columns.js') };
    const filename = require.resolve('../web/viewer/designer/designer-alarm-columns.js');
    vm.runInNewContext(fs.readFileSync(filename, 'utf8'), { window }, { filename });
    const element = () => ({
        children: [], listeners: {},
        append(...children) { this.children.push(...children); },
        replaceChildren(...children) { this.children = children; },
        addEventListener(type, listener) { this.listeners[type] = listener; },
        setAttribute() {}, focus() {},
    });
    const container = { ...element(), ownerDocument: { createElement: element } };
    const shape = {};
    const changes = [];
    window.DesignerAlarmColumns.mount(container, shape, () => changes.push(shape.alarmColumns));
    assert.equal(shape.alarmColumns, undefined);
    const rows = () => container.children[0].children;
    rows()[0].children[2].listeners.click();
    assert.deepEqual(Array.from(shape.alarmColumns.slice(0, 2), col => col.id), ['label', 'state']);
    const firstCheckbox = rows()[0].children[0].children[0];
    firstCheckbox.checked = false;
    firstCheckbox.listeners.change();
    assert.equal(shape.alarmColumns[0].visible, false);
    assert.equal(changes[0][0].visible, true);
    assert.equal(rows()[6].children[4].hidden, true);
    rows()[6].children[3].listeners.click();
    const editor = rows()[6].children[4];
    assert.equal(editor.hidden, false);
    const dateSelect = editor.children[1].children[1];
    dateSelect.value = 'iso';
    dateSelect.listeners.change();
    assert.equal(JSON.parse(JSON.stringify(shape)).alarmColumns[6].format, 'iso');
    const [title, width] = editor.children[0].children.map(field => field.children[1]);
    title.value = 'Heure de départ';
    title.listeners.change();
    width.value = '180';
    width.listeners.change();
    assert.equal(shape.alarmColumns[6].title, 'Heure de départ');
    assert.equal(shape.alarmColumns[6].widthPx, 180);
    width.value = '-10';
    width.listeners.change();
    assert.equal(width.value, 180);
    width.value = '';
    width.listeners.change();
    assert.equal(shape.alarmColumns[6].widthPx, undefined);
    assert.equal(changes.length, 6);
});

const alarm = (path, severity, priority, active = true) => ({
    path, severity, priority, active, label: 'Pressure', display_label: 'Pression élevée', timestamp: 1,
});

test('alarm banner combines state, custom severity, text and canonical scope', () => {
    const rows = [
        alarm(['plant', 'pump_10', 'pressure'], 'Urgente', 60),
        alarm(['plant', 'pump_1', 'pressure'], 'Arrêt, équipe A', 10),
        alarm(['plant', 'pump_1', 'probe', 'pressure'], 'Urgente', 20),
        alarm(['plant', 'pump_1', 'other'], 'Urgente', 50, false),
        alarm(['plant', 'pump_1', 'misc'], 'Info', 90),
    ];
    const shape = { ...defaults, alarmPath: 'plant.pump_1', alarmSeverities: 'Arrêt, équipe A\nUrgente', alarmQuery: 'PRESSION' };
    assert.deepEqual(filterRows(rows, shape).map(({ alarm }) => alarm.priority), [20, 10]);
    assert.deepEqual(filterRows(rows, { ...shape, alarmSortDirection: 'asc' }).map(({ alarm }) => alarm.priority), [10, 20]);
    assert.deepEqual(filterRows(rows, { ...shape, alarmState: 'active' }).map(({ alarm }) => alarm.priority), [20, 10]);
    const completed = { ...rows[3], acknowledged_at: 42 };
    assert.equal(filterRows([completed], shape).length, 0);
    assert.equal(filterRows([completed, rows[3]], { ...shape, alarmState: 'closed' }).length, 2);
    assert.deepEqual(filterRows(rows, { ...shape, alarmState: 'normal' }).map(({ alarm }) => alarm.priority), [50]);
    const insideMap = alarm(['plant', 'rack', 's:probe.a', 'level'], 'custom', 20);
    assert.equal(filterRows([insideMap], { alarmPath: 'plant.rack["probe.a"]' }).length, 1);
});

test('alarm widgets subscribe once, update mounted roots and detach on view change', () => {
    let publish;
    let starts = 0;
    let stops = 0;
    const layer = createLayer({ subscribe(callback) {
        starts++;
        publish = callback;
        callback('connecting', []);
        return () => { stops++; };
    } });
    const makeElement = () => ({
        children: [], style: {},
        setAttribute() {},
        append(...children) { this.children.push(...children); },
        insertCell() { return this.insertRow(); },
        insertRow() {
            const child = makeElement();
            this.append(child);
            return child;
        },
        createTHead() { return this.insertRow(); },
        createTBody() { return this.insertRow(); },
        classList: { toggle() {} },
    });
    const doc = { createElement: makeElement };
    const root = () => ({
        ownerDocument: doc,
        parentElement: { __shape: defaults },
        querySelector() { return this.children?.find(child => child.className === 'alarm-banner-body'); },
        replaceChildren(...children) { this.children = children; },
    });
    const a = root();
    const b = root();
    layer.setRoots([a, b]);
    assert.match(a.children[1].textContent, /Connexion/);
    assert.equal(starts, 1);
    publish('ready', []);
    assert.match(b.children[1].textContent, /Aucune alarme/);
    const c = root();
    layer.setRoots([c]);
    assert.match(c.children[1].textContent, /Aucune alarme/);
    assert.equal(starts, 1);
    publish('ready', [alarm(['plant', 'pump', 'pressure'], 'Equipe A', 20)]);
    const table = c.children[1].children[0];
    assert.deepEqual(table.children[1].children[0].children.map(cell => cell.textContent),
        ['Active · non acquittée', 'Pression élevée', 'Equipe A', 20, 'plant.pump.pressure', undefined]);
    const custom = root();
    custom.parentElement.__shape = {
        ...defaults,
        alarmScroll: false,
        alarmColumns: normalize().map(column => ({ ...column, visible: ['label', 'activated_at'].includes(column.id) }))
            .sort((a, b) => Number(b.id === 'activated_at') - Number(a.id === 'activated_at'))
            .map(column => column.id === 'activated_at' ? { ...column, format: 'iso', title: 'Départ', widthPx: 180 } : column),
    };
    layer.setRoots([custom]);
    publish('ready', [{ ...alarm(['plant', 'pump', 'pressure'], 'Equipe A', 20), activated_at: 1700000000123456 }]);
    assert.match(custom.children[1].className, /alarm-banner-body-static/);
    assert.equal(custom.children[1].tabIndex, undefined);
    const customTable = custom.children[1].children[0];
    assert.equal(customTable.children[0].children[0].style.width, '180px');
    assert.deepEqual(customTable.children[1].children[0].children.map(cell => cell.textContent), ['Départ', 'Alarme']);
    assert.deepEqual(customTable.children[2].children[0].children.map(cell => cell.textContent),
        ['2023-11-14T22:13:20.123Z', 'Pression élevée']);
    layer.setRoots([]);
    assert.equal(stops, 1);
});
