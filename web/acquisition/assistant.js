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

// Présente la proposition Acquisition et applique uniquement son identifiant serveur.
(() => {
    const prefix = 'acquisition.assistant.';
    const element = id => document.getElementById('editor-assistant-' + id);
    const t = key => window.InstantServiceI18n.tr(prefix + key);
    const review = document.createElement('section');
    review.className = 'editor-assistant-result acquisition-assistant-review';
    review.hidden = true;
    element('history').after(review);
    element('inspect').closest('label').hidden = true;
    element('inspect-note').dataset.i18n = prefix + 'contextNote';
    element('instruction').dataset.i18nPlaceholder = prefix + 'placeholder';
    document.getElementById('editor-assistant').querySelector('h2').dataset.i18n = prefix + 'title';
    window.InstantServiceI18n.translate(document.getElementById('editor-assistant'));

    let controls;
    let apply;
    let reject;
    let dirtyNote;
    let busy = false;

    function clearReview() {
        review.hidden = true;
        review.replaceChildren();
        apply = undefined;
        reject = undefined;
        dirtyNote = undefined;
    }

    function checkFreshness() {
        const dirty = Boolean(window.AcquisitionAssistantWorkspace?.dirty());
        if (apply) apply.disabled = busy || dirty;
        if (dirtyNote) dirtyNote.hidden = !dirty;
        if (reject) reject.disabled = busy;
    }

    function translated(tag, key) {
        const node = document.createElement(tag);
        node.dataset.i18n = prefix + key;
        node.textContent = t(key);
        return node;
    }

    window.AssistantHost = {
        endpoint: '/api/ai/acquisition/proposal',
        changeEvent: 'acquisition-assistant-workspace-change',
        translationPrefix: prefix,
        showSource: false,
        current: () => null,
        context: () => ({ payload: {} }),
        enableModule: () => t('unavailable'),
        revision: reply => ({ code: JSON.stringify({ id: reply.prepared.id }) }),
        bindReview(value) { controls = value; },
        clearReview,
        checkFreshness,
        isReviewOpen: () => !review.hidden,
        setReviewBusy(value) { busy = value; checkFreshness(); },
        async request(body, signal, timeout, post) {
            const reply = await post(this.endpoint, body, signal, timeout);
            return { ...reply, prepared: reply.review };
        },
        review({ prepared, post, showStatus }) {
            if (!prepared) return false;
            clearReview();
            const title = translated('h3', prepared.action);
            const summary = document.createElement('div');
            for (const item of prepared.items ?? [prepared]) {
                const entry = document.createElement('div');
                if (prepared.items) entry.append(translated('h4', item.action));
                if (item.source_id) {
                    const source = document.createElement('p');
                    source.append(translated('span', 'copySource'), ' ', item.source_id);
                    entry.append(source);
                }
                for (const [label, value] of [['before', item.before], ['after', item.after]]) {
                    if (!value) continue;
                    const details = document.createElement('details');
                    details.open = !prepared.items;
                    const content = document.createElement('pre');
                    content.textContent = JSON.stringify(value, null, 2);
                    const caption = document.createElement('summary');
                    caption.append(translated('span', label));
                    if (prepared.items) caption.append(' · ', value.context_path || value.id);
                    details.append(caption, content);
                    entry.append(details);
                }
                summary.append(entry);
            }
            const actions = document.createElement('div');
            actions.className = 'editor-assistant-actions';
            reject = translated('button', 'reject');
            apply = translated('button', 'approve');
            apply.className = 'editor-assistant-primary';
            reject.type = apply.type = 'button';
            reject.addEventListener('click', () => controls.clearResult());
            apply.addEventListener('click', async () => {
                if (busy || window.AcquisitionAssistantWorkspace?.dirty()) return;
                busy = true;
                checkFreshness();
                try {
                    await post('/api/ai/acquisition/apply', { id: prepared.id }, new AbortController().signal, 30000);
                    controls.clearResult();
                    controls.showLocalizedStatus('applied');
                    await window.AcquisitionAssistantWorkspace?.refresh();
                } catch (error) {
                    showStatus(error.message, 'error');
                } finally {
                    busy = false;
                    checkFreshness();
                }
            });
            actions.append(reject, apply);
            dirtyNote = translated('p', 'dirty');
            review.append(title);
            if ((prepared.items ?? [prepared]).some(item => item.source_id)) {
                review.append(translated('p', 'copyCredentials'));
            }
            review.append(summary, dirtyNote, actions);
            review.hidden = false;
            showStatus('');
            checkFreshness();
            return true;
        }
    };
})();
