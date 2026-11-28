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
/* Rendu des valeurs et graphiques SVG. Les données restent accessibles en tableau.
 * Ce module n'effectue ni requête réseau ni modification de définition. */
(function () {
    'use strict';
    const text = (key) => window.EnergyDashboardText(key);
    const escape = (value) => String(value ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
    const colors = ['#2075d6', '#c44e19', '#1f9366', '#8554b0', '#aa7b00', '#d33f78', '#00838f', '#666d7a'];
    // Les usages partagent leurs pastilles avec le reste d'Energy ; les couleurs
    // non hexadécimales sont ignorées avant toute interpolation dans un SVG.
    const color = (value) => typeof value === 'string' && /^#(?:[a-f0-9]{3}|[a-f0-9]{4}|[a-f0-9]{6}|[a-f0-9]{8})$/i.test(value) ? value : null;
    const locale = () => window.InstantServiceI18n?.language || document.documentElement.lang || 'fr';
    function number(value, decimals = 2) {
        return value == null || !Number.isFinite(value) ? '—' : new Intl.NumberFormat(locale(), { maximumFractionDigits: decimals }).format(value);
    }
    function date(value, timezone = 'UTC') {
        return value == null ? '—' : new Intl.DateTimeFormat(locale(), { dateStyle: 'short', timeStyle: 'short', timeZone: timezone }).format(new Date(value));
    }
    function variation(row, widget) {
        const delta = window.EnergyDashboardModel.variation(row.value, row.reference);
        const partial = row.partial || row.reference_partial;
        const reason = row.value == null || row.reference == null ? text('comparisonMissing')
            : row.reference === 0 ? text('comparisonZero') : partial ? text('comparisonPartialHint') : '';
        const badge = partial && delta.percent != null ? `<sup class="dashboard-comparison-partial" aria-label="${escape(text('comparisonPartial'))}">*</sup>` : '';
        return `<span class="dashboard-change" title="${escape(reason)}">${number(delta.absolute, widget.decimals)} ${escape(row.unit)} / ${number(delta.percent, widget.decimals)} %${badge}</span>`;
    }
    function table(rows, widget, compare, samples = false) {
        const body = samples ? rows.flatMap((row) => row.samples.map(([timestamp, value], index) => ({ ...row,
            name: `${row.name} · ${date(timestamp, row.timezone)}`, value,
            reference: row.reference_samples[index]?.[1] ?? null,
            referenceDate: row.reference_samples[index]?.[0], partial: row.provisional.includes(timestamp) || value == null }))) : [...rows];
        const container = document.createElement('div');
        container.className = 'dashboard-data-table';
        let page = 0;
        let direction = 1;
        let sort = 'name';
        function draw() {
            body.sort((a,b) => direction * (sort === 'value' ? (a.value ?? -Infinity) - (b.value ?? -Infinity) : a.name.localeCompare(b.name)));
            const pages = Math.max(1, Math.ceil(body.length / 20));
            container.innerHTML = `<div class="table-wrap"><table class="data-table"><thead><tr>
                <th><button type="button" data-sort="name">${escape(text('name'))}</button></th>
                <th><button type="button" data-sort="value">${escape(text('value'))}</button></th><th>${escape(text('unit'))}</th>
                ${compare ? `<th>${escape(text('reference'))}</th><th>${escape(text('change'))}</th>` : ''}<th>${escape(text('quality'))}</th>
                </tr></thead><tbody>${body.slice(page * 20, (page + 1) * 20).map((row) => `<tr><td>${escape(row.name)}</td>
                <td>${number(row.value, widget.decimals)}</td><td>${escape(row.unit)}</td>
                ${compare ? `<td>${number(row.reference, widget.decimals)}${row.referenceDate != null ? `<br><small>${escape(date(row.referenceDate, row.timezone))}</small>` : ''}</td><td>${variation(row, widget)}</td>` : ''}
                <td>${escape(text(row.value == null ? 'noData' : row.partial ? 'partial' : 'complete'))}</td></tr>`).join('')}</tbody></table></div>
                <div class="dashboard-pagination"><button type="button" data-page="-1" ${page === 0 ? 'disabled' : ''}>${escape(text('first'))}</button>
                <span>${page + 1} / ${pages}</span><button type="button" data-page="1" ${page + 1 === pages ? 'disabled' : ''}>${escape(text('next'))}</button></div>`;
            container.querySelectorAll('[data-page]').forEach((button) => button.onclick = () => { page += Number(button.dataset.page); draw(); });
            container.querySelectorAll('[data-sort]').forEach((button) => button.onclick = () => {
                if (sort === button.dataset.sort) direction *= -1; else { sort = button.dataset.sort; direction = 1; }
                page = 0; draw();
            });
        }
        draw();
        return container;
    }
    function circular(rows, widget, palette) {
        const total = rows.reduce((sum, row) => sum + (row.value ?? 0), 0);
        const shares = window.EnergyDashboardModel.percentageShares(rows);
        const labels = [];
        const labelBoxes = [];
        let offset = 0;
        const segments = rows.map((row, index) => {
            // Une catégorie sans mesure reste dans la légende et le tableau,
            // mais ne reçoit pas un secteur de taille inventée.
            if (row.value == null) return '';
            const part = row.value / total;
            const angle = part * Math.PI * 2;
            const startX = 120 + 90 * Math.cos(offset - Math.PI / 2);
            const startY = 120 + 90 * Math.sin(offset - Math.PI / 2);
            const endX = 120 + 90 * Math.cos(offset + angle - Math.PI / 2);
            const endY = 120 + 90 * Math.sin(offset + angle - Math.PI / 2);
            if (['chart','both'].includes(widget.percentages) && shares[index] >= 5) {
                // Les très petites parts restent dans les infobulles/légendes,
                // afin de conserver des étiquettes distinctes dans l'anneau.
                const middle = offset + angle / 2 - Math.PI / 2;
                const radius = widget.kind === 'donut' ? 72 : 60;
                const x = 120 + radius * Math.cos(middle), y = 120 + radius * Math.sin(middle);
                const caption = `${number(shares[index], widget.decimals)} %`;
                const box = { left: x - (caption.length * 7 + 6) / 2, right: x + (caption.length * 7 + 6) / 2, top: y - 9, bottom: y + 9 };
                if (!labelBoxes.some((b) => box.left < b.right && b.left < box.right && box.top < b.bottom && b.top < box.bottom)) {
                    labelBoxes.push(box);
                    labels.push(`<text class="dashboard-slice-percent" x="${x}" y="${y}" text-anchor="middle" dominant-baseline="middle">${caption}</text>`);
                }
            }
            offset += angle;
            const title = `<title>${escape(row.name)} : ${number(row.value, widget.decimals)} ${escape(row.unit)} (${number(part * 100)} %)</title>`;
            if (part >= 1) return `<circle cx="120" cy="120" r="90" fill="${palette[index]}">${title}</circle>`;
            if (part <= 0) return '';
            return `<path d="M120,120 L${startX},${startY} A90,90 0 ${part > .5 ? 1 : 0},1 ${endX},${endY} Z" fill="${palette[index]}">${title}</path>`;
        }).join('');
        return `<svg viewBox="0 0 240 240" role="img" aria-label="${escape(widget.title)}">${segments}
            ${widget.kind === 'donut' ? '<circle cx="120" cy="120" r="53" class="dashboard-donut-hole"/>' : ''}${labels.join('')}</svg>
            <p class="dashboard-total">${number(total, widget.decimals)} ${escape(rows[0]?.unit)}</p>`;
    }
    function plot(rows, widget, compare, palette) {
        const timed = widget.kind === 'line' || widget.grouping === 'time';
        const values = rows.flatMap((r) => timed ? [...r.samples.map((p) => p[1]), ...(compare ? r.reference_samples.map((p) => p[1]) : [])] : [r.value, ...(compare ? [r.reference] : [])]).filter((v) => v != null && Number.isFinite(v));
        if (!values.length) return `<p>${escape(text('noData'))}</p>`;
        let minimum = Math.min(0, ...values), maximum = Math.max(0, ...values);
        const autoscale = widget.kind === 'line' && widget.autoscale !== false;
        if (autoscale) {
            const low = Math.min(...values), high = Math.max(...values);
            const padding = (high - low || Math.abs(high) || 1) * .05;
            minimum = low - padding;
            maximum = high + padding;
        }
        const range = maximum - minimum || 1;
        const y = (v) => 215 - (v - minimum) / range * 185;
        const timestamps = rows.flatMap((row) => row.samples.map(([timestamp]) => timestamp)).filter(Number.isFinite);
        const firstTime = timestamps.length ? Math.min(...timestamps) : null;
        const lastTime = timestamps.length ? Math.max(...timestamps) : null;
        const timeX = (timestamp) => firstTime === lastTime ? 320 : 65 + (timestamp - firstTime) * 510 / (lastTime - firstTime);
        const label = (name, value, unit, timestamp, timezone) => `${escape(name)} : ${number(value, widget.decimals)} ${escape(unit)}${timestamp == null ? '' : ` · ${escape(date(timestamp, timezone))}`}`;
        let marks = '';
        let plotHeight = 265;
        if (widget.kind === 'line') {
            rows.forEach((row, index) => {
                const renderLine = (samples, reference) => {
                    let path = '', segment = false;
                    samples.forEach(([timestamp, value], i) => {
                        const position = reference ? row.samples[i]?.[0] : timestamp;
                        if (!Number.isFinite(value) || !Number.isFinite(position)) { segment = false; return; }
                        const pointX = timeX(position);
                        path += `${segment ? 'L' : 'M'}${pointX},${y(value)} `;
                        segment = true;
                        marks += `<circle data-curve-point cx="${pointX}" cy="${y(value)}" r="3" fill="${palette[index]}"><title>${label(row.name, value, row.unit, timestamp, row.timezone)}${reference ? ` · ${escape(text('reference'))}` : ''}</title></circle>`;
                    });
                    marks += `<path d="${path}" stroke="${palette[index]}" fill="none" stroke-width="2" ${reference ? 'stroke-dasharray="6 4"' : ''}/>`;
                };
                renderLine(row.samples, false);
                if (compare) renderLine(row.reference_samples, true);
            });
        } else {
            const entries = timed ? rows[0]?.samples.map(([timestamp, value], i) => ({ ...rows[0], value, reference: rows[0].reference_samples[i]?.[1], name: date(timestamp, rows[0].timezone) })) || [] : rows;
            const shares = window.EnergyDashboardModel.percentageShares(entries);
            const referenceShares = compare ? window.EnergyDashboardModel.percentageShares(entries.map((row) => ({ value: row.reference }))) : [];
            const labelBoxes = [];
            const step = 510 / Math.max(1, entries.length);
            entries.forEach((row, i) => {
                const left = 55 + i * step;
                const barWidth = Math.max(1, step * (compare ? .36 : .72));
                [row.value, ...(compare ? [row.reference] : [])].forEach((value, j) => {
                    if (value == null) return;
                    const share = (j ? referenceShares : shares)[i];
                    const caption = share == null ? '' : `${number(share, widget.decimals)} %`;
                    const center = left + (j + .5) * barWidth;
                    const top = Math.min(y(0), y(value)) - 6;
                    const halfWidth = caption.length * 3.5 + 3;
                    const box = { left: center - halfWidth, right: center + halfWidth, top: top - 12, bottom: top + 2 };
                    if (caption && ['chart', 'both'].includes(widget.percentages)
                        && !labelBoxes.some((b) => box.left < b.right && b.left < box.right && box.top < b.bottom && b.top < box.bottom)) {
                        labelBoxes.push(box);
                        marks += `<text class="dashboard-bar-percent" x="${center}" y="${top}" text-anchor="middle" font-size="12" fill="currentColor">${caption}</text>`;
                    }
                    marks += `<rect x="${left + j * barWidth}" y="${Math.min(y(0), y(value))}" width="${barWidth}" height="${Math.max(1, Math.abs(y(value) - y(0)))}" fill="${j ? '#b3bdcb' : palette[i % palette.length]}"><title>${label(row.name, value, row.unit)}${caption ? ` (${caption})` : ''}${j ? ` · ${escape(text('reference'))}` : ''}</title></rect>`;
                });
                if (timed || !widget.legend) {
                    const capacity = Math.max(1, Math.floor((step - 8) / 6));
                    const lines = [];
                    let line = '';
                    for (const word of String(row.name).split(/\s+/)) {
                        if (line && line.length + word.length + 1 > capacity) {
                            lines.push(line); line = '';
                        }
                        const characters = Array.from(word);
                        while (characters.length > capacity) lines.push(characters.splice(0, capacity).join(''));
                        if (characters.length) line += `${line ? ' ' : ''}${characters.join('')}`;
                    }
                    if (line) lines.push(line);
                    plotHeight = Math.max(plotHeight, 243 + lines.length * 13 + (timed ? 23 : 0));
                    const center = left + step * .36;
                    marks += `<text class="dashboard-bar-label" x="${center}" y="237" text-anchor="middle" font-size="10">${lines.map((part, index) => `<tspan x="${center}" dy="${index ? 13 : 0}">${escape(part)}</tspan>`).join('')}</text>`;
                }
            });
        }
        const first = firstTime, last = lastTime;
        return `<svg viewBox="0 0 620 ${plotHeight}" role="img" aria-label="${escape(widget.title)}">
            <line x1="50" y1="${autoscale ? 215 : y(0)}" x2="590" y2="${autoscale ? 215 : y(0)}" stroke="currentColor" opacity=".3"/>
            <text x="0" y="30" font-size="11">${number(maximum)}</text><text x="0" y="215" font-size="11">${number(minimum)}</text>
            ${marks}${timed ? `<text x="55" y="${plotHeight - 5}" font-size="10">${escape(date(first, rows[0].timezone))}</text><text x="585" y="${plotHeight - 5}" text-anchor="end" font-size="10">${escape(date(last, rows[0].timezone))}</text>` : ''}</svg>`;
    }
    function crosshair(visual) {
        const svg = visual.querySelector('svg');
        const points = Array.from(svg?.querySelectorAll('[data-curve-point]') || []);
        if (!points.length) return;
        const ns = 'http://www.w3.org/2000/svg';
        const guides = document.createElementNS(ns, 'g');
        guides.classList.add('dashboard-crosshair');
        guides.setAttribute('visibility', 'hidden');
        const vertical = document.createElementNS(ns, 'line');
        const horizontal = document.createElementNS(ns, 'line');
        vertical.setAttribute('y1', '30'); vertical.setAttribute('y2', '215');
        horizontal.setAttribute('x1', '50'); horizontal.setAttribute('x2', '590');
        guides.append(vertical, horizontal); svg.append(guides);
        const tooltip = document.createElement('div');
        tooltip.className = 'dashboard-curve-tooltip'; tooltip.hidden = true;
        tooltip.setAttribute('role', 'status'); visual.append(tooltip);
        const coordinates = points.map((point) => ({ point, x: Number(point.getAttribute('cx')), y: Number(point.getAttribute('cy')) }));
        const positions = [...new Set(coordinates.map((p) => p.x))].sort((a, b) => a - b);
        let selected = 0;
        function show(x, pointerY = 122) {
            const atTime = coordinates.filter((p) => p.x === x);
            const closest = atTime.reduce((a, b) => Math.abs(a.y - pointerY) <= Math.abs(b.y - pointerY) ? a : b);
            selected = positions.indexOf(x);
            vertical.setAttribute('x1', x); vertical.setAttribute('x2', x);
            horizontal.setAttribute('y1', closest.y); horizontal.setAttribute('y2', closest.y);
            points.forEach((point) => point.setAttribute('r', '3'));
            atTime.forEach(({ point }) => point.setAttribute('r', '5'));
            tooltip.replaceChildren(...atTime.map(({ point }) => {
                const line = document.createElement('div');
                line.textContent = point.querySelector('title').textContent;
                return line;
            }));
            guides.setAttribute('visibility', 'visible'); tooltip.hidden = false;
        }
        function hide() {
            guides.setAttribute('visibility', 'hidden'); tooltip.hidden = true;
            points.forEach((point) => point.setAttribute('r', '3'));
        }
        svg.setAttribute('tabindex', '0');
        svg.addEventListener('pointermove', (event) => {
            const matrix = svg.getScreenCTM();
            if (!matrix) return;
            const cursor = svg.createSVGPoint(); cursor.x = event.clientX; cursor.y = event.clientY;
            const local = cursor.matrixTransform(matrix.inverse());
            if (local.x < 50 || local.x > 590 || local.y < 30 || local.y > 215) { hide(); return; }
            const nearest = positions.reduce((a, b) => Math.abs(a - local.x) <= Math.abs(b - local.x) ? a : b);
            show(nearest, local.y);
        });
        svg.addEventListener('pointerleave', hide);
        svg.addEventListener('focus', () => show(positions[selected]));
        svg.addEventListener('blur', hide);
        svg.addEventListener('keydown', (event) => {
            if (event.key === 'Escape') hide();
            if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
            event.preventDefault();
            selected = event.key === 'Home' ? 0 : event.key === 'End' ? positions.length - 1
                : Math.max(0, Math.min(positions.length - 1, selected + (event.key === 'ArrowRight' ? 1 : -1)));
            show(positions[selected]);
        });
    }
    function sourceCoverage(result, timezone) {
        const coverage = result.coverage.length ? `<div class="dashboard-data-table dashboard-coverage-table"><div class="table-wrap"><table class="data-table">
            <thead><tr>${['source', 'samples', 'firstReading', 'lastReading', 'readingStatus'].map((key) => `<th scope="col">${escape(text(key))}</th>`).join('')}</tr></thead>
            <tbody>${result.coverage.map((c) => {
                const status = c.unavailable ? 'unavailable' : c.samples === 0 ? 'noData' : 'readingsAvailable';
                return `<tr><th scope="row">${escape(c.name)}</th><td>${number(c.samples, 0)}</td><td>${escape(date(c.from, timezone))}</td><td>${escape(date(c.to, timezone))}</td><td><span class="dashboard-source-status${c.unavailable || c.samples === 0 ? ' dashboard-source-muted' : ''}">${escape(text(status))}</span></td></tr>`;
            }).join('')}</tbody></table></div></div>` : `<p class="dashboard-quality-explanation">${escape(text('noCoverage'))}</p>`;
        return `<summary>${escape(text('coverage'))}</summary>${coverage}<p class="dashboard-coverage-timezone">${escape(text('timezone'))} : ${escape(timezone)}</p>`;
    }
    function render(container, result, widget, catalog = {}) {
        container.replaceChildren();
        if (widget.kind === 'usage_tree') {
            const period = document.createElement('p'); period.className = 'dashboard-period-summary';
            period.textContent = `${date(result.from * 1000, result.timezone || 'UTC')} – ${date(result.to * 1000, result.timezone || 'UTC')}`;
            container.append(period);
            if (!result.historian_enabled || !result.by_usage.length) {
                const message = document.createElement('p'); message.textContent = text('unavailable'); container.append(message); return;
            }
            const usages = document.createElement('div'); usages.className = 'usage-list'; container.append(usages);
            window.EnergyUsageWidget.render(usages, result.by_usage, {from: result.from * 1000, to: result.to * 1000});
            return;
        }
        const rows = result.rows;
        const usageColors = new Map((catalog.usages || []).map((usage) => [usage.id, color(usage.color)]));
        const palette = rows.map((row, i) => (widget.source === 'meters' && widget.grouping === 'usage' ? usageColors.get(row.id) : null) || colors[i % colors.length]);
        const compare = result.reference_period != null;
        const summary = document.createElement('p');
        summary.className = 'dashboard-period-summary';
        const timezone = rows[0]?.timezone || 'UTC';
        summary.textContent = `${date(result.period.from, timezone)} → ${date(result.period.to, timezone)} · ${timezone}`;
        container.append(summary);
        const warnings = [...new Set(rows.flatMap(row => row.warnings || []))];
        if (warnings.length) {
            const warning = document.createElement('details');
            warning.className = 'dashboard-details dashboard-missing-warning';
            warning.innerHTML = `<summary>${escape(text('warning'))}</summary><ul>${warnings.map(message => `<li>${escape(message)}</li>`).join('')}</ul>`;
            container.append(warning);
        }
        if (result.period.adjusted || result.reference_period?.adjusted) summary.title = text('adjusted');
        if (!rows.length) {
            const empty = document.createElement('p'); empty.textContent = text(widget.source === 'meters' ? 'noMeters' : 'noData'); container.append(empty); return;
        }
        let quality = null;
        let qualityReason = '';
        // Une fenêtre civile simplement en cours est une information normale.
        // La couverture incomplète reste consultable sans bannière d'alerte.
        if (rows.some((r) => r.partial || (compare && r.reference_partial) || r.value == null)
            || result.coverage.some((source) => source.unavailable)) {
            qualityReason = text(['donut', 'pie'].includes(widget.kind) ? 'partialDistribution'
                : compare && rows.some((r) => r.reference_partial) ? 'comparisonPartialHint' : 'partialHint');
            quality = document.createElement('button'); quality.type = 'button'; quality.className = 'dashboard-data-quality';
            quality.textContent = text('partialShort'); quality.title = qualityReason;
            quality.setAttribute('aria-label', `${text('partialShort')} : ${qualityReason}`);
            summary.append(' ', quality);
        }
        if (widget.kind === 'table') container.append(table(rows, widget, compare));
        else {
            const visual = document.createElement('div'); visual.className = 'dashboard-visual';
            if (widget.kind === 'card') {
                const row = rows[0];
                visual.innerHTML = `<strong class="dashboard-value">${number(row.value, widget.decimals)} <small>${escape(row.unit)}</small></strong>
                    ${compare ? `<p>${escape(text('reference'))} : ${number(row.reference, widget.decimals)} ${escape(row.unit)}</p><p>${escape(text('change'))} : ${variation(row, widget)}</p>` : ''}
                    ${row.objective ? `<p>${escape(text('objective'))} : ${escape(text(row.objective.status === 'met' ? 'attained' : row.objective.status))} · ${escape(text('target'))} ${number(row.objective.target, widget.decimals)} ${escape(row.unit)}</p>` : ''}`;
            } else visual.innerHTML = ['donut', 'pie'].includes(widget.kind) ? circular(rows, widget, palette) : plot(rows, widget, compare, palette);
            container.append(visual);
            if (widget.kind === 'line') crosshair(visual);
            if (widget.legend && widget.kind !== 'card') {
                const legend = document.createElement('ul'); legend.className = 'dashboard-legend';
                const shares = ['bar','donut','pie'].includes(widget.kind) && ['legend','both'].includes(widget.percentages)
                    ? window.EnergyDashboardModel.percentageShares(rows) : null;
                legend.innerHTML = rows.map((row, i) => `<li><span style="background:${palette[i]}"></span>${escape(row.name)} · ${escape(row.unit)}${shares ? ` · <strong class="dashboard-legend-percent">${shares[i] == null ? '—' : `${number(shares[i], widget.decimals)} %`}</strong>` : ''}</li>`).join('')
                    + (compare ? `<li>┄ ${escape(text('reference'))}</li>` : '');
                container.append(legend);
            }
            const details = document.createElement('details');
            details.className = 'dashboard-details';
            details.innerHTML = `<summary>${escape(text('details'))}</summary>`;
            details.append(table(result.breakdown?.length ? result.breakdown : rows, widget, compare, widget.kind === 'line' || widget.kind === 'bar' && widget.grouping === 'time'));
            container.append(details);
        }
        const sources = document.createElement('details');
        sources.className = 'dashboard-details dashboard-source-details';
        sources.innerHTML = sourceCoverage(result, timezone);
        if(quality) {
            const explanation=document.createElement('p');explanation.className='dashboard-quality-explanation';explanation.textContent=qualityReason;
            sources.querySelector('summary').after(explanation);
            quality.onclick=()=>{sources.open=!sources.open;if(sources.open)sources.scrollIntoView({block:'nearest'});};
        }
        container.append(sources);
        const stamp = document.createElement('small'); stamp.className = 'dashboard-updated';
        stamp.textContent = `${text('updated')} : ${date(result.updated_at, timezone)}`;
        container.append(stamp);
    }
    window.EnergyDashboardRender = { render, escape, number, date, color };
})();
