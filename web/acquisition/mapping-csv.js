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
/* Contrat tabulaire unique pour modèle, CSV et presse-papiers. Ce module reste
 * indépendant du DOM ; préparer un import ne modifie jamais le brouillon. */
(function (root) {
    'use strict';
    const columns = ['id', 'connection_id', 'context_path', 'address', 'direction', 'deadband', 'io_type', 'description',
        'scaling_enabled', 'raw_min', 'raw_max', 'eng_min', 'eng_max', 'clamp'];
    const required = ['connection_id', 'context_path', 'address'];
    function cells(point) {
        return columns.map(key => {
            if (key === 'scaling_enabled') return point.scaling ? String(point.scaling.enabled) : '';
            if (['raw_min', 'raw_max', 'eng_min', 'eng_max', 'clamp'].includes(key)) return point.scaling?.[key] ?? '';
            return point[key] ?? '';
        });
    }
    function stringify(points, separator = ';') {
        const quote = value => {
            const text = String(value);
            return /["\r\n;,\t]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
        };
        return [columns, ...points.map(cells)].map(row => row.map(quote).join(separator)).join('\r\n') + '\r\n';
    }
    // Séparateur détecté sur l'en-tête ; guillemets doublés et retours à la ligne
    // à l'intérieur d'une cellule sont préservés (CSV et tableaux copiés d'Excel).
    function read(text) {
        text = text.replace(/^\uFEFF/, '');
        const first = text.split(/\r?\n/, 1)[0];
        const separator = [';', ',', '\t'].sort((a, b) => first.split(b).length - first.split(a).length)[0];
        const rows = []; let row = [], cell = '', quoted = false, closed = false;
        const endCell = () => { row.push(cell); cell = ''; closed = false; };
        const endRow = () => { endCell(); if (row.some(v => v.trim())) rows.push(row); row = []; };
        for (let i = 0; i < text.length; i++) {
            const char = text[i];
            if (quoted) {
                if (char === '"' && text[i + 1] === '"') { cell += '"'; i++; }
                else if (char === '"') { quoted = false; closed = true; }
                else cell += char;
            } else if (char === separator) endCell();
            else if (char === '\n' || char === '\r') { if (char === '\r' && text[i + 1] === '\n') i++; endRow(); }
            else if (char === '"' && !cell && !closed) quoted = true;
            else if (closed || char === '"') throw new Error('Guillemets CSV invalides');
            else cell += char;
        }
        if (quoted) throw new Error('Cellule CSV non terminée');
        if (cell || row.length || closed) endRow();
        return rows;
    }
    function parse(text) {
        const rows = read(text);
        if (!rows.length) throw new Error('Le fichier est vide');
        const headers = rows.shift().map(v => v.trim());
        if (new Set(headers).size !== headers.length || headers.some(h => !columns.includes(h))) throw new Error('Colonnes inconnues ou dupliquées');
        if (required.some(h => !headers.includes(h))) throw new Error(`Colonnes requises : ${required.join(', ')}`);
        const errors = [], points = [], ids = new Set();
        rows.forEach((row, index) => {
            try {
                if (row.length !== headers.length) throw new Error('Nombre de colonnes incorrect');
                const values = Object.fromEntries(headers.map((h, i) => [h, row[i]]));
                const number = (key, fallback) => {
                    const raw = values[key]?.trim();
                    const value = raw ? Number(raw.replace(',', '.')) : fallback;
                    if (!Number.isFinite(value)) throw new Error(`${key} : nombre requis`);
                    return value;
                };
                const boolean = key => {
                    const value = (values[key] || '').trim().toLowerCase();
                    if (!['', 'true', 'false', '1', '0'].includes(value)) throw new Error(`${key} : true ou false attendu`);
                    return value === 'true' || value === '1';
                };
                const point = { id: (values.id || '').trim(), connection_id: values.connection_id.trim(),
                    context_path: values.context_path.trim(), address: values.address.trim(), direction: values.direction?.trim() || 'read',
                    deadband: number('deadband', 0), io_type: values.io_type?.trim() || null, description: values.description || null, scaling: null };
                if (required.some(k => !point[k])) throw new Error('Connexion, chemin et adresse requis');
                if (!['read', 'write', 'bidirectional'].includes(point.direction)) throw new Error('Direction invalide');
                if (point.deadband < 0) throw new Error('Deadband négatif');
                if (point.io_type && !['int', 'float', 'string', 'bool'].includes(point.io_type)) throw new Error('Type IO invalide');
                if (point.id && ids.has(point.id)) throw new Error(`Identifiant dupliqué : ${point.id}`);
                if (point.id) ids.add(point.id);
                // Un scaling désactivé mais présent doit survivre à un aller-retour.
                if (values.scaling_enabled?.trim()) {
                    point.scaling = { enabled: boolean('scaling_enabled'), raw_min: number('raw_min', NaN), raw_max: number('raw_max', NaN),
                        eng_min: number('eng_min', NaN), eng_max: number('eng_max', NaN), clamp: boolean('clamp') };
                    if (point.scaling.enabled && (point.scaling.raw_min === point.scaling.raw_max || point.scaling.eng_min === point.scaling.eng_max)) throw new Error('Bornes de scaling identiques');
                }
                points.push(point);
            } catch (error) { errors.push(`Ligne ${index + 2} : ${error.message}`); }
        });
        return { points, errors };
    }
    function prepare(current, imported, mode, scope, connectionIds, createId) {
        if (!['update', 'replace'].includes(mode)) throw new Error('Mode d’import invalide');
        if (scope && !connectionIds.includes(scope)) throw new Error('Périmètre inconnu');
        const existing = new Map(current.map(p => [p.id, p]));
        const seen = new Set();
        const points = imported.map(p => {
            if (!connectionIds.includes(p.connection_id)) throw new Error(`Connexion inconnue : ${p.connection_id}`);
            if (scope && p.connection_id !== scope) throw new Error(`Point hors périmètre : ${p.context_path}`);
            if (scope && p.id && existing.has(p.id) && existing.get(p.id).connection_id !== scope) throw new Error(`Identifiant hors périmètre : ${p.id}`);
            const id = p.id || createId();
            if (seen.has(id)) throw new Error(`Identifiant dupliqué : ${id}`);
            seen.add(id);
            const importedPoint = { ...p, id };
            // Un export réimporté sans changement doit rester un vrai no-op,
            // malgré l'ordre des propriétés et les champs optionnels absents.
            const old = existing.get(id);
            return old && JSON.stringify(cells(old)) === JSON.stringify(cells(importedPoint)) ? old : importedPoint;
        });
        const retained = current.filter(p => !seen.has(p.id) && (mode === 'update' || (scope && p.connection_id !== scope)));
        const replacements = new Map(points.map(p => [p.id, p]));
        const next = mode === 'update'
            ? [...current.map(p => replacements.get(p.id) || p), ...points.filter(p => !existing.has(p.id))]
            : [...retained, ...points];
        const nextIds = new Set(next.map(p => p.id));
        const count = { added: points.filter(p => !existing.has(p.id)).length,
            changed: points.filter(p => existing.has(p.id) && JSON.stringify(cells(existing.get(p.id))) !== JSON.stringify(cells(p))).length,
            removed: current.filter(p => !nextIds.has(p.id)).length };
        return { points: next, count };
    }
    const api = { columns, stringify, parse, prepare };
    root.MappingCsv = api;
    if (typeof module !== 'undefined') module.exports = api;
})(typeof window === 'undefined' ? globalThis : window);
