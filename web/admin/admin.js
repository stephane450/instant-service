// ── State ────────────────────────────────────────────────────────────────────
let allDocuments = [];
let allTopics    = [];
let deleteTarget = null;   // { type: 'document'|'topic', id, name }
let diagData     = [];

const STEP_LABELS = {
    embedding:        'Embedding',
    load_chunks:      'Chargement chunks',
    cosine_search:    'Recherche Cosine',
    bm25_search:      'Recherche BM25',
    prepare_context:  'Préparation contexte',
    generation:       'Génération LLM',
};

// ── Init ─────────────────────────────────────────────────────────────────────
document.addEventListener('DOMContentLoaded', () => {
    setupTabs();
    loadAll();
    setupTopicForm();
    setupUpload();
    setupDeleteModal();
    setupFilters();
    document.getElementById('diag-refresh').addEventListener('click', loadMetrics);
    setInterval(loadMetrics, 30000);

    // Toggle expand/collapse des entrées de diagnostics (délégation)
    document.getElementById('diag-list').addEventListener('click', (e) => {
        const entry = e.target.closest('.diag-entry');
        if (entry) entry.classList.toggle('expanded');
    });
});

async function loadAll() {
    await Promise.all([loadTopics(), loadDocuments(), loadHealth(), loadMetrics()]);
}

// ── Tabs ─────────────────────────────────────────────────────────────────────
function setupTabs() {
    document.querySelectorAll('.tab-btn').forEach(btn => {
        btn.addEventListener('click', () => {
            document.querySelectorAll('.tab-btn').forEach(b => b.classList.remove('active'));
            document.querySelectorAll('.tab-panel').forEach(p => p.classList.remove('active'));
            btn.classList.add('active');
            document.getElementById('tab-' + btn.dataset.tab).classList.add('active');
        });
    });
}

// ── Health ───────────────────────────────────────────────────────────────────
async function loadHealth() {
    try {
        const r = await fetch('/api/ai/health');
        const h = await r.json();
        const el = document.getElementById('ollama-status');
        el.textContent = h.ollama_ok ? 'OK' : 'Hors ligne';
        el.style.color = h.ollama_ok ? 'var(--success)' : 'var(--error-color)';
    } catch { /* ignore */ }
}

// ── Topics ───────────────────────────────────────────────────────────────────
async function loadTopics() {
    try {
        const r = await fetch('/api/ai/topics');
        allTopics = await r.json();
        renderTopics();
        refreshTopicSelects();
        document.getElementById('total-topics').textContent = allTopics.length;
    } catch (e) {
        document.getElementById('topics-list').innerHTML = '<div class="loading-state">Erreur de chargement</div>';
    }
}

function renderTopics() {
    const container = document.getElementById('topics-list');
    if (allTopics.length === 0) {
        container.innerHTML = '<div class="loading-state">Aucun topic — créez-en un pour commencer</div>';
        return;
    }
    container.innerHTML = allTopics.map(t => `
        <div class="topic-row">
            <div class="topic-info">
                <span class="topic-name">${escapeHtml(t.name)}</span>
                <span class="topic-desc">${escapeHtml(t.description || '')}</span>
            </div>
            <span class="topic-count">${t.documents_count} doc${t.documents_count !== 1 ? 's' : ''}</span>
            <button class="btn btn-danger btn-sm" onclick="showDeleteTopic(${t.id}, '${escapeHtml(t.name)}', ${t.documents_count})">Supprimer</button>
        </div>
    `).join('');
}

function refreshTopicSelects() {
    const options = allTopics.map(t => `<option value="${t.id}">${escapeHtml(t.name)}</option>`).join('');
    document.getElementById('filter-topic').innerHTML = '<option value="">Tous les topics</option>' + options;
    document.getElementById('upload-topic-select').innerHTML = '<option value="">-- Choisir un topic --</option>' + options;
}

function setupTopicForm() {
    document.getElementById('btn-new-topic').addEventListener('click', () => {
        document.getElementById('new-topic-form').style.display = 'flex';
        document.getElementById('topic-name-input').focus();
    });
    document.getElementById('btn-cancel-topic').addEventListener('click', () => {
        document.getElementById('new-topic-form').style.display = 'none';
        document.getElementById('topic-name-input').value = '';
        document.getElementById('topic-desc-input').value = '';
    });
    document.getElementById('btn-save-topic').addEventListener('click', createTopic);
    document.getElementById('topic-name-input').addEventListener('keydown', e => {
        if (e.key === 'Enter') createTopic();
    });
}

async function createTopic() {
    const name = document.getElementById('topic-name-input').value.trim();
    const desc = document.getElementById('topic-desc-input').value.trim();
    if (!name) { document.getElementById('topic-name-input').focus(); return; }
    try {
        const r = await fetch('/api/ai/topics', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ name, description: desc }),
        });
        if (!r.ok) { const t = await r.text(); throw new Error(t); }
        document.getElementById('new-topic-form').style.display = 'none';
        document.getElementById('topic-name-input').value = '';
        document.getElementById('topic-desc-input').value = '';
        await loadTopics();
    } catch (e) {
        alert('Erreur : ' + e.message);
    }
}

function showDeleteTopic(id, name, docsCount) {
    deleteTarget = { type: 'topic', id, name };
    document.getElementById('delete-target-name').textContent = `le topic "${name}"`;
    document.getElementById('delete-warning').textContent =
        docsCount > 0 ? `⚠️ Ce topic contient ${docsCount} document(s) qui seront également supprimés.` : '';
    document.getElementById('delete-modal').classList.add('show');
}

// ── Documents ────────────────────────────────────────────────────────────────
async function loadDocuments() {
    try {
        const r = await fetch('/api/ai/documents');
        allDocuments = await r.json();
        renderDocuments();
        updateDocStats();
    } catch (e) {
        document.getElementById('documents-tbody').innerHTML =
            '<tr><td colspan="8" class="loading-state">Erreur de chargement</td></tr>';
    }
}

function setupFilters() {
    document.getElementById('search-input').addEventListener('input', renderDocuments);
    document.getElementById('filter-topic').addEventListener('change', renderDocuments);
    document.getElementById('filter-active').addEventListener('change', renderDocuments);
}

function renderDocuments() {
    const search       = document.getElementById('search-input').value.toLowerCase();
    const topicFilter  = document.getElementById('filter-topic').value;
    const activeFilter = document.getElementById('filter-active').value;

    const filtered = allDocuments.filter(doc => {
        if (search && !doc.filename.toLowerCase().includes(search)) return false;
        if (topicFilter && String(doc.topic_id) !== topicFilter) return false;
        if (activeFilter === '1' && !doc.active) return false;
        if (activeFilter === '0' && doc.active) return false;
        return true;
    });

    const tbody = document.getElementById('documents-tbody');
    if (filtered.length === 0) {
        tbody.innerHTML = '<tr><td colspan="8" class="loading-state">Aucun document trouvé</td></tr>';
        return;
    }

    tbody.innerHTML = filtered.map(doc => `
        <tr class="${doc.active ? '' : 'row-inactive'}">
            <td class="col-filename" title="${escapeHtml(doc.filename)}">${escapeHtml(doc.filename)}</td>
            <td><span class="topic-badge">${escapeHtml(doc.topic_name)}</span></td>
            <td>${doc.format.toUpperCase()}</td>
            <td class="col-num">${doc.size_mb.toFixed(2)} MB</td>
            <td class="col-num">${doc.chunks_count}</td>
            <td class="col-num">${formatDate(doc.indexed_at)}</td>
            <td><span class="status-badge ${doc.active ? 'active' : 'inactive'}">${doc.active ? 'Actif' : 'Inactif'}</span></td>
            <td class="col-actions">
                <button class="btn btn-sm btn-toggle" onclick="toggleDocument(${doc.id}, ${!doc.active})">
                    ${doc.active ? 'Désactiver' : 'Activer'}
                </button>
                <button class="btn btn-sm btn-danger" onclick="showDeleteDocument(${doc.id}, '${escapeHtml(doc.filename)}')">✕</button>
            </td>
        </tr>
    `).join('');
}

function updateDocStats() {
    document.getElementById('total-docs').textContent  = allDocuments.length;
    document.getElementById('active-docs').textContent = allDocuments.filter(d => d.active).length;
}

async function toggleDocument(id, active) {
    try {
        const r = await fetch(`/api/ai/documents/${id}/active`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ active }),
        });
        if (!r.ok) throw new Error();
        const doc = allDocuments.find(d => d.id === id);
        if (doc) doc.active = active;
        renderDocuments();
        updateDocStats();
    } catch {
        alert('Erreur lors de la mise à jour');
    }
}

function showDeleteDocument(id, filename) {
    deleteTarget = { type: 'document', id, name: filename };
    document.getElementById('delete-target-name').textContent = `"${filename}"`;
    document.getElementById('delete-warning').textContent = '';
    document.getElementById('delete-modal').classList.add('show');
}

// ── Upload ───────────────────────────────────────────────────────────────────
function setupUpload() {
    document.getElementById('btn-upload').addEventListener('click', () => {
        document.getElementById('upload-zone').style.display = 'block';
    });
    document.getElementById('btn-cancel-upload').addEventListener('click', () => {
        document.getElementById('upload-zone').style.display = 'none';
        document.getElementById('upload-queue').innerHTML = '';
        document.getElementById('file-input').value = '';
    });

    const dropArea  = document.getElementById('drop-area');
    const fileInput = document.getElementById('file-input');

    fileInput.addEventListener('change', () => handleFiles(Array.from(fileInput.files)));

    // Clic sur la zone : ouvre le sélecteur de fichier.
    // On ignore les clics dont la cible est le fileInput (clic programmatique qui remonte)
    // ou le label (le label gère lui-même l'ouverture via for="file-input").
    dropArea.addEventListener('click', (e) => {
        if (e.target === fileInput || e.target.closest('label')) return;
        fileInput.click();
    });

    dropArea.addEventListener('dragover', e => { e.preventDefault(); dropArea.classList.add('drag-over'); });
    dropArea.addEventListener('dragleave', () => dropArea.classList.remove('drag-over'));
    dropArea.addEventListener('drop', e => {
        e.preventDefault();
        dropArea.classList.remove('drag-over');
        handleFiles(Array.from(e.dataTransfer.files));
    });
}

async function handleFiles(files) {
    const topicId = document.getElementById('upload-topic-select').value;
    if (!topicId) {
        alert('Veuillez choisir un topic avant de déposer des fichiers.');
        return;
    }
    for (const file of files) {
        await uploadFile(file, parseInt(topicId));
    }
    await loadDocuments();
    await loadTopics();
}

async function uploadFile(file, topicId) {
    const queue  = document.getElementById('upload-queue');
    const itemId = 'up-' + Math.random().toString(36).substr(2, 8);

    queue.insertAdjacentHTML('beforeend', `
        <div class="upload-item" id="${itemId}">
            <span class="upload-filename">${escapeHtml(file.name)}</span>
            <span class="upload-status uploading">Lecture…</span>
        </div>
    `);
    const statusEl = document.getElementById(itemId).querySelector('.upload-status');

    try {
        const base64 = await new Promise((resolve, reject) => {
            const reader = new FileReader();
            reader.onload = () => resolve(reader.result.split(',')[1]);
            reader.onerror = reject;
            reader.readAsDataURL(file);
        });

        statusEl.textContent = 'Indexation…';

        const r = await fetch('/api/ai/documents/upload', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ topic_id: topicId, filename: file.name, data: base64 }),
        });
        if (!r.ok) { const msg = await r.text(); throw new Error(msg); }
        statusEl.textContent = '✓ Indexé';
        statusEl.className = 'upload-status success';
    } catch (e) {
        statusEl.textContent = '✗ ' + (e.message || 'Erreur');
        statusEl.className = 'upload-status error';
    }
}

// ── Delete modal ──────────────────────────────────────────────────────────────
function setupDeleteModal() {
    document.getElementById('cancel-delete').addEventListener('click', hideDeleteModal);
    document.getElementById('confirm-delete').addEventListener('click', confirmDelete);
    document.getElementById('delete-modal').addEventListener('click', e => {
        if (e.target.id === 'delete-modal') hideDeleteModal();
    });
}

function hideDeleteModal() {
    deleteTarget = null;
    document.getElementById('delete-modal').classList.remove('show');
}

async function confirmDelete() {
    if (!deleteTarget) return;
    try {
        if (deleteTarget.type === 'document') {
            const r = await fetch(`/api/ai/documents/${deleteTarget.id}`, { method: 'DELETE' });
            if (!r.ok) throw new Error();
            allDocuments = allDocuments.filter(d => d.id !== deleteTarget.id);
            renderDocuments();
            updateDocStats();
            await loadTopics();
        } else {
            const r = await fetch(`/api/ai/topics/${deleteTarget.id}`, { method: 'DELETE' });
            if (!r.ok) throw new Error();
            await loadTopics();
            await loadDocuments();
        }
        hideDeleteModal();
    } catch {
        alert('Erreur lors de la suppression');
        hideDeleteModal();
    }
}

// ── Diagnostics ───────────────────────────────────────────────────────────────
async function loadMetrics() {
    try {
        const r = await fetch('/api/ai/metrics');
        if (!r.ok) return;
        diagData = await r.json();
        renderMetrics();
    } catch { /* ignore */ }
}

function renderMetrics() {
    const list  = document.getElementById('diag-list');
    const count = document.getElementById('diag-count');
    count.textContent = `${diagData.length} / 100`;

    if (diagData.length === 0) {
        list.innerHTML = '<div class="diag-empty">Aucune requête enregistrée</div>';
        return;
    }

    list.innerHTML = [...diagData].reverse().map(entry => {
        const speedClass = entry.total_ms < 2000 ? 'fast' : entry.total_ms < 8000 ? 'slow' : 'very-slow';
        const stepsHtml = entry.steps.map(s => {
            const pct = Math.round((s.duration_ms / entry.total_ms) * 100) || 0;
            return `<div class="diag-step-row">
                <span class="diag-step-name">${escapeHtml(STEP_LABELS[s.name] || s.name)}</span>
                <div class="diag-step-bar-wrap"><div class="diag-step-bar" style="width:${pct}%"></div></div>
                <span class="diag-step-ms">${s.duration_ms} ms</span>
            </div>`;
        }).join('');

        const topicLabel = entry.topic_name
            ? `<span class="diag-topic">${escapeHtml(entry.topic_name)}</span>`
            : '<span class="diag-topic muted">Tous les topics</span>';

        return `<div class="diag-entry">
            <div class="diag-entry-header">
                <span class="diag-question" title="${escapeHtml(entry.question)}">${escapeHtml(entry.question.substring(0, 80))}${entry.question.length > 80 ? '…' : ''}</span>
                <span class="diag-total ${speedClass}">${entry.total_ms} ms</span>
                <span class="diag-toggle">▶</span>
            </div>
            <div class="diag-meta">${topicLabel} · ${entry.chunks_found} chunk(s)</div>
            <div class="diag-steps">${stepsHtml}</div>
        </div>`;
    }).join('');
}

// ── Helpers ───────────────────────────────────────────────────────────────────
function escapeHtml(text) {
    const d = document.createElement('div');
    d.textContent = String(text);
    return d.innerHTML;
}

function formatDate(dateString) {
    return new Date(dateString).toLocaleDateString('fr-FR', { day: '2-digit', month: '2-digit', year: 'numeric' });
}