/* Read-only published dashboards. Only saved widget identities are sent for evaluation. */
(function () {
    'use strict';
    const select = document.getElementById('publicViewSelect');
    const panel = document.getElementById('publicDashboardPanel');
    const listStatus = document.getElementById('publicDashboardListStatus');
    const text = key => window.EnergyDashboardText(key);
    const storageKey = 'energy.public.view';
    let dashboards = [], context, generation = 0, requests = [];
    const url = new URL(location.href);
    let selected = url.searchParams.get('dashboard');
    if (selected == null) { try { selected = localStorage.getItem(storageKey) || ''; } catch {} }
    window.EnergyPublicDashboard = { active: () => !!selected };
    const node = (tag, className, value) => {
        const item = document.createElement(tag); item.className = className || '';
        if (value != null) item.textContent = value; return item;
    };
    async function request(path, options = {}) {
        const response = await fetch(path, { credentials: 'include', ...options });
        if (!response.ok) throw new Error(text('unavailable'));
        return response.json();
    }
    function stop() { generation++; requests.forEach(r => r.abort()); requests = []; }
    function save(push) {
        try { localStorage.setItem(storageKey, selected); } catch {}
        const next = new URL(location.href);
        if (selected) next.searchParams.set('dashboard', selected); else next.searchParams.delete('dashboard');
        if (push) history.pushState(null, '', next); else history.replaceState(null, '', next);
    }
    function show() {
        stop(); panel.replaceChildren();
        panel.hidden = false;
        const dashboard = dashboards.find(d => d.id === selected);
        if (!dashboard) {
            if (!dashboards.length) panel.append(node('p', 'empty-state', text('noPublicDashboards')));
            return;
        }
        if (!context) return;
        const token = generation;
        if (dashboard.description) panel.append(node('p', '', dashboard.description));
        const grid = node('div', 'dashboard-grid'); panel.append(grid);
        if (!dashboard.widgets.length) grid.append(node('p', '', text('noWidgets')));
        const jobs = [];
        for (const widget of [...dashboard.widgets].sort((a,b) => a.layout.y-b.layout.y || a.layout.x-b.layout.x)) {
            const article = node('article', 'dashboard-widget');
            article.style.gridColumn = `${widget.layout.x+1} / span ${widget.layout.w}`;
            article.style.gridRow = `${widget.layout.y+1} / span ${widget.layout.h}`;
            article.append(node('h3', '', widget.title));
            if (Object.values(widget.overrides).some(v => v != null)) article.append(node('small', 'badge', text('local')));
            if (widget.source === 'kpi') article.append(node('small', 'badge', text('fixed')));
            else if (dashboard.settings.location_ids.length) article.append(node('small', 'badge', text('dashboardScope')));
            const state = node('p'); state.setAttribute('role', 'status'); article.append(state);
            const content = node('div', 'dashboard-widget-content'); article.append(content); grid.append(article);
            async function load() {
                if (token !== generation) return;
                const abort = new AbortController(); requests.push(abort);
                state.textContent = text('loading'); content.setAttribute('aria-busy', 'true');
                try {
                    const result = await request(`/api/energy/dashboards/public/${encodeURIComponent(dashboard.id)}/evaluate`, {
                        method: 'POST', headers: { 'Content-Type': 'application/json' }, signal: abort.signal,
                        body: JSON.stringify({ widget_id: widget.id, ...context }),
                    });
                    if (token !== generation) return;
                    window.EnergyDashboardRender.render(content, result, widget);
                    state.textContent = '';
                } catch (error) {
                    if (error.name === 'AbortError' || token !== generation) return;
                    state.textContent = error.message;
                    const retry = node('button', 'btn btn-secondary', text('retry'));
                    retry.type = 'button'; retry.onclick = load; state.append(' ', retry);
                } finally {
                    requests = requests.filter(r => r !== abort);
                    if (token === generation) content.setAttribute('aria-busy', 'false');
                }
            }
            jobs.push(load);
        }
        let index = 0;
        const worker = async () => { while (token === generation && index < jobs.length) await jobs[index++](); };
        void Promise.all(Array.from({length: Math.min(3, jobs.length)}, worker));
    }
    function choose(id, push) {
        selected = dashboards.some(d => d.id === id) ? id : dashboards[0]?.id || '';
        select.value = selected; save(push);
        show();
    }
    select.addEventListener('change', () => choose(select.value, true));
    window.addEventListener('popstate', () => choose(new URL(location.href).searchParams.get('dashboard') || '', false));
    window.addEventListener('instantservice:energy-contextchange', event => { context = event.detail; show(); });
    function labels() {
        document.getElementById('publicViewLabel').textContent = text('dashboardSingular');

    }
    window.addEventListener('instantservice:languagechange', () => { labels(); show(); });
    async function boot() {
        labels(); listStatus.textContent = text('loading');
        try {
            dashboards = await request('/api/energy/dashboards/public');
            select.replaceChildren();
            select.disabled = !dashboards.length;
            for (const d of dashboards) select.append(new Option(d.name, d.id));
            listStatus.textContent = ''; choose(selected, false);
        } catch {
            selected = ''; stop(); panel.replaceChildren();
            listStatus.textContent = text('unavailable');
            const retry = node('button', 'btn btn-secondary', text('retry')); retry.type = 'button'; retry.onclick = boot; listStatus.append(' ', retry);

        }
    }
    void boot();
})();
