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

// Redimensionne le panneau droit sans modifier le modèle Monaco.
(() => {
    const panel = document.getElementById('editor-assistant');
    const handle = document.getElementById('editor-assistant-resizer');
    let drag = null;

    function limits() {
        const style = getComputedStyle(panel);
        const available = panel.parentElement.clientWidth;
        const minimum = Math.min(available, parseFloat(style.getPropertyValue('--assistant-min-width')));
        const reserved = parseFloat(style.getPropertyValue('--assistant-reserved-width'));
        return [minimum, Math.max(minimum, available - reserved)];
    }

    function currentWidth() {
        return Math.round(panel.getBoundingClientRect().width);
    }

    function updateAria() {
        if (panel.hidden) return;
        const [min, max] = limits();
        handle.setAttribute('aria-valuemin', String(min));
        handle.setAttribute('aria-valuemax', String(max));
        handle.setAttribute('aria-valuenow', String(currentWidth()));
    }

    function resize(width) {
        const [min, max] = limits();
        panel.style.setProperty('--assistant-width', Math.round(Math.max(min, Math.min(max, width))) + 'px');
        updateAria();
    }

    handle.addEventListener('pointerdown', event => {
        if (event.button !== 0 || drag) return;
        event.preventDefault();
        handle.focus({ preventScroll: true });
        handle.setPointerCapture(event.pointerId);
        drag = { id: event.pointerId, startX: event.clientX, width: currentWidth() };
        handle.classList.add('is-dragging');
    });
    handle.addEventListener('pointermove', event => {
        if (drag?.id !== event.pointerId) return;
        // Le panneau est ancré à droite, donc tirer à gauche l'élargit.
        resize(drag.width + drag.startX - event.clientX);
    });
    handle.addEventListener('lostpointercapture', event => {
        if (drag?.id !== event.pointerId) return;
        drag = null;
        handle.classList.remove('is-dragging');
    });

    handle.addEventListener('keydown', event => {
        const [min, max] = limits();
        const width = currentWidth();
        const step = event.shiftKey ? 64 : 16;
        switch (event.key) {
            case 'ArrowLeft': resize(width + step); break;
            case 'ArrowRight': resize(width - step); break;
            case 'Home': resize(min); break;
            case 'End': resize(max); break;
            default: return;
        }
        event.preventDefault();
    });

    const observer = new ResizeObserver(updateAria);
    observer.observe(panel);
    observer.observe(panel.parentElement);
})();
