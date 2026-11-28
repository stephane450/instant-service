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
'use strict';
// La visibilité du lien ne remplace pas le contrôle d'autorisation dans chaque API.
document.addEventListener('DOMContentLoaded', async () => {
    try {
        const response = await fetch('/api/auth/me', { cache: 'no-store' });
        if (!response.ok) return;
        const user = await response.json();
        if (user.must_change_password || !(user.builtin_rights || []).includes('admin.manage_configuration')) return;
        const link = document.createElement('a');
        link.href = '/admin/configuration.html'; link.className = 'navbar-button'; link.textContent = 'Configuration des serveurs';
        document.getElementById('navbar-actions')?.prepend(link);
    } catch { /* Le contrôle serveur reste en place si le service est indisponible. */ }
});
