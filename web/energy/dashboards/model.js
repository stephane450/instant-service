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
/* Modèle pur de l'éditeur : valeurs initiales, héritage et placement sans chevauchement. */
(function (root) {
    'use strict';
    const clone = (value) => JSON.parse(JSON.stringify(value));
    const id = () => root.crypto?.randomUUID?.() || `w-${Date.now()}-${Math.random().toString(36).slice(2)}`;
    function settings() {
        return { location_ids: [], usage_ids: [], meter_ids: [], descendants: true,
            include_disabled: false, period: { mode: 'month', from: '', to: '' },
            timezone: Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC', comparison: 'none' };
    }
    function definition(name) { return { name, description: '', public: false, settings: settings(), widgets: [] }; }
    function widget(kind, title) {
        return { id: id(), title, kind, source: 'meters', kpi_ids: [], grouping: kind === 'line' ? 'usage' : 'meter',
            location_depth: 0, calculation_period: 'daily', decimals: 2, legend: true, autoscale: true, percentages: 'none',
            layout: { x: 0, y: 0, w: 6, h: kind === 'card' ? 2 : 4 }, overrides: {} };
    }
    function overlap(a, b) {
        return a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
    }
    /** Conserve les coordonnées désirées puis descend les voisins en collision.
     * L'ordre est stable ; aucun widget n'est perdu lors d'un déplacement. */
    function place(widgets, changedId) {
        const ordered = [...widgets].sort((a,b) => (a.id === changedId ? -1 : b.id === changedId ? 1 : a.layout.y - b.layout.y || a.layout.x - b.layout.x));
        const placed = [];
        for (const item of ordered) {
            const position = item.layout;
            position.x = Math.max(0, Math.min(12 - position.w, Math.round(position.x)));
            position.y = Math.max(0, Math.round(position.y));
            while (placed.some((other) => overlap(position, other))) position.y++;
            placed.push(position);
        }
        return widgets;
    }
    function append(widgets, item) {
        const occupied = widgets.map((w) => w.layout);
        for (let y = 0; y <= 1000; y++) {
            for (let x = 0; x <= 12 - item.layout.w; x++) {
                const candidate = { ...item.layout, x, y };
                if (!occupied.some((other) => overlap(candidate, other))) {
                    item.layout = candidate; widgets.push(item); return item;
                }
            }
        }
        throw new Error('Grille pleine');
    }
    /** Calcule un aperçu sans toucher à la définition : échange lorsqu'un voisin
     * peut occuper la place libérée, sinon décale uniquement les collisions. */
    function previewLayout(widgets, changedId, target, mode = 'move') {
        const next = widgets.map((item) => ({ id: item.id, layout: { ...item.layout } }));
        const changed = next.find((item) => item.id === changedId);
        if (!changed) return next;
        const origin = { ...changed.layout };
        changed.layout = {
            x: Math.max(0, Math.min(12 - origin.w, Math.round(target.x ?? origin.x))),
            y: Math.max(0, Math.min(1000, Math.round(target.y ?? origin.y))),
            w: origin.w, h: origin.h,
        };
        if (mode === 'resize') {
            changed.layout.x = origin.x; changed.layout.y = origin.y;
            changed.layout.w = Math.max(3, Math.min(12 - origin.x, Math.round(target.w ?? origin.w)));
            changed.layout.h = Math.max(2, Math.min(12, Math.round(target.h ?? origin.h)));
        }
        const collisions = next.filter((item) => item !== changed && overlap(item.layout, changed.layout));
        if (mode === 'move' && collisions.length === 1) {
            const neighbor = collisions[0];
            const replacement = { ...neighbor.layout, x: origin.x, y: origin.y };
            if (changed.layout.x === neighbor.layout.x && changed.layout.y === neighbor.layout.y
                && replacement.x + replacement.w <= 12
                && !overlap(replacement, changed.layout)
                && next.every((item) => item === changed || item === neighbor || !overlap(replacement, item.layout))) {
                neighbor.layout = replacement;
                return next;
            }
        }
        place(next, changedId);
        return next.some((item) => item.layout.y > 1000)
            ? widgets.map((item) => ({ id: item.id, layout: { ...item.layout } })) : next;
    }
    function resolve(defaults, overrides) {
        const result = clone(defaults);
        for (const [key, value] of Object.entries(overrides)) if (value !== null) result[key] = clone(value);
        return result;
    }
    /** La qualité de couverture accompagne l'affichage, sans empêcher le calcul
     * mathématique entre deux valeurs mesurées finies. */
    function variation(value, reference) {
        if (!Number.isFinite(value) || !Number.isFinite(reference)) return { absolute: null, percent: null };
        const absolute = value - reference;
        const percent = reference !== 0 ? absolute / reference * 100 : null;
        return { absolute: Number.isFinite(absolute) ? absolute : null, percent: Number.isFinite(percent) ? percent : null };
    }
    /** Même dénominateur pour le graphique et sa légende, incluant « Autres ».
     * Une mesure absente reste absente ; zéro mesuré conserve une part nulle. */
    function percentageShares(rows) {
        const total = rows.reduce((sum, row) => sum + (row.value ?? 0), 0);
        const valid = Number.isFinite(total) && total > 0 && rows.every((r) => r.value == null || Number.isFinite(r.value) && r.value >= 0);
        return rows.map((row) => valid && row.value != null ? row.value / total * 100 : null);
    }
    const api = { clone, id, settings, definition, widget, overlap, place, append, previewLayout, resolve, variation, percentageShares };
    if (typeof module === 'object' && module.exports) module.exports = api;
    else root.EnergyDashboardModel = api;
})(typeof window === 'undefined' ? globalThis : window);
