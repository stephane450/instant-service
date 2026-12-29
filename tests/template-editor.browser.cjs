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
// Real DOM and Monaco, isolated from the running project and its persistence.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { spawn } = require('node:child_process');
const { once } = require('node:events');
const root = path.resolve(__dirname, '..');
const chrome = [process.env.ENERGY_TEST_CHROME,
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', '/usr/bin/chromium',
].find(file => file && fs.existsSync(file));
if (!chrome) throw Error('Définir ENERGY_TEST_CHROME vers Chromium.');

// The Rust tests exercise parsing; this fixture models API responses for UI journeys.
function describe(code) {
    const header = /template (\w+)(?: extends (\w+))?\s*/.exec(code);
    const range = (start, end) => ({ start, end });
    const fields = [...code.matchAll(/attribute (published )?(?:(historized(?:\([^)]*\))?) )?(\w+): ([^=;]+?)(?: = ([^;]+))?;/g)].map(m => ({
        name: m[3], field_type: m[4].trim(), default_value: m[5] || '', historized: m[2] || null, published: !!m[1], range: range(m.index, m.index + m[0].length),
    }));
    const methods = [...code.matchAll(/(function (\w+)\([^)]*\)(?:: \w+)?\s*)\{([^}]*?)\}/g)].map(m => ({
        name: m[2], signature: m[1].trim(), body: m[3], range: range(m.index, m.index + m[0].length),
        signature_range: range(m.index, m.index + m[1].length), body_range: range(m.index + m[1].length + 1, m.index + m[0].length - 1),
    }));
    const nestedCondition = '((inheritedValue > 80) && (!(false) || true))';
    const value = value => ({ kind: 'value', value });
    const nestedBlocks = {
        kind: 'logic', operator: 'AND',
        left: { kind: 'comparison', operator: '>', left: 'inheritedValue', right: '80' },
        right: { kind: 'logic', operator: 'OR', left: { kind: 'not', child: value('false') }, right: value('true') },
    };
    const alarms = [...code.matchAll(/alarm (\w+)(?:\((.*?)\))? when ([^;]+);/g)].map(m => {
        const options = m[2] || '';
        const display_options = Object.fromEntries([...options.matchAll(/(\w+): ("(?:[^"\\]|\\.)*")/g)]
            .map(option => [option[1], { source: option[0], value: JSON.parse(option[2]) }]));
        return {
            name: m[1], priority: /priority: (\d+)/.exec(options)?.[1] || null, display_options,
            other_options: [], condition: m[3], blocks: m[3] === nestedCondition ? nestedBlocks : value(m[3]),
            range: range(m.index, m.index + m[0].length),
        };
    });
    const parent = header[2] || null;
    return { document: { name: header[1], parent, locked: code.includes('locked template'), fields, methods, alarms,
        header_range: range(header.index, header.index + header[0].length), insert_range: range(code.lastIndexOf('}'), code.lastIndexOf('}')) },
        parents: ['Base', 'Other'], inherited: parent ? [{ name: parent, fields: [{ name: 'inheritedValue', field_type: 'int' }], methods: [] }] : [] };
}

const checks = async function () {
    const result = document.createElement('pre'); result.id = 'test-result'; document.body.append(result);
    const check = (condition, message) => { if (!condition) throw Error(message); };
    const wait = async predicate => {
        for (let i = 0; i < 250; i++) {
            if (predicate()) return;
            await new Promise(resolve => setTimeout(resolve, 20));
        }
        throw Error('Délai de chargement dépassé');
    };
    try {
        await new Promise(resolve => require(['vs/editor/editor.main'], resolve));
        window.InstantServiceBuiltins = {
            templates: () => ({ Inverseur: { parent: "Drive", fields: [{ name: "running", type: "bool" }] }, Drive: { fields: [{ name: "speed", type: "int" }] }, Alarm: { fields: [{ name: "active", type: "bool" }] } }),
            globalInstances: () => [],
        };
        let provider;
        const register = monaco.languages.registerCompletionItemProvider;
        monaco.languages.registerCompletionItemProvider = (language, candidate) => {
            if (language === "instantservice") provider = candidate;
            return register(language, candidate);
        };
        const script = document.createElement("script");
        script.src = "/editor/instant-service-lang.js";
        document.head.appendChild(script);
        await wait(() => provider);
        monaco.languages.registerCompletionItemProvider = register;
        const hasCompletion = async (model, label = "active") => {
            const lineNumber = model.getLineCount();
            const result = await provider.provideCompletionItems(model, { lineNumber, column: model.getLineMaxColumn(lineNumber) });
            return result.suggestions.some(item => item.label === label);
        };
        const source = '// garder 🦀\ntemplate Pump extends Base {\nattribute published name: string = "pump";\nfunction run(): int {\nreturn 1;\n}\nalarm valid when true;\n}';
        const mainModel = monaco.editor.createModel(source + "\nvar pompe = new Pump {};\npompe.valid.", "instantservice");
        check(await hasCompletion(mainModel), "Propriété proposée dans le modèle source");
        mainModel.dispose();
        const fixtureTemplates = 'template BaseDrive { attribute enabled: bool; }\n'
            + 'template Drive extends BaseDrive { attribute speed: int; }\n';
        for (const initializer of ['template Plant { attribute drive: Drive { ', 'global plant { drive: Drive { ']) {
            const draft = monaco.editor.createModel(fixtureTemplates + initializer, "instantservice");
            check(await hasCompletion(draft, 'speed') && await hasCompletion(draft, 'enabled'),
                'Attributs directs et herites dans une initialisation Monaco');
            draft.dispose();
        }

        for (const [policy, expected] of [
            ['historized(', 'change'],
            ['historized(every 10', 'ms'],
            ['historized(every 10s or change 2', '%'],
        ]) {
            const draft = monaco.editor.createModel('template Probe {\n    attribute ' + policy, 'instantservice');
            check(await hasCompletion(draft, expected), 'Option d historisation proposee selon le curseur');
            draft.dispose();
        }
        let buffer = source;
        window._deployedCode = source;
        window.loadSourceCode = async (_kind, name) => {
            window.closeTemplateEditorIfOpen();
            buffer = name === 'Locked' ? source.replace('template Pump', 'locked template Pump') : source;
            window._currentEditedElement = { kind: 'template', name };
            return true;
        };
        window.editorAPI = {
            getValue: () => buffer, layout() {},
            replaceRange(start, end, text) { buffer = buffer.slice(0, start) + text + buffer.slice(end); },
        };
        await window.openTemplateEditor('Pump');
        const host = document.getElementById('template-editor-view');
        const tab = key => host.querySelector('[data-tab="' + key + '"]');
        const panel = key => host.querySelector('#te-panel-' + key);
        const choose = key => tab(key).click();
        check(!panel('attributes').hidden && panel('alarms').hidden, 'Attributs affiches au premier chargement');
        tab('attributes').dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
        check(!panel('methods').hidden && document.activeElement === tab('methods'), 'Navigation clavier');
        choose('inherited');
        check(!host.hidden && document.getElementById('editor').style.display === 'none', 'Vue graphique par défaut');
        check(host.textContent.includes('inheritedValue'), 'Membres hérités visibles');
        check(getComputedStyle(host).backgroundColor === 'rgb(30, 30, 46)', 'Palette cohérente avec les sections globales');
        choose('methods');
        check(host.querySelector('[data-method="0"]').getAttribute('aria-pressed') === 'true', 'Méthode active identifiée');
        check(getComputedStyle(host.querySelector('.te-method-layout')).display === 'grid', 'Liste et corps structurés en deux panneaux');
        check(host.querySelectorAll('#te-signature').length === 1, 'Une signature pour la méthode sélectionnée');
        choose('faceplates');
        await wait(() => host.querySelector('#te-faceplates a'));
        check(host.querySelector('#te-faceplates a').getAttribute('href').includes('faceplate=pump'), 'Lien direct vers le faceplate');
        choose('attributes');
        const name = host.querySelector('[data-property="name"]');
        name.value = 'displayName'; name.dispatchEvent(new Event('input', { bubbles: true }));
        check(buffer.includes('attribute published displayName: string'), 'Attribut synchronisé');
        check(window._deployedCode === source, 'Le brouillon ne devient pas la version déployée');
        const bodyEditor = () => monaco.editor.getEditors().find(editor => editor.getDomNode()?.closest('#te-method-body'));
        choose('methods');
        bodyEditor().setValue('displayN');
        check(await hasCompletion(bodyEditor().getModel(), 'displayName'), 'Nom de l attribut propose dans la methode');
        bodyEditor().setValue('ru');
        check(await hasCompletion(bodyEditor().getModel(), 'run'), 'Methode du template proposee');
        bodyEditor().setValue('self.valid.');
        check(await hasCompletion(bodyEditor().getModel()), 'Propriété proposée dans le Monaco de méthode');
        bodyEditor().setValue('\nreturn 42;\n');
        check(buffer.includes('return 42;'), 'Corps Monaco synchronisé');
        check(buffer.startsWith('// garder 🦀') && buffer.includes('alarm valid when true;'), 'Commentaires et alarmes préservés');
        const alarms = () => host.querySelector('#te-alarms');
        choose('alarms');
        alarms().querySelector('h3 button').click();
        const dialog = () => alarms().querySelector('dialog');
        const change = (input, value) => {
            input.value = value;
            input.dispatchEvent(new Event(input.tagName === 'SELECT' ? 'change' : 'input', { bubbles: true }));
        };
        change(dialog().querySelector('[name=name]'), 'overheat');
        change(dialog().querySelector('[name=priority]'), '15');
        const bounds = dialog().getBoundingClientRect();
        check(Math.abs((bounds.left + bounds.right) / 2 - innerWidth / 2) < 2
            && Math.abs((bounds.top + bounds.bottom) / 2 - innerHeight / 2) < 2, 'Fenêtre centrée dans le navigateur');
        const preview = state => dialog().querySelector('[data-label-preview=' + state + ']').textContent;
        const customize = (key, text) => {
            const input = dialog().querySelector('[name=' + key + ']');
            const toggle = input.closest('fieldset').querySelector('[type=checkbox]');
            if (!toggle.checked) toggle.click();
            change(input, text);
            return toggle;
        };
        check(preview('normal') === 'overheat' && preview('active') === 'overheat', 'Le nom sert de libellé par défaut');
        customize('severity', 'high');
        customize('label', 'Pompe "A"');
        check(preview('normal') === 'Pompe "A"' && preview('active') === 'Pompe "A"', 'Le libellé général sert aux deux états');
        customize('normal_label', 'RAS');
        const customFault = customize('fault_label', '');
        check(preview('normal') === 'RAS' && preview('active') === '(libellé vide)', 'Le libellé défaut explicitement vide est pris en compte');
        customFault.click();
        check(preview('active') === 'Pompe "A"', 'Désactiver le libellé personnalisé restaure le repli');
        customize('fault_label', 'Arrêt\nurgent');
        check(preview('active') === 'Arrêt\nurgent', 'Le libellé défaut et ses retours à la ligne sont affichés');
        const block = () => dialog().querySelector('.te-alarm-block');
        const kind = fieldset => fieldset.querySelector(':scope > div select');
        const children = fieldset => fieldset.querySelectorAll(':scope > fieldset');
        change(kind(block()), 'AND');
        const [comparison, second] = children(block());
        check(dialog().querySelector('datalist option[value=inheritedValue]'), 'Attribut hérité proposé');
        const [left, right] = comparison.querySelectorAll('input');
        change(left, 'inheritedValue');
        change(comparison.querySelectorAll('select')[1], '>');
        change(right, '80');
        change(kind(second), 'OR');
        const or = children(block())[1];
        change(kind(children(or)[0]), 'NOT');
        change(children(children(or)[0])[0].querySelector('input'), 'false');
        dialog().querySelector('[type=submit]').click();
        await wait(() => buffer.includes('alarm overheat(severity: "high",'));
        check(buffer.includes('label: "Pompe \\"A\\""') && buffer.includes('fault_label: "Arrêt\\nurgent"')
            && buffer.includes('priority: 15'), 'Les options sont écrites et échappées dans le code');
        check(buffer.includes('when ((inheritedValue > 80) && (!(false) || true));'), 'Condition composée enregistrée');
        check(!dialog().open, 'Le formulaire se ferme après enregistrement');
        check(!panel('alarms').hidden, 'Onglet conserve apres enregistrement');
        const draft = buffer;
        host.querySelector('[data-action="code"]').click();
        check(host.hidden && !document.getElementById('template-graph-btn').hidden, 'Accès au code et retour graphique');
        document.getElementById('template-graph-btn').click();
        await wait(() => !host.hidden);
        [...alarms().querySelectorAll('li button')].find(button => button.textContent === 'overheat').click();
        check(dialog().querySelector('[name=priority]').value === '15', 'Priorité relue à partir du code');
        check(dialog().querySelector('[name=severity]').value === 'high'
            && dialog().querySelector('[name=label]').value === 'Pompe "A"'
            && preview('normal') === 'RAS' && preview('active') === 'Arrêt\nurgent', 'Gravité et libellés reconstruits depuis le code');
        check(kind(block()).value === 'AND' && kind(children(block())[1]).value === 'OR'
            && kind(children(children(block())[1])[0]).value === 'NOT', 'AND, OR et NOT reconstruits');
        dialog().querySelector('[type=button]').click();
        check(buffer === draft && host.querySelector('[data-property="name"]').value === 'displayName', 'Retour graphique sans recharger le serveur');
        choose('attributes');
        host.querySelector('[data-action="add-field"]').click();
        await wait(() => host.querySelectorAll('[data-field]').length === 2);
        const added = host.querySelector('[data-field="1"]');
        const fieldType = added.querySelector('[data-property="field_type"]');
        const fieldInitial = added.querySelector('[data-property="default_value"]');
        change(fieldType, 'Inverseur');
        check(fieldInitial.value === '{}' && buffer.includes('attribute attribute1: Inverseur {};'),
            'Initialisation automatique du type template');
        fieldInitial.focus();
        fieldInitial.setSelectionRange(1, 1);
        fieldInitial.dispatchEvent(new MouseEvent('click'));
        const options = host.querySelector('#te-initializer-options-1');
        check(options.matches(':popover-open') && options.textContent.includes('running : bool')
            && options.textContent.includes('speed : int'), 'Attributs du template et attributs herites proposes');
        fieldInitial.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', bubbles: true }));
        fieldInitial.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
        check(fieldInitial.value === '{speed: }' && buffer.includes('attribute attribute1: Inverseur {speed: };'),
            'Insertion du champ herite');
        change(fieldInitial, '{speed: 42, }');
        fieldInitial.setSelectionRange(12, 12);
        fieldInitial.dispatchEvent(new MouseEvent('click'));
        check(options.textContent.includes('running') && !options.textContent.includes('speed'),
            'Un champ deja initialise est exclu des propositions');
        change(fieldInitial, '');
        check(buffer.includes('attribute attribute1: Inverseur;'), 'Le bloc peut etre efface');
        await window.onTemplateEditorExecuted();
        const reopened = host.querySelector('[data-field="1"]');
        const reopenedInitial = reopened.querySelector('[data-property="default_value"]');
        change(reopenedInitial, '{');
        change(reopenedInitial, '{}');
        check(buffer.includes('attribute attribute1: Inverseur {};'),
            'Les accolades retapees restent un bloc apres relecture du brouillon');
        change(reopened.querySelector('[data-property="field_type"]'), 'string');
        check(reopenedInitial.value === '' && buffer.includes('attribute attribute1: string;'),
            'Initialisation retiree au retour vers un type primitif');
        const selectHistory = () => host.querySelector('[data-field="1"] [data-action="history"]');
        const historyDialog = () => host.querySelector('.te-history-dialog[open]');
        change(reopened.querySelector('[data-property="field_type"]'), 'float');
        selectHistory().click();
        let history = historyDialog();
        change(history.querySelector('[name=mode]'), 'hybrid');
        change(history.querySelector('[name=interval]'), '10');
        change(history.querySelector('[name=threshold]'), '2,5');
        change(history.querySelector('[name=scale]'), '%');
        history.querySelector('[type=submit]').click();
        check(buffer.includes('attribute historized(every 10s or change 2.5%) attribute1: float;'),
            'Historisation hybride appliquee au brouillon');
        check(selectHistory().querySelector('.te-history-mode').textContent === 'Hybride'
            && selectHistory().querySelector('.te-history-summary').textContent === '10 s · Seuil 2.5 %',
            'Le bouton resume immediatement la politique hybride');
        await window.onTemplateEditorExecuted();
        check(selectHistory().querySelector('.te-history-summary').textContent === '10 s · Seuil 2.5 %',
            'Le resume est restaure depuis le code');
        selectHistory().click();
        history = historyDialog();
        check(history.querySelector('[name=mode]').value === 'hybrid'
            && history.querySelector('[name=interval]').value === '10'
            && history.querySelector('[name=threshold]').value === '2.5'
            && history.querySelector('[name=scale]').value === '%',
            'Politique restauree depuis la declaration');
        change(history.querySelector('[name=mode]'), 'periodic');
        change(history.querySelector('[name=interval]'), '500');
        change(history.querySelector('[name=unit]'), 'ms');
        history.querySelector('[type=submit]').click();
        check(buffer.includes('attribute historized(every 500ms) attribute1: float;'),
            'Mode periodique sans seuil');
        check(selectHistory().querySelector('.te-history-summary').textContent === '500 ms',
            'Le resume periodique affiche son intervalle');
        selectHistory().click();
        history = historyDialog();
        change(history.querySelector('[name=mode]'), 'change');
        history.querySelector('[type=submit]').click();
        check(buffer.includes('attribute historized attribute1: float;'), 'Mode changement sans seuil');
        selectHistory().click();
        history = historyDialog();
        change(history.querySelector('[name=mode]'), 'off');
        history.querySelector('[type=submit]').click();
        check(buffer.includes('attribute attribute1: float;'), 'Historisation desactivee');
        check(selectHistory().querySelector('.te-history-summary').hidden, 'Pas de details quand la politique est desactivee');
        host.querySelector('[data-field="1"] [data-action="remove-field"]').click();
        await wait(() => host.querySelectorAll('[data-field]').length === 1);
        choose('methods');
        host.querySelector('[data-action="add-method"]').click();
        await wait(() => host.querySelectorAll('[data-method]').length === 2);
        host.querySelector('[data-method="1"]').click();
        check(host.querySelector('[data-method="1"]').getAttribute('aria-pressed') === 'true', 'Sélection visuelle actualisée');
        check(host.querySelector('#te-signature').value.includes('method1'), 'Signature actualisée avec la sélection');
        host.querySelector('[data-remove-method="1"]').click();
        await wait(() => host.querySelectorAll('[data-method]').length === 1);
        choose('inherited');
        const parent = host.querySelector('#te-parent'); parent.value = 'Other'; parent.dispatchEvent(new Event('change'));
        await wait(() => host.querySelector('summary').textContent === 'Other');
        check(buffer.includes('extends Other'), 'Changement de parent');
        choose('methods');
        bodyEditor().setValue('@@');
        choose('attributes');
        host.querySelector('[data-action="add-field"]').click();
        await wait(() => !host.querySelector('.te-error').hidden);
        check(buffer.includes('@@') && host.querySelectorAll('[data-field]').length === 1, 'Brouillon invalide conservé sans ajout partiel');
        host.querySelector('[data-action="code"]').click();
        document.getElementById('template-graph-btn').click();
        await wait(() => document.getElementById('output').textContent.includes('Erreur de syntaxe'));
        check(host.hidden && buffer.includes('@@'), 'Code invalide accessible et conservé');
        await window.openTemplateEditor('Locked');
        choose('methods');
        check(host.querySelector('[data-property="name"]').disabled && bodyEditor().getRawOptions().readOnly, 'Template verrouillé en lecture seule');
        await fetch('/deny-faceplates');
        await window.onTemplateEditorExecuted();
        await wait(() => host.querySelector('#te-faceplates').textContent.includes('accès'));
        check(!host.hidden, 'Absence de droit faceplate sans blocage du template');
        {
            // Vérifie la saisie libre, le diagnostic et l'insertion explicite.
            const panel = document.getElementById('editor-assistant');
            const instruction = document.getElementById('editor-assistant-instruction');
            const submit = document.getElementById('editor-assistant-submit');
            const draft = document.getElementById('editor-assistant-draft');
            const review = document.getElementById('editor-assistant-review');
            const status = document.getElementById('editor-assistant-status');
            const previousBuffer = buffer;
            await window.InstantServiceI18n.ready;
            let version = 1;
            window.editorAPI.assistantDraft = () => ({ ...window._currentEditedElement, code: buffer, version, uri: 'test:CTA' });
            window.editorAPI.matchesAssistantDraft = target => target.version === version && target.code === buffer;
            window.editorAPI.focus = () => {};
            window.newCodeArea = code => { buffer = code; return true; };
            document.getElementById('editor-assistant-toggle').click();
            check(!panel.hidden && document.activeElement === instruction && submit.disabled, 'Panneau et champ de demande');
            const grip = document.getElementById('editor-assistant-resizer');
            const initialWidth = panel.getBoundingClientRect().width;
            grip.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowLeft', cancelable: true }));
            check(panel.getBoundingClientRect().width > initialWidth, 'Poignée élargissable au clavier');
            grip.dispatchEvent(new KeyboardEvent('keydown', { key: 'Home', cancelable: true }));
            check(panel.getBoundingClientRect().width === 280 && grip.getAttribute('aria-valuenow') === '280', 'Largeur minimale accessible');
            for (const [description, diagnostic] of [
                ['Syntaxe invalide', 'Nom de template attendu'],
                ['Proposition invalide', 'Diagnostic IS'],
                ['Adapter CTA, adjust et Ventilation', 'Prévisualisation réussie.'],
            ]) {
                instruction.value = description;
                instruction.dispatchEvent(new Event('input', { bubbles: true }));
                submit.click();
                await wait(() => status.textContent === diagnostic);
                if (description === 'Syntaxe invalide') {
                    check(document.getElementById('editor-assistant-code').textContent === 'template {', 'Code rejeté visible');
                }
                check(buffer === previousBuffer, 'Brouillon intact avant insertion');
                check(review.hidden === description.endsWith('invalide'), 'Insertion réservée au code validé');
            }
            check(document.getElementById('editor-assistant-code').textContent.includes('cta_1: CTA;'), 'Code IS proposé visible');
            draft.click();
            await wait(() => buffer.includes('global Ventilation') && buffer.includes('template CTA') && buffer.includes('function adjust'));
            // Une modification vise le brouillon ouvert et devient obsolète après une nouvelle saisie.
            window._currentEditedElement = { kind: 'template', name: 'CTA' };
            buffer = 'template CTA { attribute vitesse: int = 17; }';
            window.editorAPI.applyAssistantEdit = (target, code) => {
                if (!window.editorAPI.matchesAssistantDraft(target)) return false;
                buffer = code;
                return true;
            };
            document.dispatchEvent(new Event('editor-assistant-buffer-change'));
            instruction.value = 'Modifier la vitesse';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            const history = document.getElementById('editor-assistant-history');
            await wait(() => history.textContent.includes('Quelle vitesse ?') && !instruction.disabled);
            check(!history.hidden && !instruction.value && review.hidden, 'La clarification reste dans le fil');
            window.InstantServiceI18n.setLanguage('en');
            check(document.getElementById('editor-assistant-title').textContent === 'Code Assistant'
                && document.getElementById('editor-assistant-instruction-label').textContent === 'Answer the question'
                && document.getElementById('editor-assistant-close').getAttribute('aria-label') === 'Close assistant'
                && instruction.placeholder.startsWith('Describe a template')
                && submit.textContent.includes('Send') && history.textContent.includes('Quelle vitesse ?'),
                'Le panneau et ses libellés dynamiques sont traduits, avec la conversation intacte');
            window.InstantServiceI18n.setLanguage('fr');
            check(document.getElementById('editor-assistant-instruction-label').textContent === 'Réponds à la question',
                'Retour des libellés en français');
            version++;
            buffer = buffer.replace('17', '18');
            document.dispatchEvent(new Event('editor-assistant-buffer-change'));
            instruction.value = 'Passe-la à 25';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            await wait(() => status.textContent === 'Prévisualisation réussie.' && !review.hidden);
            const diff = document.getElementById('editor-assistant-diff');
            check(review.parentElement.classList.contains('editor-panel') && diff.querySelector('.monaco-diff-editor'),
                'Diff Monaco dans la zone de code principale');
            document.getElementById('editor-assistant-reject').click();
            check(review.hidden && buffer.includes('= 18') && !buffer.includes('function adjust'),
                'Refus global sans modification du brouillon');
            instruction.value = 'Passe-la à 25';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            await wait(() => status.textContent === 'Prévisualisation réussie.' && !review.hidden);
            check(buffer.includes('= 18'), 'Code initial conservé jusqu’à l’insertion');
            version++;
            buffer = buffer.replace('18', '19');
            document.dispatchEvent(new Event('editor-assistant-buffer-change'));
            check(review.hidden && status.textContent.includes('a changé') && buffer.includes('= 19'), 'Proposition obsolète bloquée');
            instruction.value = 'Applique la même vitesse';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            await wait(() => status.textContent === 'Prévisualisation réussie.' && !review.hidden);
            draft.click();
            check(review.hidden && buffer.includes('= 25') && buffer.includes('function adjust')
                && buffer.includes('global Plant') && window._currentEditedElement.name === 'CTA',
                'Toutes les déclarations approuvées dans le même brouillon');
            let dialog = false;
            window.uiConfirm = window.uiAlert = async () => { dialog = true; };
            let checkedImpact;
            window.checkImpactBeforeDelete = async (kind, name) => { checkedImpact = [kind, name]; };
            await new window.ContextMenu().deleteTemplate({ name: 'Parent' });
            check(checkedImpact?.join('/') === 'template/Parent' && !dialog,
                'Suppression du template via le panneau xref avant toute confirmation');

            const inspect = document.getElementById('editor-assistant-inspect');
            check(!inspect.checked, 'Inspection désactivée par défaut');
            inspect.click();
            const editedTemplate = window._currentEditedElement;
            window._currentEditedElement = null;
            document.dispatchEvent(new Event('editor-assistant-buffer-change'));
            check(!inspect.checked, 'Activation limitée au fil courant');
            window._currentEditedElement = editedTemplate;
            document.dispatchEvent(new Event('editor-assistant-buffer-change'));
            check(inspect.checked, 'Activation retrouvée sur le fil du template');
            instruction.value = 'Diagnostique la vitesse';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            await wait(() => history.textContent.includes('La vitesse est de 25') && !instruction.disabled);
            check(history.textContent.includes('Plant.pump.speed') && review.hidden, 'Diagnostic et chemin consulté visibles');
            window.InstantServiceI18n.setLanguage('en');
            check(history.textContent.includes('Consulted') && history.textContent.includes('Plant.pump.speed'),
                'Le libellé des lectures suit la langue du panneau');
            window.InstantServiceI18n.setLanguage('fr');
            document.getElementById('editor-assistant-reset').click();
            await wait(() => !inspect.checked && history.hidden);
            check(!inspect.checked && history.hidden, 'Un nouveau fil réinitialise l’inspection');
            const provider = document.getElementById('editor-assistant-provider');
            const attachments = document.getElementById('editor-assistant-attachments');
            check(getComputedStyle(attachments).display === 'none' && instruction.maxLength === 2000, 'Ollama conserve sa saisie habituelle');
            provider.value = 'chatgpt';
            provider.dispatchEvent(new Event('change'));
            check(!attachments.hidden && instruction.maxLength === 16000, 'Prompts longs et fichiers avec ChatGPT');
            const files = document.getElementById('editor-assistant-files');
            const transfer = new DataTransfer();
            transfer.items.add(new File(['<pump/>'], 'notes.xml'));
            transfer.items.add(new File(['%PDF-1.7'], 'plan.pdf'));
            files.files = transfer.files;
            files.dispatchEvent(new Event('change'));
            const attached = document.getElementById('editor-assistant-attachment-list');
            check(attached.querySelectorAll('button').length === 2, 'Sélection de plusieurs pièces jointes');

            instruction.value = 'Demande longue ' + 'a'.repeat(3500);
            instruction.dispatchEvent(new Event('input'));
            await wait(() => !submit.disabled);
            submit.click();
            await wait(() => history.textContent.includes('Deux pièces jointes reçues') && !instruction.disabled);
            attached.querySelector('button').click();
            instruction.value = 'Suite avec un seul fichier';
            instruction.dispatchEvent(new Event('input'));
            submit.click();
            await wait(() => history.textContent.includes('Un fichier et la demande longue précédente reçus'));
            document.getElementById('editor-assistant-close').click();
            check(panel.hidden, 'Fermeture du panneau');
        }
        result.textContent = 'PASS';
    } catch (error) { result.textContent = error.stack; }
};

const editorPage = fs.readFileSync(path.join(root, 'web/editor/index.html'), 'utf8');
const assistantMarkup = editorPage.match(/<button id="editor-assistant-toggle".*?<\/button>/)[0] + '<div id=\"assistant-panel-mount\"></div>';
const ventilationCode = 'template CTA { attribute vitesse: int = 20; }\nfunction adjust(): int { return 20; }\nglobal Ventilation {\n    cta_1: CTA;\n    cta_2: CTA;\n}\n';
const reviewMarkup = editorPage.match(/<section id="editor-assistant-review"[\s\S]*?<\/section>/)[0];
const editCode = 'template CTA { attribute vitesse: int = 25; }\nfunction adjust() {}\nglobal Plant { fan: CTA; }';
let deny = false;
const history = [];
const server = http.createServer(async (request, response) => {
    const url = new URL(request.url, 'http://localhost');
    if (url.pathname === '/') {
        response.setHeader('Content-Type', 'text/html; charset=utf-8');
        return response.end(`<!doctype html><html><head><link rel="stylesheet" href="/editor/styles.css"><link rel="stylesheet" href="/editor/dark-modern.css"><link rel="stylesheet" href="/editor/template-editor.css"><link rel="stylesheet" href="/common/ai/panel.css">
            <script src="/common/ai/i18n.js"></script><script src="/editor/i18n.js"></script><script src="/common/i18n.js"></script>
            <style>body { margin:0; height:100vh; display:flex; flex-direction:column; font-family: 'Segoe UI', sans-serif; } #output { display:none; } #test-result { position:fixed; bottom:0; right:0; }</style></head><body>
            <div class="editor-panel"><div id="editor"></div>${reviewMarkup}</div><div id="output"></div><button id="template-graph-btn" hidden></button><div id="template-editor-view" hidden></div>
            <script src="/editor/monaco-editor/min/vs/loader.js"></script>
            <script>window.SERVER_URL = ''; require.config({paths:{vs:'/editor/monaco-editor/min/vs'}});</script>
            <script src="/editor/api-utils.js"></script><script src="/editor/template-document.js"></script>
            <script src="/editor/template-alarms.js"></script><script src="/editor/template-editor-view.js"></script><script src="/editor/template-faceplates.js"></script>
            <script src="/editor/template-editor.js"></script><script src="/editor/context-menu.js"></script>${assistantMarkup}<script src="/common/ai/panel.js"></script><script src="/common/ai/provider.js"></script><script src="/editor/editor-assistant-diff.js"></script><script src="/common/ai/resizer.js"></script><script src="/editor/editor-assistant-review.js"></script><script src="/common/ai/conversation.js"></script><script src="/checks.js"></script></body></html>`);
    }
    if (url.pathname === '/checks.js') {
        response.setHeader('Content-Type', 'application/javascript'); return response.end(`window.addEventListener('DOMContentLoaded',()=>(${checks})());`);
    }
    if (url.pathname === '/api/config/ui') {
        response.setHeader('Content-Type', 'application/json');
        return response.end(JSON.stringify({ default_language: 'fr', allow_language_selection: true }));
    }
    if (url.pathname === '/deny-faceplates') { deny = true; return response.end(); }
    if (url.pathname === '/api/ai/chatgpt') {
        response.setHeader('Content-Type', 'application/json');
        return response.end(JSON.stringify({ connected: true, models: [{ slug: 'fixture', display_name: 'Fixture' }] }));
    }
    if (url.pathname === '/api/ai/conversation') {
        if (request.method === 'DELETE') {
            history.length = 0;
            response.statusCode = 204;
            return response.end();
        }
        response.setHeader('Content-Type', 'application/json');
        return response.end(JSON.stringify(history));
    }
    if (url.pathname === '/api/ai/editor/proposal' && request.method === 'POST') {
        response.setHeader('Content-Type', 'application/json');
        let body = ''; for await (const chunk of request) body += chunk;
        const { instruction, target, inspect_project, attachments, provider } = JSON.parse(body);
        const send = reply => {
            const type = reply.answer ? 'answer' : reply.clarification ? 'clarification' : 'proposal';
            history.push({ instruction, type, ...reply });
            if (history.length > 8) history.shift();
            return response.end(JSON.stringify(reply));
        };
        if (provider === 'chatgpt' && instruction.startsWith('Demande longue ')) {
            const valid = instruction.length > 3500 && attachments?.length === 2
                && attachments[0].name === 'notes.xml' && Buffer.from(attachments[0].data, 'base64').toString() === '<pump/>'
                && attachments[1].name === 'plan.pdf' && Buffer.from(attachments[1].data, 'base64').toString() === '%PDF-1.7';
            return send({ clarification: valid ? 'Deux pièces jointes reçues' : 'Pièces manquantes' });
        }
        if (provider === 'chatgpt' && instruction === 'Suite avec un seul fichier') {
            const valid = attachments?.length === 1 && attachments[0].name === 'plan.pdf'
                && history.some(turn => turn.instruction.startsWith('Demande longue ') && turn.instruction.length > 3500);
            return send({ clarification: valid
                ? 'Un fichier et la demande longue précédente reçus' : 'Historique ou fichier manquant' });
        }
        if (instruction === 'Diagnostique la vitesse') {
            return send(inspect_project
                ? { answer: 'La vitesse est de 25', inspections: ['Plant.pump.speed (2026-11-24T12:00:00Z)'] }
                : { clarification: 'Inspection désactivée' });
        }
        if (instruction === 'Modifier la vitesse') {
            return send({ clarification: 'Quelle vitesse ?' });
        }
        if (instruction === 'Passe-la à 25' || instruction === 'Applique la même vitesse') {
            const firstFollowUp = instruction === 'Passe-la à 25';
            const valid = target?.kind === 'template' && target?.name === 'CTA'
                && target.code.includes(firstFollowUp ? '= 18' : '= 19')
                && history.some(turn => turn.instruction === 'Modifier la vitesse' && turn.clarification === 'Quelle vitesse ?')
                && (firstFollowUp || history.some(turn => turn.code === editCode));
            return send({ code: valid ? editCode : '', edits_active_target: true,
                baseline: target?.code + '\nfunction adjust() {}', diagnostic: valid ? null : 'Brouillon absent' });
        }
        if (instruction === 'Syntaxe invalide') {
            return send({ code: 'template {', diagnostic: 'Nom de template attendu' });
        }
        const code = instruction === 'Proposition invalide'
            ? 'global Ventilation { cta_1: Unknown; }'
            : instruction === 'Adapter CTA, adjust et Ventilation' ? ventilationCode : '';
        const baseline = code === ventilationCode
            ? 'template CTA { attribute vitesse: int = 17; }\nfunction adjust(): int { return 17; }\nglobal Ventilation { cta_1: CTA; }'
            : undefined;
        return send({ code, baseline });
    }
    if (url.pathname === '/api/preview' && request.method === 'POST') {
        let body = ''; for await (const chunk of request) body += chunk;
        const { code, allow_redefinitions, original_kind, original_name } = JSON.parse(body);
        response.setHeader('Content-Type', 'application/json');
        const modification = code === editCode && allow_redefinitions === true && original_kind === 'template' && original_name === 'CTA';
        const creation = code === ventilationCode && allow_redefinitions === true && original_kind === null;
        const success = modification || creation;
        const redefinitions = success ? {
            templates: [{ name: 'CTA', exists: true }],
            functions: [{ name: 'adjust', exists: true }],
            global_sections: creation ? [{ name: 'Ventilation', exists: true }] : []
        } : null;
        return response.end(JSON.stringify({ success, error: success ? null : 'Diagnostic IS', redefinitions }));
    }
    if (url.pathname === '/api/faceplates') {
        response.setHeader('Content-Type', 'application/json');
        response.statusCode = deny ? 403 : 200;
        return response.end(JSON.stringify(deny ? { error: 'Droit manquant' } : [{ id: 'pump', name: 'Pump faceplate', template: 'Pump', symbolName: 'PumpSymbol' }]));
    }
    if (url.pathname === '/api/context/template_editor') {
        let body = ''; for await (const chunk of request) body += chunk;
        const { code } = JSON.parse(body);
        if (code.includes('@@')) { response.statusCode = 400; return response.end('Erreur de syntaxe'); }
        response.setHeader('Content-Type', 'application/json'); return response.end(JSON.stringify(describe(code)));
    }
    const web = path.join(root, 'web');
    const file = path.resolve(web, '.' + url.pathname);
    if (!file.startsWith(web + path.sep) || !fs.existsSync(file)) { response.statusCode = 404; return response.end(); }
    response.setHeader('Content-Type', file.endsWith('.js') ? 'application/javascript' : file.endsWith('.css') ? 'text/css' : 'application/octet-stream');
    response.end(fs.readFileSync(file));
});
(async () => {
    let browser;
    try {
        server.listen(0, '127.0.0.1'); await once(server, 'listening');
        fs.mkdirSync(path.join(root, 'target'), { recursive: true });
        const profile = fs.mkdtempSync(path.join(root, 'target', 'template-editor-browser-'));
        browser = spawn(chrome, ['--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
            '--window-size=1440,1000',
            ...(process.env.TEMPLATE_EDITOR_SCREENSHOT ? [`--screenshot=${process.env.TEMPLATE_EDITOR_SCREENSHOT}`] : []),
            `--user-data-dir=${profile}`, '--dump-dom', '--virtual-time-budget=20000',
            `http://127.0.0.1:${server.address().port}`], { windowsHide: true });
        let output = ''; browser.stdout.on('data', data => { output += data; });
        let errors = ''; browser.stderr.on('data', data => { errors += data; });
        const timer = setTimeout(() => browser.kill(), 45000);
        try { await once(browser, 'close'); } finally { clearTimeout(timer); }
        const result = output.match(/<pre id="test-result">([\s\S]*?)<\/pre>/)?.[1];
        assert.equal(result, 'PASS', result || errors || output.slice(-3000));
        console.log('PASS: template form, real Monaco, inheritance, code round trip, drafts, locked templates and faceplates.');
    } finally { browser?.kill(); server.close(); }
})().catch(error => { console.error(error); process.exitCode = 1; });
