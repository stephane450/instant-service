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

// Construit le panneau partagé de l'assistant. Chaque interface fournit son bouton et sa zone d'ancrage.
(() => {
    const mount = document.getElementById('assistant-panel-mount');
    if (!mount) return;
    mount.insertAdjacentHTML('beforebegin', `<aside id="editor-assistant" class="editor-assistant" aria-labelledby="editor-assistant-title" hidden>
    <div id="editor-assistant-resizer" class="editor-assistant-resizer" tabindex="0"
        role="separator" aria-orientation="vertical" aria-label="Largeur du panneau Assistant IA" data-i18n-aria-label="editor.assistant.resize"
        aria-controls="editor-assistant"></div>
    <header class="editor-assistant-header">
        <h2 id="editor-assistant-title" data-i18n="editor.assistant.title">Assistant de code</h2>
        <button id="editor-assistant-close" type="button" class="editor-assistant-close" aria-label="Fermer l’assistant" data-i18n-aria-label="editor.assistant.close">×</button>
    </header>
    <div class="editor-assistant-body">
        <div class="editor-assistant-provider">
            <label for="editor-assistant-provider" data-i18n="editor.assistant.provider">Fournisseur</label>
            <select id="editor-assistant-provider">
                <option value="ollama" data-i18n="editor.assistant.ollama">Ollama · Local</option>
                <option value="chatgpt" data-i18n="editor.assistant.chatgpt">ChatGPT · Mon forfait</option>
            </select>
        </div>
        <section id="editor-assistant-account" class="editor-assistant-account" aria-label="Compte ChatGPT" data-i18n-aria-label="editor.assistant.account" hidden>
            <p id="editor-assistant-account-status" role="status"></p>
            <div id="editor-assistant-account-connect" hidden>
                <p id="editor-assistant-account-note" data-i18n="editor.assistant.accountNote">Les demandes, le contexte IS et le brouillon à modifier seront envoyés à OpenAI et utiliseront ton forfait éligible.</p>
                <div class="editor-assistant-actions">
                    <button id="editor-assistant-chatgpt-start" type="button" data-oai-siwc-button data-i18n="editor.assistant.connect">Continuer avec ChatGPT</button>
                    <button id="editor-assistant-chatgpt-switch" type="button" hidden data-i18n="editor.assistant.switchAccount">Autre compte</button>
                </div>
            </div>
            <div id="editor-assistant-account-model" class="editor-assistant-model" hidden>
                <label for="editor-assistant-model" data-i18n="editor.assistant.model">Modèle</label>
                <select id="editor-assistant-model"></select>
                <div class="editor-assistant-actions">
                    <a href="https://chatgpt.com/settings/usage" target="_blank" rel="noopener noreferrer" data-i18n="editor.assistant.usage">Gérer l’utilisation</a>
                    <button id="editor-assistant-chatgpt-disconnect" type="button" data-i18n="editor.assistant.disconnect">Déconnecter</button>
                </div>
            </div>
        </section>
        <div id="editor-assistant-transcript" class="editor-assistant-transcript">
            <ol id="editor-assistant-history" aria-label="Conversation" data-i18n-aria-label="editor.assistant.history" aria-live="polite" hidden></ol>
            <div id="editor-assistant-proposal"></div>
            <p id="editor-assistant-status" role="status"></p>
        </div>
        <form id="editor-assistant-form" class="editor-assistant-composer">
            <p id="editor-assistant-target" hidden></p>
            <label>
                <input id="editor-assistant-inspect" type="checkbox" aria-describedby="editor-assistant-inspect-note">
                <span data-i18n="editor.assistant.inspect">Autoriser l’inspection du projet pour ce fil</span>
            </label>
            <p id="editor-assistant-inspect-note" data-i18n="editor.assistant.inspectNote">Les sources et valeurs consultées peuvent être transmises au fournisseur sélectionné.</p>
            <label id="editor-assistant-instruction-label" for="editor-assistant-instruction" data-i18n="editor.assistant.requestPrompt">Que veux-tu faire ?</label>
            <textarea id="editor-assistant-instruction" rows="4" maxlength="2000" required
                placeholder="Décris un template, une section ou une fonction…" data-i18n-placeholder="editor.assistant.placeholder"></textarea>
            <div id="editor-assistant-attachments" hidden>
                <input id="editor-assistant-files" type="file" multiple hidden
                    accept=".pdf,.png,.jpg,.jpeg,.webp,.txt,.md,.is,.csv,.tsv,.json,.log,.xml,.yaml,.yml,.ini,.sql">
                <button id="editor-assistant-attach" type="button" data-i18n="editor.assistant.attach"
                    aria-describedby="editor-assistant-attachment-note">Ajouter des fichiers</button>
                <p id="editor-assistant-attachment-note" data-i18n="editor.assistant.attachmentNote">ChatGPT reçoit les fichiers sélectionnés à chaque envoi de ce fil. Jusqu’à 5 fichiers, 10 Mio au total, dont 256 Kio de texte UTF-8. Formats : PDF, PNG, JPEG, WebP, TXT, MD, IS, CSV, TSV, JSON, LOG, XML, YAML (YML), INI et SQL.</p>
                <ul id="editor-assistant-attachment-list" aria-label="Pièces jointes" data-i18n-aria-label="editor.assistant.attachments" hidden></ul>
            </div>
            <div class="editor-assistant-actions">
                <button id="editor-assistant-submit" type="submit" class="editor-assistant-primary" disabled><span data-i18n="editor.assistant.send">Envoyer</span> <span aria-hidden="true">↑</span></button>
                <button id="editor-assistant-reset" type="button" hidden data-i18n="editor.assistant.reset">Nouveau fil</button>
                <button id="editor-assistant-cancel" type="button" hidden data-i18n="editor.assistant.cancel">Annuler</button>
            </div>
        </form>
        <section id="editor-assistant-result" class="editor-assistant-result" aria-labelledby="editor-assistant-result-title" hidden>
            <header>
                <h3 id="editor-assistant-result-title" data-i18n="editor.assistant.result">Code proposé</h3>
                <button id="editor-assistant-copy" type="button" data-i18n="editor.assistant.copy">Copier</button>
            </header>
            <pre id="editor-assistant-code" tabindex="0"></pre>
        </section>
    </div>
</aside>`);
    mount.remove();
    const panel = document.getElementById('editor-assistant');
    window.InstantServiceI18n.translate(panel);
    const read = async url => {
        const response = await fetch(url, { cache: 'no-store' });
        return response.ok ? response.json() : null;
    };
    void Promise.all([read('/api/config/modules'), read('/api/auth/me')]).then(([config, user]) => {
        const rights = user?.builtin_rights ?? [];
        if (!config?.assistant || user?.must_change_password || !rights.includes('assistant.chat')) return;
        const toggle = document.getElementById('editor-assistant-toggle');
        if (location.pathname.startsWith('/acquisition') && rights.includes('acquisition.view')) toggle.hidden = false;
    }).catch(() => {});

})();
