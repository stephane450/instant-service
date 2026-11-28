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
/* Présentation des valeurs : les unités proviennent du backend, jamais d’une heuristique sur les entiers. */
(function (root) {
    'use strict';

    /** Les dates utilisent le fuseau du navigateur ; les six chiffres de microsecondes restent visibles. */
    function formatValue(node, tr, locale, timeZone) {
        if (node.value_unread) return { text: '—', raw: null };
        if (!node.error && node.value_format === 'collection_size' && Number.isSafeInteger(node.value)) {
            return { text: tr(node.value === 0 ? 'emptyCollection' : 'collectionSize', { count: node.value }), raw: null };
        }
        const fallback = {
            text: node.error || (node.value === null ? (node.field_type === 'Null' ? 'null' : '—') : JSON.stringify(node.value)),
            raw: null,
        };
        if (node.error || node.value_format !== 'unix_microseconds' || !Number.isSafeInteger(node.value) || node.value < 0) {
            return fallback;
        }
        const raw = `${node.value} µs Unix`;
        if (node.value === 0) return { text: tr('notReceived'), raw };
        const date = new Date(Math.floor(node.value / 1000));
        if (Number.isNaN(date.getTime())) return fallback;
        const formatter = new Intl.DateTimeFormat(locale || undefined, {
            year: 'numeric', month: '2-digit', day: '2-digit',
            hour: '2-digit', minute: '2-digit', second: '2-digit',
            fractionalSecondDigits: 3, hourCycle: 'h23', timeZoneName: 'shortOffset',
            ...(timeZone ? { timeZone } : {}),
        });
        const fraction = String(node.value % 1_000_000).padStart(6, '0');
        const text = formatter.formatToParts(date).map(part =>
            part.type === 'fractionalSecond' ? fraction : part.value).join('');
        return { text, raw };
    }

    root.ContextDebugValues = { formatValue };
    if (typeof module !== 'undefined') module.exports = root.ContextDebugValues;
})(typeof window !== 'undefined' ? window : globalThis);
