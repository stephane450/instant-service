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
/* Tracés de filiation inspirés du navigateur de contexte : prolongements des
 * ancêtres, raccord de chaque enfant et coude terminal en fin de fratrie. */
(function (root) {
    'use strict';
    const step = 28;
    const maxDepth = 12;
    function draw(cell, item, expanded) {
        const depth = Math.min(item.depth, maxDepth);
        const guides = document.createElement('span');
        guides.className = 'meter-tree-guides';
        guides.setAttribute('aria-hidden', 'true');
        for (let level = 0; level < depth; level++) {
            const guide = document.createElement('span');
            guide.style.left = `${level * step + 13}px`;
            guide.className = level === depth - 1
                ? `meter-tree-branch${item.last ? ' meter-tree-last' : ''}`
                : (item.ancestors[level] ? 'meter-tree-continuation' : '');
            guides.appendChild(guide);
        }
        if (expanded && item.branch) {
            const stem = document.createElement('span');
            stem.className = 'meter-tree-stem';
            stem.style.left = `${depth * step + 13}px`;
            guides.appendChild(stem);
        }
        cell.classList.toggle('meter-tree-cell', true);
        cell.appendChild(guides);
        return depth * step;
    }
    root.InstantServiceMeterTreeGuides = { draw };
})(window);
