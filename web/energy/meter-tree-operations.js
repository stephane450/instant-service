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
/* Transactions de l’arbre : seules les colonnes modifiées sont transmises au
 * moteur CSV. Le serveur reste responsable des droits et de la validation finale. */
(function (root) {
    'use strict';
    const editable = new Set(['parent_meter_id', 'usage_ids', 'location_id', 'enabled']);
    const equal = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
    function moveRoots(meters, ids, parentId) {
        const byId = new Map(meters.map(m => [m.id, m]));
        const chosen = new Set(ids);
        if (!chosen.size) throw new Error('EMPTY_SELECTION');
        if (parentId && !byId.has(parentId)) throw new Error('REFERENCE_UNKNOWN');
        for (const id of chosen) if (!byId.has(id)) throw new Error('REFERENCE_UNKNOWN');
        // Écarter les descendants déjà déplacés avec une branche sélectionnée.
        const roots = [...chosen].filter(id => {
            const seen = new Set([id]); let parent = byId.get(id).parent_meter_id;
            while (parent && !seen.has(parent)) {
                if (chosen.has(parent)) return false;
                seen.add(parent); parent = byId.get(parent)?.parent_meter_id;
            }
            return true;
        });
        let cursor = parentId; const seen = new Set();
        while (cursor && !seen.has(cursor)) {
            if (chosen.has(cursor)) throw new Error('PARENT_CYCLE');
            seen.add(cursor); cursor = byId.get(cursor)?.parent_meter_id;
        }
        return roots;
    }
    function encode(patches, stringify) {
        const fields = [...new Set(patches.flatMap(p => Object.keys(p.values)))];
        if (!patches.length || fields.some(field => !editable.has(field))) throw new Error('INVALID_PATCH');
        // Toutes les lignes portent les mêmes colonnes pour éviter tout effacement implicite.
        if (patches.some(p => fields.some(field => !Object.hasOwn(p.values, field)))) throw new Error('INVALID_PATCH');
        return stringify([['id', ...fields], ...patches.map(p => [p.id, ...fields.map(field => field === 'usage_ids' ? p.values[field].join('|') : p.values[field] ?? '')])]);
    }
    function create({ getMeters, stringify, request, reload, notify }) {
        let busy = false, undo = null;
        const state = () => ({ busy, canUndo: !!undo });
        async function execute(patches) {
            if (busy) return;
            busy = true; notify(state(), 'saving');
            let committed = false;
            try {
                const csv = encode(patches, stringify);
                const before = new Map(getMeters().map(m => [m.id, m]));
                const preview = await request('preview', { csv });
                if (!preview.valid) throw new Error(preview.diagnostics.filter(d => d.level === 'error').map(d => `${d.code}: ${d.message}`).join('\n'));
                for (const change of preview.changes) {
                    const patch = patches.find(p => p.id === change.after.id);
                    if (!change.before || !before.has(change.after.id) || Object.keys(patch.values).some(field => !equal(change.before[field], before.get(change.after.id)[field]))) throw new Error('PREVIEW_STALE');
                }
                const result = await request('apply', { csv, expected_revision: preview.revision });
                if (!result.valid) throw new Error(result.diagnostics.filter(d => d.level === 'error').map(d => `${d.code}: ${d.message}`).join('\n'));
                committed = true;
                const changed = result.changes.filter(c => c.action !== 'unchanged');
                if (changed.length) {
                    undo = null;
                    // Préparer l’inverse sans écriture. Sa révision protège l’annulation
                    // d’une modification ultérieure, même faite dans une autre fenêtre.
                    const reverse = changed.map(change => ({ id: change.after.id, values: Object.fromEntries(Object.keys(patches.find(p => p.id === change.after.id).values).map(field => [field, change.before[field]])) }));
                    try {
                        const reverseCsv = encode(reverse, stringify);
                        const inverse = await request('preview', { csv: reverseCsv });
                        if (inverse.valid && inverse.changes.every(change => {
                            const after = changed.find(c => c.after.id === change.after.id)?.after;
                            return after && Object.keys(reverse.find(p => p.id === change.after.id).values).every(field => equal(change.before?.[field], after[field]));
                        })) undo = { csv: reverseCsv, revision: inverse.revision };
                    } catch (_) { /* La sauvegarde réussie reste distincte d’une annulation indisponible. */ }
                }
                await reload(); notify(state(), changed.length ? 'saved' : 'unchanged');
            } catch (error) {
                notify(state(), committed ? 'savedReloadFailed' : 'error', error.message);
                if (!committed) await reload().catch(() => {});
            } finally { busy = false; notify(state()); }
        }
        return {
            state,
            execute,
            async move(ids, parentId) {
                try { await execute(moveRoots(getMeters(), ids, parentId).map(id => ({ id, values: { parent_meter_id: parentId || null } }))); }
                catch (error) { notify(state(), 'error', error.message); }
            },
            async undo() {
                if (busy || !undo) return;
                busy = true; notify(state(), 'saving');
                let committed = false;
                try {
                    const result = await request('apply', { csv: undo.csv, expected_revision: undo.revision });
                    if (!result.valid) throw new Error(result.diagnostics.filter(d => d.level === 'error').map(d => d.message).join('\n'));
                    committed = true; undo = null; await reload(); notify(state(), 'undone');
                } catch (error) {
                    undo = null; notify(state(), committed ? 'savedReloadFailed' : 'error', error.message);
                    if (!committed) await reload().catch(() => {});
                }
                finally { busy = false; notify(state()); }
            },
        };
    }
    const api = { moveRoots, encode, create };
    if (typeof module !== 'undefined') module.exports = api;
    else root.InstantServiceMeterTreeOperations = api;
})(typeof window === 'undefined' ? globalThis : window);
