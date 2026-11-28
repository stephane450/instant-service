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
 * Classe pour gérer les fenêtres modales (dialogs)
 * Remplace les alert() et confirm() standards par des fenêtres personnalisées
 */
class Modal {
    constructor() {
        this.zIndexBase = 10000;
        this.activeModals = [];
    }

    /**
     * Affiche un message d'information
     * @param {string} message - Le message à afficher
     * @param {string} title - Le titre de la fenêtre (optionnel)
     * @returns {Promise<void>}
     */
    alert(message, title = 'Information') {
        return new Promise((resolve) => {
            const modal = this.createModal();
            const content = this.createContent(title);

            const messageDiv = document.createElement('div');
            messageDiv.style.cssText = 'margin:20px 0;line-height:1.6;color:#ecf0f1;white-space:pre-wrap;';
            messageDiv.textContent = message;
            content.appendChild(messageDiv);

            const btnContainer = document.createElement('div');
            btnContainer.style.cssText = 'display:flex;justify-content:flex-end;margin-top:20px;';

            const btnOk = this.createButton('OK', '#3498db');
            btnOk.addEventListener('click', () => {
                this.closeModal(modal);
                resolve();
            });

            btnContainer.appendChild(btnOk);
            content.appendChild(btnContainer);
            modal.appendChild(content);
            document.body.appendChild(modal);

            // Focus sur le bouton OK
            setTimeout(() => btnOk.focus(), 100);
        });
    }

    /**
     * Affiche une fenêtre de confirmation
     * @param {string} message - Le message à afficher
     * @param {string} title - Le titre de la fenêtre (optionnel)
     * @returns {Promise<boolean>} - true si confirmé, false sinon
     */
    confirm(message, title = 'Confirmation') {
        return new Promise((resolve) => {
            const modal = this.createModal();
            const content = this.createContent(title);

            const messageDiv = document.createElement('div');
            messageDiv.style.cssText = 'margin:20px 0;line-height:1.6;color:#ecf0f1;white-space:pre-wrap;';
            messageDiv.textContent = message;
            content.appendChild(messageDiv);

            const btnContainer = document.createElement('div');
            btnContainer.style.cssText = 'display:flex;justify-content:flex-end;gap:10px;margin-top:20px;';

            const btnCancel = this.createButton('Annuler', '#7f8c8d');
            btnCancel.addEventListener('click', () => {
                this.closeModal(modal);
                resolve(false);
            });

            const btnConfirm = this.createButton('Confirmer', '#3498db');
            btnConfirm.addEventListener('click', () => {
                this.closeModal(modal);
                resolve(true);
            });

            btnContainer.appendChild(btnCancel);
            btnContainer.appendChild(btnConfirm);
            content.appendChild(btnContainer);
            modal.appendChild(content);
            document.body.appendChild(modal);

            // Focus sur le bouton de confirmation
            setTimeout(() => btnConfirm.focus(), 100);
        });
    }

    /**
     * Affiche une fenêtre d'erreur
     * @param {string} message - Le message d'erreur
     * @param {string} title - Le titre de la fenêtre (optionnel)
     * @returns {Promise<void>}
     */
    error(message, title = 'Erreur') {
        return new Promise((resolve) => {
            const modal = this.createModal();
            const content = this.createContent(title, '#e74c3c');

            const messageDiv = document.createElement('div');
            messageDiv.style.cssText = 'margin:20px 0;line-height:1.6;color:#ecf0f1;white-space:pre-wrap;';
            messageDiv.textContent = message;
            content.appendChild(messageDiv);

            const btnContainer = document.createElement('div');
            btnContainer.style.cssText = 'display:flex;justify-content:flex-end;margin-top:20px;';

            const btnOk = this.createButton('OK', '#e74c3c');
            btnOk.addEventListener('click', () => {
                this.closeModal(modal);
                resolve();
            });

            btnContainer.appendChild(btnOk);
            content.appendChild(btnContainer);
            modal.appendChild(content);
            document.body.appendChild(modal);

            // Focus sur le bouton OK
            setTimeout(() => btnOk.focus(), 100);
        });
    }

    /**
     * Affiche une fenêtre de succès
     * @param {string} message - Le message de succès
     * @param {string} title - Le titre de la fenêtre (optionnel)
     * @returns {Promise<void>}
     */
    success(message, title = 'Succès') {
        return new Promise((resolve) => {
            const modal = this.createModal();
            const content = this.createContent(title, '#27ae60');

            const messageDiv = document.createElement('div');
            messageDiv.style.cssText = 'margin:20px 0;line-height:1.6;color:#ecf0f1;white-space:pre-wrap;';
            messageDiv.textContent = message;
            content.appendChild(messageDiv);

            const btnContainer = document.createElement('div');
            btnContainer.style.cssText = 'display:flex;justify-content:flex-end;margin-top:20px;';

            const btnOk = this.createButton('OK', '#27ae60');
            btnOk.addEventListener('click', () => {
                this.closeModal(modal);
                resolve();
            });

            btnContainer.appendChild(btnOk);
            content.appendChild(btnContainer);
            modal.appendChild(content);
            document.body.appendChild(modal);

            // Focus sur le bouton OK
            setTimeout(() => btnOk.focus(), 100);
        });
    }

    /**
     * Affiche une fenêtre de prompt avec un champ de saisie
     * @param {string} message - Le message à afficher
     * @param {string} defaultValue - La valeur par défaut
     * @param {string} title - Le titre de la fenêtre (optionnel)
     * @returns {Promise<string|null>} - La valeur saisie ou null si annulé
     */
    prompt(message, defaultValue = '', title = 'Saisie') {
        return new Promise((resolve) => {
            const modal = this.createModal();
            const content = this.createContent(title);

            const messageDiv = document.createElement('div');
            messageDiv.style.cssText = 'margin:20px 0 10px 0;line-height:1.6;color:#ecf0f1;';
            messageDiv.textContent = message;
            content.appendChild(messageDiv);

            const input = document.createElement('input');
            input.type = 'text';
            input.value = defaultValue;
            input.style.cssText = 'width:100%;padding:10px;margin-bottom:10px;background:#34495e;color:#ecf0f1;border:1px solid #7f8c8d;border-radius:4px;font-size:14px;box-sizing:border-box;';
            content.appendChild(input);

            const btnContainer = document.createElement('div');
            btnContainer.style.cssText = 'display:flex;justify-content:flex-end;gap:10px;margin-top:20px;';

            const btnCancel = this.createButton('Annuler', '#7f8c8d');
            btnCancel.addEventListener('click', () => {
                this.closeModal(modal);
                resolve(null);
            });

            const btnOk = this.createButton('OK', '#3498db');
            btnOk.addEventListener('click', () => {
                this.closeModal(modal);
                resolve(input.value);
            });

            btnContainer.appendChild(btnCancel);
            btnContainer.appendChild(btnOk);
            content.appendChild(btnContainer);
            modal.appendChild(content);
            document.body.appendChild(modal);

            // Focus et sélectionner l'entrée
            setTimeout(() => {
                input.focus();
                input.select();
            }, 100);

            // Permettre la touche Entrée pour confirmer
            input.addEventListener('keypress', (e) => {
                if (e.key === 'Enter') {
                    this.closeModal(modal);
                    resolve(input.value);
                }
            });
        });
    }

    /**
     * Crée l'élément modal de base
     * @returns {HTMLElement}
     */
    createModal() {
        const modal = document.createElement('div');
        modal.style.cssText = `
            position: fixed;
            top: 0;
            left: 0;
            right: 0;
            bottom: 0;
            background: rgba(0, 0, 0, 0.6);
            display: flex;
            align-items: center;
            justify-content: center;
            z-index: ${this.zIndexBase + this.activeModals.length};
            animation: fadeIn 0.2s ease-in-out;
        `;
        this.activeModals.push(modal);

        // Fermer au clic sur l'arrière-plan
        modal.addEventListener('click', (e) => {
            if (e.target === modal) {
                // Trouver et cliquer sur le bouton annuler/fermer
                const cancelBtn = modal.querySelector('button');
                if (cancelBtn) {
                    cancelBtn.click();
                }
            }
        });

        // Fermer sur la touche ESC
        const escHandler = (e) => {
            if (e.key === 'Escape') {
                const cancelBtn = modal.querySelector('button');
                if (cancelBtn) {
                    cancelBtn.click();
                }
            }
        };
        document.addEventListener('keydown', escHandler);
        modal._escHandler = escHandler;

        return modal;
    }

    /**
     * Crée le contenu de la fenêtre modale
     * @param {string} title - Le titre
     * @param {string} titleColor - La couleur du titre
     * @returns {HTMLElement}
     */
    createContent(title, titleColor = '#3498db') {
        const content = document.createElement('div');
        content.style.cssText = `
            background: #2c3e50;
            color: #ecf0f1;
            padding: 0;
            border-radius: 10px;
            min-width: 400px;
            max-width: 600px;
            width: 90%;
            max-height: 80vh;
            overflow-y: auto;
            box-shadow: 0 10px 40px rgba(0, 0, 0, 0.5);
            animation: slideIn 0.3s ease-out;
        `;

        const titleDiv = document.createElement('div');
        titleDiv.style.cssText = `
            margin: 0;
            padding: 20px 30px;
            color: ${titleColor};
            border-bottom: 2px solid ${titleColor};
            font-size: 18px;
            font-weight: bold;
            background: rgba(0, 0, 0, 0.2);
            border-radius: 10px 10px 0 0;
        `;
        titleDiv.textContent = title;
        content.appendChild(titleDiv);

        const bodyDiv = document.createElement('div');
        bodyDiv.style.cssText = 'padding: 30px;';
        
        // Cloner les enfants dans le corps (sera ajouté par l'appelant)
        content._bodyDiv = bodyDiv;
        
        // Surcharger appendChild pour ajouter au corps
        const originalAppendChild = content.appendChild.bind(content);
        content.appendChild = (child) => {
            if (child !== titleDiv && child !== bodyDiv) {
                return bodyDiv.appendChild(child);
            }
            return originalAppendChild(child);
        };

        originalAppendChild(bodyDiv);

        // Empêcher les clics à l'intérieur du contenu de fermer la modale
        content.addEventListener('click', (e) => {
            e.stopPropagation();
        });

        return content;
    }

    /**
     * Crée un bouton stylisé
     * @param {string} text - Le texte du bouton
     * @param {string} color - La couleur du bouton
     * @returns {HTMLElement}
     */
    createButton(text, color) {
        const btn = document.createElement('button');
        btn.textContent = text;
        btn.style.cssText = `
            padding: 10px 24px;
            background: ${color};
            color: white;
            border: none;
            border-radius: 6px;
            cursor: pointer;
            font-size: 14px;
            font-weight: 500;
            transition: all 0.2s;
            min-width: 80px;
        `;
        
        btn.addEventListener('mouseenter', () => {
            btn.style.filter = 'brightness(1.2)';
            btn.style.transform = 'translateY(-1px)';
            btn.style.boxShadow = '0 4px 12px rgba(0, 0, 0, 0.3)';
        });
        
        btn.addEventListener('mouseleave', () => {
            btn.style.filter = 'brightness(1)';
            btn.style.transform = 'translateY(0)';
            btn.style.boxShadow = 'none';
        });

        return btn;
    }

    /**
     * Ferme une fenêtre modale
     * @param {HTMLElement} modal - L'élément modal à fermer
     */
    closeModal(modal) {
        modal.style.animation = 'fadeOut 0.2s ease-in-out';
        setTimeout(() => {
            if (modal.parentNode) {
                document.body.removeChild(modal);
            }
            if (modal._escHandler) {
                document.removeEventListener('keydown', modal._escHandler);
            }
            const index = this.activeModals.indexOf(modal);
            if (index > -1) {
                this.activeModals.splice(index, 1);
            }
        }, 200);
    }
}

// Ajouter les animations CSS
const style = document.createElement('style');
style.textContent = `
    @keyframes fadeIn {
        from {
            opacity: 0;
        }
        to {
            opacity: 1;
        }
    }

    @keyframes fadeOut {
        from {
            opacity: 1;
        }
        to {
            opacity: 0;
        }
    }

    @keyframes slideIn {
        from {
            transform: translateY(-50px);
            opacity: 0;
        }
        to {
            transform: translateY(0);
            opacity: 1;
        }
    }
`;
document.head.appendChild(style);

// Créer une instance globale
window.modal = new Modal();
