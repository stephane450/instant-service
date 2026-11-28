/* Vue et chargement de l'aide uniquement ; aucun choix de guide métier ici.
 * Les pages compilées sont isolées dans une iframe sans exécution de scripts.
 * Une génération empêche une réponse ancienne de remplacer l'aide courante. */
(function () {
    'use strict';
    window.ContextHelp = {
        create() {
            const panel = document.createElement('aside');
            panel.className = 'help-panel';
            panel.id = 'contextHelpPanel';
            panel.hidden = true;
            panel.setAttribute('popover', 'manual');
            panel.setAttribute('aria-labelledby', 'contextHelpTitle');
            panel.innerHTML = `<div class="help-panel-header"><h2 id="contextHelpTitle"></h2>
                <button type="button" class="btn btn-secondary">Fermer l’aide</button></div>
                <p class="help-panel-status" role="status"></p><iframe sandbox="allow-same-origin" title="Guide contextuel" hidden></iframe>`;
            document.body.append(panel);
            const title = panel.querySelector('h2');
            const closeButton = panel.querySelector('button');
            const status = panel.querySelector('[role="status"]');
            const frame = panel.querySelector('iframe');
            let trigger;
            let generation = 0;
            let initialAnchor = '';
            function close() {
                generation++;
                panel.hidden = true;
                if (panel.matches(':popover-open')) panel.hidePopover();
                frame.srcdoc = '';
                trigger?.setAttribute('aria-expanded', 'false');
                trigger?.focus();
            }
            closeButton.addEventListener('click', close);
            function onKeydown(event) {
                if (event.key === 'Escape' && !panel.hidden) { event.preventDefault(); event.stopImmediatePropagation(); close(); }
            }
            document.addEventListener('keydown', onKeydown);
            function restrictNavigation(event) {
                const link = event.target.closest?.('a[href]');
                if (!link) return;
                const href = link.getAttribute('href').trim();
                // Dans srcdoc, une ancre native utilise l'URL de la page hôte
                // comme base et peut charger l'application dans l'iframe.
                event.preventDefault();
                // Seules les ancres du guide courant sont navigables.
                // Aucun lien documentaire ne doit ouvrir une vue de l'application.
                if (event.type === 'click' && href.startsWith('#') && !link.hasAttribute('target') && !link.hasAttribute('download')) {
                    try {
                        const target = link.ownerDocument.getElementById(decodeURIComponent(href.slice(1)));
                        target?.scrollIntoView({ block: 'start' });
                    } catch (error) { /* Une ancre mal encodée ne doit jamais naviguer. */ }
                }
            }
            // Les touches de l'iframe ne remontent pas au document parent.
            frame.addEventListener('load', () => {
                const doc = frame.contentDocument;
                if (initialAnchor) doc?.getElementById(initialAnchor)?.scrollIntoView({ block: 'start' });
                doc?.addEventListener('keydown', onKeydown);
                doc?.addEventListener('click', restrictNavigation, true);
                doc?.addEventListener('auxclick', restrictNavigation, true);
                // Rendre la restriction visible aussi aux utilisateurs clavier.
                doc?.querySelectorAll('a[href]').forEach(link => {
                    if (!link.getAttribute('href').trim().startsWith('#') || link.hasAttribute('target') || link.hasAttribute('download')) {
                        link.setAttribute('aria-disabled', 'true');
                        link.setAttribute('tabindex', '-1');
                        link.title = 'Navigation désactivée dans l’aide';
                    }
                });
            });
            return {
                close,
                async open(guide, button) {
                    const token = ++generation;
                    trigger?.setAttribute('aria-expanded', 'false');
                    trigger = button;
                    // Rester dans le dialogue actif pour éviter son inertie modale.
                    // Le popover place l'aide au-dessus du dialogue sans le fermer.
                    const host = button?.closest('dialog[open]') || document.body;
                    if (panel.matches(':popover-open')) panel.hidePopover();
                    host.append(panel);
                    trigger?.setAttribute('aria-expanded', 'true');
                    panel.hidden = false;
                    panel.showPopover();
                    title.textContent = guide.title;
                    frame.hidden = true;
                    status.hidden = false;
                    status.textContent = 'Chargement de l’aide…';
                    closeButton.focus();
                    try {
                        const response = await fetch(guide.url, { cache: 'no-cache' });
                        if (!response.ok) throw new Error(`HTTP ${response.status}`);
                        const html = await response.text();
                        if (token !== generation) return;
                        initialAnchor = guide.anchor || '';
                        frame.srcdoc = html;
                        frame.hidden = false;
                        status.hidden = true;
                    } catch (error) {
                        if (token !== generation) return;
                        status.textContent = 'Impossible de charger l’aide. Fermez le panneau puis réessayez.';
                    }
                },
            };
        },
    };
}());
