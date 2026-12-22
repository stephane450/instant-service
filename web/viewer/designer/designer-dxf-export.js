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

// Export local du fond seul. La recette identifie son origine et le SVG embarqué
// contient déjà le cadrage, les couleurs et les textes retenus à l'import.
window.DesignerDxfExport = (() => {
    'use strict';

    const PREFIX = 'data:image/svg+xml;base64,';
    const MAX_SIDE = 16384;
    // Le seul tampon RGBA occupe déjà 256 Mo à cette limite, avant encodage PNG.
    const MAX_PIXELS = 64000000;

    function canExport(shape) {
        return shape?.type === 'image' && Boolean(shape.dxfImport) && shape.imageData?.startsWith(PREFIX);
    }

    function filename(shape) {
        return shape.dxfImport.sourceFile?.split(/[\\/]/).pop().replace(/\.dxf$/i, '') || 'fond-de-plan';
    }

    function download(blob, name) {
        const link = document.createElement('a');
        link.download = name;
        link.href = URL.createObjectURL(blob);
        link.click();
        // Laisser au navigateur le temps de prendre en charge le téléchargement.
        setTimeout(() => URL.revokeObjectURL(link.href), 30000);
    }

    // Décoder uniquement la source locale, sans sérialiser le canevas de l'éditeur.
    async function source(shape) {
        if (!canExport(shape)) throw new Error('Ce fond DXF ne contient pas de SVG.');
        return (await fetch(shape.imageData)).blob();
    }

    async function svg(shape) {
        try {
            download(await source(shape), filename(shape) + '.svg');
        } catch (error) {
            await window.modal.alert(error.message, 'Export SVG');
        }
    }

    // Le moteur DXF écrit les dimensions en pixels dans la balise racine ASCII.
    // Lire uniquement cet en-tête évite de construire un DOM pour des milliers de tracés.
    async function dimensions(blob) {
        const head = (await blob.slice(0, 1024).text()).split('>')[0];
        const width = Number(head.match(/ width="([\d.]+)"/)?.[1]);
        const height = Number(head.match(/ height="([\d.]+)"/)?.[1]);
        if (!(width > 0 && height > 0)) throw new Error('Dimensions du fond DXF introuvables.');
        return { width, height, head };
    }

    async function rasterize(blob, head, width, height) {
        // Conserver le viewBox vectoriel et ajuster la fenêtre SVG avant décodage.
        // L'arrondi au pixel entier ne doit pas laisser de bord transparent.
        const resized = head.replace(/ width="[^"]+"/, ' width="' + width + '"')
            .replace(/ height="[^"]+"/, ' height="' + height + '"') + ' preserveAspectRatio="none"';
        const vector = new Blob([resized, blob.slice(head.length)], { type: 'image/svg+xml' });
        const url = URL.createObjectURL(vector);
        const canvas = document.createElement('canvas');
        try {
            const image = new Image();
            image.src = url;
            await image.decode();
            canvas.width = width;
            canvas.height = height;
            const context = canvas.getContext('2d');
            if (!context) throw new Error('Canevas indisponible');
            context.drawImage(image, 0, 0, width, height);
            const png = await new Promise(resolve => canvas.toBlob(resolve, 'image/png'));
            if (!png) throw new Error('Encodage impossible');
            return png;
        } finally {
            URL.revokeObjectURL(url);
            canvas.width = canvas.height = 0;
        }
    }

    function resolutionDialog(blob, original, name) {
        const dialog = document.createElement('dialog');
        dialog.className = 'dxf-export-dialog';
        dialog.setAttribute('aria-labelledby', 'dxf-export-title');
        dialog.innerHTML = `<form novalidate>
            <h2 id="dxf-export-title">Exporter le fond en PNG</h2>
            <p class="dxf-export-name"></p>
            <div class="dxf-export-size">
                <label>Largeur (px)<input name="width" type="number" min="1" required autofocus></label>
                <span>×</span>
                <label>Hauteur (px)<input name="height" type="number" min="1" required></label>
            </div>
            <p>Les proportions du plan sont conservées.</p>
            <p role="status"></p>
            <div class="dxf-export-actions">
                <button type="button">Annuler</button>
                <button type="submit">Exporter en PNG</button>
            </div>
        </form>`;
        dialog.querySelector('.dxf-export-name').textContent = name + '.png';
        const form = dialog.querySelector('form');
        const { width, height } = form.elements;
        const status = dialog.querySelector('[role="status"]');
        const submit = dialog.querySelector('[type="submit"]');
        const cancel = dialog.querySelector('[type="button"]');
        const ratio = original.width / original.height;

        function validate() {
            const w = width.valueAsNumber, h = height.valueAsNumber;
            const valid = Number.isInteger(w) && Number.isInteger(h) && w > 0 && h > 0;
            const tooLarge = valid && (Math.max(w, h) > MAX_SIDE || w * h > MAX_PIXELS);
            submit.disabled = !valid || tooLarge;
            status.classList.toggle('is-error', submit.disabled);
            status.textContent = !valid ? 'Saisissez un nombre entier positif.'
                : tooLarge ? 'Limite de 16 384 px par côté et de 64 millions de pixels au total.'
                : (w * h).toLocaleString('fr-FR') + ' pixels';
        }

        // Toujours repartir du rapport initial pour éviter les arrondis cumulés.
        function sync(input, other, factor) {
            const value = input.valueAsNumber;
            other.value = value > 0 ? Math.max(1, Math.round(value * factor)) : '';
            validate();
        }
        width.value = Math.round(original.width);
        sync(width, height, 1 / ratio);
        width.oninput = () => sync(width, height, 1 / ratio);
        height.oninput = () => sync(height, width, ratio);
        // Les raccourcis clavier du synoptique ne doivent pas agir derrière la fenêtre.
        dialog.onkeydown = event => event.stopPropagation();
        cancel.onclick = () => dialog.close();
        dialog.onclose = () => dialog.remove();
        form.onsubmit = async event => {
            event.preventDefault();
            if (submit.disabled) return;
            submit.disabled = width.disabled = height.disabled = true;
            status.textContent = 'Création du PNG…';
            try {
                const png = await rasterize(blob, original.head, width.valueAsNumber, height.valueAsNumber);
                if (!dialog.open) return;
                download(png, name + '.png');
                dialog.close();
            } catch {
                submit.disabled = width.disabled = height.disabled = false;
                status.classList.add('is-error');
                status.textContent = 'Création du PNG impossible. Essayez une résolution plus faible.';
            }
        };
        document.body.appendChild(dialog);
        dialog.showModal();
    }

    async function png(shape) {
        try {
            const blob = await source(shape);
            resolutionDialog(blob, await dimensions(blob), filename(shape));
        } catch (error) {
            await window.modal.alert(error.message, 'Export PNG');
        }
    }

    return { canExport, svg, png };
})();
