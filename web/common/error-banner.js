/*
 * Bannière d'erreur générique, fixée en bas de l'écran : à utiliser partout où un appel API
 * peut échouer pour des raisons d'authentification/autorisation (401/403), au lieu de se
 * contenter d'un texte "erreur de chargement" dans la zone concernée.
 *
 * Reste affichée tant qu'elle n'est pas explicitement fermée (bouton ×) ou remplacée par un
 * nouveau message : ne se cache jamais toute seule (ex: en changeant d'onglet).
 *
 * Les échecs 401/403 redirigent vers /login.html (qui affiche le motif), y compris pour tout
 * appel fetch vers /api/* de la page (garde installée automatiquement au chargement du script).
 *
 * Attributs optionnels du <script> :
 *   data-required-rights="a.b,c.d" : droit(s) d'accès à la page (un seul suffit), sinon login ;
 *   data-forbidden="banner"        : une fois l'accès accordé, un 403 n'affiche que le bandeau
 *                                    (refus d'une opération, pas du module).
 *
 * Usage :
 *   const r = await fetch(...);
 *   if (!r.ok) { await InstantServiceErrorBanner.handleApiError(r); return; }
 */
(function() {
    'use strict';

    const script = document.currentScript;
    const forbiddenAsBanner = script?.dataset.forbidden === 'banner';
    const requiredRights = (script?.dataset.requiredRights || '')
        .split(',').map(s => s.trim()).filter(Boolean);

    function ensureBanner() {
        let el = document.getElementById('instant-error-banner');
        if (!el) {
            el = document.createElement('div');
            el.id = 'instant-error-banner';
            el.style.cssText = 'position:fixed;left:0;right:0;bottom:0;z-index:9999;' +
                'padding:12px 44px 12px 20px;background:#f87171;color:#231313;font-size:14px;' +
                'font-weight:600;text-align:center;box-shadow:0 -2px 12px rgba(0,0,0,0.35);' +
                'display:none;';

            const text = document.createElement('span');
            text.id = 'instant-error-banner-text';
            el.appendChild(text);

            const closeBtn = document.createElement('button');
            closeBtn.textContent = '✕';
            closeBtn.setAttribute('aria-label', 'Fermer');
            closeBtn.style.cssText = 'position:absolute;right:14px;top:50%;transform:translateY(-50%);' +
                'background:none;border:none;color:inherit;font-size:15px;font-weight:700;cursor:pointer;';
            closeBtn.addEventListener('click', hide);
            el.appendChild(closeBtn);

            document.body.appendChild(el);
        }
        return el;
    }

    /// Affiche un message d'erreur fixe en bas de l'écran ; reste visible jusqu'à fermeture
    /// manuelle ou remplacement par un nouveau message (ne disparaît jamais tout seul).
    function show(message) {
        const el = ensureBanner();
        el.querySelector('#instant-error-banner-text').textContent = message;
        el.style.display = 'block';
    }

    function hide() {
        const el = document.getElementById('instant-error-banner');
        if (el) el.style.display = 'none';
    }

    let redirecting = false;

    /// Redirige vers l'écran de login en conservant la page courante pour y revenir ensuite.
    function redirectToLogin(status) {
        if (redirecting) return;
        redirecting = true;
        if (document.body) {
            show(status === 403
                ? 'Droits insuffisants : redirection vers la connexion…'
                : 'Session expirée : redirection vers la connexion…');
        }
        const reason = status === 403 ? 'forbidden' : 'unauthenticated';
        const here = window.location.pathname + window.location.search + window.location.hash;
        window.location.href = '/login.html?reason=' + reason + '&redirect=' + encodeURIComponent(here);
    }

    /// Refus d'une opération (403) : bandeau seul si la page l'a demandé, sinon login.
    function handleForbidden(message) {
        if (forbiddenAsBanner) {
            show(message ? `Droits insuffisants : ${message}` : 'Droits insuffisants pour effectuer cette action.');
        } else {
            redirectToLogin(403);
        }
    }

    /// Interprète une Response fetch en échec : 401 → login, 403 → cf. handleForbidden, les
    /// autres erreurs affichent le bandeau. Retourne le message affiché.
    async function handleApiError(response) {
        if (response.status === 401) {
            redirectToLogin(401);
            return 'Redirection vers la connexion';
        }
        const text = await response.text().catch(() => '');
        if (response.status === 403) {
            handleForbidden(text);
            return text || 'Droits insuffisants';
        }
        const message = text || `Erreur serveur (${response.status})`;
        show(message);
        return message;
    }

    // /api/auth/* est exclu : ces routes signalent un 401 attendu (login invalide, "qui suis-je")
    // que les pages traitent elles-mêmes.
    function isGuardedUrl(input) {
        const raw = typeof input === 'string' ? input : (input && input.url) || '';
        let url;
        try { url = new URL(raw, window.location.href); } catch { return false; }
        return url.origin === window.location.origin
            && url.pathname.startsWith('/api/')
            && !url.pathname.startsWith('/api/auth/');
    }

    const nativeFetch = window.fetch.bind(window);
    window.fetch = async function guardedFetch(input, init) {
        const response = await nativeFetch(input, init);
        if (isGuardedUrl(input)) {
            if (response.status === 401) {
                redirectToLogin(401);
            } else if (response.status === 403) {
                handleForbidden(await response.clone().text().catch(() => ''));
            }
        }
        return response;
    };

    /// Vérifie le droit d'accès à la page (data-required-rights) : absent → login.
    async function checkPageAccess() {
        if (requiredRights.length === 0) return true;
        try {
            const r = await nativeFetch('/api/auth/me');
            if (!r.ok) {
                redirectToLogin(401);
                return false;
            }
            const me = await r.json();
            const granted = me.builtin_rights || [];
            if (!requiredRights.some(id => granted.includes(id))) {
                redirectToLogin(403);
                return false;
            }
            return true;
        } catch (error) {
            console.warn('Impossible de vérifier les droits d\'accès à la page:', error);
            // Les API gardent leur contrôle serveur ; leurs erreurs restent visibles.
            return true;
        }
    }
    window.InstantServiceErrorBanner = {
        show, hide, handleApiError, handleForbidden, redirectToLogin,
        // Les pages peuvent attendre la même garde sans refaire /api/auth/me.
        ready: checkPageAccess(),
        get isRedirecting() { return redirecting; },
    };
})();
