'use strict';

// The occupant page now hosts published dashboards. Mount the standalone KPI
// panel explicitly to exercise its read-only API and links in the real drawer.
module.exports = async function mountPublicKpi(page) {
    await page.waitForFunction(() => window.EnergyPublicContext);
    await page.addStyleTag({ url: '/energy/kpi.css' });
    await page.evaluate(() => {
        document.querySelector('.container').insertAdjacentHTML('beforeend', `
            <section id="publicKpiPanel">
                <select id="publicKpiCategoryFilter"></select>
                <button id="publicKpiRefresh" type="button">Actualiser</button>
                <p id="publicKpiStatus"></p>
                <div id="publicKpiResults" class="kpi-grid"></div>
            </section>`);
    });
    await page.addScriptTag({ url: '/energy/kpi/objectives.js' });
    await page.addScriptTag({ url: '/energy/kpi/dashboard.js' });
    await page.addScriptTag({ url: '/energy/kpi/public-dashboard.js' });
    await page.evaluate(() => {
        function refresh() {
            const params = new URL(document.getElementById('publicCompareMeters').href).searchParams;
            const detail = { from: Number(params.get('from')), to: Number(params.get('to')) };
            window.dispatchEvent(new CustomEvent('instantservice:energy-periodchange', { detail }));
        }
        window.addEventListener('instantservice:energy-contextchange', refresh);
        window.addEventListener('instantservice:languagechange', refresh);
        refresh();
    });
};
