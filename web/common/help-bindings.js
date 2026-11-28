/* Branchement commun à tous les modules, y compris les boutons créés dynamiquement.
 * data-help-guide référence le catalogue généré depuis le manifeste documentaire.
 * Charger après help-panel.js et /help/guides.js, en fin de body. */
(function () {
    'use strict';
    const help = window.ContextHelp.create();
    window.lucide?.createIcons();
    document.addEventListener('click', event => {
        const button = event.target.closest('[data-help-guide]');
        if (!button) return;
        const guide = window.ContextHelpGuides[button.dataset.helpGuide];
        if (!guide) {
            console.error('Guide contextuel inconnu :', button.dataset.helpGuide);
            return;
        }
        help.open({ ...guide, anchor: button.dataset.helpAnchor, title: `Aide — ${guide.title}` }, button);
    });
}());
