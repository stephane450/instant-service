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
(function () {
    'use strict';
    const tr = (key, fallback) => window.InstantServiceI18n?.tr(`editor.template.${key}`, {}, fallback) || fallback;

    /** This catalogue is optional: a missing designer permission must not block editing. */
    window.renderTemplateFaceplates = async function (host, templateName) {
        host.textContent = tr('loadingFaceplates', 'Chargement des faceplates…');
        try {
            const response = await fetch('/api/faceplates');
            if (response.status === 403) {
                host.textContent = tr('faceplatePermission', 'La consultation des faceplates nécessite un accès au designer ou au runtime.');
                return;
            }
            await window.checkApiResponse(response);
            const definitions = (await response.json()).filter(item => item.template === templateName);
            // Thumbnails are stored on the associated graphics, not on faceplates.
            // Keep the catalogue usable if the optional graphics request is denied.
            let graphics = [];
            if (definitions.length) {
                try {
                    const graphicsResponse = await fetch('/api/views');
                    if (graphicsResponse.ok) graphics = await graphicsResponse.json();
                } catch (_) { /* Names and links remain available. */ }
            }
            host.replaceChildren();
            if (!definitions.length) host.textContent = tr('noFaceplates', 'Aucun faceplate associé.');
            for (const definition of definitions) {
                const link = document.createElement('a');
                const graphic = graphics.find(item => item.name === definition.symbolName
                    && (item.library || 'project') === (definition.symbolLibrary || 'project'));
                if (graphic?.thumbnail) {
                    const image = document.createElement('img');
                    image.src = graphic.thumbnail;
                    image.alt = '';
                    image.loading = 'lazy';
                    image.addEventListener('error', () => image.remove());
                    link.append(image);
                }
                const label = document.createElement('span');
                label.textContent = `${definition.name} — ${definition.symbolName}`;
                link.append(label);
                link.href = `/viewer/designer.html?faceplate=${encodeURIComponent(definition.id)}`;
                link.target = '_blank';
                link.rel = 'noopener';
                host.append(link);
            }
        } catch (error) { host.textContent = `${tr('faceplateError', 'Catalogue indisponible')} : ${error.message}`; }
    };
})();
