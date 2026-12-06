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
            let documentUrl;
            function releaseDocument() {
                frame.hidden = true;
                frame.removeAttribute('src');
                if (documentUrl) {
                    URL.revokeObjectURL(documentUrl);
                    documentUrl = undefined;
                }
            }
            function close() {
                generation++;
                panel.hidden = true;
                if (panel.matches(':popover-open')) panel.hidePopover();
                releaseDocument();
                trigger?.setAttribute('aria-expanded', 'false');
                trigger?.focus();
            }
            closeButton.addEventListener('click', close);
            function onKeydown(event) {
                if (event.key === 'Escape' && !panel.hidden) {
                    event.preventDefault();
                    event.stopImmediatePropagation();
                    close();
                }
            }
            document.addEventListener('keydown', onKeydown);

            function isSectionLink(link, doc) {
                const href = link.getAttribute('href')?.trim() || '';
                if (!href.startsWith('#') || link.hasAttribute('target') || link.hasAttribute('download')) return false;
                try {
                    return Boolean(doc.getElementById(decodeURIComponent(href.slice(1))));
                } catch {
                    return false;
                }
            }

            function prepareDocument(html, guideUrl) {
                const doc = new DOMParser().parseFromString(html, 'text/html');
                // Le document Blob a sa propre URL : ses ancres ne reprennent pas
                // l'URL de base de l'éditeur. Les styles gardent leur URL serveur.
                doc.querySelectorAll('base').forEach(base => base.remove());
                for (const style of doc.querySelectorAll('link[rel="stylesheet"][href]')) {
                    style.href = new URL(style.getAttribute('href'), guideUrl).href;
                }
                for (const link of doc.querySelectorAll('a[href]')) {
                    if (isSectionLink(link, doc)) continue;
                    link.removeAttribute('href');
                    link.setAttribute('aria-disabled', 'true');
                    link.tabIndex = -1;
                    link.title = 'Navigation désactivée dans l’aide';
                }
                return new Blob(['<!DOCTYPE html>\n', doc.documentElement.outerHTML], { type: 'text/html' });
            }
            // Les touches de l'iframe ne remontent pas au document parent.
            frame.addEventListener('load', () => {
                const doc = frame.contentDocument;
                if (!documentUrl || !doc || doc.URL.split('#')[0] !== documentUrl) return;
                doc.addEventListener('keydown', onKeydown);
                frame.hidden = false;
                status.hidden = true;
                const anchor = frame.src.split('#')[1];
                if (anchor) doc.getElementById(decodeURIComponent(anchor))?.scrollIntoView({ block: 'start' });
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
                    releaseDocument();
                    status.hidden = false;
                    status.textContent = 'Chargement de l’aide…';
                    closeButton.focus();
                    try {
                        const response = await fetch(guide.url, { cache: 'no-cache' });
                        if (!response.ok) throw new Error(`HTTP ${response.status}`);
                        const html = await response.text();
                        if (token !== generation) return;
                        const guideUrl = response.url || new URL(guide.url, location.href);
                        documentUrl = URL.createObjectURL(prepareDocument(html, guideUrl));
                        frame.src = guide.anchor ? `${documentUrl}#${encodeURIComponent(guide.anchor)}` : documentUrl;
                    } catch (error) {
                        if (token !== generation) return;
                        status.textContent = 'Impossible de charger l’aide. Fermez le panneau puis réessayez.';
                    }
                },
            };
        },
    };
}());
