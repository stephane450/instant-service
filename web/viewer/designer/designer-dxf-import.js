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
/*
 * Import d'un plan DXF comme fond de synoptique.
 *
 * Le serveur lit le fichier une fois et le garde en session ; ce dialogue ne fait ensuite
 * qu'envoyer la recette (calques, types et blocs masqués, cadre, options) et afficher
 * l'aperçu rendu. Le résultat est une image SVG figée, verrouillée à l'arrière-plan, qui
 * garde sa recette (`dxfImport`) pour pouvoir être réimportée avec d'autres réglages ou
 * depuis un nouvel indice du plan.
 */
(function (root) {
    'use strict';

    const API = '/api/designer/dxf-import';
    const layoutStorageKey = 'designer.dxf-import.layout';
    /** Délai d'attente après un réglage avant de redemander l'aperçu. */
    const PREVIEW_DELAY_MS = 250;
    /** Distance de capture d'un clic sur l'aperçu, en pixels écran. */
    const PICK_RADIUS_PX = 6;
    /** Déplacement en deçà duquel un appui-relâché est un clic et non un glisser. */
    const CLICK_SLOP_PX = 4;

    function element(tag, className, text) {
        const node = document.createElement(tag);
        if (className) node.className = className;
        if (text !== undefined) node.textContent = text;
        return node;
    }

    function formatCount(value) {
        return Number(value || 0).toLocaleString('fr-FR');
    }

    function formatSize(bytes) {
        return bytes >= 1048576 ? `${(bytes / 1048576).toFixed(1)} Mo` : `${Math.ceil(bytes / 1024)} Ko`;
    }

    async function responseError(response) {
        const text = await response.text().catch(() => '');
        return new Error(text || `Erreur ${response.status}`);
    }

    async function postJson(url, body, signal) {
        const response = await fetch(url, {
            method: 'POST',
            credentials: 'include',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
            signal
        });
        if (!response.ok) throw await responseError(response);
        return response.json();
    }

    /** Envoi du fichier brut, avec suivi de progression : un plan dépasse souvent 100 Mo. */
    function upload(file, onProgress) {
        return new Promise((resolve, reject) => {
            const request = new XMLHttpRequest();
            request.open('POST', `${API}?name=${encodeURIComponent(file.name)}`);
            request.withCredentials = true;
            request.setRequestHeader('Content-Type', 'application/octet-stream');
            request.upload.onprogress = event => {
                if (event.lengthComputable) onProgress(event.loaded / event.total);
            };
            request.upload.onload = () => onProgress(1);
            request.onload = () => {
                if (request.status >= 200 && request.status < 300) {
                    try {
                        resolve(JSON.parse(request.responseText));
                    } catch (error) {
                        reject(error);
                    }
                } else if (request.status === 413) {
                    reject(new Error('Le fichier dépasse la taille autorisée par le serveur (server.max_dxf_upload_mb).'));
                } else {
                    reject(new Error(request.responseText || `Erreur ${request.status}`));
                }
            };
            request.onerror = () => reject(new Error('Envoi du fichier impossible.'));
            request.send(file);
        });
    }

    function chooseFile() {
        return new Promise(resolve => {
            const input = document.createElement('input');
            input.type = 'file';
            input.accept = '.dxf';
            input.addEventListener('change', () => resolve(input.files[0] || null), { once: true });
            input.addEventListener('cancel', () => resolve(null), { once: true });
            input.click();
        });
    }

    class DxfImportDialog {
        /**
         * @param designer instance du designer
         * @param target forme image à réimporter, ou null pour un nouveau fond
         */
        constructor(designer, target) {
            this.designer = designer;
            this.target = target;
            this.session = null;
            this.summary = null;
            this.recipe = null;
            this.preview = null;
            this.newLayers = new Set();
            this.previewUrl = null;
            this.previewTimer = null;
            this.previewAbort = null;
            this.previewSequence = 0;
            // Zoom et position de l'aperçu dans sa zone d'affichage.
            this.view = { scale: 1, x: 0, y: 0 };
            this.cropping = false;
            this.onKeyDown = event => {
                if (event.key === 'Escape') this.cancelOrClose();
            };
        }

        async start() {
            const file = await chooseFile();
            if (!file) return;
            if (!/\.dxf$/i.test(file.name)) {
                await root.modal.alert('Choisissez un fichier .dxf. Les fichiers DWG doivent d’abord être enregistrés au format DXF.', 'Import DXF');
                return;
            }
            this.build(file.name);
            this.setBusy(`Envoi de ${file.name} (${formatSize(file.size)})…`);
            try {
                const opened = await upload(file, ratio => {
                    this.setBusy(ratio < 1 ? `Envoi du fichier : ${Math.round(ratio * 100)} %` : 'Lecture du plan sur le serveur…');
                });
                this.session = opened.session;
                this.summary = opened.summary;
                this.recipe = this.initialRecipe(opened.recipe, file.name);
                this.renderSidebar();
                this.setBusy(null);
                this.refresh(true);
            } catch (error) {
                this.close();
                await root.modal.alert(error.message, 'Import DXF impossible');
            }
        }

        /** Recette de départ : celle du serveur pour un premier import, celle de l'image sinon. */
        initialRecipe(proposed, fileName) {
            const previous = this.target?.dxfImport;
            if (!previous) return proposed;
            const known = new Set(previous.knownLayers || []);
            // Un calque apparu depuis le dernier import est signalé, et masqué s'il ne
            // l'était pas dans AutoCAD : il ne doit pas surgir sans qu'on l'ait choisi.
            const hiddenByDefault = new Set(proposed.hiddenLayers);
            const hidden = new Set(previous.hiddenLayers || []);
            for (const layer of this.summary.layers) {
                if (known.size && !known.has(layer.name)) {
                    this.newLayers.add(layer.name);
                    if (hiddenByDefault.has(layer.name)) hidden.add(layer.name);
                }
            }
            // Une édition annulée ne doit pas modifier les filtres du fond existant.
            const textFilter = { ...proposed.textFilter, ...previous.textFilter };
            return { ...proposed, ...previous, textFilter, sourceFile: fileName, hiddenLayers: [...hidden] };
        }

        // ------------------------------------------------------------------ structure

        build(fileName) {
            this.overlay = element('div', 'dxf-import-overlay');
            const dialog = element('div', 'dxf-import-dialog');
            this.dialog = dialog;
            let layout;
            try {
                layout = JSON.parse(localStorage.getItem(layoutStorageKey));
            } catch {}
            for (const dimension of ['width', 'height']) {
                const size = layout?.[dimension];
                if (Number.isFinite(size) && size > 0) dialog.style[dimension] = `${size}px`;
            }
            dialog.setAttribute('role', 'dialog');
            dialog.setAttribute('aria-modal', 'true');
            dialog.setAttribute('aria-label', 'Import de fond de plan DXF');

            const header = element('header', 'dxf-import-header');
            header.appendChild(element('h3', null, this.target ? 'Réimporter le fond de plan DXF' : 'Importer un fond de plan DXF'));
            header.appendChild(element('span', 'dxf-import-file', fileName));
            dialog.appendChild(header);

            const body = element('div', 'dxf-import-body');
            this.sidebar = element('aside', 'dxf-import-sidebar');
            this.layersPane = element('div', 'dxf-import-layers');
            this.layersPane.id = 'dxf-import-layers';
            this.settingsPane = element('div', 'dxf-import-settings');
            const splitter = element('div', 'dxf-import-layer-splitter');
            this.bindLayerSplitter(splitter, layout?.layerShare);
            this.sidebar.append(this.layersPane, splitter, this.settingsPane);
            body.appendChild(this.sidebar);

            const main = element('section', 'dxf-import-main');
            const tools = element('div', 'dxf-import-tools');
            this.cropButton = element('button', null, 'Recadrer');
            this.cropButton.type = 'button';
            this.cropButton.title = 'Glisser sur l’aperçu pour choisir la portion du plan à garder';
            this.cropButton.addEventListener('click', () => this.setCropping(!this.cropping));
            const autoFrame = element('button', null, 'Cadre automatique');
            autoFrame.type = 'button';
            autoFrame.title = 'Recalculer le cadre sur les éléments visibles';
            autoFrame.addEventListener('click', () => {
                this.recipe.frame = null;
                this.refresh(true);
            });
            const fit = element('button', null, 'Ajuster');
            fit.type = 'button';
            fit.title = 'Afficher tout l’aperçu';
            fit.addEventListener('click', () => this.fitView());
            tools.append(this.cropButton, autoFrame, fit);
            tools.appendChild(element('span', 'dxf-import-hint', 'Molette : zoom · Glisser : déplacer · Clic : masquer un élément'));
            main.appendChild(tools);

            this.stage = element('div', 'dxf-import-stage');
            this.canvas = element('div', 'dxf-import-canvas');
            this.image = element('img');
            this.image.alt = 'Aperçu du fond de plan';
            this.image.draggable = false;
            this.canvas.appendChild(this.image);
            this.cropBox = element('div', 'dxf-import-crop');
            this.cropBox.hidden = true;
            this.stage.append(this.canvas, this.cropBox);
            this.busy = element('div', 'dxf-import-busy');
            this.stage.appendChild(this.busy);
            this.menu = element('div', 'dxf-import-menu');
            this.menu.hidden = true;
            this.stage.appendChild(this.menu);
            main.appendChild(this.stage);
            this.status = element('div', 'dxf-import-status');
            main.appendChild(this.status);
            body.appendChild(main);
            dialog.appendChild(body);

            const footer = element('footer', 'dxf-import-footer');
            const cancel = element('button', 'dxf-import-cancel', 'Annuler');
            cancel.type = 'button';
            cancel.addEventListener('click', () => this.close());
            this.insertButton = element('button', 'dxf-import-insert', this.target ? 'Remplacer le fond' : 'Insérer le fond');
            this.insertButton.type = 'button';
            this.insertButton.disabled = true;
            this.insertButton.addEventListener('click', () => this.insert());
            footer.append(cancel, this.insertButton);
            dialog.appendChild(footer);

            this.overlay.appendChild(dialog);
            document.body.appendChild(this.overlay);
            document.addEventListener('keydown', this.onKeyDown);
            this.bindStage();
            this.stageSizeObserver = new ResizeObserver(() => {
                if (this.fitted) this.fitView();
            });
            this.stageSizeObserver.observe(this.stage);
        }

        bindLayerSplitter(splitter, savedShare) {
            const minimum = 20;
            const maximum = 80;
            let share = 48;
            let drag = null;

            splitter.tabIndex = 0;
            splitter.setAttribute('role', 'separator');
            splitter.setAttribute('aria-orientation', 'horizontal');
            splitter.setAttribute('aria-label', 'Hauteur du panneau des calques');
            splitter.setAttribute('aria-controls', this.layersPane.id);
            splitter.setAttribute('aria-valuemin', minimum);
            splitter.setAttribute('aria-valuemax', maximum);

            const resize = value => {
                share = Math.max(minimum, Math.min(maximum, value));
                this.layerShare = share;
                this.sidebar.style.setProperty('--dxf-layers-share', `${share}%`);
                splitter.setAttribute('aria-valuenow', Math.round(share));
            };
            resize(Number.isFinite(savedShare) ? savedShare : share);

            splitter.addEventListener('pointerdown', event => {
                if (event.button !== 0 || drag) return;
                event.preventDefault();
                splitter.focus();
                splitter.setPointerCapture(event.pointerId);
                splitter.classList.add('dragging');
                drag = { id: event.pointerId, y: event.clientY, share };
            });
            splitter.addEventListener('pointermove', event => {
                if (drag?.id !== event.pointerId || !this.sidebar.clientHeight) return;
                resize(drag.share + 100 * (event.clientY - drag.y) / this.sidebar.clientHeight);
            });
            splitter.addEventListener('lostpointercapture', event => {
                if (drag?.id !== event.pointerId) return;
                drag = null;
                splitter.classList.remove('dragging');
            });
            splitter.addEventListener('keydown', event => {
                if (event.key === 'ArrowUp') resize(share - 5);
                else if (event.key === 'ArrowDown') resize(share + 5);
                else if (event.key === 'Home') resize(minimum);
                else if (event.key === 'End') resize(maximum);
                else return;
                event.preventDefault();
            });
        }

        setBusy(message) {
            this.busy.hidden = !message;
            this.busy.textContent = message || '';
            if (this.insertButton) this.insertButton.disabled = Boolean(message) || !this.preview?.frame;
        }

        // ------------------------------------------------------------------ panneau latéral

        renderSidebar() {
            this.layersPane.replaceChildren(this.layersSection());
            this.settingsPane.replaceChildren(this.typesSection(), this.textFilterSection(), this.blocksSection(), this.optionsSection(), this.reportSection());
        }

        section(title) {
            const section = element('section', 'dxf-import-section');
            section.appendChild(element('h4', null, title));
            return section;
        }

        /** Case à cocher « visible » : cochée quand le nom n'est pas dans la liste masquée. */
        visibilityRow(list, name, label, count, extra) {
            const row = element('label', 'dxf-import-row');
            const input = element('input');
            input.type = 'checkbox';
            input.checked = !this.recipe[list].includes(name);
            input.addEventListener('change', () => {
                this.setHidden(list, name, !input.checked);
            });
            row.appendChild(input);
            if (extra) row.appendChild(extra);
            const text = element('span', 'dxf-import-name', label);
            text.title = label;
            row.appendChild(text);
            if (count !== undefined) row.appendChild(element('span', 'dxf-import-count', formatCount(count)));
            return row;
        }

        setHidden(list, name, hidden) {
            const names = new Set(this.recipe[list]);
            if (hidden) names.add(name);
            else names.delete(name);
            this.recipe[list] = [...names];
            this.refresh();
        }

        layersSection() {
            const section = this.section(`Calques (${this.summary.layers.length})`);
            const actions = element('div', 'dxf-import-actions');
            const filter = element('input', 'dxf-import-filter');
            filter.type = 'search';
            filter.placeholder = 'Filtrer les calques';
            const showAll = element('button', null, 'Tout afficher');
            const hideAll = element('button', null, 'Tout masquer');
            showAll.type = hideAll.type = 'button';
            actions.append(filter, showAll, hideAll);
            section.appendChild(actions);
            const list = element('div', 'dxf-import-list');
            section.appendChild(list);

            const visibleLayers = () => {
                const needle = filter.value.trim().toLowerCase();
                return this.summary.layers.filter(layer => !needle || layer.name.toLowerCase().includes(needle));
            };
            const fill = () => {
                list.replaceChildren(...visibleLayers().map(layer => {
                    const row = this.visibilityRow('hiddenLayers', layer.name, layer.name, layer.count, this.layerColorPicker(layer, fill));
                    const notes = [];
                    if (this.newLayers.has(layer.name)) notes.push('nouveau');
                    if (layer.frozen) notes.push('gelé');
                    if (layer.off) notes.push('éteint');
                    for (const note of notes) row.insertBefore(element('span', `dxf-import-badge${note === 'nouveau' ? ' is-new' : ''}`, note), row.lastChild);
                    return row;
                }));
            };
            // Les boutons agissent sur les calques filtrés : « Tout masquer » puis filtrer
            // « MUR » et « Tout afficher » ne garde que les murs.
            const setAll = hidden => {
                const names = new Set(this.recipe.hiddenLayers);
                for (const layer of visibleLayers()) {
                    if (hidden) names.add(layer.name);
                    else names.delete(layer.name);
                }
                this.recipe.hiddenLayers = [...names];
                fill();
                this.refresh();
            };
            filter.addEventListener('input', fill);
            showAll.addEventListener('click', () => setAll(false));
            hideAll.addEventListener('click', () => setAll(true));
            this.refillLayers = fill;
            fill();
            return section;
        }

        /**
         * Couleur du calque, modifiable : la couleur choisie remplace celle d'AutoCAD pour
         * tout ce qui est tracé sur le calque, et s'enregistre dans la recette.
         */
        layerColorPicker(layer, refill) {
            const wrapper = element('span', 'dxf-import-color');
            const substituted = this.recipe.layerColors?.[layer.name];
            const input = element('input');
            input.type = 'color';
            input.value = substituted || layer.color;
            input.title = substituted ? `Couleur imposée (AutoCAD : ${layer.color})` : 'Changer la couleur du calque';
            input.addEventListener('change', () => this.setLayerColor(layer.name, input.value));
            wrapper.appendChild(input);
            if (substituted) {
                wrapper.classList.add('is-substituted');
                const reset = element('button', 'dxf-import-remove', '↺');
                reset.type = 'button';
                reset.title = `Revenir à la couleur d’AutoCAD (${layer.color})`;
                reset.addEventListener('click', event => {
                    event.preventDefault();
                    this.setLayerColor(layer.name, null);
                    refill();
                });
                wrapper.appendChild(reset);
            }
            return wrapper;
        }

        setLayerColor(name, color) {
            const colors = { ...(this.recipe.layerColors || {}) };
            if (color) colors[name] = color;
            else delete colors[name];
            this.recipe.layerColors = colors;
            this.refillLayers?.();
            this.refresh();
        }

        typesSection() {
            const section = this.section('Types d’entités');
            const list = element('div', 'dxf-import-list is-short');
            for (const type of this.summary.types) {
                list.appendChild(this.visibilityRow('hiddenTypes', type.name, type.name, type.count));
            }
            section.appendChild(list);
            return section;
        }

        blocksSection() {
            const section = this.section('Blocs exclus');
            const list = element('div', 'dxf-import-list is-short');
            if (!this.recipe.hiddenBlocks.length) {
                list.appendChild(element('p', 'dxf-import-empty', 'Aucun. Cliquez un élément de l’aperçu pour exclure son bloc.'));
            }
            for (const name of this.recipe.hiddenBlocks) {
                const row = element('div', 'dxf-import-row');
                const text = element('span', 'dxf-import-name', name);
                text.title = name;
                const remove = element('button', 'dxf-import-remove', '×');
                remove.type = 'button';
                remove.title = 'Réafficher ce bloc';
                remove.addEventListener('click', () => {
                    this.setHidden('hiddenBlocks', name, false);
                    this.renderSidebar();
                });
                row.append(text, remove);
                list.appendChild(row);
            }
            section.appendChild(list);
            return section;
        }

        // Une ligne par motif permet aussi de coller une liste de repères.
        // Le serveur reste seul responsable de la correspondance et des priorités.
        textFilterSection() {
            const section = this.section('Filtrage des textes');
            const panel = element('div', 'dxf-import-text-filter');
            const filter = this.recipe.textFilter;
            const fields = element('div');
            fields.hidden = !filter.enabled;
            const toggle = (key, title) => {
                const label = element('label', 'dxf-import-row');
                const input = element('input');
                input.type = 'checkbox';
                input.checked = filter[key];
                input.addEventListener('change', () => {
                    filter[key] = input.checked;
                    fields.hidden = !filter.enabled;
                    this.refresh();
                });
                label.append(input, title);
                return label;
            };
            const patterns = (key, title, placeholder) => {
                const label = element('label', 'dxf-import-patterns', title);
                const input = element('textarea');
                input.rows = 2;
                input.spellcheck = false;
                input.placeholder = placeholder;
                input.value = filter[key].join('\n');
                input.addEventListener('input', () => {
                    filter[key] = input.value.split('\n').map(line => line.trim()).filter(Boolean);
                    this.refresh();
                });
                label.appendChild(input);
                return label;
            };
            fields.append(
                element('small', null, 'Un motif par ligne. * remplace zéro ou plusieurs caractères, ? un seul.'),
                patterns('include', 'Inclure uniquement', 'Ex. CTA*  ·  Vide pour tout inclure'),
                patterns('exclude', 'Exclure en priorité', 'Ex. *ESSAI*'),
                toggle('caseSensitive', 'Respecter la casse')
            );
            this.textCount = element('small');
            panel.append(toggle('enabled', 'Activer le filtrage'), fields, this.textCount);
            section.appendChild(panel);
            return section;
        }

        optionsSection() {
            const section = this.section('Rendu');
            const number = (label, key, min, max, step, title) => {
                const row = element('label', 'dxf-import-option');
                row.title = title;
                row.appendChild(element('span', null, label));
                const input = element('input');
                input.type = 'number';
                Object.assign(input, { min, max, step, value: this.recipe[key] });
                input.addEventListener('change', () => {
                    const value = Number(input.value);
                    if (Number.isFinite(value)) {
                        this.recipe[key] = Math.min(max, Math.max(min, value));
                        input.value = this.recipe[key];
                        this.refresh();
                    }
                });
                row.appendChild(input);
                return row;
            };
            const toggle = (label, key, title) => {
                const row = element('label', 'dxf-import-option');
                row.title = title;
                const input = element('input');
                input.type = 'checkbox';
                input.checked = Boolean(this.recipe[key]);
                input.addEventListener('change', () => {
                    this.recipe[key] = input.checked;
                    this.refresh();
                });
                row.append(input, element('span', null, label));
                return row;
            };
            const background = element('label', 'dxf-import-option');
            background.appendChild(element('span', null, 'Fond'));
            const color = element('input');
            color.type = 'color';
            color.value = this.recipe.background;
            color.addEventListener('change', () => {
                this.recipe.background = color.value;
                this.refresh();
            });
            background.appendChild(color);
            section.append(
                number('Largeur (px)', 'width', 200, 20000, 100, 'Largeur de l’image produite : fixe la finesse des traits et des textes'),
                number('Épaisseur des traits', 'strokeWidth', 0.05, 20, 0.1, 'Épaisseur des traits, en pixels de l’image'),
                toggle('Textes', 'texts', 'Afficher les textes du plan'),
                number('Texte minimal (px)', 'minTextSize', 0, 200, 0.5, 'Les textes plus petits, illisibles à l’échelle du fond, sont omis'),
                background,
                toggle('Assombrir les couleurs claires', 'darkenLightColors', 'Les traits blancs, dessinés pour le fond noir d’AutoCAD, sont rendus en gris foncé')
            );
            return section;
        }

        reportSection() {
            const details = element('details', 'dxf-import-report');
            details.appendChild(element('summary', null, 'Rapport de lecture'));
            const { report } = this.summary;
            const lines = [
                `Version ${this.summary.version || '?'}${this.summary.units ? `, unités : ${this.summary.units}` : ''}`,
                `${formatCount(this.summary.primitives)} primitives, ${formatCount(this.summary.texts)} textes`
            ];
            const ignored = Object.entries(report.ignored || {});
            if (ignored.length) lines.push(`Ignorés : ${ignored.map(([name, count]) => `${name} (${formatCount(count)})`).join(', ')}`);
            if (report.missingBlocks) lines.push(`Insertions de blocs introuvables : ${formatCount(report.missingBlocks)}`);
            if (report.tooDeep) lines.push(`Blocs trop imbriqués : ${formatCount(report.tooDeep)}`);
            for (const line of lines) details.appendChild(element('p', null, line));
            return details;
        }

        // ------------------------------------------------------------------ aperçu

        /** Redemande l'aperçu, après un court délai pour regrouper les réglages successifs. */
        refresh(immediate = false) {
            clearTimeout(this.previewTimer);
            this.hideMenu();
            this.previewTimer = setTimeout(() => this.loadPreview(), immediate ? 0 : PREVIEW_DELAY_MS);
        }

        async loadPreview() {
            if (!this.session) return;
            this.previewAbort?.abort();
            const abort = new AbortController();
            this.previewAbort = abort;
            const sequence = ++this.previewSequence;
            const frameChanged = JSON.stringify(this.preview?.frame) !== JSON.stringify(this.recipe.frame) || !this.preview;
            this.status.textContent = 'Rendu de l’aperçu…';
            try {
                const preview = await postJson(`${API}/${this.session}/preview`, { recipe: this.recipe }, abort.signal);
                if (sequence !== this.previewSequence) return;
                const previousSize = this.preview && [this.preview.width, this.preview.height];
                this.preview = preview;
                if (this.previewUrl) URL.revokeObjectURL(this.previewUrl);
                this.previewUrl = URL.createObjectURL(new Blob([preview.svg], { type: 'image/svg+xml' }));
                this.image.src = this.previewUrl;
                this.image.style.width = `${preview.width}px`;
                this.image.style.height = `${preview.height}px`;
                const sizeChanged = !previousSize || previousSize[0] !== preview.width || previousSize[1] !== preview.height;
                if (frameChanged && sizeChanged) this.fitView();
                this.showStatus();
                this.setBusy(null);
            } catch (error) {
                if (error.name === 'AbortError' || sequence !== this.previewSequence) return;
                if (/expiré/.test(error.message)) this.session = null;
                this.status.textContent = error.message;
                this.status.classList.add('is-error');
            }
        }

        showStatus() {
            const preview = this.preview;
            this.textCount.textContent = `${formatCount(preview.texts)} textes dessinés sur ${formatCount(this.summary.texts)} au total`;
            this.status.classList.remove('is-error');
            const parts = [
                `${formatCount(preview.primitives)} primitives`,
                `${formatCount(preview.texts)} textes`,
                `image ${Math.round(preview.width)} × ${Math.round(preview.height)} px`,
                `${formatSize(new Blob([preview.svg]).size)}`
            ];
            if (!preview.frame) parts.unshift('Rien de visible');
            const missing = [];
            if (preview.missingLayers.length) missing.push(`calques absents du plan : ${preview.missingLayers.join(', ')}`);
            if (preview.missingBlocks.length) missing.push(`blocs absents du plan : ${preview.missingBlocks.join(', ')}`);
            this.status.textContent = parts.join(' · ') + (missing.length ? ` — ${missing.join(' ; ')}` : '');
        }

        applyView() {
            const { x, y, scale } = this.view;
            this.canvas.style.transform = `translate(${x}px, ${y}px) scale(${scale})`;
        }

        fitView() {
            if (!this.preview) return;
            const box = this.stage.getBoundingClientRect();
            const scale = Math.min(box.width / this.preview.width, box.height / this.preview.height) * 0.96;
            if (!(scale > 0)) return;
            this.fitted = true;
            this.view = {
                scale,
                x: (box.width - this.preview.width * scale) / 2,
                y: (box.height - this.preview.height * scale) / 2
            };
            this.applyView();
        }

        /** Point de l'écran ramené en unités de l'aperçu. */
        toPreview(event) {
            const box = this.stage.getBoundingClientRect();
            return {
                x: (event.clientX - box.left - this.view.x) / this.view.scale,
                y: (event.clientY - box.top - this.view.y) / this.view.scale
            };
        }

        /** Unités de l'aperçu ramenées en coordonnées du dessin, via le cadre rendu. */
        toDrawing(point) {
            const { frame, width, height } = this.preview;
            return {
                x: frame.x0 + point.x / width * (frame.x1 - frame.x0),
                y: frame.y1 - point.y / height * (frame.y1 - frame.y0)
            };
        }

        setCropping(active) {
            this.cropping = active;
            this.cropButton.classList.toggle('active', active);
            this.stage.classList.toggle('is-cropping', active);
        }

        bindStage() {
            this.stage.addEventListener('wheel', event => {
                event.preventDefault();
                this.fitted = false;
                const box = this.stage.getBoundingClientRect();
                const factor = Math.exp(-event.deltaY * 0.0015);
                const scale = Math.min(64, Math.max(0.01, this.view.scale * factor));
                const cx = event.clientX - box.left;
                const cy = event.clientY - box.top;
                // Le point sous le curseur reste immobile.
                this.view.x = cx - (cx - this.view.x) * scale / this.view.scale;
                this.view.y = cy - (cy - this.view.y) * scale / this.view.scale;
                this.view.scale = scale;
                this.applyView();
            }, { passive: false });

            this.stage.addEventListener('pointerdown', event => {
                if (event.button !== 0 || !this.preview?.frame || event.target.closest('.dxf-import-menu')) return;
                this.hideMenu();
                this.stage.setPointerCapture(event.pointerId);
                const start = { clientX: event.clientX, clientY: event.clientY, view: { ...this.view } };
                let moved = false;
                const box = this.stage.getBoundingClientRect();
                const move = moveEvent => {
                    const dx = moveEvent.clientX - start.clientX;
                    const dy = moveEvent.clientY - start.clientY;
                    moved ||= Math.hypot(dx, dy) > CLICK_SLOP_PX;
                    if (!moved) return;
                    if (this.cropping) {
                        Object.assign(this.cropBox.style, {
                            left: `${Math.min(start.clientX, moveEvent.clientX) - box.left}px`,
                            top: `${Math.min(start.clientY, moveEvent.clientY) - box.top}px`,
                            width: `${Math.abs(dx)}px`,
                            height: `${Math.abs(dy)}px`
                        });
                        this.cropBox.hidden = false;
                    } else {
                        this.fitted = false;
                        this.view.x = start.view.x + dx;
                        this.view.y = start.view.y + dy;
                        this.applyView();
                    }
                };
                const up = upEvent => {
                    this.stage.removeEventListener('pointermove', move);
                    this.stage.removeEventListener('pointerup', up);
                    this.stage.removeEventListener('pointercancel', up);
                    this.cropBox.hidden = true;
                    if (!moved) this.pick(upEvent);
                    else if (this.cropping) this.crop(start, upEvent);
                };
                this.stage.addEventListener('pointermove', move);
                this.stage.addEventListener('pointerup', up);
                this.stage.addEventListener('pointercancel', up);
            });
        }

        crop(start, end) {
            const a = this.toDrawing(this.toPreview(start));
            const b = this.toDrawing(this.toPreview(end));
            if (Math.abs(a.x - b.x) <= 0 || Math.abs(a.y - b.y) <= 0) return;
            this.recipe.frame = { x0: Math.min(a.x, b.x), y0: Math.min(a.y, b.y), x1: Math.max(a.x, b.x), y1: Math.max(a.y, b.y) };
            this.setCropping(false);
            this.refresh(true);
        }

        async pick(event) {
            const at = this.toPreview(event);
            const box = this.stage.getBoundingClientRect();
            const anchor = { x: event.clientX - box.left, y: event.clientY - box.top };
            try {
                const { picked } = await postJson(`${API}/${this.session}/pick`, {
                    recipe: this.recipe,
                    x: at.x,
                    y: at.y,
                    tolerance: PICK_RADIUS_PX / this.view.scale
                });
                this.showMenu(anchor, picked);
            } catch (error) {
                this.status.textContent = error.message;
                this.status.classList.add('is-error');
            }
        }

        /** Propose de masquer le bloc, le calque ou le type de l'élément cliqué. */
        showMenu(anchor, picked) {
            this.menu.replaceChildren();
            if (!picked) {
                this.menu.appendChild(element('p', 'dxf-import-empty', 'Aucun élément ici.'));
            } else {
                const item = (label, action) => {
                    const button = element('button', null, label);
                    button.type = 'button';
                    button.addEventListener('click', () => {
                        action();
                        this.hideMenu();
                        this.renderSidebar();
                    });
                    this.menu.appendChild(button);
                };
                if (picked.block) item(`Masquer le bloc « ${picked.block} »`, () => this.setHidden('hiddenBlocks', picked.block, true));
                item(`Masquer le calque « ${picked.layer} »`, () => this.setHidden('hiddenLayers', picked.layer, true));
                item(`Masquer le type ${picked.kind}`, () => this.setHidden('hiddenTypes', picked.kind, true));
                const layer = this.summary.layers.find(entry => entry.name === picked.layer);
                if (layer) {
                    const color = element('label', 'dxf-import-menu-color');
                    const input = element('input');
                    input.type = 'color';
                    input.value = this.recipe.layerColors?.[layer.name] || layer.color;
                    input.addEventListener('change', () => {
                        this.setLayerColor(layer.name, input.value);
                        this.hideMenu();
                    });
                    color.append(input, element('span', null, `Couleur du calque « ${layer.name} »`));
                    this.menu.appendChild(color);
                }
            }
            this.menu.style.left = `${anchor.x}px`;
            this.menu.style.top = `${anchor.y}px`;
            this.menu.hidden = false;
        }

        hideMenu() {
            if (this.menu) this.menu.hidden = true;
        }

        // ------------------------------------------------------------------ insertion

        async insert() {
            this.setBusy('Production du fond de plan…');
            try {
                const result = await postJson(`${API}/${this.session}/finalize`, { recipe: this.recipe });
                this.place(result);
                this.close();
            } catch (error) {
                this.setBusy(null);
                await root.modal.alert(error.message, 'Import DXF');
            }
        }

        /** Pose l'image : remplace celle qu'on réimporte, ou s'ajoute verrouillée en arrière-plan. */
        place(result) {
            const designer = this.designer;
            const ratio = result.height / result.width;
            if (this.target) {
                // La largeur posée est conservée : avec le même cadre, le plan retombe exactement
                // à sa place sous les éléments du synoptique.
                Object.assign(this.target, {
                    imageData: result.imageData,
                    height: this.target.width * ratio,
                    dxfImport: result.recipe
                });
                designer.render();
                designer.saveState();
                designer.updatePropertiesPanel?.();
                designer.updateStatus?.(`Fond de plan réimporté (${formatSize(result.bytes)})`);
                return;
            }
            const scale = Math.min(designer.viewWidth / result.width, designer.viewHeight / result.height);
            const shape = {
                id: `shape_${designer.shapeCounter++}`,
                type: 'image',
                name: 'Fond de plan',
                x: (designer.viewWidth - result.width * scale) / 2,
                y: (designer.viewHeight - result.height * scale) / 2,
                width: result.width * scale,
                height: result.height * scale,
                imageData: result.imageData,
                opacity: 1,
                preserveAspectRatio: 'none',
                locked: true,
                dxfImport: result.recipe
            };
            // En tête de liste : la première forme est tracée en dessous de toutes les autres.
            designer.shapes.unshift(shape);
            designer.saveState();
            designer.render();
            designer.selectShape(shape);
            designer.updateStatus?.(`Fond de plan inséré (${formatSize(result.bytes)})`);
        }

        cancelOrClose() {
            if (this.menu && !this.menu.hidden) this.hideMenu();
            else if (this.cropping) this.setCropping(false);
            else this.close();
        }

        close() {
            if (this.dialog?.isConnected) {
                try {
                    localStorage.setItem(layoutStorageKey, JSON.stringify({
                        width: parseFloat(this.dialog.style.width),
                        height: parseFloat(this.dialog.style.height),
                        layerShare: this.layerShare
                    }));
                } catch {}
            }
            this.stageSizeObserver?.disconnect();
            clearTimeout(this.previewTimer);
            this.previewAbort?.abort();
            document.removeEventListener('keydown', this.onKeyDown);
            if (this.previewUrl) URL.revokeObjectURL(this.previewUrl);
            this.overlay?.remove();
            // Le dessin occupe la mémoire du serveur : on le libère sans attendre l'expiration.
            if (this.session) {
                fetch(`${API}/${this.session}`, { method: 'DELETE', credentials: 'include' }).catch(() => {});
                this.session = null;
            }
        }
    }

    root.DesignerDxfImport = {
        /** Nouveau fond de plan. */
        open(designer) {
            return new DxfImportDialog(designer, null).start();
        },
        /** Réimport d'une image produite par un import DXF, avec sa recette. */
        reimport(designer, shape) {
            return new DxfImportDialog(designer, shape).start();
        }
    };
})(window);
