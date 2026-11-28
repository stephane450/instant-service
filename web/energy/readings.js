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
/* Contrôleur de l'onglet Données. Les valeurs affichées sont les relevés bruts.
 * Les réponses anciennes sont ignorées dès que la sélection ou les filtres changent. */
(function () {
    'use strict';
    const api = window.EnergyReadingsApi;
    const byId = id => document.getElementById(id);
    const meter = byId('readingsMeter');
    const status = byId('readingsStatus');
    const body = byId('readingsBody');
    const report = byId('readingsReport');
    // Les résultats sont chargés une seule fois, mais le DOM reste borné à une page.
    const pageSize = 250;
    let readings = [];
    let page = 0;
    let generation = 0;
    let loadingMeters = false;
    let validatedImport = null;
    let importing = false;
    let permissions = { can_import: false, can_edit: false };
    let selectedLabel = '';
    const manage = window.EnergyReadingsManage?.create(api, {
        meter: () => meter.value,
        meterLabel: () => selectedLabel || meter.value,
        message: message => { status.textContent = message; },
        refresh: () => consult(true),
        busy: value => setImportBusy(value),
    });
    const picker = window.EnergyReadingsPicker.create(selected => {
        meter.value = selected.id;
        selectedLabel = selected.name;
        invalidate();
    });
    const editor = window.EnergyReadingsEditor.create(api, async result => {
        await consult(true);
        status.textContent = result.message;
    });
    byId('readingsApply').disabled = true;
    function setImportBusy(busy) {
        importing = busy;
        manage?.setBusy(busy);
        ['readingsMeter', 'readingsFrom', 'readingsTo', 'readingsLimit', 'readingsCsv',
            'readingsCsvFile', 'readingsPreview', 'readingsConsult', 'readingsChooseMeter'].forEach(id => { byId(id).disabled = busy; });
        byId('readingsApply').disabled = busy || !permissions.can_import || !validatedImport;
        byId('readingsApply').textContent = busy ? 'Import en cours…' : 'Importer dans QuestDB';
    }
    function cell(row, text) {
        const td = document.createElement('td');
        td.textContent = text;
        row.append(td);
    }
    function renderPage() {
        body.replaceChildren();
        const start = page * pageSize;
        const fragment = document.createDocumentFragment();
        for (const point of readings.slice(start, start + pageSize)) {
            const row = document.createElement('tr');
            // Date seul perdrait la précision microseconde de QuestDB.
            const iso = new Date(Math.floor(point.timestamp_us / 1000)).toISOString();
            cell(row, iso.replace(/\.\d{3}Z$/, `.${String(point.timestamp_us % 1000000).padStart(6, '0')}Z`));
            cell(row, String(Object.values(point.value)[0]));
            cell(row, point.quality);
            if (permissions.can_edit) {
                const actions = document.createElement('td');
                const button = document.createElement('button');
                button.type = 'button'; button.className = 'btn btn-secondary';
                button.textContent = 'Modifier';
                button.disabled = !Number.isSafeInteger(point.timestamp_us)
                    || ('Int' in point.value && !Number.isSafeInteger(point.value.Int));
                button.addEventListener('click', () => editor.open(meter.value, selectedLabel, point));
                actions.append(button); row.append(actions);
            }
            fragment.append(row);
        }
        body.append(fragment);
        byId('readingsPagination').hidden = readings.length === 0;
        byId('readingsPrevious').disabled = page === 0;
        byId('readingsNext').disabled = start + pageSize >= readings.length;
        byId('readingsPageInfo').textContent = readings.length
            ? `${start + 1}–${Math.min(start + pageSize, readings.length)} sur ${readings.length} relevés · Page ${page + 1}/${Math.ceil(readings.length / pageSize)}`
            : '';
        if (!readings.length) {
            const row = document.createElement('tr');
            const empty = document.createElement('td');
            empty.colSpan = permissions.can_edit ? 4 : 3;
            empty.className = 'meter-filter-empty';
            empty.textContent = 'Aucun relevé pour cette période.';
            row.append(empty);
            body.append(row);
        }
    }
    byId('readingsPrevious').addEventListener('click', () => {
        if (page > 0) { page--; renderPage(); }
    });
    byId('readingsNext').addEventListener('click', () => {
        if ((page + 1) * pageSize < readings.length) { page++; renderPage(); }
    });
    function invalidate() {
        manage?.invalidate();
        generation++;
        validatedImport = null;
        byId('readingsApply').disabled = true;
        readings = [];
        page = 0;
        byId('readingsPagination').hidden = true;
        byId('readingsExport').hidden = true;
        byId('readingsExport').removeAttribute('href');
        body.replaceChildren();
        report.replaceChildren();
        status.textContent = '';
    }
    ['readingsMeter', 'readingsFrom', 'readingsTo', 'readingsLimit', 'readingsCsv'].forEach(id => {
        byId(id).addEventListener('input', invalidate);
    });
    // Réutiliser directement un export, sans copier-coller son contenu manuellement.
    byId('readingsCsvFile').addEventListener('change', async event => {
        invalidate();
        const token = generation;
        const file = event.target.files[0];
        if (!file) return;
        byId('readingsCsv').value = '';
        if (file.size > 32 * 1024 * 1024) {
            status.textContent = 'Fichier limité à 32 Mio.';
            return;
        }
        status.textContent = 'Lecture du fichier…';
        try {
            const text = await file.text();
            if (token !== generation) return;
            byId('readingsCsv').value = text;
            status.textContent = 'Fichier chargé. Cliquez sur Valider et prévisualiser.';
        } catch (error) {
            if (token === generation) status.textContent = `Lecture du fichier impossible : ${error.message}`;
        }
    });
    function localDate(date) {
        return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
    }
    byId('readingsTo').value = localDate(new Date());
    byId('readingsFrom').value = localDate(new Date(Date.now() - 86400000));

    // Recharger les compteurs à chaque ouverture pour suivre les modifications de configuration.
    document.querySelector('[data-tab="readings"]').addEventListener('click', async () => {
        if (loadingMeters || importing) return;
        loadingMeters = true;
        meter.disabled = true;
        byId('readingsChooseMeter').disabled = true;
        permissions = { can_import: false, can_edit: false };
        manage?.setPermissions(permissions);
        byId('readingsImport').hidden = true;
        byId('readingsEditHeading').hidden = true;
        const previous = meter.value;
        invalidate();
        const token = generation;
        try {
            const [meters, rights] = await Promise.all([api.meters(), api.permissions()]);
            permissions = { can_import: rights.can_import === true, can_edit: rights.can_edit === true };
            manage?.setPermissions(permissions);
            byId('readingsImport').hidden = !permissions.can_import;
            byId('readingsEditHeading').hidden = !permissions.can_edit;
            byId('readingsPermissionHint').textContent = !permissions.can_import && !permissions.can_edit
                ? 'Consultation seule : votre profil ne permet ni l’import CSV ni la correction des relevés.' : '';
            const selected = picker.setMeters(meters, previous);
            meter.value = selected?.id || '';
            selectedLabel = selected?.name || '';
            if (!meters.some(item => !item.kind.Estimated)) status.textContent = 'Aucun compteur avec série mesurée.';
        } catch (error) { if (token === generation) status.textContent = error.message; }
        finally { loadingMeters = false; meter.disabled = importing; byId('readingsChooseMeter').disabled = importing; }
    });
    byId('readingsForm').addEventListener('submit', async event => {
        event.preventDefault();
        if (importing) return;
        await consult(false);
    });
    async function consult(preserve) {
        // Une mutation recharge les filtres courants sans vider le DOM : le
        // tableau reste lisible pendant la requête et en cas d'échec de lecture.
        if (!preserve) invalidate();
        else {
            generation++;
            validatedImport = null;
            byId('readingsApply').disabled = true;
            manage?.invalidate();
        }
        const token = generation;
        if (!meter.value) { status.textContent = 'Sélectionnez un compteur.'; return false; }
        const from = new Date(byId('readingsFrom').value).getTime();
        const to = new Date(byId('readingsTo').value).getTime();
        if (!Number.isFinite(from) || !Number.isFinite(to) || from > to) {
            status.textContent = 'Période invalide.'; return false;
        }
        // Capturer les critères consultés, pour que l'export corresponde au tableau.
        const meterId = meter.value;
        status.textContent = 'Chargement…';
        try {
            const result = await api.list(meterId, { from, to, limit: byId('readingsLimit').value });
            if (token !== generation) return;
            readings = result.readings;
            page = preserve ? Math.min(page, Math.max(0, Math.ceil(readings.length / pageSize) - 1)) : 0;
            renderPage();
            // Le téléchargement natif reçoit le flux CSV sans créer un Blob en mémoire.
            byId('readingsExport').href = api.exportUrl(meterId, { from, to });
            byId('readingsExport').hidden = false;
            status.textContent = `${result.readings.length} relevé(s), du plus récent au plus ancien.`
                + (result.truncated ? ' Liste tronquée : augmentez le maximum de relevés (jusqu’à 100 000) ou réduisez la période.' : '');
            return true;
        } catch (error) {
            if (token === generation) status.textContent = error.message;
            return false;
        }
    }
    byId('readingsPreview').addEventListener('click', async () => {
        if (importing || !permissions.can_import) return;
        invalidate();
        const token = generation;
        if (!meter.value) { status.textContent = 'Sélectionnez un compteur.'; return; }
        const snapshot = { meterId: meter.value, csv: byId('readingsCsv').value };
        status.textContent = 'Validation…';
        try {
            const result = await api.preview(snapshot.meterId, snapshot.csv);
            if (token !== generation) return;
            if (result.valid) {
                validatedImport = snapshot;
                byId('readingsApply').disabled = false;
            }
            status.textContent = result.valid
                ? `${result.rows.length} relevé(s) valide(s) dans le fichier. Aucune écriture effectuée.`
                : 'Le fichier contient des erreurs. Aucune écriture effectuée.';
            const lines = result.diagnostics.map(item => `Ligne ${item.line} : ${item.message}`);
            // Borner aussi le rendu de la prévisualisation ; le serveur valide toutes les lignes.
            lines.push(...result.rows.slice(0, 20).map(item => `Ligne ${item.line} : ${item.timestamp_us} µs UTC → ${JSON.stringify(Object.values(item.value)[0])} (${Object.keys(item.value)[0]}, ${item.quality})`));
            if (result.rows.length > 20) lines.push('Aperçu limité aux 20 premiers relevés valides.');
            report.textContent = lines.join('\n');
        } catch (error) { if (token === generation) status.textContent = error.message; }
    });
    byId('readingsApply').addEventListener('click', async () => {
        if (importing || !permissions.can_import || !validatedImport) return;
        const snapshot = validatedImport;
        // Refuser une modification programmée qui n'aurait pas émis d'événement input.
        if (snapshot.meterId !== meter.value || snapshot.csv !== byId('readingsCsv').value) {
            invalidate();
            status.textContent = 'Validez à nouveau le fichier et le compteur avant l’import.';
            return;
        }
        setImportBusy(true);
        status.textContent = 'Écriture dans QuestDB…';
        try {
            const result = await api.apply(snapshot.meterId, snapshot.csv);
            invalidate();
            status.textContent = result.state === 'committed'
                ? `${result.inserted} relevé(s) inséré(s), ${result.skipped} déjà présent(s). ${result.message}`
                : result.message;
            report.textContent = result.diagnostics.map(item => `Ligne ${item.line} : ${item.message}`).join('\n');
        } catch (error) {
            invalidate();
            status.textContent = error.status
                ? error.message
                : 'Réponse de l’import non reçue. Vérifiez les relevés avant toute nouvelle tentative ; aucune relance automatique.';
        } finally { setImportBusy(false); }
    });
}());
