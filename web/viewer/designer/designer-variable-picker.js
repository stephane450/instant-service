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

class DesignerVariablePicker {
    static filter(variables, query) {
        const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
        return variables.filter(variable => words.every(word =>
            `${variable.path} ${variable.field_type || ''}`.toLowerCase().includes(word)));
    }

    static insert(expression, path, start = expression.length, end = start) {
        return expression.slice(0, start) + path + expression.slice(end);
    }

    static isVisible(control) {
        for (let parent = control.parentElement; parent; parent = parent.parentElement) {
            if (parent.tagName === 'DETAILS' && !parent.open && control !== parent.firstElementChild) return false;
        }
        return Boolean(control.getClientRects().length);
    }

    static tree(variables) {
        const roots = new Map();
        for (const variable of variables) {
            let children = roots;
            let path = '';
            let node;
            for (const label of variable.path.split('.')) {
                path = path ? `${path}.${label}` : label;
                if (!children.has(label)) children.set(label, { label, path, children: new Map() });
                node = children.get(label);
                children = node.children;
            }
            if (node) node.variable = variable;
        }
        return roots;
    }

    static compareNodes(left, right) {
        return Number(right.path === 'this') - Number(left.path === 'this') || left.label.localeCompare(right.label);
    }

    static browseButton(input, variables, { title = 'Choisir une variable', apply, isCurrent = () => true, allowExpressions = true } = {}) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'variable-browse-command';
        button.title = title;
        button.setAttribute('aria-label', title);
        const icon = document.createElement('img');
        icon.src = 'icons/folder-input.svg';
        icon.alt = '';
        button.appendChild(icon);
        button.addEventListener('pointerdown', event => event.preventDefault());
        button.addEventListener('click', async () => {
            const expression = input.value;
            const editing = document.activeElement === input;
            const start = editing ? input.selectionStart ?? expression.length : 0;
            const end = editing ? input.selectionEnd ?? start : expression.length;
            const path = await this.choose(typeof variables === 'function' ? variables() : variables,
                { title, currentValue: expression });
            if (path !== null && isCurrent()) {
                const value = allowExpressions ? this.insert(expression, path, start, end) : path;
                // Some owners persist without rebuilding the palette (faceplates).
                // Update the visible draft before invoking a callback that may replace it.
                input.value = value;
                apply(value);
            }
        });
        return button;
    }

    static choose(variables, { title = 'Choisir une variable', currentValue = '' } = {}) {
        return new Promise(resolve => {
            const opener = document.activeElement;
            const dialog = modal.createModal();
            const content = modal.createContent(title);
            content.classList.add('designer-variable-picker');
            content.setAttribute('role', 'dialog');
            content.setAttribute('aria-modal', 'true');
            content.setAttribute('aria-label', title);
            const search = document.createElement('input');
            search.type = 'search';
            search.placeholder = 'Rechercher une variable';
            search.setAttribute('aria-label', 'Rechercher une variable');
            const tree = document.createElement('div');
            tree.className = 'variable-picker-tree';
            tree.setAttribute('role', 'region');
            tree.setAttribute('aria-label', 'Variables disponibles');
            const opened = new Set();
            let selected = variables.some(variable => variable.path === currentValue) ? currentValue : '';
            if (selected) {
                const parts = selected.split('.');
                for (let depth = 1; depth < parts.length; depth++) opened.add(parts.slice(0, depth).join('.'));
            }
            const status = document.createElement('p');
            status.setAttribute('role', 'status');
            const selection = document.createElement('p');
            selection.className = 'variable-picker-selection';
            const commands = document.createElement('div');
            commands.className = 'variable-picker-commands';
            let finished = false;
            const finish = value => {
                if (finished) return;
                finished = true;
                modal.closeModal(dialog);
                if (opener?.isConnected) opener.focus();
                resolve(value);
            };
            document.removeEventListener('keydown', dialog._escHandler);
            delete dialog._escHandler;
            dialog.addEventListener('click', event => {
                if (event.target === dialog) { event.stopImmediatePropagation(); finish(null); }
            }, { capture: true });
            const cancel = modal.createButton('Annuler', '#7f8c8d');
            cancel.addEventListener('click', () => finish(null));
            const accept = modal.createButton('Insérer', '#3498db');
            const confirm = () => { if (!accept.disabled) finish(selected); };
            accept.addEventListener('click', confirm);
            const select = path => {
                selected = path;
                accept.disabled = !path;
                selection.textContent = path || 'Aucune sélection';
                for (const button of tree.querySelectorAll('[data-variable-path]')) {
                    button.setAttribute('aria-pressed', String(button.dataset.variablePath === path));
                }
            };
            const appendNodes = (nodes, parent) => {
                const sorted = [...nodes.values()].sort(this.compareNodes);
                for (const node of sorted) {
                    let container = parent;
                    if (node.children.size) {
                        const folder = document.createElement('details');
                        folder.dataset.variableBranch = node.path;
                        folder.open = Boolean(search.value.trim()) || opened.has(node.path);
                        const summary = document.createElement('summary');
                        summary.textContent = node.label;
                        folder.appendChild(summary);
                        container = document.createElement('div');
                        container.className = 'variable-picker-children';
                        folder.appendChild(container);
                        folder.addEventListener('toggle', () => {
                            if (folder.isConnected && !search.value.trim()) {
                                if (folder.open) opened.add(node.path);
                                else opened.delete(node.path);
                            }
                        });
                        parent.appendChild(folder);
                    }
                    if (node.variable) {
                        const button = document.createElement('button');
                        button.type = 'button';
                        button.className = 'variable-picker-leaf';
                        button.dataset.variablePath = node.path;
                        button.title = node.path;
                        const label = document.createElement('span');
                        label.textContent = node.label;
                        const type = document.createElement('small');
                        type.textContent = node.variable.description || node.variable.field_type || 'type inconnu';
                        button.append(label, type);
                        button.addEventListener('click', () => select(node.path));
                        button.addEventListener('focus', () => select(node.path));
                        button.addEventListener('dblclick', confirm);
                        container.appendChild(button);
                    }
                    appendNodes(node.children, container);
                }
            };
            const render = () => {
                const choices = this.filter(variables, search.value);
                tree.replaceChildren();
                appendNodes(this.tree(choices), tree);
                select(choices.some(variable => variable.path === selected) ? selected : '');
                status.textContent = choices.length ? `${choices.length} variable(s)` : 'Aucune variable';
            };
            search.addEventListener('input', render);
            tree.addEventListener('keydown', event => {
                const controls = [...tree.querySelectorAll('summary, [data-variable-path]')]
                    .filter(control => this.isVisible(control));
                const index = controls.indexOf(document.activeElement);
                const destinations = { ArrowDown: index + 1, ArrowUp: index - 1, Home: 0, End: controls.length - 1 };
                if (Object.prototype.hasOwnProperty.call(destinations, event.key)) {
                    event.preventDefault();
                    controls[Math.max(0, Math.min(controls.length - 1, destinations[event.key]))]?.focus();
                } else if (event.key === 'ArrowRight' && event.target.tagName === 'SUMMARY') {
                    event.preventDefault();
                    event.target.parentElement.open = true;
                } else if (event.key === 'ArrowLeft') {
                    const folder = event.target.closest('details');
                    if (folder) { event.preventDefault(); folder.open = false; folder.querySelector('summary').focus(); }
                }
            });
            content.addEventListener('keydown', event => {
                event.stopPropagation();
                if (event.key === 'Escape') { event.preventDefault(); finish(null); }
                else if (event.key === 'Enter' && (event.target === search || event.target.closest('[data-variable-path]'))) {
                    event.preventDefault();
                    confirm();
                } else if (event.key === 'Tab') {
                    const controls = [search, ...tree.querySelectorAll('summary, [data-variable-path]'), cancel, accept]
                        .filter(control => !control.disabled && this.isVisible(control));
                    const boundary = event.shiftKey ? controls[0] : controls.at(-1);
                    if (document.activeElement === boundary) {
                        event.preventDefault();
                        (event.shiftKey ? controls.at(-1) : controls[0]).focus();
                    }
                }
            });
            commands.append(cancel, accept);
            content.appendChild(search);
            content.appendChild(tree);
            content.appendChild(status);
            content.appendChild(selection);
            content.appendChild(commands);
            dialog.appendChild(content);
            document.body.appendChild(dialog);
            render();
            search.focus();
        });
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerVariablePicker;
else window.DesignerVariablePicker = DesignerVariablePicker;
