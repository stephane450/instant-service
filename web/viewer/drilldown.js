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

(function (global) {
    'use strict';

    class DrilldownWidget {
        constructor(shape, root) {
            this.shape = shape;
            this.root = root;
            this.nodes = [];
            this.parentId = String(shape.rootParentValue ?? '');
            this.stack = [];
            this.expandedNodeIds = new Set();
            this.destroyed = false;
            this.pollTimer = null;
            this.pollInFlight = false;
            this.rowsById = new Map();
            this.renderedStructureSignature = '';
            this.root.tabIndex = 0;
            this.root.innerHTML = `
                <header class="drilldown-header" ${shape.showHeader === false ? 'hidden' : ''}>
                    <button type="button" class="drilldown-back" disabled>Retour</button>
                    <span class="drilldown-title"></span>
                </header>
                <ul class="drilldown-list"></ul>
                <p class="drilldown-status" role="status" aria-live="polite">Chargement...</p>
            `;
            this.backButton = this.root.querySelector('.drilldown-back');
            this.titleElement = this.root.querySelector('.drilldown-title');
            this.listElement = this.root.querySelector('.drilldown-list');
            this.statusElement = this.root.querySelector('.drilldown-status');
            this.backButton.addEventListener('click', () => this.goBack());
            this.load();
        }

        matches(shape) {
            return this.shape.id === shape.id
                && this.shape.sourcePath === shape.sourcePath
                && Number(this.shape.refreshIntervalMs ?? 5000) === Number(shape.refreshIntervalMs ?? 5000)
                && this.shape.idField === shape.idField
                && this.shape.parentField === shape.parentField
                && this.shape.labelField === shape.labelField
                && this.shape.resultField === shape.resultField
                && this.shape.resultNumberFormat === shape.resultNumberFormat
                && this.shape.resultUnit === shape.resultUnit
                && this.shape.parentFontFamily === shape.parentFontFamily
                && this.shape.childFontFamily === shape.childFontFamily
                && this.shape.parentFontSize === shape.parentFontSize
                && this.shape.childFontSize === shape.childFontSize
                && this.shape.parentFontWeight === shape.parentFontWeight
                && this.shape.childFontWeight === shape.childFontWeight
                && this.shape.parentFontStyle === shape.parentFontStyle
                && this.shape.childFontStyle === shape.childFontStyle
                && this.shape.parentTextAnchor === shape.parentTextAnchor
                && this.shape.childTextAnchor === shape.childTextAnchor
                && this.shape.parentTextColor === shape.parentTextColor
                && this.shape.childTextColor === shape.childTextColor
                && this.shape.mode === shape.mode
                && (this.shape.expandAll === true) === (shape.expandAll === true)
                && String(this.shape.rootParentValue ?? '') === String(shape.rootParentValue ?? '')
                && this.shape.title === shape.title
                && (this.shape.showHeader !== false) === (shape.showHeader !== false);
        }

        rebind(root, shape) {
            if (root !== this.root) root.replaceWith(this.root);
            this.shape = shape;
        }

        async load() {
            const path = String(this.shape.sourcePath || '').trim();
            if (!path) {
                this.setStatus('Renseignez un chemin publié dans les propriétés.', 'error');
                return;
            }
            try {
                const query = new URLSearchParams({ path });
                const response = await fetch(`/api/context/published_collection?${query}`, { credentials: 'include' });
                if (!response.ok) throw new Error(await response.text());
                const data = await response.json();
                if (!Array.isArray(data)) throw new Error('La source publiée doit être une liste de nœuds.');
                if (this.destroyed) return;
                this.nodes = data;
                this.applyExpandAllDefault();
                this.setStatus('', '');
                this.render();
                const refreshIntervalMs = Number(this.shape.refreshIntervalMs ?? 5000);
                if (Number.isFinite(refreshIntervalMs) && refreshIntervalMs > 0) {
                    this.pollTimer = setInterval(() => this.refreshCollection(), refreshIntervalMs);
                }
            } catch (error) {
                if (!this.destroyed) this.setStatus(error.message, 'error');
            }
        }

        structureSignature(nodes) {
            const idField = this.shape.idField || 'id';
            const parentField = this.shape.parentField || 'parent_id';
            return JSON.stringify(nodes.map(node => [
                this.fieldValue(node, idField),
                this.fieldValue(node, parentField),
            ]));
        }

        applyExpandAllDefault() {
            if (this.shape.mode !== 'tree' || this.shape.expandAll !== true) return;
            const idField = this.shape.idField || 'id';
            const parentField = this.shape.parentField || 'parent_id';
            const parentIds = new Set(this.nodes.map(node => String(this.fieldValue(node, parentField) ?? '')));
            this.expandedNodeIds = new Set(this.nodes
                .map(node => this.fieldValue(node, idField))
                .filter(id => id !== null && id !== undefined && parentIds.has(String(id)))
                .map(String));
        }

        async refreshCollection() {
            if (this.destroyed || this.pollInFlight) return;
            this.pollInFlight = true;
            try {
                const query = new URLSearchParams({ path: String(this.shape.sourcePath || '').trim() });
                const response = await fetch(`/api/context/published_collection?${query}`, { credentials: 'include' });
                if (!response.ok) throw new Error(await response.text());
                const nextNodes = await response.json();
                if (!Array.isArray(nextNodes) || this.destroyed) return;

                const nextStructureSignature = this.structureSignature(nextNodes);
                this.nodes = nextNodes;
                this.setStatus('', '');
                if (nextStructureSignature !== this.renderedStructureSignature) {
                    this.applyExpandAllDefault();
                    this.render();
                } else {
                    this.updateRenderedRows();
                }
            } catch (error) {
                if (!this.destroyed) this.setStatus(error.message, 'error');
            } finally {
                this.pollInFlight = false;
            }
        }

        setStatus(message, state) {
            this.statusElement.textContent = message;
            this.statusElement.dataset.state = state;
            this.statusElement.hidden = !message;
        }

        fieldValue(node, fieldName) {
            return node && typeof node === 'object' ? node[fieldName] : undefined;
        }

        formatResult(value) {
            let formatted;
            if (typeof value === 'number') {
                const format = this.shape.resultNumberFormat || 'auto';
                const precision = format === 'auto' ? null : Number(format);
                const options = precision === null
                    ? { maximumFractionDigits: 3 }
                    : { minimumFractionDigits: precision, maximumFractionDigits: precision };
                formatted = new Intl.NumberFormat('fr-FR', options).format(value);
            } else if (value && typeof value === 'object') {
                formatted = JSON.stringify(value);
            } else {
                formatted = String(value ?? '');
            }
            const unit = String(this.shape.resultUnit || '').trim();
            return unit && formatted ? `${formatted} ${unit}` : formatted;
        }

        applyRowTextStyle(row, isParent) {
            const prefix = isParent ? 'parent' : 'child';
            const anchor = this.shape[`${prefix}TextAnchor`] || 'start';
            row.style.fontFamily = this.shape[`${prefix}FontFamily`] || 'Segoe UI';
            row.style.fontSize = `${Number(this.shape[`${prefix}FontSize`]) || 14}px`;
            row.style.fontWeight = this.shape[`${prefix}FontWeight`] || 'normal';
            row.style.fontStyle = this.shape[`${prefix}FontStyle`] || 'normal';
            row.style.color = this.shape[`${prefix}TextColor`] || '#e0e0e0';
            row.style.textAlign = anchor === 'middle' ? 'center' : anchor === 'end' ? 'right' : 'left';
        }

        applyResultColor(resultElement, isParent) {
            const prefix = isParent ? 'parent' : 'child';
            resultElement.style.color = this.shape[`${prefix}TextColor`] || '#e0e0e0';
        }

        updateRenderedRows() {
            const idField = this.shape.idField || 'id';
            const labelField = this.shape.labelField || 'label';
            const resultField = String(this.shape.resultField || '').trim();
            const nodesById = new Map(this.nodes.map(node => [
                String(this.fieldValue(node, idField) ?? ''),
                node,
            ]));

            for (const [id, rendered] of this.rowsById) {
                const node = nodesById.get(id);
                if (!node) continue;

                const label = this.fieldValue(node, labelField);
                const children = this.nodes.filter(item => String(this.fieldValue(item, this.shape.parentField || 'parent_id') ?? '') === id);
                const isParent = children.length > 0;
                rendered.label.textContent = String(label ?? id);
                this.applyRowTextStyle(rendered.row, isParent);

                const value = resultField ? this.fieldValue(node, resultField) : null;
                if (value !== null && value !== undefined && value !== '') {
                    if (!rendered.result) {
                        rendered.result = document.createElement('span');
                        rendered.result.className = 'drilldown-item-result';
                        rendered.row.insertBefore(rendered.result, rendered.resultAnchor);
                    }
                    rendered.result.textContent = this.formatResult(value);
                    this.applyResultColor(rendered.result, isParent);
                } else if (rendered.result) {
                    rendered.result.remove();
                    rendered.result = null;
                }
            }
        }

        render() {
            this.titleElement.textContent = [this.shape.title || 'Navigation', ...this.stack.map(item => item.label)].join(' / ');
            const treeMode = this.shape.mode === 'tree';
            this.rowsById = new Map();
            this.renderedStructureSignature = this.structureSignature(this.nodes);
            this.backButton.hidden = treeMode;
            this.backButton.disabled = this.stack.length === 0;
            const parentField = this.shape.parentField || 'parent_id';
            const idField = this.shape.idField || 'id';
            const labelField = this.shape.labelField || 'label';
            if (treeMode) {
                const roots = this.nodes.filter(node => String(this.fieldValue(node, parentField) ?? '') === String(this.shape.rootParentValue ?? ''));
                this.listElement.replaceChildren(...roots.map(node => this.renderTreeNode(node, 0)));
                this.setStatus(roots.length ? '' : 'Aucun élément dans cette collection.', '');
                return;
            }

            const visibleNodes = this.nodes.filter(node => String(this.fieldValue(node, parentField) ?? '') === this.parentId);

            const rows = [];
            if (this.shape.showHeader === false && this.stack.length) {
                const backItem = document.createElement('li');
                backItem.className = 'drilldown-back-row';
                const backButton = document.createElement('button');
                backButton.type = 'button';
                backButton.className = 'drilldown-item drilldown-back-item';
                backButton.textContent = '‹ Retour';
                backButton.addEventListener('click', () => this.goBack());
                backItem.appendChild(backButton);
                rows.push(backItem);
            }

            rows.push(...visibleNodes.map((node, index) => {
                const id = this.fieldValue(node, idField);
                const label = this.fieldValue(node, labelField);
                const childId = String(id ?? '');
                const nestedChildren = treeMode ? this.fieldValue(node, this.shape.childrenField || 'children') : null;
                const children = treeMode
                    ? (Array.isArray(nestedChildren) ? nestedChildren : [])
                    : this.nodes.filter(item => String(this.fieldValue(item, parentField) ?? '') === childId);
                const button = document.createElement('button');
                button.type = 'button';
                button.className = 'drilldown-item';
                button.style.animationDelay = `${Math.min(index * 25, 200)}ms`;
                this.applyRowTextStyle(button, children.length > 0);
                const labelElement = document.createElement('span');
                labelElement.className = 'drilldown-item-label';
                labelElement.textContent = String(label ?? id ?? '');
                button.appendChild(labelElement);
                let resultElement = null;
                const resultField = String(this.shape.resultField || '').trim();
                const result = resultField ? this.fieldValue(node, resultField) : null;
                if (result !== null && result !== undefined && result !== '') {
                    resultElement = document.createElement('span');
                    resultElement.className = 'drilldown-item-result';
                    resultElement.textContent = this.formatResult(result);
                    this.applyResultColor(resultElement, children.length > 0);
                    button.appendChild(resultElement);
                }
                let resultAnchor = null;
                if (children.length) {
                    const count = document.createElement('span');
                    count.className = 'drilldown-item-count';
                    count.textContent = String(children.length);
                    const arrow = document.createElement('span');
                    arrow.className = 'drilldown-item-arrow';
                    arrow.textContent = '›';
                    button.append(count, arrow);
                    resultAnchor = count;
                    button.addEventListener('click', () => {
                        this.stack.push({ parentId: this.parentId, label: String(label ?? id ?? ''), children });
                        this.parentId = childId;
                        this.render();
                    });
                } else {
                    button.disabled = true;
                    button.setAttribute('aria-disabled', 'true');
                }
                this.rowsById.set(String(id ?? ''), { row: button, label: labelElement, result: resultElement, resultAnchor });
                return button;
            }));
            this.listElement.replaceChildren(...rows);

            if (!visibleNodes.length) {
                this.setStatus(this.stack.length ? 'Aucun élément à ce niveau.' : 'Aucun élément dans cette collection.', '');
            } else {
                this.setStatus('', '');
            }
        }

        renderTreeNode(node, depth) {
            const id = String(this.fieldValue(node, this.shape.idField || 'id') ?? '');
            const label = String(this.fieldValue(node, this.shape.labelField || 'label') ?? id);
            const parentField = this.shape.parentField || 'parent_id';
            const children = this.nodes.filter(item => String(this.fieldValue(item, parentField) ?? '') === id);
            const isExpanded = this.expandedNodeIds.has(id);
            const item = document.createElement('li');
            item.className = 'drilldown-tree-node';

            const row = document.createElement(children.length ? 'button' : 'div');
            row.className = `drilldown-item drilldown-tree-row${children.length ? ' has-children' : ' is-leaf'}`;
            row.style.paddingInlineStart = `${10 + depth * 20}px`;
            this.applyRowTextStyle(row, children.length > 0);
            if (children.length) {
                row.type = 'button';
                row.setAttribute('aria-expanded', String(isExpanded));
                const toggle = document.createElement('span');
                toggle.className = 'drilldown-tree-toggle';
                toggle.textContent = isExpanded ? '▾' : '▸';
                row.appendChild(toggle);
                row.addEventListener('click', () => {
                    if (isExpanded) this.expandedNodeIds.delete(id);
                    else this.expandedNodeIds.add(id);
                    this.render();
                });
            } else {
                const leaf = document.createElement('span');
                leaf.className = 'drilldown-tree-toggle is-leaf';
                leaf.textContent = '·';
                row.appendChild(leaf);
            }

            const labelElement = document.createElement('span');
            labelElement.className = 'drilldown-item-label';
            labelElement.textContent = label;
            row.appendChild(labelElement);
            let resultElement = null;
            const resultField = String(this.shape.resultField || '').trim();
            const result = resultField ? this.fieldValue(node, resultField) : null;
            if (result !== null && result !== undefined && result !== '') {
                resultElement = document.createElement('span');
                resultElement.className = 'drilldown-item-result';
                resultElement.textContent = this.formatResult(result);
                this.applyResultColor(resultElement, children.length > 0);
                row.appendChild(resultElement);
            }
            this.rowsById.set(id, { row, label: labelElement, result: resultElement, resultAnchor: null });
            item.appendChild(row);

            if (children.length && isExpanded) {
                const childList = document.createElement('ul');
                childList.className = 'drilldown-tree-children';
                childList.append(...children.map(child => this.renderTreeNode(child, depth + 1)));
                item.appendChild(childList);
            }
            return item;
        }

        goBack() {
            const previous = this.stack.pop();
            if (!previous) return;
            this.parentId = previous.parentId;
            this.render();
        }

        destroy() {
            this.destroyed = true;
            if (this.pollTimer) clearInterval(this.pollTimer);
            this.root.replaceChildren();
        }
    }

    global.DrilldownWidget = DrilldownWidget;
})(window);