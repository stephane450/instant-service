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

// Compare deux états du code IS dans un Monaco de lecture seule.
(() => {
    const t = (key, params) => window.InstantServiceI18n.tr('editor.assistant.' + key, params);
    const review = document.getElementById('editor-assistant-review');
    const host = document.getElementById('editor-assistant-diff');
    let viewer;
    let models = [];
    let obscured = [];

    function clear() {
        viewer?.dispose();
        viewer = null;
        models.forEach(model => model.dispose());
        models = [];
        obscured.forEach(element => { element.inert = false; });
        obscured = [];
        review.hidden = true;
    }

    function show(before, after) {
        clear();
        review.hidden = false;
        obscured = Array.from(review.parentElement.children).filter(element => element !== review && !element.inert);
        obscured.forEach(element => { element.inert = true; });
        const { editor } = window.monaco;
        models = [before, after].map(code => editor.createModel(code, 'instantservice'));
        viewer = editor.createDiffEditor(host, {
            automaticLayout: true,
            readOnly: true,
            originalEditable: false,
            renderSideBySide: false,
            minimap: { enabled: false },
            scrollBeyondLastLine: false,
            ariaLabel: t('diffEditor')
        });
        viewer.setModel({ original: models[0], modified: models[1] });
    }

    window.addEventListener('instantservice:languagechange', () => {
        viewer?.updateOptions({ ariaLabel: t('diffEditor') });
    });

    window.EditorAssistantDiff = { clear, show, isOpen: () => !review.hidden };
})();
