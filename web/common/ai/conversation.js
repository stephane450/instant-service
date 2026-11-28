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

// Gère le panneau et l'insertion explicite d'une proposition validée.
(() => {
    const host = window.AssistantHost;
    const t = (key, params) => {
        const i18n = window.InstantServiceI18n;
        const fallback = i18n.tr('editor.assistant.' + key, params);
        return host.translationPrefix ? i18n.tr(host.translationPrefix + key, params, fallback) : fallback;
    };
    const element = id => document.getElementById('editor-assistant-' + id);
    const panel = document.getElementById('editor-assistant');
    const toggle = element('toggle');
    const close = element('close');
    const form = element('form');
    const instruction = element('instruction');
    const attachmentControls = element('attachments');
    const attach = element('attach');
    const files = element('files');
    const attachmentList = element('attachment-list');
    const textExtensions = /\.(txt|md|is|csv|tsv|json|log|xml|ya?ml|ini|sql)$/i;
    const fileExtensions = /\.(pdf|png|jpe?g|webp)$/i;
    const submit = element('submit');
    const history = element('history');
    const transcript = element('transcript');
    const instructionLabel = element('instruction-label');
    const reset = element('reset');
    const inspectProject = element('inspect');
    const cancel = element('cancel');
    const status = element('status');
    const result = element('result');
    const source = element('code');
    const targetLabel = element('target');
    const copy = element('copy');
    const provider = window.EditorAssistantProvider;

    const panelStorageKey = 'instantservice.assistant.open';
    let request = null;
    let pendingProposal = null;
    let visibleThread = null;
    let statusTranslation = null;
    let attachments = [];
    let turns = [];
    let pendingInstruction = '';
    let historyRevision = 0;
    let resetting = false;
    const inspectionEnabled = new Set();

    function threadKey() {
        const target = host.current();
        return target ? JSON.stringify([target.kind, target.name]) : 'no-target';
    }

    function renderHistory() {
        history.replaceChildren();
        const displayed = pendingInstruction ? [...turns, { instruction: pendingInstruction, pending: true }] : turns;
        for (const turn of displayed) {
            const messages = [['you', turn.instruction]];
            if (!turn.pending) messages.push([
                'speaker', turn.answer ?? turn.clarification ?? turn.diagnostic ?? turn.summary ?? t('proposal')
            ]);
            for (const [speaker, message] of messages) {
                const item = document.createElement('li');
                item.dataset.speaker = speaker;
                const label = document.createElement('strong');
                label.textContent = t(speaker);
                item.append(label, document.createTextNode(message));
                if (speaker === 'speaker' && turn.type === 'proposal' && turn.module) {
                    const origin = document.createElement('small');
                    origin.className = 'editor-assistant-inspections';
                    origin.textContent = t('proposalOrigin', {
                        module: window.InstantServiceI18n.tr('navigation.' + turn.module)
                    });
                    item.append(origin);
                }
                if (speaker === 'speaker' && turn.inspections?.length) {
                    const reads = document.createElement('small');
                    reads.className = 'editor-assistant-inspections';
                    reads.textContent = t('consulted') + '\n' + turn.inspections.join('\n');
                    item.append(reads);
                }
                history.append(item);
            }
        }
        history.hidden = !displayed.length;
        if (displayed.length) transcript.scrollTop = transcript.scrollHeight;
        reset.hidden = !turns.length;
        const prompt = turns.at(-1)?.type === 'clarification'
            ? 'replyPrompt'
            : pendingProposal ? 'revisePrompt' : turns.length ? 'continuePrompt' : 'requestPrompt';
        instructionLabel.textContent = t(prompt);
        instructionLabel.dataset.i18n = 'editor.assistant.' + prompt;
    }

    function syncThread() {
        const key = threadKey();
        if (visibleThread === key) return;
        visibleThread = key;
        attachments = [];
        inspectProject.checked = inspectionEnabled.has(key);
        clearResult();
        instruction.value = '';
        showStatus('');
        renderHistory();
    }

    async function loadHistory() {
        const revision = ++historyRevision;
        const response = await fetch('/api/ai/conversation', { cache: 'no-store' });
        if (!response.ok) throw new Error(t('httpError', { status: response.status }));
        const history = await response.json();
        if (revision !== historyRevision) return;
        turns = history;
        renderHistory();
    }

    function refreshHistory() {
        void loadHistory().catch(error => showStatus(error.message, 'error'));
    }

    function restorePanel() {
        let open;
        try {
            open = sessionStorage.getItem(panelStorageKey) === 'true';
        } catch {
            return;
        }
        if (open !== !panel.hidden) showPanel(open, false);
        else if (open && !request && !resetting) refreshHistory();
    }

    function showPanel(open, interactive = true) {
        if (interactive) {
            try {
                sessionStorage.setItem(panelStorageKey, String(open));
            } catch {
                // Le panneau reste utilisable si le navigateur bloque le stockage.
            }
        }
        panel.hidden = !open;
        toggle.setAttribute('aria-expanded', String(open));
        if (open) {
            refreshControls();
            if (interactive) instruction.focus();
            if (!resetting) refreshHistory();
            host.checkFreshness?.();
            void provider.refresh();
        } else {
            request?.abort();
            if (interactive) toggle.focus();
        }
    }

    function refreshControls() {
        syncThread();
        const element = host.current();
        targetLabel.hidden = !element;
        targetLabel.textContent = element
            ? t('openItem', { name: element.name })
            : t('selectItem');
        reset.disabled = Boolean(request) || resetting;
        inspectProject.disabled = Boolean(request);
        instruction.disabled = Boolean(request) || resetting;
        const chatgpt = provider.selection().provider === 'chatgpt';
        instruction.maxLength = chatgpt ? 16000 : 2000;
        submit.disabled = Boolean(request) || resetting || !instruction.value.trim() || instruction.value.length > instruction.maxLength
            || !provider.ready();
        attachmentControls.hidden = !chatgpt;
        attach.disabled = Boolean(request);
        renderAttachments();
        cancel.hidden = !request;
    }

    function renderAttachments() {
        attachmentList.replaceChildren();
        attachmentList.hidden = !attachments.length;
        for (const [index, file] of attachments.entries()) {
            const item = document.createElement('li');
            const remove = document.createElement('button');
            remove.type = 'button';
            remove.textContent = t('removeAttachment', { name: file.name });
            remove.disabled = Boolean(request);
            remove.addEventListener('click', () => {
                attachments.splice(index, 1);
                renderAttachments();
                (attachmentList.querySelector('button') ?? attach).focus();
            });
            item.append(remove);
            attachmentList.append(item);
        }
    }

    attach.addEventListener('click', () => files.click());
    files.addEventListener('change', () => {
        const selected = [...files.files];
        files.value = '';
        if (!selected.length || request) return;
        const next = [...attachments, ...selected];
        const invalid = selected.find(file => !file.size || !(textExtensions.test(file.name) || fileExtensions.test(file.name)));
        if (invalid) showLocalizedStatus('attachmentFormat', 'error', { name: invalid.name });
        else if (next.length > 5) showLocalizedStatus('attachmentCount', 'error');
        else if (next.reduce((size, file) => size + file.size, 0) > 10 * 1024 * 1024) showLocalizedStatus('attachmentSize', 'error');
        else if (next.filter(file => textExtensions.test(file.name)).reduce((size, file) => size + file.size, 0) > 256 * 1024) showLocalizedStatus('attachmentTextSize', 'error');
        else {
            attachments = next;
            showStatus('');
            renderAttachments();
        }
    });

    function encodeAttachment(file) {
        return new Promise((resolve, reject) => {
            const reader = new FileReader();
            reader.addEventListener('load', () => resolve({ name: file.name, data: reader.result.split(',', 2)[1] }));
            reader.addEventListener('error', () => reject(new Error(t('attachmentRead', { name: file.name }))));
            reader.readAsDataURL(file);
        });
    }

    toggle.addEventListener('click', () => showPanel(panel.hidden));
    close.addEventListener('click', () => showPanel(false));
    cancel.addEventListener('click', () => request?.abort());
    instruction.addEventListener('input', refreshControls);
    inspectProject.addEventListener('change', () => {
        if (inspectProject.checked) inspectionEnabled.add(visibleThread);
        else inspectionEnabled.delete(visibleThread);
    });
    reset.addEventListener('click', async () => {
        ++historyRevision;
        resetting = true;
        refreshControls();
        try {
            const response = await fetch('/api/ai/conversation', { method: 'DELETE' });
            if (!response.ok) throw new Error(t('httpError', { status: response.status }));
            turns = [];
        } catch (error) {
            showStatus(error.message, 'error');
            return;
        } finally {
            resetting = false;
            refreshControls();
        }
        attachments = [];
        inspectionEnabled.delete(visibleThread);
        inspectProject.checked = false;
        clearResult();
        instruction.value = '';
        showStatus('');
        renderHistory();
        refreshControls();
        instruction.focus();
    });
    window.addEventListener('pageshow', event => {
        if (event.persisted) restorePanel();
    });
    window.addEventListener('focus', () => {
        if (!panel.hidden && !request && !resetting) refreshHistory();
    });
    document.addEventListener(host.changeEvent, () => {
        refreshControls();
        host.checkFreshness?.();
    });
    document.addEventListener('editor-assistant-provider-change', refreshControls);
    copy.addEventListener('click', async () => {
        try {
            await navigator.clipboard.writeText(source.textContent);
            copy.dataset.i18n = 'editor.assistant.copied';
            window.InstantServiceI18n.translate(copy);
        } catch {
            showLocalizedStatus('copyError', 'error');
        }
    });

    function showStatus(message, kind = '') {
        statusTranslation = null;
        status.textContent = message;
        status.dataset.kind = kind;
        if (message) transcript.scrollTop = transcript.scrollHeight;
    }

    function showLocalizedStatus(key, kind, params) {
        showStatus(t(key, params), kind);
        statusTranslation = { key, params };
    }

    window.addEventListener('instantservice:languagechange', () => {
        refreshControls();
        renderHistory();
        if (statusTranslation) status.textContent = t(statusTranslation.key, statusTranslation.params);
    });
    form.addEventListener('submit', async event => {
        event.preventDefault();
        const description = instruction.value.trim();
        if (!description || description.length > instruction.maxLength || request || resetting || !provider.ready()) return;

        const previous = pendingProposal;
        const context = previous?.context ?? host.context();
        if (!context) {
            showLocalizedStatus('openSource', 'error');
            return;
        }
        const key = threadKey();
        request = new AbortController();
        const { signal } = request;
        refreshControls();
        if (previous) host.setReviewBusy?.(true);
        pendingInstruction = description;
        renderHistory();
        showLocalizedStatus('generating');

        const selection = provider.selection();
        const selectedFiles = selection.provider === 'chatgpt' ? attachments : [];
        const inspect = inspectionEnabled.has(key);
        const callTimeout = selection.provider === 'ollama' ? 300000 : 60000;
        // Le serveur peut faire un appel initial, trois séries de lectures et une relance de validation.
        const proposalTimeout = callTimeout * (inspect ? 5 : 2) + 10000;
        try {
            const encoded = await Promise.all(selectedFiles.map(encodeAttachment));
            if (signal.aborted || key !== visibleThread) return;
            const body = {
                instruction: description,
                ...selection,
                ...context.payload,
                auto_action: true,
                ...(previous ? { revision: host.revision?.(previous.reply) ?? { code: previous.reply.code } } : {}),
                attachments: encoded,
                inspect_project: inspect
            };
            const reply = host.request
                ? await host.request(body, signal, proposalTimeout, post, context, showLocalizedStatus, previous?.reply)
                : await post(host.endpoint, body, signal, proposalTimeout);
            const { code, baseline, diagnostic, clarification, answer } = reply;
            if (signal.aborted) return;
            pendingInstruction = '';
            renderHistory();
            refreshHistory();
            if (key !== visibleThread) return;
            instruction.value = '';
            if (clarification || answer) {
                showStatus('');
                return;
            }

            if (host.showSource !== false && !previous) {
                source.textContent = code;
                result.hidden = false;
            }
            if (diagnostic) {
                showStatus(diagnostic, 'error');
                return;
            }
            const ready = await host.review({
                code, baseline, editsActiveTarget: reply.edits_active_target, context, signal, result, post, showStatus, showLocalizedStatus,
                prepared: reply.prepared, visualReviewIncomplete: reply.visualReviewIncomplete,
                revising: Boolean(previous),
                isCurrent: () => !signal.aborted && key === visibleThread
            });
            if (ready && !signal.aborted && key === visibleThread) {
                pendingProposal = { context, reply };
                renderHistory();
            }
        } catch (error) {
            if (key !== visibleThread) return;
            if (signal.aborted) showLocalizedStatus('cancelled');
            else if (error.name === 'TimeoutError') showLocalizedStatus('timeout', 'error');
            else showStatus(error.message, 'error');
        } finally {
            if (pendingInstruction) {
                pendingInstruction = '';
                renderHistory();
            }
            request = null;
            host.setReviewBusy?.(false);
            void provider.refresh();
            refreshControls();
            if ((previous || !host.isReviewOpen?.()) && key === visibleThread && !panel.hidden && !signal.aborted) instruction.focus();
        }
    });

    function clearResult() {
        host.clearReview();
        if (pendingProposal) {
            pendingProposal = null;
            renderHistory();
        }
        result.hidden = true;
        copy.dataset.i18n = 'editor.assistant.copy';
        window.InstantServiceI18n.translate(copy);
        source.textContent = '';
    }

    host.bindReview?.({ clearResult, showLocalizedStatus });
    refreshControls();
    restorePanel();

    // Les requêtes sont annulables et les réponses sont affichées comme du texte.
    async function post(path, body, signal, timeout) {
        const response = await fetch(path, {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
            signal: AbortSignal.any([signal, AbortSignal.timeout(timeout)])
        });
        if (response.status === 404 && path === host.endpoint) {
            throw new Error(host.enableModule(t));
        }
        if (!response.ok) {
            const message = await response.text();
            throw new Error(message || t('httpError', { status: response.status }));
        }
        return response.json();
    }
})();
