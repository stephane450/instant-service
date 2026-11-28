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
/* Présentation du diagnostic et de la validation, séparée de l'édition.
 * Les données runtime concernent la configuration appliquée, jamais le brouillon. */
(function () {
    'use strict';
    window.AcquisitionDiagnostics = { bind({ tr, workspace, getConnectionCells, openPoint }) {
        const get = id => document.getElementById(id);
        let statuses = new Map(), connectionStatuses = [], selectedId = null, issues = [], validating = false;
        let issuePage = 0;
        const issuePageSize = 100;
        let validationState = null, validatedSnapshot = null, available = true;
        function validationSummary() {
            if (!validationState) return;
            const [key, fallback, params] = validationState;
            get('mappingValidationSummary').textContent = tr(key, fallback, params || {});
        }
        function setValidationState(key, fallback, params) { validationState = [key, fallback, params]; validationSummary(); }
        const stateLabel = state => tr(`acquisition.runtime.${state}`, ({ connected: 'Connectée', idle: 'Sans point', waiting: 'En attente', ok: 'Opérationnel', error: 'En erreur', stopped: 'Arrêté' })[state] || state);
        const fieldLabel = field => tr(`acquisition.validation.field.${field}`, ({ id: 'Identifiant', context_path: 'Chemin contexte', address: 'Adresse', connection_id: 'Connexion', deadband: 'Deadband', scaling: 'Mise à l’échelle' })[field] || field);
        function renderConnections() {
            const byId = new Map(connectionStatuses.map(s => [s.connection_id, s]));
            for (const [id, cell] of getConnectionCells()) {
                const status = byId.get(id);
                cell.innerHTML = '';
                cell.className = status ? `runtime-cell runtime-${status.state}` : 'runtime-cell';
                const label = document.createElement('strong');
                label.textContent = status ? stateLabel(status.state) : tr('acquisition.runtime.unavailable', 'État runtime indisponible');
                cell.appendChild(label);
                if (!status) continue;
                cell.className = `runtime-cell runtime-${status.state}`;
                const details = document.createElement('div');
                details.textContent = tr('acquisition.diagnostics.counts', '{errors} point(s) en erreur sur {count}', { errors: status.error_count, count: status.point_count });
                cell.appendChild(details);
                const success = document.createElement('div');
                success.textContent = status.last_success
                    ? tr('acquisition.runtime.lastSuccess', 'Dernier succès : {time}', { time: new Date(status.last_success).toLocaleString() })
                    : tr('acquisition.diagnostics.noExchange', 'Aucun échange réussi');
                cell.appendChild(success);
                const error = document.createElement('div');
                error.textContent = Object.values(status.errors || {}).join(' · ');
                cell.appendChild(error);
                const hints = {
                    endpoint_security: 'Vérifier l’URL complète et la compatibilité du mode et de la politique de sécurité.',
                    certificate: 'Vérifier la confiance, la validité et les noms des certificats client et serveur.',
                    security: 'Vérifier le mode et la politique de sécurité acceptés par le serveur.',
                    connection: 'Vérifier l’adresse du serveur, le port et sa disponibilité.',
                };
                if (hints[status.diagnostic_code]) {
                    const hint = document.createElement('div');
                    hint.textContent = tr(`acquisition.diagnostics.hint.${status.diagnostic_code}`, hints[status.diagnostic_code]);
                    cell.appendChild(hint);
                }
            }
        }
        function renderPoint() {
            if (!selectedId) return;
            const point = workspace.points.find(p => p.id === selectedId);
            const status = statuses.get(selectedId);
            const applied = workspace.baseline.find(p => p.id === selectedId);
            get('pointDiagnosticTitle').textContent = point?.context_path || selectedId;
            get('pointDiagnosticState').textContent = available ? (status ? stateLabel(status.state) : applied ? stateLabel('waiting') : tr('acquisition.diagnostics.notApplied', 'Point non appliqué')) : tr('acquisition.runtime.unavailable', 'État runtime indisponible');
            get('pointDiagnosticSuccess').textContent = status?.last_success
                ? tr('acquisition.runtime.lastSuccess', 'Dernier succès : {time}', { time: new Date(status.last_success).toLocaleString() })
                : tr('acquisition.diagnostics.noExchange', 'Aucun échange réussi');
            get('pointDiagnosticErrors').innerHTML = '';
            for (const [source, message] of Object.entries(status?.errors || {})) {
                const item = document.createElement('li');
                const kind = ['address', 'driver', 'resolution', 'decode'].includes(source) ? 'configuration' : 'communication';
                item.textContent = `${tr(`acquisition.diagnostics.${kind}`, kind === 'configuration' ? 'Configuration' : 'Communication')} · ${source} : ${message}`;
                get('pointDiagnosticErrors').appendChild(item);
            }
            get('pointDiagnosticDraft').hidden = !point || JSON.stringify(point) === JSON.stringify(applied);
        }
        function renderIssues() {
            get('mappingValidationIssues').innerHTML = '';
            const pages = Math.max(1, Math.ceil(issues.length / issuePageSize));
            issuePage = Math.min(issuePage, pages - 1);
            get('validationPage').textContent = issues.length ? tr('acquisition.validation.page', 'Erreurs : page {page} sur {pages}', { page: issuePage + 1, pages }) : '';
            for (const [id, disabled] of [['validationPrevious', issuePage === 0], ['validationNext', issuePage + 1 === pages]]) {
                get(id).hidden = pages === 1; get(id).disabled = disabled;
            }
            for (const issue of issues.slice(issuePage * issuePageSize, (issuePage + 1) * issuePageSize)) {
                const item = document.createElement('li');
                const button = document.createElement('button');
                button.type = 'button'; button.className = 'validation-point-link';
                button.textContent = `${issue.context_path || issue.id} · ${fieldLabel(issue.field)} : ${tr(`acquisition.validation.issue.${issue.code}`, issue.message)}`;
                button.addEventListener('click', () => {
                    const point = workspace.points.find(p => p.id === issue.id);
                    if (point) {
                        openPoint(point);
                        const fields = { context_path: 'mappingContextPathInput', address: 'mappingAddressInput',
                            connection_id: 'mappingConnectionSelect', deadband: 'mappingDeadbandInput', scaling: 'mappingRawMin' };
                        if (fields[issue.field]) get(fields[issue.field]).focus();
                    }
                });
                item.appendChild(button); get('mappingValidationIssues').appendChild(item);
            }
        }
        get('validationPrevious').addEventListener('click', () => { issuePage = Math.max(0, issuePage - 1); renderIssues(); });
        get('validationNext').addEventListener('click', () => { issuePage++; renderIssues(); });
        get('closePointDiagnosticBtn').addEventListener('click', () => {
            selectedId = null; get('pointDiagnosticDialog').classList.remove('show');
        });
        get('editDiagnosticPointBtn').addEventListener('click', () => {
            const point = workspace.points.find(p => p.id === selectedId);
            if (point) { get('pointDiagnosticDialog').classList.remove('show'); selectedId = null; openPoint(point); }
        });
        get('validateMappingsBtn').addEventListener('click', async () => {
            if (validating) return;
            validating = true; get('validateMappingsBtn').disabled = true;
            const snapshot = JSON.stringify(workspace.points);
            get('mappingValidationPanel').hidden = false;
            setValidationState('acquisition.validation.running', 'Validation en cours…');
            issues = []; issuePage = 0; renderIssues();
            try {
                const response = await fetch('/api/acquisition/mappings/validate', {
                    method: 'POST', credentials: 'include', headers: { 'Content-Type': 'application/json' },
                    body: JSON.stringify({ baseline: workspace.baseline, mappings: workspace.points }),
                });
                if (!response.ok) throw new Error('validation failed');
                const result = await response.json();
                if (snapshot !== JSON.stringify(workspace.points)) {
                    setValidationState('acquisition.validation.stale', 'Le brouillon a changé. Relancez la validation.');
                    return;
                }
                validatedSnapshot = snapshot;
                issues = result.issues; issuePage = 0;
                renderIssues();
                setValidationState('acquisition.validation.result', '{count} erreur(s) de configuration. {unresolved} type(s) IO à résoudre au runtime.', { count: issues.length, unresolved: result.unresolved_type_count });
            } catch (_) { setValidationState('acquisition.validation.failed', 'Validation indisponible. Brouillon conservé.'); }
            finally { validating = false; get('validateMappingsBtn').disabled = false; }
        });
        window.addEventListener('instantservice:languagechange', () => { renderConnections(); renderPoint(); renderIssues(); validationSummary(); });
        return {
            setRuntime(points, connections) { available = true; statuses = new Map(points.map(p => [p.id, p])); connectionStatuses = connections; renderConnections(); renderPoint(); },
            unavailable() { available = false; connectionStatuses = []; renderConnections(); renderPoint(); },
            draftChanged() {
                if (validatedSnapshot && validatedSnapshot !== JSON.stringify(workspace.points)) {
                    validatedSnapshot = null;
                    setValidationState('acquisition.validation.stale', 'Le brouillon a changé. Relancez la validation.');
                }
            },
            matches(id, state) { return !state || statuses.get(id)?.state === state; },
            showPoint(id) { selectedId = id; renderPoint(); get('pointDiagnosticDialog').classList.add('show'); },
            showValidation(errors) {
                issues = errors; issuePage = 0; get('mappingValidationPanel').hidden = false;
                validatedSnapshot = JSON.stringify(workspace.points);
                setValidationState('acquisition.validation.blocked', 'Application bloquée : corrigez les erreurs de configuration.');
                renderIssues();
            },
        };
    } };
})();
