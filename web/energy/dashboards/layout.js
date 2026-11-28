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
/* Interaction de grille au pointeur : aperçu, capture, défilement et annulation.
 * Le modèle pur résout les collisions ; aucune requête ni sauvegarde ici. */
(function () {
    'use strict';
    const model = window.EnergyDashboardModel;
    const setPosition = (node, layout) => {
        node.style.gridColumn = `${layout.x + 1} / span ${layout.w}`;
        node.style.gridRow = `${layout.y + 1} / span ${layout.h}`;
    };

    function create({ grid, widgets, onCommit }) {
        let cancel = null;
        function pointerDown(event) {
            if (cancel || event.button !== 0 || !event.isPrimary || window.matchMedia('(max-width:800px)').matches) return;
            const handle = event.target.closest('.dashboard-resize, .dashboard-widget-header');
            if (!handle || !grid.contains(handle) || event.target.closest('a,input,select,textarea')) return;
            const article = handle.closest('.dashboard-widget');
            const id = article?.dataset.widgetId;
            const source = widgets().find((widget) => widget.id === id);
            if (!source) return;
            event.preventDefault();
            const mode = handle.classList.contains('dashboard-resize') ? 'resize' : 'move';
            const original = widgets().map((widget) => ({ id: widget.id, layout: { ...widget.layout } }));
            const nodes = new Map(Array.from(grid.querySelectorAll('.dashboard-widget'), (node) => [node.dataset.widgetId, node]));
            const start = { x: event.clientX, y: event.clientY };
            const bounds = article.getBoundingClientRect();
            const grab = { x: start.x - bounds.left, y: start.y - bounds.top };
            const origin = { ...source.layout };
            let latest = start, active = false, ghost, placeholder, frame, preview = original, lastKey = '';
            const oldHeight = grid.style.minHeight;

            function restore() { original.forEach((item) => setPosition(nodes.get(item.id), item.layout)); }
            function begin() {
                active = true;
                grid.classList.add('dashboard-layout-active');
                document.body.classList.add('dashboard-layout-dragging');
                article.classList.add(mode === 'move' ? 'dashboard-layout-source' : 'dashboard-layout-resizing');
                // La surface supplémentaire permet de déposer sous la dernière ligne.
                const style = getComputedStyle(grid);
                const rowPitch = parseFloat(style.gridAutoRows) + parseFloat(style.rowGap || 0);
                grid.style.minHeight = `${grid.getBoundingClientRect().height + 3 * rowPitch}px`;
                placeholder = document.createElement('div');
                placeholder.className = 'dashboard-drop-target'; placeholder.setAttribute('aria-hidden', 'true');
                grid.append(placeholder);
                if (mode === 'move') {
                    ghost = article.cloneNode(true); ghost.removeAttribute('data-widget-id');
                    ghost.className = 'dashboard-widget dashboard-drag-ghost';
                    ghost.setAttribute('aria-hidden', 'true'); ghost.inert = true;
                    Object.assign(ghost.style, { width: `${bounds.width}px`, height: `${bounds.height}px`, gridColumn: '', gridRow: '' });
                    document.body.append(ghost);
                }
            }
            function update() {
                if (!active) return;
                const style = getComputedStyle(grid), rect = grid.getBoundingClientRect();
                // Le pas inclut les espacements : largeur/12 seul décale le dépôt.
                const column = (grid.clientWidth + parseFloat(style.columnGap || 0)) / 12;
                const row = parseFloat(style.gridAutoRows) + parseFloat(style.rowGap || 0);
                let target;
                if (mode === 'move') {
                    const left = latest.x - grab.x, top = latest.y - grab.y;
                    ghost.style.transform = `translate3d(${left}px,${top}px,0)`;
                    target = { x: (left - rect.left) / column, y: (top - rect.top + grid.scrollTop) / row };
                } else {
                    target = { w: origin.w + (latest.x - start.x) / column, h: origin.h + (latest.y - start.y) / row };
                }
                const candidate = model.previewLayout(original, id, target, mode);
                const key = JSON.stringify(candidate);
                if (key !== lastKey) {
                    lastKey = key; preview = candidate;
                    candidate.forEach((item) => setPosition(nodes.get(item.id), item.layout));
                    setPosition(placeholder, candidate.find((item) => item.id === id).layout);
                }
            }
            function tick() {
                if (!active) return;
                const edge = 64;
                const velocity = latest.y < edge ? -Math.ceil((edge - latest.y) / 4)
                    : latest.y > window.innerHeight - edge ? Math.ceil((latest.y - window.innerHeight + edge) / 4) : 0;
                if (velocity) { window.scrollBy(0, Math.max(-20, Math.min(20, velocity))); update(); }
                frame = requestAnimationFrame(tick);
            }
            function move(moveEvent) {
                if (moveEvent.pointerId !== event.pointerId) return;
                latest = { x: moveEvent.clientX, y: moveEvent.clientY };
                if (!active && Math.hypot(latest.x - start.x, latest.y - start.y) < 6) return;
                if (!active) { begin(); frame = requestAnimationFrame(tick); }
                update();
            }
            function finish(commit) {
                cancelAnimationFrame(frame);
                window.removeEventListener('pointermove', move);
                window.removeEventListener('pointerup', up);
                window.removeEventListener('pointercancel', abort);
                window.removeEventListener('keydown', keydown);
                window.removeEventListener('blur', abort);
                window.removeEventListener('resize', abort);
                handle.removeEventListener('lostpointercapture', abort);
                if (handle.hasPointerCapture(event.pointerId)) handle.releasePointerCapture(event.pointerId);
                ghost?.remove(); placeholder?.remove(); article.classList.remove('dashboard-layout-source', 'dashboard-layout-resizing');
                grid.classList.remove('dashboard-layout-active'); document.body.classList.remove('dashboard-layout-dragging');
                grid.style.minHeight = oldHeight;
                cancel = null;
                const changed = active && preview.some((item, i) => JSON.stringify(item.layout) !== JSON.stringify(original[i].layout));
                if (commit && changed) onCommit(preview); else restore();
            }
            function up(upEvent) {
                if (upEvent.pointerId !== event.pointerId) return;
                move(upEvent); finish(true);
            }
            function abort(cancelEvent) {
                if (cancelEvent?.pointerId != null && cancelEvent.pointerId !== event.pointerId) return;
                finish(false);
            }
            function keydown(keyEvent) { if (keyEvent.key === 'Escape') { keyEvent.preventDefault(); finish(false); } }
            cancel = abort;
            handle.setPointerCapture(event.pointerId);
            window.addEventListener('pointermove', move);
            window.addEventListener('pointerup', up);
            window.addEventListener('pointercancel', abort);
            window.addEventListener('keydown', keydown);
            window.addEventListener('blur', abort);
            window.addEventListener('resize', abort);
            handle.addEventListener('lostpointercapture', abort);
        }
        grid.addEventListener('pointerdown', pointerDown);
        return { cancel: () => cancel?.(), destroy: () => { cancel?.(); grid.removeEventListener('pointerdown', pointerDown); } };
    }
    window.EnergyDashboardLayout = { create };
})();
