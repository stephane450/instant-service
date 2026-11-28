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

/**
 * Module d'autocomplétion pour les variables
 * Fournit un widget d'autocomplétion réutilisable pour sélectionner des variables
 * avec leurs types et chemins complets
 */

class VariableAutocomplete {
    constructor(inputElement, variables, options = {}) {
        this.input = inputElement;
        this.variables = variables || [];
        this.options = {
            placeholder: options.placeholder || 'Saisir un nom de variable...',
            allowExpressions: options.allowExpressions !== false,
            onSelect: options.onSelect || null,
            minChars: options.minChars || 0,
            maxResults: options.maxResults || 20,
            containerClass: options.containerClass || 'variable-autocomplete',
        };
        
        this.dropdown = null;
        this.selectedIndex = -1;
        this.filteredVariables = [];
        this.isOpen = false;
        
        this.init();
    }
    
    init() {
        // Configurer l'input
        this.input.placeholder = this.options.placeholder;
        this.input.autocomplete = 'off';
        this.input.setAttribute('data-variable-autocomplete', 'true');
        
        // Créer le dropdown
        this.createDropdown();
        
        // Événements
        this.input.addEventListener('input', () => this.onInput());
        this.input.addEventListener('keydown', (e) => this.onKeyDown(e));
        this.input.addEventListener('focus', () => this.onFocus());
        this.input.addEventListener('blur', () => this.onBlur());
        
        // Fermer le dropdown si on clique ailleurs
        document.addEventListener('click', (e) => {
            if (!this.input.contains(e.target) && !this.dropdown.contains(e.target)) {
                this.close();
            }
        });
    }
    
    createDropdown() {
        this.dropdown = document.createElement('div');
        this.dropdown.className = this.options.containerClass;
        this.dropdown.style.cssText = `
            position: absolute;
            background: white;
            border: 1px solid #bdc3c7;
            border-radius: 4px;
            box-shadow: 0 2px 8px rgba(0,0,0,0.15);
            max-height: 300px;
            overflow-y: auto;
            z-index: 10000;
            display: none;
            min-width: 250px;
        `;
        
        // Positionner le dropdown par rapport à l'input
        this.input.parentElement.style.position = 'relative';
        this.input.parentElement.appendChild(this.dropdown);
    }
    
    onInput() {
        const value = this.input.value.trim();
        
        if (value.length < this.options.minChars) {
            this.close();
            return;
        }
        
        this.filterVariables(value);
        
        if (this.filteredVariables.length > 0) {
            this.render();
            this.open();
        } else {
            this.close();
        }
    }
    
    onKeyDown(e) {
        if (!this.isOpen) {
            if (e.key === 'ArrowDown') {
                e.preventDefault();
                this.onInput(); // Ouvrir le dropdown
            }
            return;
        }
        
        switch(e.key) {
            case 'ArrowDown':
                e.preventDefault();
                this.selectNext();
                break;
            case 'ArrowUp':
                e.preventDefault();
                this.selectPrevious();
                break;
            case 'Enter':
                e.preventDefault();
                if (this.selectedIndex >= 0 && this.selectedIndex < this.filteredVariables.length) {
                    this.selectVariable(this.filteredVariables[this.selectedIndex]);
                }
                break;
            case 'Escape':
                e.preventDefault();
                this.close();
                break;
        }
    }
    
    onFocus() {
        // Afficher toutes les variables si l'input est vide
        if (this.input.value.trim().length === 0) {
            this.filterVariables('');
            if (this.filteredVariables.length > 0) {
                this.render();
                this.open();
            }
        }
    }
    
    onBlur() {
        // Fermer avec un délai pour permettre le clic sur un élément
        setTimeout(() => {
            if (!this.dropdown.matches(':hover')) {
                this.close();
            }
        }, 200);
    }
    
    filterVariables(query) {
        const lowerQuery = query.toLowerCase();
        
        // Si query est vide, retourner toutes les variables
        if (query.length === 0) {
            this.filteredVariables = this.variables.slice(0, this.options.maxResults);
            return;
        }
        
        // Filtrer les variables qui correspondent
        this.filteredVariables = this.variables
            .filter(v => {
                const path = v.path.toLowerCase();
                const type = v.field_type.toLowerCase();
                return path.includes(lowerQuery) || type.includes(lowerQuery);
            })
            .sort((a, b) => {
                // Priorité aux correspondances exactes au début
                const aStarts = a.path.toLowerCase().startsWith(lowerQuery);
                const bStarts = b.path.toLowerCase().startsWith(lowerQuery);
                if (aStarts && !bStarts) return -1;
                if (!aStarts && bStarts) return 1;
                return a.path.localeCompare(b.path);
            })
            .slice(0, this.options.maxResults);
    }
    
    render() {
        let html = '';
        
        this.filteredVariables.forEach((variable, index) => {
            const isSelected = index === this.selectedIndex;
            const bgColor = isSelected ? '#3498db' : 'white';
            const textColor = isSelected ? 'white' : '#2c3e50';
            const typeColor = isSelected ? '#ecf0f1' : '#7f8c8d';
            
            html += `
                <div class="variable-item" data-index="${index}" style="
                    padding: 8px 12px;
                    cursor: pointer;
                    background: ${bgColor};
                    color: ${textColor};
                    border-bottom: 1px solid #ecf0f1;
                    transition: background 0.15s;
                ">
                    <div style="font-size: 13px; font-weight: 500;">${this.escapeHtml(variable.path)}</div>
                    <div style="font-size: 11px; color: ${typeColor}; margin-top: 2px;">${this.escapeHtml(variable.field_type)}</div>
                </div>
            `;
        });
        
        if (this.options.allowExpressions && this.input.value.trim().length > 0) {
            const hasOperators = /[+\-*/%<>=!&|()]/.test(this.input.value);
            if (hasOperators) {
                html += `
                    <div style="
                        padding: 8px 12px;
                        font-size: 11px;
                        color: #7f8c8d;
                        background: #f8f9fa;
                        border-top: 1px solid #bdc3c7;
                    ">
                        💡 Expression détectée - opérateurs: + - * / % == != &lt; &gt; &lt;= &gt;= &amp;&amp; || !
                    </div>
                `;
            }
        }
        
        this.dropdown.innerHTML = html;
        
        // Ajouter les événements de clic
        this.dropdown.querySelectorAll('.variable-item').forEach(item => {
            item.addEventListener('click', () => {
                const index = parseInt(item.dataset.index);
                this.selectVariable(this.filteredVariables[index]);
            });
            
            item.addEventListener('mouseenter', () => {
                this.selectedIndex = parseInt(item.dataset.index);
                this.render();
            });
        });
    }
    
    selectNext() {
        this.selectedIndex = Math.min(this.selectedIndex + 1, this.filteredVariables.length - 1);
        this.render();
        this.scrollToSelected();
    }
    
    selectPrevious() {
        this.selectedIndex = Math.max(this.selectedIndex - 1, 0);
        this.render();
        this.scrollToSelected();
    }
    
    scrollToSelected() {
        const items = this.dropdown.querySelectorAll('.variable-item');
        if (items[this.selectedIndex]) {
            items[this.selectedIndex].scrollIntoView({
                block: 'nearest',
                behavior: 'smooth'
            });
        }
    }
    
    selectVariable(variable) {
        this.input.value = variable.path;
        this.close();
        
        if (this.options.onSelect) {
            this.options.onSelect(variable);
        }
        
        // Déclencher un événement change
        this.input.dispatchEvent(new Event('change', { bubbles: true }));
    }
    
    open() {
        this.isOpen = true;
        this.dropdown.style.display = 'block';
        
        // Positionner le dropdown
        const inputRect = this.input.getBoundingClientRect();
        const parentRect = this.input.parentElement.getBoundingClientRect();
        this.dropdown.style.top = (inputRect.bottom - parentRect.top + 2) + 'px';
        this.dropdown.style.left = (inputRect.left - parentRect.left) + 'px';
        this.dropdown.style.width = Math.max(inputRect.width, 250) + 'px';
    }
    
    close() {
        this.isOpen = false;
        this.dropdown.style.display = 'none';
        this.selectedIndex = -1;
    }
    
    updateVariables(variables) {
        this.variables = variables || [];
        if (this.isOpen) {
            this.filterVariables(this.input.value.trim());
            this.render();
        }
    }
    
    destroy() {
        if (this.dropdown && this.dropdown.parentElement) {
            this.dropdown.parentElement.removeChild(this.dropdown);
        }
    }
    
    escapeHtml(text) {
        const div = document.createElement('div');
        div.textContent = text;
        return div.innerHTML;
    }
}
