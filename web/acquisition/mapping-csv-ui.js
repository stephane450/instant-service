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
/* Contrôleur des échanges tabulaires : un aperçu figé précède toute mutation.
 * Mode, périmètre, fichier ou texte modifiés invalident cet aperçu. */
(function () {
    'use strict';
    window.MappingCsvUi = { bind({ workspace, getConnections, getVisible, render, inferType, tr }) {
        const csv = window.MappingCsv;
        const get = id => document.getElementById(id);
        let preview = null, previewBase = '', fileRead = 0, reading = false;
        let selectedFileName = '';
        function updateFileName() {
            get('mappingImportFileName').textContent = selectedFileName
                ? tr('acquisition.csv.selectedFile', 'Fichier sélectionné : {name}', { name: selectedFileName })
                : tr('acquisition.csv.noFile', 'Aucun fichier sélectionné');
        }
        // Le bouton natif dépend de la langue du navigateur. Un bouton applicatif
        // garde le style et la langue de la page, tout en ouvrant le sélecteur système.
        get('chooseImportFileBtn').addEventListener('click', () => get('mappingImportFile').click());
        window.addEventListener('instantservice:languagechange', updateFileName);
        updateFileName();
        if (window.InstantServiceI18n) window.InstantServiceI18n.ready.then(updateFileName);
        const invalidate = () => {
            preview = null;
            get('confirmImportBtn').disabled = true;
            get('mappingImportPreview').textContent = '';
            get('mappingImportSample').textContent = '';
            get('mappingImportError').textContent = '';
        };
        function download(name, points) {
            const url = URL.createObjectURL(new Blob(['\uFEFF', csv.stringify(points)], { type: 'text/csv;charset=utf-8' }));
            const anchor = document.createElement('a');
            anchor.href = url; anchor.download = name;
            document.body.appendChild(anchor); anchor.click(); anchor.remove();
            setTimeout(() => URL.revokeObjectURL(url), 1000);
        }
        get('templateMappingsBtn').addEventListener('click', () => download('acquisition-modele.csv', [{
            id: '', connection_id: getConnections()[0]?.id || 'equipement', context_path: 'sensors.temperature',
            address: 'ADRESSE_A_ADAPTER', direction: 'read', deadband: 0, io_type: null,
            description: 'Exemple : adapter le chemin et l’adresse au protocole', scaling: null,
        }]));
        get('exportMappingsBtn').addEventListener('click', () => download('acquisition.csv', get('mappingExportScope').value === 'filtered' ? getVisible() : workspace.points));
        get('copyMappingsBtn').addEventListener('click', async () => {
            try {
                await navigator.clipboard.writeText(csv.stringify(get('mappingExportScope').value === 'filtered' ? getVisible() : workspace.points, '\t'));
                get('mappingTransferStatus').textContent = tr('acquisition.csv.copied', 'Tableau copié avec ses en-têtes.');
            } catch (_) {
                get('mappingTransferStatus').textContent = tr('acquisition.csv.copyFailed', 'Copie indisponible. Utilisez l’export CSV.');
            }
        });
        function openImport(focusText) {
            fileRead++; reading = false; get('previewImportBtn').disabled = false;
            invalidate();
            const scope = get('mappingImportScope');
            scope.innerHTML = '';
            for (const connection of [{ id: '', name: tr('acquisition.csv.project', 'Tout le projet') }, ...getConnections()]) {
                const option = document.createElement('option'); option.value = connection.id;
                option.textContent = connection.id ? `${connection.name} (${connection.id})` : connection.name;
                scope.appendChild(option);
            }
            // Le périmètre est toujours explicite et indépendant des filtres de grille.
            scope.value = '';
            get('mappingImportMode').value = 'update';
            get('mappingImportDialog').classList.add('show');
            if (focusText) get('mappingImportText').focus();
        }
        get('importMappingsBtn').addEventListener('click', () => openImport(false));
        get('pasteMappingsBtn').addEventListener('click', () => openImport(true));
        get('cancelImportBtn').addEventListener('click', () => {
            fileRead++; reading = false; get('previewImportBtn').disabled = false;
            get('mappingImportDialog').classList.remove('show');
        });
        ['mappingImportText', 'mappingImportMode', 'mappingImportScope'].forEach(id => get(id).addEventListener(id === 'mappingImportText' ? 'input' : 'change', () => { fileRead++; reading = false; get('previewImportBtn').disabled = false; invalidate(); }));
        get('mappingImportFile').addEventListener('change', async () => {
            invalidate();
            const generation = ++fileRead;
            const file = get('mappingImportFile').files[0];
            selectedFileName = file ? file.name : '';
            updateFileName();
            if (!file) return;
            reading = true; get('previewImportBtn').disabled = true;
            try {
                const text = await file.text();
                if (generation === fileRead) { invalidate(); get('mappingImportText').value = text; }
            } catch (_) { if (generation === fileRead) get('mappingImportError').textContent = tr('acquisition.csv.readFailed', 'Impossible de lire le fichier.'); }
            finally { if (generation === fileRead) { reading = false; get('previewImportBtn').disabled = false; } }
        });
        get('previewImportBtn').addEventListener('click', () => {
            if (reading) return;
            invalidate();
            try {
                const result = csv.parse(get('mappingImportText').value);
                if (result.errors.length) {
                    get('mappingImportError').textContent = result.errors.join('\n');
                    return;
                }
                const points = result.points.map(p => ({ ...p, io_type: inferType(p.context_path) || p.io_type || null }));
                preview = csv.prepare(workspace.points, points, get('mappingImportMode').value,
                    get('mappingImportScope').value, getConnections().map(c => c.id), () => window.crypto.randomUUID());
                previewBase = JSON.stringify(workspace.points);
                get('mappingImportSample').textContent = csv.stringify(points.slice(0, 10), '\t');
                const scope = get('mappingImportScope').value || tr('acquisition.csv.project', 'Tout le projet');
                const mode = get('mappingImportMode').value === 'replace' ? tr('acquisition.csv.replace', 'Remplacer') : tr('acquisition.csv.update', 'Mettre à jour et ajouter');
                get('mappingImportPreview').textContent = `${mode} · ${scope}\n` + tr('acquisition.batch.summary', '{added} ajout(s), {changed} modification(s), {removed} suppression(s)', preview.count);
                get('confirmImportBtn').disabled = false;
            } catch (error) { get('mappingImportError').textContent = error.message; }
        });
        get('confirmImportBtn').addEventListener('click', () => {
            if (!preview) return;
            if (previewBase !== JSON.stringify(workspace.points)) {
                invalidate();
                get('mappingImportError').textContent = tr('acquisition.csv.stale', 'Le brouillon a changé. Recalculez l’aperçu.');
                return;
            }
            workspace.points = preview.points;
            invalidate();
            get('mappingImportDialog').classList.remove('show');
            render();
        });
    } };
})();
