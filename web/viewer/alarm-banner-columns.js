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
/* Définition et formats des colonnes partagés par le designer et le synoptique. */
(function (root) {
    'use strict';

    const dateFormats = [
        ['dateTime', 'Date et heure'],
        ['date', 'Date seule'],
        ['time', 'Heure seule'],
        ['iso', 'ISO 8601 (UTC)'],
    ];
    const definitions = new Map([
        ['state', { label: 'État', visible: true }],
        ['label', { label: 'Alarme', visible: true }],
        ['severity', { label: 'Gravité', visible: true }],
        ['priority', { label: 'Priorité', visible: true, formats: [['raw', 'Entier brut'], ['localized', 'Entier localisé']] }],
        ['path', { label: 'Chemin', visible: true, formats: [['full', 'Chemin complet'], ['name', 'Nom de l’alarme']] }],
        ['acknowledge', { label: 'Acquitter', visible: true }],
        ['activated_at', { label: 'Déclenchement', formats: dateFormats }],
        ['cleared_at', { label: 'Disparition', formats: dateFormats }],
        ['acknowledged_at', { label: 'Acquittement', formats: dateFormats }],
        ['timestamp', { label: 'Dernier changement', formats: dateFormats }],
        ['acknowledged_by', { label: 'Acquittée par' }],
    ]);

    // Les anciennes vues héritent des colonnes par défaut. Une vue enregistrée garde son ordre.
    function normalize(saved) {
        const columns = new Map();
        for (const item of Array.isArray(saved) ? saved : []) {
            const definition = definitions.get(item?.id);
            if (!definition || columns.has(item.id)) continue;
            const column = { id: item.id, visible: item.visible !== false };
            if (typeof item.title === 'string' && item.title.trim()) column.title = item.title.trim();
            if (Number.isSafeInteger(item.widthPx) && item.widthPx > 0) column.widthPx = item.widthPx;
            if (definition.formats) {
                column.format = definition.formats.some(([format]) => format === item.format)
                    ? item.format : definition.formats[0][0];
            }
            columns.set(item.id, column);
        }
        for (const [id, definition] of definitions) {
            if (columns.has(id)) continue;
            const column = { id, visible: Boolean(definition.visible) };
            if (definition.formats) column.format = definition.formats[0][0];
            columns.set(id, column);
        }
        const result = [...columns.values()];
        if (!result.some(column => column.visible)) result[0].visible = true;
        return result;
    }

    function createFormatter(column, locale) {
        const { id, format } = column;
        if (definitions.get(id)?.formats === dateFormats) {
            const options = {
                dateTime: { dateStyle: 'short', timeStyle: 'medium' },
                date: { dateStyle: 'short' },
                time: { timeStyle: 'medium' },
            }[format];
            const formatter = options && new Intl.DateTimeFormat(locale, options);
            return ({ alarm }) => {
                const timestamp = alarm[id];
                if (!Number.isFinite(timestamp) || timestamp <= 0) return '—';
                // Le registre fournit des microsecondes Unix et Date attend des millisecondes.
                const date = new Date(Math.floor(timestamp / 1000));
                if (Number.isNaN(date.getTime())) return '—';
                return formatter ? formatter.format(date) : date.toISOString();
            };
        }
        if (id === 'priority' && format === 'localized') {
            const formatter = new Intl.NumberFormat(locale, { maximumFractionDigits: 0 });
            return ({ alarm }) => formatter.format(alarm.priority);
        }
        if (id === 'path') return ({ alarm, path }) => format === 'name' ? alarm.path.at(-1).replace(/^[si]:/, '') : path;
        if (id === 'label') return ({ alarm }) => alarm.display_label;
        return ({ alarm }) => alarm[id] ?? '—';
    }

    const api = { definitions, normalize, createFormatter };
    if (typeof module !== 'undefined' && module.exports) module.exports = api;
    else root.AlarmBannerColumns = api;
})(typeof window !== 'undefined' ? window : globalThis);
