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
/* Conversion des chemins : le format de transport conserve le type des clés de map. */
(function (root) {
    'use strict';

    /** Identifiant stable d’une branche, sans ambiguïté sur les points dans les noms. */
    function key(path) {
        return JSON.stringify(path);
    }

    /** Libellé de lecture ; ce texte ne doit pas être réinterprété comme chemin API. */
    function displayPath(path) {
        return path.map((part, index) => {
            if (part.startsWith('s:')) return `[${JSON.stringify(part.slice(2))}]`;
            if (part.startsWith('i:')) return `[${part.slice(2)}]`;
            if (/^\d+$/.test(part)) return `[${part}]`;
            return `${index ? '.' : ''}${part}`;
        }).join('');
    }

    const api = { key, displayPath };
    root.ContextDebugPaths = api;
    if (typeof module !== 'undefined') module.exports = api;
})(typeof window !== 'undefined' ? window : globalThis);
