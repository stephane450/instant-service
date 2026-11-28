/* Shared occupant and dashboard consumption tree. Values come from the consumption API. */
(function () {
    'use strict';
    window.EnergyUsageWidget = { render(usageList, byUsage, bounds, append = false) {
        const energyLocale = () => window.InstantServiceI18n?.language || 'fr';
        const energyText = (key, fallback, params = {}) => window.InstantServiceI18n?.tr(key, params, fallback) || fallback.replace(/\{(\w+)\}/g, (token, name) => params[name] ?? token);
        const escape = value => String(value ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
        function buildMeterTree(meters) {
            const byId = new Map(meters.map((m) => [m.meter_id, Object.assign({}, m, { children: [] })]));
            const roots = [];
            byId.forEach((node) => {
                if (node.parent_meter_id && byId.has(node.parent_meter_id)) {
                    byId.get(node.parent_meter_id).children.push(node);
                } else {
                    roots.push(node);
                }
            });
            return roots;
        }

        /// Un nœud de compteur, replié par défaut s'il a des sous-compteurs (drill-down
        /// imbriqué, pour ne jamais afficher d'un coup une longue liste à plat). `referenceTotal`
        /// est le dénominateur de la petite barre de proportion : le total de l'usage pour un
        /// compteur racine, le total du PARENT pour un sous-compteur — ça donne visuellement
        /// l'impact du sous-comptage sur son parent (ou sur l'usage s'il n'a pas de parent).
        function renderMeterNode(node, unit, referenceTotal) {
            const el = document.createElement('div');
            el.className = 'meter-node';
            const hasChildren = node.children.length > 0;
            const hasRemainder = node.remaining_to_count != null;
            const hasDetails = hasChildren || hasRemainder;
            const measurement = (node.unavailable
                ? ` : ${energyText('energy.public.noData', 'Aucune donnée')}`
                : ` : ${node.total.toLocaleString(energyLocale(), { maximumFractionDigits: 1 })} ${unit}`
                    + (node.partial ? ` (${energyText('energy.public.partialConsumption', 'périodes complètes disponibles uniquement')})` : ''))
                + (node.counted_in_total ? '' : ` ${energyText('energy.public.submeterExcluded', '(sous-comptage, non inclus dans le total)')}`);
            const pct = referenceTotal > 0 ? Math.min(100, Math.max(0, (node.total / referenceTotal) * 100)) : 0;
            el.innerHTML = `
                <div class="meter-node-row">
                    ${hasDetails ? '<button type="button" class="meter-toggle">▸</button>' : '<span class="meter-toggle-spacer"></span>'}
                    <span class="meter-node-label"></span>
                </div>
                <div class="meter-node-bar"><div class="meter-node-bar-fill" style="width:${pct}%"></div></div>
                ${hasDetails ? '<div class="meter-node-children" style="display:none;"></div>' : ''}
            `;
            const curve = document.createElement('a');
            curve.className = 'meter-curve-link';
            const period = bounds;
            const params = new URLSearchParams({ meter: node.meter_id, public: '1', from: period.from, to: period.to });
            curve.href = `/trends/?${params}`;
            curve.title = energyText('energy.public.curve', `Historique de ${node.meter_name}`, { name: node.meter_name });
            curve.setAttribute('aria-label', curve.title);
            curve.innerHTML = '<i data-lucide="chart-no-axes-combined"></i>';
            const label = el.querySelector('.meter-node-label');
            label.append(document.createTextNode(node.meter_name), curve, document.createTextNode(measurement));
            if (hasDetails) {
                const toggle = el.querySelector('.meter-toggle');
                toggle.setAttribute('aria-expanded', 'false');
                toggle.setAttribute('aria-label', node.meter_name);
                const childrenEl = el.querySelector('.meter-node-children');
                node.children.forEach((child) => childrenEl.appendChild(renderMeterNode(child, unit, node.total)));
                if (hasRemainder) {
                    const remainder = document.createElement('div');
                    remainder.className = 'meter-remainder';
                    remainder.textContent = energyText('energy.public.remainder', 'Reste à compter : {value} {unit}', {
                        value: node.remaining_to_count.toLocaleString(energyLocale(), { maximumFractionDigits: 1 }), unit
                    });
                    childrenEl.appendChild(remainder);
                }
                toggle.addEventListener('click', () => {
                    const isOpen = childrenEl.style.display !== 'none';
                    childrenEl.style.display = isOpen ? 'none' : 'block';
                    toggle.textContent = isOpen ? '▸' : '▾';
                    toggle.setAttribute('aria-expanded', String(!isOpen));
                });
            }
            return el;
        }

        function renderUsages(byUsage, append = false) {
            if (!append) usageList.innerHTML = '';
            if (!byUsage.length) return;
            const groups = new Map();
            byUsage.forEach(usage => {
                const key = usage.usage_id ?? usage.usage_name;
                if (!groups.has(key)) groups.set(key, []);
                groups.get(key).push(usage);
            });
            groups.forEach((parts) => {
                const usage = parts[0];
                const row = document.createElement('div');
                row.className = 'usage-row';
                const color = /^#[0-9a-f]{3,8}$/i.test(usage.color || '') ? usage.color : '#667eea';
                const totals = parts.map(part => {
                    const contributors = part.meters.filter(meter => meter.counted_in_total);
                    if (contributors.length && contributors.every(meter => meter.unavailable)) {
                        return energyText('energy.public.noData', 'Aucune donnée');
                    }
                    const partial = contributors.some(meter => meter.partial || meter.unavailable);
                    return `${part.total.toLocaleString(energyLocale(), { minimumFractionDigits: 1, maximumFractionDigits: 1 })} ${part.unit}`
                        + (partial ? ` (${energyText('energy.public.partialTotal', 'total partiel')})` : '');
                }).join(' · ');
                row.innerHTML = `
                    <div class="usage-row-header">
                        <button type="button" class="usage-toggle">▸</button>
                        <span class="color-swatch" style="background:${color}"></span>
                        <span class="usage-row-name">${escape(usage.usage_name)}</span>
                        <span class="usage-row-total">${escape(totals)}</span>
                    </div>
                    <div class="usage-row-bar"><div class="usage-row-bar-fill" style="width:100%;background:${color}"></div></div>
                    <div class="usage-row-meters" style="display:none;"></div>
                `;
                const metersContainer = row.querySelector('.usage-row-meters');
                parts.forEach(part => {
                    if (parts.length > 1) {
                        const heading = document.createElement('h4');
                        heading.textContent = part.unit;
                        metersContainer.appendChild(heading);
                    }
                    buildMeterTree(part.meters).forEach((node) => metersContainer.appendChild(renderMeterNode(node, part.unit, part.total)));
                });

                const toggleBtn = row.querySelector('.usage-toggle');
                toggleBtn.setAttribute('aria-expanded', 'false');
                toggleBtn.setAttribute('aria-label', usage.usage_name);
                const header = row.querySelector('.usage-row-header');
                const toggleUsage = () => {
                    const isOpen = metersContainer.style.display !== 'none';
                    metersContainer.style.display = isOpen ? 'none' : 'block';
                    toggleBtn.textContent = isOpen ? '▸' : '▾';
                    toggleBtn.setAttribute('aria-expanded', String(!isOpen));
                };
                toggleBtn.addEventListener('click', toggleUsage);
                header.addEventListener('click', (e) => { if (e.target !== toggleBtn) toggleUsage(); });

                usageList.appendChild(row);
            });
            window.lucide?.createIcons();
        }


        renderUsages(byUsage, append);
    }};
})();
