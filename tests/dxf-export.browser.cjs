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

// Exercer le décodeur SVG et l'encodeur PNG du navigateur sans toucher au projet ouvert.
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const http = require('node:http');
const { spawn } = require('node:child_process');

async function check() {
    function verify(condition, message) {
        if (!condition) throw new Error(message);
    }
    try {
        const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 3000 1924" width="300.0" height="192.4">' +
            '<rect width="3000" height="1924" fill="#123456"/><text>Étage</text></svg>';
        const plan = { type: 'image', locked: true, width: 10, height: 10,
            imageData: 'data:image/svg+xml;base64,' + btoa(String.fromCharCode(...new TextEncoder().encode(svg))),
            dxfImport: { sourceFile: 'Étage.DXF' } };
        const api = window.DesignerDxfExport;
        verify(!api.canExport({ ...plan, dxfImport: null }), 'Image ordinaire');
        verify(!api.canExport({ ...plan, type: 'rectangle' }), 'Forme ordinaire');
        verify(api.canExport(plan), 'Fond verrouillé');

        // Intercepter le fichier au moment du téléchargement, sans écrire sur le disque.
        let file;
        HTMLAnchorElement.prototype.click = function () {
            file = { name: this.download, data: fetch(this.href).then(response => response.blob()) };
        };
        await api.svg(plan);
        verify(file.name === 'Étage.svg' && await (await file.data).text() === svg, 'Fidélité SVG');
        await api.png(plan);
        const form = document.querySelector('dialog form');
        const { width, height } = form.elements;
        const submit = form.querySelector('[type=submit]');
        function edit(field, value) {
            field.value = value;
            field.dispatchEvent(new Event('input'));
        }
        edit(width, 12000);
        verify(submit.disabled, 'Limite de surface');
        edit(width, 0);
        verify(submit.disabled, 'Dimension nulle');
        edit(width, 6000);
        verify(height.value === '3848' && !submit.disabled, 'Calcul de hauteur');
        edit(height, 481);
        verify(width.value === '750', 'Calcul de largeur');
        await form.onsubmit(new Event('submit'));
        verify(file.name === 'Étage.png', 'Nom PNG');
        const blob = await file.data;
        const image = await createImageBitmap(blob);
        verify(blob.type === 'image/png' && image.width === 750 && image.height === 481, 'Dimensions PNG');
        const ctx = document.createElement('canvas').getContext('2d');
        ctx.drawImage(image, 0, 0);
        verify(ctx.getImageData(10, 10, 1, 1).data.join() === '18,52,86,255', 'Couleur du plan');
        await fetch('/result', { method: 'POST', body: 'OK' });
    } catch (error) {
        await fetch('/result', { method: 'POST', body: error.stack });
    }
}

const chrome = [process.env.ENERGY_TEST_CHROME,
    'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',
    path.join(process.env.LOCALAPPDATA || '', 'ms-playwright/chromium-1248/chrome-win64/chrome.exe'),
    '/usr/bin/chromium'
].find(file => file && fs.existsSync(file));
assert.ok(chrome, 'Définir ENERGY_TEST_CHROME vers Chromium.');
const dir = fs.mkdtempSync(path.join(require('node:os').tmpdir(), 'dxf-export-'));
const script = fs.readFileSync(require.resolve('../web/viewer/designer/designer-dxf-export.js'), 'utf8');
// Attendre la fin de l'encodage asynchrone du navigateur avant de clore le test.
let browser, timer;
function finish(result) {
    clearTimeout(timer);
    browser.kill();
    server.close();
    assert.equal(result, 'OK');
    console.log('Exports SVG et PNG vérifiés dans Chromium.');
}
const server = http.createServer(async (req, res) => {
    if (req.url === '/result' && req.method === 'POST') {
        let result = '';
        for await (const chunk of req) result += chunk;
        res.end();
        finish(result);
    } else if (req.url !== '/') {
        res.end();
    } else {
        res.setHeader('Content-Type', 'text/html; charset=utf-8');
        res.end(`<!doctype html><body><script>window.onerror = message => fetch('/result', {method:'POST', body:message});</script><script>${script}\n(${check})();</script>`);
    }
});
server.listen(0, '127.0.0.1', () => {
    browser = spawn(chrome, ['--headless', '--disable-gpu', '--no-first-run', '--user-data-dir=' + dir,
        'http://127.0.0.1:' + server.address().port], { windowsHide: true, stdio: 'ignore' });
    timer = setTimeout(() => finish('Délai dépassé'), 30000);
});
