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
/* État de travail indépendant du DOM et des protocoles. Les identifiants restent
 * stables pendant l'édition ; le serveur contrôle le snapshot avant application. */
(function (root) {
    'use strict';
    const clone = value => JSON.parse(JSON.stringify(value));
    class MappingWorkspace {
        constructor() { this.reset([]); }
        reset(points) { this.baseline = clone(points); this.points = clone(points); }
        get dirty() { return JSON.stringify(this.baseline) !== JSON.stringify(this.points); }
        summary() {
            const old = new Map(this.baseline.map(p => [p.id, JSON.stringify(p)]));
            const ids = new Set(this.points.map(p => p.id));
            return {
                added: this.points.filter(p => !old.has(p.id)).length,
                changed: this.points.filter(p => old.has(p.id) && old.get(p.id) !== JSON.stringify(p)).length,
                removed: this.baseline.filter(p => !ids.has(p.id)).length,
            };
        }
        add(point) {
            const created = { ...clone(point), id: root.crypto.randomUUID() };
            this.points.push(created);
            return created;
        }
        remove(id) { this.points = this.points.filter(p => p.id !== id); }

    }
    root.MappingWorkspace = MappingWorkspace;
    if (typeof module !== 'undefined') module.exports = MappingWorkspace;
})(typeof window === 'undefined' ? globalThis : window);
