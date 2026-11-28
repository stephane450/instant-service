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
(function () {
    'use strict';

    function timeMillis(value) {
        const [hours, minutes, seconds = 0] = value.split(':').map(Number);
        if (![hours, minutes, seconds].every(Number.isFinite) || hours < 0 || hours > 23 || minutes < 0 || minutes > 59 || seconds < 0 || seconds > 59) throw new Error('Heure de contrôle invalide');
        return (hours * 3600 + minutes * 60 + seconds) * 1000;
    }

    function serializeRule(values) {
        const index = values.metric === 'index_decrease';
        return {
            id: values.id || '', name: values.name.trim(), metric: values.metric,
            threshold: Number(values.threshold), comparison: index ? 'above' : values.comparison,
            period: !index && values.metric === 'consumption' && values.period === 'calendar_day'
                ? { kind: 'calendar_day', timezone: values.timezone.trim(), check_after_ms: timeMillis(values.checkTime) }
                : { kind: 'rolling' },
            recovery_threshold: index || values.recovery === '' ? null : Number(values.recovery),
            window_ms: Number(values.windowSeconds) * 1000,
            for_ms: index ? 0 : Number(values.forSeconds) * 1000,
            cooldown_ms: Number(values.cooldownSeconds) * 1000,
            enabled: values.enabled,
        };
    }

    function create({ container, text, samplingSeconds, meterKind, unit }) {
        function append(rule = {}) {
            const row = document.createElement('fieldset');
            row.className = 'meter-alert-rule';
            row.dataset.ruleId = rule.id || '';
            const heading = document.createElement('div');
            heading.className = 'meter-alert-rule-heading';
            const enabledLabel = document.createElement('label');
            const enabled = document.createElement('input');
            enabled.type = 'checkbox';
            enabled.checked = rule.enabled !== false;
            enabled.dataset.ruleField = 'enabled';
            enabledLabel.append(enabled, document.createTextNode(` ${text('energy.alert.ruleEnabled', 'Activée')}`));
            const remove = document.createElement('button');
            remove.type = 'button';
            remove.className = 'btn btn-danger';
            remove.textContent = text('energy.alert.removeRule', 'Supprimer');
            remove.addEventListener('click', () => row.remove());
            heading.append(enabledLabel, remove);
            row.append(heading);
            const fields = document.createElement('div');
            fields.className = 'meter-alert-rule-fields';
            row.append(fields);
            const controls = {};
            const wrappers = {};
            const labels = {};
            function field(key, label, control) {
                const wrapper = document.createElement('label');
                wrapper.className = 'meter-alert-field';
                if (key === 'name') wrapper.classList.add('meter-alert-field-name');
                const caption = document.createElement('span');
                caption.textContent = label;
                control.dataset.ruleField = key;
                wrapper.append(caption, control);
                fields.append(wrapper);
                controls[key] = control;
                wrappers[key] = wrapper;
                labels[key] = caption;
                return control;
            }
            function input(key, label, type, value, required = false) {
                const control = document.createElement('input');
                control.type = type;
                control.value = value;
                control.required = required;
                if (type === 'number') { control.min = '0'; control.step = 'any'; }
                return field(key, label, control);
            }
            function select(key, label, options, value) {
                const control = document.createElement('select');
                options.forEach(([value, label]) => control.add(new Option(label, value)));
                control.value = value;
                return field(key, label, control);
            }
            input('name', text('energy.alert.ruleName', 'Nom'), 'text', rule.name || '', true);
            select('metric', text('energy.alert.metric', 'Grandeur'), [
                ['consumption_rate', text('energy.alert.metric.consumption', 'Débit consommé')],
                ['unaccounted_rate', text('energy.alert.metric.unaccounted', 'Débit restant à compter')],
                ['consumption', text('energy.alert.metric.quantity', 'Quantité consommée')],
                ['index_decrease', text('energy.alert.metric.indexDecrease', "Baisse d’index")],
            ], rule.metric || 'consumption_rate');
            select('comparison', text('energy.alert.comparison', 'Condition'), [
                ['above', text('energy.alert.maximum', 'Supérieure au maximum')],
                ['below', text('energy.alert.minimum', 'Inférieure au minimum')],
            ], rule.comparison || 'above');
            input('threshold', text('energy.alert.threshold', 'Seuil'), 'number', rule.threshold ?? 1, true);
            input('recovery', text('energy.alert.recovery', 'Seuil de retour'), 'number', rule.recovery_threshold ?? '').placeholder = text('energy.alert.sameThreshold', 'Identique au seuil');
            select('period', text('energy.alert.period', 'Période'), [
                ['rolling', text('energy.alert.rolling', 'Fenêtre glissante')],
                ['calendar_day', text('energy.alert.calendarDay', 'Journée civile')],
            ], rule.period?.kind || 'rolling');
            input('windowSeconds', text('energy.alert.window', 'Fenêtre (s)'), 'number', rule.window_ms == null ? Math.max(120, samplingSeconds() * 2) : rule.window_ms / 1000, true);
            input('forSeconds', text('energy.alert.duration', 'Maintien (s)'), 'number', rule.for_ms == null ? 60 : rule.for_ms / 1000, true);
            input('cooldownSeconds', text('energy.alert.cooldown', 'Délai avant nouveau déclenchement (s)'), 'number', (rule.cooldown_ms ?? 300000) / 1000, true);
            const timezone = rule.period?.timezone || Intl.DateTimeFormat().resolvedOptions().timeZone || 'UTC';
            select('timezone', text('energy.alert.timezone', 'Fuseau horaire'),
                window.InstantServiceTimezones.list([timezone]).map(zone => [zone, zone]), timezone);
            const check = rule.period?.check_after_ms ?? (rule.comparison === 'below' ? 18 * 3600000 : 0);
            const checkTime = [Math.floor(check / 3600000), Math.floor(check / 60000) % 60, Math.floor(check / 1000) % 60].map(part => String(part).padStart(2, '0')).join(':');
            input('checkTime', text('energy.alert.checkTime', 'Début du contrôle'), 'time', checkTime, true).step = '1';
            function update() {
                const index = controls.metric.value === 'index_decrease';
                const quantity = controls.metric.value === 'consumption';
                const daily = quantity && controls.period.value === 'calendar_day';
                controls.metric.querySelector('[value="index_decrease"]').disabled = meterKind() !== 'Cumulative';
                const visible = {
                    comparison: !index, recovery: !index, period: quantity,
                    windowSeconds: !index && !daily, forSeconds: !index,
                    timezone: daily, checkTime: daily,
                };
                Object.entries(visible).forEach(([key, show]) => {
                    wrappers[key].hidden = !show;
                    controls[key].disabled = !show;
                });
                const suffix = index || quantity ? unit() : `${unit()}/h`;
                labels.threshold.textContent = `${text(index ? 'energy.alert.dropTolerance' : 'energy.alert.quantityThreshold', index ? 'Baisse supérieure à' : 'Seuil')} (${suffix})`;
                labels.recovery.textContent = `${text('energy.alert.recovery', 'Seuil de retour')} (${suffix})`;
            }
            controls.metric.addEventListener('change', update);
            controls.period.addEventListener('change', () => {
                if (controls.period.value === 'calendar_day' && controls.comparison.value === 'below' && controls.checkTime.value === '00:00:00') controls.checkTime.value = '18:00:00';
                update();
            });
            controls.comparison.addEventListener('change', () => {
                if (controls.period.value === 'calendar_day' && controls.checkTime.value === '00:00:00' && controls.comparison.value === 'below') controls.checkTime.value = '18:00:00';
            });
            row.refreshRule = update;
            container.append(row);
            update();
        }
        return {
            append,
            render(rules) { container.replaceChildren(); rules.forEach(append); },
            refresh() { container.querySelectorAll('.meter-alert-rule').forEach(row => row.refreshRule()); },
            serialize() {
                return Array.from(container.querySelectorAll('.meter-alert-rule'), row => {
                    const values = { id: row.dataset.ruleId };
                    row.querySelectorAll('[data-rule-field]').forEach(control => { values[control.dataset.ruleField] = control.type === 'checkbox' ? control.checked : control.value; });
                    return serializeRule(values);
                });
            },
        };
    }
    if (typeof module !== 'undefined' && module.exports) module.exports = { timeMillis, serializeRule };
    if (typeof window !== 'undefined') window.InstantServiceMeterAlertRules = { create };
})();