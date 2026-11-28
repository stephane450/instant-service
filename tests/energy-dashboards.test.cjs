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
/* Règles de copie, d'héritage et de placement indépendantes du DOM. */
const test = require('node:test');
const assert = require('node:assert/strict');
const model = require('../web/energy/dashboards/model.js');

test('Déplacer et agrandir un widget conserve tous les voisins sans chevauchement', () => {
    const widgets = [];
    for (let i = 0; i < 20; i++) model.append(widgets, model.widget(i % 2 ? 'card' : 'line', String(i)));
    const ids = new Set(widgets.map((w) => w.id));
    widgets[19].layout = { x: 0, y: 0, w: 12, h: 6 };
    model.place(widgets, widgets[19].id);
    assert.deepEqual(new Set(widgets.map((w) => w.id)), ids);
    widgets.forEach((widget, i) => {
        assert.ok(widget.layout.x >= 0 && widget.layout.x + widget.layout.w <= 12);
        assert.ok(widgets.slice(i + 1).every((other) => !model.overlap(widget.layout, other.layout)));
    });
});

test('Une dérogation remplace sa famille sans modifier les valeurs héritées', () => {
    const defaults = model.settings(); defaults.meter_ids = ['general']; defaults.usage_ids = ['heating'];
    const local = { meter_ids: [], location_ids: ['building-b'], comparison: null };
    const resolved = model.resolve(defaults, local);
    assert.deepEqual(resolved.meter_ids, []);
    assert.deepEqual(resolved.usage_ids, ['heating']);
    assert.deepEqual(resolved.location_ids, ['building-b']);
    resolved.usage_ids.push('lighting');
    assert.deepEqual(defaults.usage_ids, ['heating']);
});

test('Zéro, absence, référence nulle et couverture partielle restent distincts', () => {
    assert.deepEqual(model.variation(0, 5), { absolute: -5, percent: -100 });
    assert.deepEqual(model.variation(5, 0), { absolute: 5, percent: null });
    assert.deepEqual(model.variation(null, 5), { absolute: null, percent: null });
    assert.deepEqual(model.variation(20, 10, true), { absolute: 10, percent: 100 });
    assert.deepEqual(model.variation(120, 100), { absolute: 20, percent: 20 });
    assert.deepEqual(model.variation(NaN, 10), { absolute: null, percent: null });
    assert.deepEqual(model.variation(Infinity, 10), { absolute: null, percent: null });
});

test('La duplication ne partage ni disposition ni filtres avec l’original', () => {
    const original = model.definition('Bâtiment');
    model.append(original.widgets, model.widget('card', 'Consommation'));
    const copy = model.clone(original);
    copy.widgets[0].layout.w = 12; copy.settings.meter_ids.push('another');
    assert.equal(original.widgets[0].layout.w, 6);
    assert.deepEqual(original.settings.meter_ids, []);
});

test('L’aperçu échange les voisins sans déplacer les widgets non concernés ni modifier la définition', () => {
    const widgets=[{id:'a',layout:{x:0,y:0,w:6,h:4}},{id:'b',layout:{x:6,y:0,w:6,h:4}},{id:'c',layout:{x:0,y:4,w:12,h:4}}];
    const before=model.clone(widgets);
    const result=model.previewLayout(widgets,'a',{x:6,y:0});
    assert.deepEqual(widgets,before);
    assert.deepEqual(result.map(w=>[w.layout.x,w.layout.y]),[[6,0],[0,0],[0,4]]);
});

test('Les collisions et redimensionnements sont prévisualisés sans chevauchement ni sortie de grille', () => {
    const widgets=[];
    for(let i=0;i<20;i++) model.append(widgets,model.widget('line',String(i)));
    for(const mode of ['move','resize']) {
        const next=model.previewLayout(widgets,widgets[0].id,{x:99,y:-10,w:99,h:99},mode);
        for(let i=0;i<next.length;i++) {
            assert.ok(next[i].layout.x>=0 && next[i].layout.x+next[i].layout.w<=12);
            assert.ok(next[i].layout.h>=2 && next[i].layout.h<=12);
            assert.ok(next.slice(i+1).every(w=>!model.overlap(w.layout,next[i].layout)));
        }
    }
});

test('Les pourcentages incluent Autres sans confondre absence et zéro', () => {
    assert.deepEqual(model.percentageShares([{value:20},{value:30},{id:'others',value:50},{value:null},{value:0}]),[20,30,50,null,0]);
    assert.deepEqual(model.percentageShares([{value:0},{value:null}]),[null,null]);
    assert.deepEqual(model.percentageShares([{value:-1},{value:20}]),[null,null]);
    assert.deepEqual(model.percentageShares([{value:Infinity}]),[null]);
    assert.equal(model.widget('donut','Répartition').percentages,'none');
});
