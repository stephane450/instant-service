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

class DesignerLibrary {
    constructor(fetcher = (...args) => fetch(...args)) {
        this.fetcher = fetcher;
    }

    listViews() {
        return this.fetcher('/api/views');
    }

    getView(filename) {
        return this.fetcher(`/api/views/${filename}`);
    }

    saveView(filename, content, overwrite) {
        return this.fetcher(`/api/views/${encodeURIComponent(filename)}`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ content, toolset: content.toolset, library: content.library, overwrite })
        });
    }

    renameView(filename, newName) {
        return this.fetcher(`/api/views/${filename}/${newName}.json`, { method: 'PATCH' });
    }

    deleteView(filename) {
        return this.fetcher(`/api/views/${filename}`, { method: 'DELETE' });
    }

    async getCatalog() {
        const [response, folderResponse, sharedResponse] = await Promise.all([
            this.listViews(), this.fetcher('/api/view-toolsets'), this.fetcher('/api/view-toolsets?library=shared')
        ]);
        const views = await response.json();
        if (!response.ok || !Array.isArray(views)) throw new Error(views.error || 'Bibliothèque indisponible');
        if (!folderResponse.ok && folderResponse.status !== 404) throw new Error('Toolsets indisponibles');
        const folders = folderResponse.ok ? await folderResponse.json() : [];
        const sharedFolders = sharedResponse.ok ? await sharedResponse.json() : [];
        if (!Array.isArray(folders)) throw new Error('Liste des toolsets invalide');
        if (!Array.isArray(sharedFolders)) throw new Error('Liste des toolsets partagés invalide');
        return { views, folders, sharedFolders, toolsetsSupported: folderResponse.ok };
    }

    static buildToolsetTree(views, folders) {
        const root = { path: '', name: 'Racine', folders: [], views: [] };
        const nodes = new Map([['', root]]);
        const ensure = path => {
            if (nodes.has(path)) return nodes.get(path);
            const separator = path.lastIndexOf('/');
            const parent = ensure(separator < 0 ? '' : path.slice(0, separator));
            const node = { path, name: path.slice(separator + 1), folders: [], views: [] };
            parent.folders.push(node);
            nodes.set(path, node);
            return node;
        };
        for (const path of folders) ensure(path);
        for (const view of views) ensure(view.toolset || '').views.push(view);
        for (const node of nodes.values()) node.folders.sort((left, right) => left.name.localeCompare(right.name));
        return root;
    }

    async moveView(filename, destination) {
        const response = await this.fetcher('/api/view-toolsets/move-view', {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ filename, toolset: destination.toolset, library: destination.library })
        });
        const result = await this.readToolsetResponse(response);
        if (!response.ok || !result.success) throw new Error(result.error || result.message || 'Déplacement impossible');
        return result;
    }

    async readToolsetResponse(response) {
        if (response.status === 401) throw new Error('Session expirée : reconnectez-vous.');
        if (response.status === 403) throw new Error('Droit manquant pour modifier les toolsets.');
        const text = await response.text();
        if (!text.trim()) {
            if (response.status === 404 || response.status === 405) {
                throw new Error('API des toolsets indisponible : redémarrez le serveur avec le nouveau build Windows.');
            }
            throw new Error(`Réponse vide du serveur (HTTP ${response.status}).`);
        }
        let result;
        try { result = JSON.parse(text); }
        catch { throw new Error(`Réponse du serveur non JSON (HTTP ${response.status}).`); }
        if (!result || typeof result !== 'object' || Array.isArray(result)) {
            throw new Error(`Réponse de toolset invalide (HTTP ${response.status}).`);
        }
        return result;
    }

    async changeToolset(method, path, newPath, library = 'project') {
        const response = await this.fetcher('/api/view-toolsets', {
            method, headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ path, new_path: newPath, library })
        });
        const result = await this.readToolsetResponse(response);
        if (!response.ok || !result.success) throw new Error(result.error || result.message || 'Opération impossible');
    }
}

if (typeof module !== 'undefined' && module.exports) module.exports = DesignerLibrary;
if (typeof window !== 'undefined') window.DesignerLibrary = DesignerLibrary;