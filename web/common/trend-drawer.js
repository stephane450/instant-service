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
(function () {
    'use strict';

    const storageKey = 'instantservice.energy-trend-drawer';
    const drawer = document.createElement('section');
    drawer.className = 'trend-drawer';
    drawer.id = 'energy-trend-drawer';
    drawer.hidden = true;
    drawer.setAttribute('role', 'region');
    drawer.setAttribute('aria-label', 'Courbe historique');
    drawer.innerHTML = `
        <div class="trend-drawer-resize" role="separator" aria-orientation="horizontal" aria-valuemin="32" aria-valuemax="90" aria-valuenow="78" aria-label="Redimensionner le volet" aria-controls="energy-trend-drawer" tabindex="0"></div>
        <div class="trend-drawer-header">
            <div class="trend-drawer-heading"><h2>Courbe historique</h2></div>
            <div class="trend-drawer-actions">
                <button type="button" class="trend-drawer-close" title="Fermer le volet" aria-label="Fermer le volet">
                    <i data-lucide="x" aria-hidden="true"></i>
                </button>
            </div>
        </div>
        <iframe class="trend-drawer-frame" title="Courbe historique" loading="lazy"></iframe>
    `;

    const reopenButton = document.createElement('button');
    reopenButton.type = 'button';
    reopenButton.className = 'trend-drawer-reopen';
    reopenButton.hidden = true;
    reopenButton.innerHTML = '<i data-lucide="chart-no-axes-combined" aria-hidden="true"></i><span>Rappeler la courbe</span>';
    document.body.append(drawer, reopenButton);

    const frame = drawer.querySelector('iframe');
    const title = drawer.querySelector('h2');
    const closeButton = drawer.querySelector('.trend-drawer-close');
    const resizeHandle = drawer.querySelector('.trend-drawer-resize');
    let activeUrl = '';
    let heightPercent = window.matchMedia('(max-width: 600px)').matches ? 86 : 78;
    let dragState = null;

    function setHeight(percent) {
        heightPercent = Math.max(32, Math.min(90, percent));
        drawer.style.setProperty('--trend-drawer-height', `${heightPercent}vh`);
        resizeHandle.setAttribute('aria-valuenow', String(Math.round(heightPercent)));
    }

    function saveHeight() {
        try {
            const saved = JSON.parse(sessionStorage.getItem(storageKey) || 'null');
            if (saved && saved.url) {
                saved.height = heightPercent;
                sessionStorage.setItem(storageKey, JSON.stringify(saved));
            }
        } catch { /* Le redimensionnement fonctionne aussi si le stockage est indisponible. */ }
    }

    setHeight(heightPercent);

    function embeddedUrl(rawUrl) {
        const url = new URL(rawUrl, window.location.origin);
        if (url.origin !== window.location.origin) return null;
        url.searchParams.set('embedded', '1');
        return url.href;
    }

    function showDrawer() {
        drawer.hidden = false;
        reopenButton.hidden = true;
        closeButton.focus();
    }

    function closeDrawer() {
        drawer.hidden = true;
        reopenButton.hidden = false;
        reopenButton.focus();
    }

    function openCurve(link) {
        const url = embeddedUrl(link.href);
        if (!url) return;

        title.textContent = link.title || 'Courbe historique';
        frame.title = title.textContent;
        if (activeUrl !== url) {
            activeUrl = url;
            frame.src = url;
        }
        try {
            sessionStorage.setItem(storageKey, JSON.stringify({ url, title: title.textContent, height: heightPercent }));
        } catch { /* Le volet fonctionne aussi si le stockage de session est indisponible. */ }
        showDrawer();
    }

    document.addEventListener('click', (event) => {
        const link = event.target.closest('.meter-curve-link, [data-trend-link]');
        if (!link) return;
        event.preventDefault();
        openCurve(link);
    });

    closeButton.addEventListener('click', closeDrawer);
    reopenButton.addEventListener('click', showDrawer);
    resizeHandle.addEventListener('pointerdown', (event) => {
        if (event.pointerType === 'mouse' && event.button !== 0) return;
        event.preventDefault();
        dragState = {
            pointerId: event.pointerId,
            startY: event.clientY,
            startHeight: drawer.getBoundingClientRect().height,
        };
        resizeHandle.setPointerCapture(event.pointerId);
    });
    resizeHandle.addEventListener('pointermove', (event) => {
        if (!dragState || event.pointerId !== dragState.pointerId) return;
        const nextHeight = dragState.startHeight + dragState.startY - event.clientY;
        setHeight((nextHeight / window.innerHeight) * 100);
    });
    const finishResize = (event) => {
        if (!dragState || event.pointerId !== dragState.pointerId) return;
        dragState = null;
        saveHeight();
    };
    resizeHandle.addEventListener('pointerup', finishResize);
    resizeHandle.addEventListener('pointercancel', finishResize);
    resizeHandle.addEventListener('keydown', (event) => {
        const increments = { ArrowUp: 4, ArrowDown: -4, PageUp: 10, PageDown: -10 };
        if (event.key === 'Home') setHeight(32);
        else if (event.key === 'End') setHeight(90);
        else if (increments[event.key]) setHeight(heightPercent + increments[event.key]);
        else return;
        event.preventDefault();
        saveHeight();
    });
    document.addEventListener('keydown', (event) => {
        if (event.key === 'Escape' && !drawer.hidden) closeDrawer();
    });

    try {
        const saved = JSON.parse(sessionStorage.getItem(storageKey) || 'null');
        if (saved && saved.url) {
            const url = embeddedUrl(saved.url);
            if (url) {
                activeUrl = url;
                frame.src = url;
                title.textContent = saved.title || 'Courbe historique';
                frame.title = title.textContent;
                if (Number.isFinite(saved.height)) setHeight(saved.height);
                reopenButton.hidden = false;
            }
        }
    } catch { /* Le volet démarre vide si le stockage est illisible. */ }

    if (window.lucide) window.lucide.createIcons();
})();