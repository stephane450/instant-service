/* 
 * Script de navigation commune pour tous les modules InstantService
 * À inclure dans chaque page HTML après le DOM
 */

(function() {
    'use strict';
    
    // Configuration des modules
    const modules = [
        { id: 'home', name: 'Accueil', icon: 'H', path: '/' },
        { id: 'designer', name: 'Designer', icon: 'D', path: '/designer/' },
        { id: 'editor', name: 'Éditeur', icon: 'E', path: '/editor/' },
        { id: 'schedulers', name: 'Planning', icon: 'S', path: '/schedulers/' }
    ];
    
    // Détecter le module actif en fonction de l'URL
    function getActiveModule() {
        const path = window.location.pathname;
        if (path === '/' || path === '/index.html') return 'home';
        if (path.startsWith('/designer')) return 'designer';
        if (path.startsWith('/editor')) return 'editor';
        if (path.startsWith('/schedulers')) return 'schedulers';
        return null;
    }
    
    // Créer la barre de navigation
    function createNavigation() {
        const activeModule = getActiveModule();
        
        const nav = document.createElement('nav');
        nav.className = 'instant-nav';
        nav.setAttribute('role', 'navigation');
        nav.setAttribute('aria-label', 'Navigation principale');
        
        const container = document.createElement('div');
        container.className = 'instant-nav-container';
        
        // Brand/Logo
        const brand = document.createElement('a');
        brand.href = '/';
        brand.className = 'instant-nav-brand';
        brand.innerHTML = `
            <span class="instant-nav-brand-icon">IS</span>
            <span>InstantService</span>
        `;
        
        // Menu
        const menu = document.createElement('ul');
        menu.className = 'instant-nav-menu';
        
        modules.forEach(module => {
            const item = document.createElement('li');
            item.className = 'instant-nav-item';
            
            const link = document.createElement('a');
            link.href = module.path;
            link.className = 'instant-nav-link';
            if (module.id === activeModule) {
                link.classList.add('active');
                link.setAttribute('aria-current', 'page');
            }
            
            link.innerHTML = `
                <span class="instant-nav-icon" aria-hidden="true">${module.icon}</span>
                <span>${module.name}</span>
            `;
            
            item.appendChild(link);
            menu.appendChild(item);
        });
        
        container.appendChild(brand);
        container.appendChild(menu);
        nav.appendChild(container);
        
        return nav;
    }
    
    // Insérer la navigation au début du body
    function insertNavigation() {
        // Insérer la navigation
        const nav = createNavigation();
        document.body.insertBefore(nav, document.body.firstChild);
    }
    
    // Initialiser au chargement du DOM
    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', insertNavigation);
    } else {
        insertNavigation();
    }
})();
