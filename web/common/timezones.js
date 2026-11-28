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

    const fallbackTimeZones = [
        'Africa/Cairo', 'Africa/Johannesburg', 'America/Anchorage', 'America/Chicago',
        'America/Denver', 'America/Los_Angeles', 'America/Mexico_City', 'America/New_York',
        'America/Phoenix', 'America/Sao_Paulo', 'Asia/Dubai', 'Asia/Hong_Kong',
        'Asia/Kolkata', 'Asia/Seoul', 'Asia/Shanghai', 'Asia/Singapore', 'Asia/Tokyo',
        'Australia/Brisbane', 'Australia/Melbourne', 'Australia/Perth', 'Australia/Sydney',
        'Etc/GMT', 'Europe/Amsterdam', 'Europe/Athens', 'Europe/Berlin', 'Europe/Brussels',
        'Europe/Dublin', 'Europe/Helsinki', 'Europe/Istanbul', 'Europe/Lisbon',
        'Europe/London', 'Europe/Madrid', 'Europe/Moscow', 'Europe/Paris', 'Europe/Rome',
        'Pacific/Auckland', 'Pacific/Honolulu',
    ];

    function list(preferred = []) {
        const zones = new Set(['UTC']);
        if (typeof Intl.supportedValuesOf === 'function') {
            Intl.supportedValuesOf('timeZone').forEach(zone => zones.add(zone));
        } else {
            fallbackTimeZones.forEach(zone => zones.add(zone));
        }
        preferred.forEach(zone => {
            if (typeof zone === 'string' && zone.trim()) zones.add(zone.trim());
        });
        return Array.from(zones).sort((left, right) => {
            if (left === 'UTC') return -1;
            if (right === 'UTC') return 1;
            return left.localeCompare(right);
        });
    }

    if (typeof module !== 'undefined' && module.exports) module.exports = { list };
    if (typeof window !== 'undefined') window.InstantServiceTimezones = { list };
})();
