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

// Valide les propositions de l'assistant et les soumet à approbation dans l'éditeur de code.
(() => {
    const diff = window.EditorAssistantDiff;
    const draft = document.getElementById('editor-assistant-draft');
    const reject = document.getElementById('editor-assistant-reject');
    const composer = document.getElementById('editor-assistant-form');
    let proposal;
    let applying = false;
    let clearResult;
    let showLocalizedStatus;

    function checkReviewFreshness() {
        if (!applying && proposal && !window.editorAPI.matchesAssistantDraft(proposal.snapshot)) markStale();
    }

    function markStale() {
        clearResult();
        showLocalizedStatus('stale', 'error');
    }

    function bindReview(controls) {
        ({ clearResult, showLocalizedStatus } = controls);
    }

    reject.addEventListener('click', () => {
        if (reject.disabled) return;
        clearResult();
        showLocalizedStatus('rejected');
        window.editorAPI.focus();
    });

    draft.addEventListener('click', async () => {
        if (!proposal || draft.disabled) return;
        const pending = proposal;
        const { code, target, snapshot } = pending;
        if (!window.editorAPI.matchesAssistantDraft(snapshot)) {
            markStale();
            return;
        }

        applying = true;
        composer.inert = true;
        draft.disabled = reject.disabled = true;
        try {
            const applied = target
                ? window.editorAPI.applyAssistantEdit(target, code)
                : await newCodeArea(code, snapshot);
            if (proposal !== pending) return;
            if (!applied) {
                if (!window.editorAPI.matchesAssistantDraft(snapshot)) markStale();
                return;
            }
            clearResult();
            showLocalizedStatus('applied');
            window.editorAPI.focus();
        } finally {
            applying = false;
            composer.inert = false;
            draft.disabled = reject.disabled = false;
        }
    });

    window.AssistantHost = {
        endpoint: '/api/ai/editor/proposal',
        changeEvent: 'editor-assistant-buffer-change',
        current: () => window._currentEditedElement,
        enableModule: t => t('enableModule'),
        context() {
            const snapshot = window.editorAPI?.assistantDraft?.();
            if (!snapshot) return null;
            const target = snapshot.kind && !snapshot.file && snapshot.code.trim() ? snapshot : null;
            return {
                snapshot,
                target,
                payload: { target: target ? { kind: target.kind, name: target.name, code: target.code } : null }
            };
        },
        bindReview,
        checkFreshness: checkReviewFreshness,
        isReviewOpen: () => diff.isOpen(),
        setReviewBusy(busy) {
            draft.disabled = reject.disabled = busy || applying;
        },
        clearReview() {
            proposal = null;
            diff.clear();
        },
        async review({ code, baseline, editsActiveTarget, context: { target, snapshot }, signal, result, post, showStatus, isCurrent, revising }) {
            target = editsActiveTarget ? target : null;
            showLocalizedStatus('validating');

            // Le validateur IS examine le code indépendamment du modèle.
            const preview = await post('/api/preview', {
                code,
                allow_redefinitions: true,
                original_kind: target?.kind ?? null,
                original_name: target?.name ?? null
            }, signal, 15000);
            if (!isCurrent()) return;
            if (!preview.success) {
                if (preview.error) showStatus(preview.error, 'error');
                else showLocalizedStatus('previewFailed', 'error');
                return;
            }
            if (preview.impact?.length) {
                showLocalizedStatus('removal', 'error');
                return;
            }
            if (!window.editorAPI.matchesAssistantDraft(snapshot)) {
                markStale();
                return;
            }
            if (!revising && target && target.code.replace(/\r\n/g, '\n').trim() === code.trim()) {
                showLocalizedStatus('identical');
                return;
            }
            diff.show(baseline ?? target?.code ?? '', code);
            proposal = { code, target, snapshot };
            draft.dataset.i18n = 'editor.assistant.' + (baseline ? 'approveChange' : 'approveCreation');
            window.InstantServiceI18n.translate(draft);
            result.hidden = true;
            showLocalizedStatus('previewSuccess');
            if (!revising) draft.focus();
            return true;
        }
    };
})();
