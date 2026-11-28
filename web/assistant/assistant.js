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

// Pilote l'interface de conversation et la base de connaissances d'Instant Assistant.
// État de l'application
let isLoading = false;
let currentTopicId = null;
let currentTopicName = null;
let currentSearchMode = 'combined'; // 'rag' | 'knowledge' | 'combined'

// Configurer marked pour supporter les sauts de ligne simples
marked.use({
    breaks: true,     // Convertir les \n en <br>
    gfm: true,        // GitHub Flavored Markdown
    pedantic: false,  // Ne pas être strict
    headerIds: false, // Pas besoin d'IDs sur les headers
    mangle: false     // Ne pas encoder les emails
});

// Initialisation au chargement
document.addEventListener('DOMContentLoaded', () => {
    setupEventListeners();
    setupTabs();
    setupSplitter();
    loadTopics();
    loadSystemStatus();
    loadKnowledgeList();

    // Auto-refresh toutes les 30 secondes
    setInterval(() => {
        if (!isLoading) {
            loadSystemStatus();
        }
    }, 30000);
});

// =============================================
// Splitter de redimensionnement de la sidebar
// =============================================
const SIDEBAR_WIDTH_KEY = 'assistant.sidebarWidth';
const SIDEBAR_MIN_WIDTH = 220;
const SIDEBAR_DEFAULT_WIDTH = 280;

function setupSplitter() {
    const splitter = document.getElementById('sidebar-splitter');
    const sidebar = document.querySelector('.sidebar');
    if (!splitter || !sidebar) return;

    // Restaurer la largeur sauvegardée
    const savedWidth = parseInt(localStorage.getItem(SIDEBAR_WIDTH_KEY), 10);
    if (!isNaN(savedWidth)) {
        applySidebarWidth(savedWidth);
    }

    function applySidebarWidth(width) {
        const maxWidth = Math.floor(window.innerWidth * 0.6);
        const clamped = Math.max(SIDEBAR_MIN_WIDTH, Math.min(width, maxWidth));
        sidebar.style.width = clamped + 'px';
        sidebar.style.minWidth = clamped + 'px';
        return clamped;
    }

    function startDrag(event) {
        // Ne pas démarrer si la sidebar est cachée (mode mobile)
        if (window.getComputedStyle(splitter).display === 'none') return;

        event.preventDefault();
        const startX = event.clientX;
        const startWidth = sidebar.getBoundingClientRect().width;

        splitter.classList.add('dragging');
        document.body.classList.add('sidebar-resizing');

        function onMove(moveEvent) {
            const delta = moveEvent.clientX - startX;
            applySidebarWidth(startWidth + delta);
        }

        function onUp(upEvent) {
            document.removeEventListener('mousemove', onMove);
            document.removeEventListener('mouseup', onUp);
            splitter.classList.remove('dragging');
            document.body.classList.remove('sidebar-resizing');

            // Sauvegarder la largeur finale
            const finalWidth = sidebar.getBoundingClientRect().width;
            localStorage.setItem(SIDEBAR_WIDTH_KEY, String(Math.round(finalWidth)));
        }

        document.addEventListener('mousemove', onMove);
        document.addEventListener('mouseup', onUp);
    }

    splitter.addEventListener('mousedown', startDrag);

    // Double-clic : réinitialiser la largeur par défaut
    splitter.addEventListener('dblclick', () => {
        applySidebarWidth(SIDEBAR_DEFAULT_WIDTH);
        localStorage.removeItem(SIDEBAR_WIDTH_KEY);
    });
}

// Gérer les onglets de la sidebar
function setupTabs() {
    const tabs = document.querySelectorAll('.sidebar-tab');
    tabs.forEach(tab => {
        tab.addEventListener('click', () => {
            const targetTab = tab.dataset.tab;

            // Retirer la classe active de tous les onglets
            tabs.forEach(t => t.classList.remove('active'));
            document.querySelectorAll('.tab-content').forEach(c => c.classList.remove('active'));

            // Activer l'onglet cliqué
            tab.classList.add('active');
            document.getElementById(`tab-${targetTab}`).classList.add('active');

            // Charger les connaissances si on passe sur cet onglet
            if (targetTab === 'knowledge') {
                loadKnowledgeList();
            }
        });
    });
}

function setupEventListeners() {
    const btnSend = document.getElementById('btn-send');
    const btnNewConversation = document.getElementById('btn-new-conversation');
    const questionInput = document.getElementById('question-input');
    const topicSelect = document.getElementById('topic-select');
    const btnAddKnowledge = document.getElementById('btn-add-knowledge');
    const searchModeButtons = document.querySelectorAll('.search-mode-btn');

    btnSend.addEventListener('click', sendQuestion);
    btnNewConversation.addEventListener('click', resetConversation);
    btnAddKnowledge.addEventListener('click', addKnowledge);

    searchModeButtons.forEach(btn => {
        btn.addEventListener('click', () => {
            searchModeButtons.forEach(b => b.classList.remove('active'));
            btn.classList.add('active');
            currentSearchMode = btn.dataset.mode;
        });
    });

    // Envoi avec Enter (Shift+Enter pour nouvelle ligne)
    questionInput.addEventListener('keydown', (e) => {
        if (e.key === 'Enter' && !e.shiftKey) {
            e.preventDefault();
            sendQuestion();
        }
    });

    topicSelect.addEventListener('change', () => {
        const selected = topicSelect.options[topicSelect.selectedIndex];
        currentTopicId   = topicSelect.value ? parseInt(topicSelect.value) : null;
        currentTopicName = topicSelect.value ? selected.textContent : null;
        changeTopic();
    });
}

// Charger les topics disponibles
async function loadTopics() {
    try {
        const r = await fetch('/api/ai/topics');
        if (!r.ok) return;
        const topics = await r.json();
        const sel = document.getElementById('topic-select');
        sel.innerHTML = '<option value="">Tous les topics</option>';
        topics.forEach(t => {
            const opt = document.createElement('option');
            opt.value = t.id;
            opt.textContent = t.name;
            sel.appendChild(opt);
        });
    } catch { /* ignore */ }
}

// Changer de topic (réinitialise la session)
async function changeTopic() {
    try {
        await fetch('/api/ai/session/topic', {
            method: 'POST',
            credentials: 'same-origin',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ topic_id: currentTopicId, topic_name: currentTopicName }),
        });
        const chatMessages = document.getElementById('chat-messages');
        chatMessages.innerHTML = '';
        document.getElementById('welcome').style.display = 'block';
        const label = currentTopicName ? `Topic « ${currentTopicName} » sélectionné.` : 'Tous les topics sélectionnés.';
        await addMessage('system', `💬 ${label} Nouvelle conversation.`);

        // Recharger la liste des connaissances
        loadKnowledgeList();
    } catch (e) {
        console.error('Erreur changement topic:', e);
    }
}

// Charger l'état du système
async function loadSystemStatus() {
    try {
        const response = await fetch('/api/ai/health');
        const data = await response.json();

        const statusHtml = `
            <div class="system-status-item">
                <div class="status-indicator ${data.ollama_ok ? 'ok' : 'error'}"></div>
                <span>Ollama: ${data.ollama_ok ? 'Connecté' : 'Déconnecté'}</span>
            </div>
            <div class="system-status-item">
                <div class="status-indicator ok"></div>
                <span>Base de données: OK</span>
            </div>
        `;

        document.getElementById('system-status').innerHTML = statusHtml;

        if (!data.ollama_ok) {
            showSystemMessage('⚠️ Ollama n\'est pas connecté. Démarrez-le avec: ollama serve', 'error');
        }
    } catch (error) {
        console.error('Erreur chargement status:', error);
        document.getElementById('system-status').innerHTML = `
            <div class="system-status-item">
                <div class="status-indicator error"></div>
                <span>Erreur de connexion</span>
            </div>
        `;
    }
}

// =============================================
// Base de connaissances
// =============================================

// Charger la liste des connaissances
async function loadKnowledgeList() {
    try {
        const url = currentTopicId
            ? `/api/ai/knowledge?topic_id=${currentTopicId}`
            : '/api/ai/knowledge';

        const response = await fetch(url);
        if (!response.ok) {
            throw new Error(`HTTP ${response.status}`);
        }

        const knowledgeItems = await response.json();
        displayKnowledgeList(knowledgeItems);
    } catch (error) {
        console.error('Erreur chargement connaissances:', error);
        document.getElementById('knowledge-list').innerHTML =
            '<div class="loading">Erreur de chargement</div>';
    }
}

// Afficher la liste des connaissances
function displayKnowledgeList(items) {
    const container = document.getElementById('knowledge-list');

    if (items.length === 0) {
        container.innerHTML = '<div class="loading">Aucune connaissance enregistrée</div>';
        return;
    }

    container.innerHTML = items.map(item => `
        <div class="knowledge-item" data-id="${item.id}">
            <div class="knowledge-header">
                <div class="knowledge-title">${escapeHtml(item.title)}</div>
                <div class="knowledge-actions">
                    <button class="btn-icon btn-edit" onclick="editKnowledge(${item.id})" title="Modifier">
                        ✏️
                    </button>
                    <button class="btn-icon btn-delete" onclick="deleteKnowledge(${item.id})" title="Supprimer">
                        🗑️
                    </button>
                </div>
            </div>
            <div class="knowledge-content">${escapeHtml(item.content)}</div>
            <div class="knowledge-meta">
                ${item.topic_name} · Modifié le ${formatDate(item.updated_at)}
            </div>
            <div class="edit-form">
                <input type="text" class="edit-title" value="${escapeHtml(item.title)}" />
                <textarea class="edit-content">${escapeHtml(item.content)}</textarea>
                <div class="edit-actions">
                    <button class="btn-small" onclick="cancelEdit(${item.id})">Annuler</button>
                    <button class="btn-small btn-save" onclick="saveKnowledge(${item.id})">Enregistrer</button>
                </div>
            </div>
        </div>
    `).join('');
}

// Ajouter une nouvelle connaissance
async function addKnowledge() {
    const titleInput = document.getElementById('knowledge-title');
    const contentInput = document.getElementById('knowledge-content');
    const btnAdd = document.getElementById('btn-add-knowledge');

    const title = titleInput.value.trim();
    const content = contentInput.value.trim();

    if (!title || !content) {
        showSystemMessage('⚠️ Veuillez remplir le titre et le contenu', 'error');
        return;
    }

    if (!currentTopicId) {
        showSystemMessage('⚠️ Veuillez sélectionner un topic dans la barre du haut', 'error');
        return;
    }

    btnAdd.disabled = true;
    btnAdd.textContent = 'Ajout en cours...';

    try {
        const response = await fetch('/api/ai/knowledge', {
            method: 'POST',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({
                topic_id: currentTopicId,
                title: title,
                content: content
            })
        });

        if (!response.ok) {
            const error = await response.text();
            throw new Error(error);
        }

        // Réinitialiser le formulaire
        titleInput.value = '';
        contentInput.value = '';

        // Recharger la liste
        await loadKnowledgeList();

        showSystemMessage('✅ Connaissance ajoutée avec succès', 'success');
    } catch (error) {
        console.error('Erreur ajout connaissance:', error);
        showSystemMessage(`❌ Erreur: ${error.message}`, 'error');
    } finally {
        btnAdd.disabled = false;
        btnAdd.textContent = 'Ajouter';
    }
}

// Passer en mode édition
function editKnowledge(id) {
    const item = document.querySelector(`.knowledge-item[data-id="${id}"]`);
    if (item) {
        item.classList.add('editing');
    }
}

// Annuler l'édition
function cancelEdit(id) {
    const item = document.querySelector(`.knowledge-item[data-id="${id}"]`);
    if (item) {
        item.classList.remove('editing');
    }
}

// Sauvegarder les modifications
async function saveKnowledge(id) {
    const item = document.querySelector(`.knowledge-item[data-id="${id}"]`);
    if (!item) return;

    const titleInput = item.querySelector('.edit-title');
    const contentInput = item.querySelector('.edit-content');

    const title = titleInput.value.trim();
    const content = contentInput.value.trim();

    if (!title || !content) {
        showSystemMessage('⚠️ Le titre et le contenu ne peuvent pas être vides', 'error');
        return;
    }

    try {
        const response = await fetch(`/api/ai/knowledge/${id}`, {
            method: 'PUT',
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ title, content })
        });

        if (!response.ok) {
            const error = await response.text();
            throw new Error(error);
        }

        // Recharger la liste
        await loadKnowledgeList();

        showSystemMessage('✅ Connaissance modifiée avec succès', 'success');
    } catch (error) {
        console.error('Erreur modification connaissance:', error);
        showSystemMessage(`❌ Erreur: ${error.message}`, 'error');
    }
}

// Supprimer une connaissance
async function deleteKnowledge(id) {
    if (!confirm('Êtes-vous sûr de vouloir supprimer cette connaissance ?')) {
        return;
    }

    try {
        const response = await fetch(`/api/ai/knowledge/${id}`, {
            method: 'DELETE'
        });

        if (!response.ok) {
            const error = await response.text();
            throw new Error(error);
        }

        // Recharger la liste
        await loadKnowledgeList();

        showSystemMessage('✅ Connaissance supprimée avec succès', 'success');
    } catch (error) {
        console.error('Erreur suppression connaissance:', error);
        showSystemMessage(`❌ Erreur: ${error.message}`, 'error');
    }
}

// Échapper le HTML pour éviter les injections XSS
function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

// Formater une date ISO en format lisible
function formatDate(isoString) {
    const date = new Date(isoString);
    const now = new Date();
    const diff = now - date;

    // Moins d'une minute
    if (diff < 60000) {
        return 'à l\'instant';
    }

    // Moins d'une heure
    if (diff < 3600000) {
        const minutes = Math.floor(diff / 60000);
        return `il y a ${minutes} min`;
    }

    // Moins d'un jour
    if (diff < 86400000) {
        const hours = Math.floor(diff / 3600000);
        return `il y a ${hours}h`;
    }

    // Format date courte
    return date.toLocaleDateString('fr-FR', {
        day: '2-digit',
        month: '2-digit',
        year: 'numeric',
        hour: '2-digit',
        minute: '2-digit'
    });
}

// Envoyer une question
async function sendQuestion() {
    console.log('=== sendQuestion() appelée ===');
    console.log('isLoading:', isLoading);
    
    if (isLoading) {
        console.log('Déjà en cours de chargement, abandon');
        return;
    }

    const questionInput = document.getElementById('question-input');
    const question = questionInput.value.trim();

    console.log('Question:', question);
    
    if (!question) {
        console.log('Question vide, abandon');
        return;
    }

    // Cacher le message de bienvenue
    document.getElementById('welcome').style.display = 'none';

    // Afficher la question de l'utilisateur
    await addMessage('user', question);

    // Vider l'input
    questionInput.value = '';

    // Désactiver l'envoi pendant le traitement
    isLoading = true;
    const btnSend = document.getElementById('btn-send');
    btnSend.disabled = true;
    btnSend.textContent = 'Recherche... ⏳';

    try {
        const startTime = Date.now();

        console.log('=== Début fetch vers /api/ai/query/stream ===');
        
        const response = await fetch('/api/ai/query/stream', {
            method: 'POST',
            credentials: 'same-origin',
            headers: {
                'Content-Type': 'application/json',
            },
            body: JSON.stringify({
                question: question,
                search_mode: currentSearchMode,
            }),
        });

        console.log('=== Response reçue ===');
        console.log('Status:', response.status);
        console.log('OK:', response.ok);

        if (!response.ok) {
            throw new Error(`Erreur HTTP ${response.status}`);
        }

        // Créer un conteneur pour la réponse progressive
        const messageDiv = createStreamingMessage();
        let fullAnswer = '';
        let sources = [];
        let metrics = null;

        console.log('=== DÉBUT STREAMING ===');

        // Lire le stream SSE
        const reader = response.body.getReader();
        const decoder = new TextDecoder();
        let buffer = '';
        let currentEvent = 'message';

        while (true) {
            const { done, value } = await reader.read();
            if (done) {
                console.log('=== STREAM TERMINÉ (done=true) ===');
                break;
            }

            buffer += decoder.decode(value, { stream: true });
            const lines = buffer.split('\n\n');
            buffer = lines.pop() || ''; // Garder le dernier bloc incomplet

            for (const block of lines) {
                if (block.trim() === '') continue;

                // Parser le bloc SSE
                const eventLines = block.split('\n');
                let eventType = 'message';
                let eventDataLines = []; // Accumuler toutes les lignes data:

                for (const line of eventLines) {
                    if (line.startsWith('event: ')) {
                        eventType = line.slice(7).trim();
                    } else if (line.startsWith('data: ')) {
                        eventDataLines.push(line.slice(6));
                    }
                }
                
                // Joindre avec \n pour reconstituer le token complet
                const eventData = eventDataLines.join('\n');

                console.log('Event reçu:', eventType, '| data length:', eventData.length);

                try {
                    if (eventType === 'sources') {
                        sources = JSON.parse(eventData);
                        console.log('Sources:', sources.length, 'chunks');
                        await updateStreamingMessage(messageDiv, fullAnswer, sources, null);
                    } else if (eventType === 'token') {
                        fullAnswer += eventData;
                        await updateStreamingMessage(messageDiv, fullAnswer, sources, null);
                    } else if (eventType === 'done') {
                        try {
                            metrics = JSON.parse(eventData);
                            console.log('=== EVENT DONE REÇU ===');
                            console.log('fullAnswer length:', fullAnswer.length);
                            console.log('fullAnswer (100 premiers chars):', fullAnswer.substring(0, 100));
                            console.log('metrics:', metrics);
                            // Appel final avec metrics pour déclencher le parsing markdown
                            await updateStreamingMessage(messageDiv, fullAnswer, sources, metrics);
                        } catch (parseError) {
                            console.error('Erreur parsing metrics:', parseError, 'Data:', eventData);
                            const totalMs = Date.now() - startTime;
                            metrics = { total_ms: totalMs };
                            await updateStreamingMessage(messageDiv, fullAnswer, sources, metrics);
                        }
                    } else if (eventType === 'error') {
                        throw new Error(eventData);
                    }
                } catch (e) {
                    console.error('Erreur parsing SSE:', e, eventData);
                }
            }
        }

        // Si aucune métrique n'a été reçue, calculer le temps localement
        if (!metrics) {
            const totalMs = Date.now() - startTime;
            await updateStreamingMessage(messageDiv, fullAnswer, sources, { total_ms: totalMs });
        }

    } catch (error) {
        console.error('Erreur query:', error);
        await addMessage('system', `❌ Erreur lors de la requête: ${error.message}`);
    } finally {
        isLoading = false;
        btnSend.disabled = false;
        btnSend.textContent = 'Envoyer 📤';
    }
}

// Créer un conteneur de message pour le streaming
function createStreamingMessage() {
    const chatMessages = document.getElementById('chat-messages');
    const messageDiv = document.createElement('div');
    messageDiv.className = 'message assistant';
    messageDiv.innerHTML = '<div class="message-content streaming">⏳ Recherche en cours...</div>';
    chatMessages.appendChild(messageDiv);
    chatMessages.scrollTop = chatMessages.scrollHeight;
    return messageDiv;
}

// Nettoyer et reformater le markdown pour assurer les sauts de ligne
async function cleanMarkdown(text) {
    if (!text) return '';
    
    // Normaliser fins de ligne
    text = text.replace(/\r\n/g, '\n');
    text = text.replace(/\r/g, '\n');
    
    // Ne rien faire d'autre - le markdown est déjà correct du LLM
    return text;
}

// Mettre à jour un message en streaming
async function updateStreamingMessage(messageDiv, content, sources = [], metrics = null) {
    let html;
    
    if (metrics === null) {
        // PENDANT LE STREAMING : afficher le texte brut avec style monospace
        console.log('=== STREAMING (texte brut) ===');
        console.log('Content length:', content.length);
        
        const escapedContent = escapeHtml(content || '⏳ Génération...');
        html = `<div class="message-content streaming-content">${escapedContent}</div>`;
    } else {
        // FIN DU STREAMING : parser le markdown complet
        console.log('=== PARSING MARKDOWN FINAL ===');
        console.log('Content length:', content.length);
        console.log('Content (premiers 300 chars):', content.substring(0, 300));
        
        // Nettoyer le markdown pour forcer les sauts de ligne
        const cleanedContent = await cleanMarkdown(content || '');
        console.log('Cleaned content (premiers 300 chars):', cleanedContent.substring(0, 300));
        
        // Parser le markdown (toujours synchrone avec notre config)
        let parsedMarkdown;
        try {
            parsedMarkdown = marked.parse(cleanedContent, { async: false });
        } catch (e) {
            console.error('Erreur parsing markdown:', e);
            parsedMarkdown = escapeHtml(content || '');
        }
        
        console.log('Parsed HTML length:', parsedMarkdown.length);
        console.log('Parsed HTML (premiers 200 chars):', parsedMarkdown.substring(0, 200));
        
        // Sanitize avec config permissive - on autorise tout sauf les éléments dangereux
        const sanitizedHtml = DOMPurify.sanitize(parsedMarkdown, {
            FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form', 'input', 'button'],
            FORBID_ATTR: ['onerror', 'onload', 'onclick', 'onmouseover'],
            KEEP_CONTENT: true,
            ALLOW_DATA_ATTR: false
        });
        console.log('Sanitized HTML length:', sanitizedHtml.length);
        
        html = `<div class="message-content">${sanitizedHtml}</div>`;
    }
    
    // Ajouter les sources si disponibles
    if (sources && sources.length > 0) {
        const uniqueDocs = [...new Set(sources.map(s => s.document))];
        html += '<div class="message-sources">';
        html += '<h4><img src="../img/books.svg" alt="Sources" class="inline-icon"> Sources consultées:</h4>';
        html += '<div class="source-list">';
        uniqueDocs.forEach((doc) => {
            html += `<span class="source-badge">${escapeHtml(doc)}</span>`;
        });
        html += '</div>';
        html += '</div>';
    }

    // Ajouter les métriques si disponibles
    if (metrics !== null) {
        const totalMs = typeof metrics === 'object' ? metrics.total_ms : metrics;
        html += `<div class="message-meta"><img src="../img/hourglass.svg" alt="Durée" class="inline-icon"> Réponse générée en ${totalMs}ms`;
        
        // Ajouter tokens/s si disponible
        if (typeof metrics === 'object' && metrics.tokens_per_second) {
            html += ` • ${Math.round(metrics.tokens_per_second)} tokens/s`;
        }
        
        // Ajouter détails LLM si disponibles (temps de réflexion + génération)
        if (typeof metrics === 'object' && metrics.prompt_eval_ms && metrics.token_gen_ms) {
            html += `<br><small style="color: var(--text-muted);">`;
            html += `LLM: ${metrics.prompt_eval_ms}ms réflexion + ${metrics.token_gen_ms}ms génération`;
            html += `</small>`;
        }
        
        html += `</div>`;
    }

    // REMPLACER tout le innerHTML d'un coup
    messageDiv.innerHTML = html;
    
    // Scroller vers le bas
    const chatMessages = document.getElementById('chat-messages');
    chatMessages.scrollTop = chatMessages.scrollHeight;
}

// Ajouter un message au chat
async function addMessage(type, content, sources = null, latency = null) {
    const chatMessages = document.getElementById('chat-messages');

    const messageDiv = document.createElement('div');
    messageDiv.className = `message ${type}`;

    let contentHtml;
    if (type === 'assistant') {
        const cleanedContent = await cleanMarkdown(content);
        const parsedMarkdown = marked.parse(cleanedContent, { async: false });
        contentHtml = DOMPurify.sanitize(parsedMarkdown, {
            FORBID_TAGS: ['script', 'style', 'iframe', 'object', 'embed', 'form', 'input', 'button'],
            FORBID_ATTR: ['onerror', 'onload', 'onclick', 'onmouseover'],
            KEEP_CONTENT: true,
            ALLOW_DATA_ATTR: false
        });
    } else {
        contentHtml = escapeHtml(content);
    }
    let html = `<div class="message-content">${contentHtml}</div>`;

    // Ajouter les sources si disponibles (dédupliquées par nom de fichier)
    if (sources && sources.length > 0) {
        // Dédupliquer par nom de document
        const uniqueDocs = [...new Set(sources.map(s => s.document))];
        
        html += '<div class="message-sources">';
        html += '<h4><img src="../img/books.svg" alt="Sources" class="inline-icon"> Sources consultées:</h4>';
        html += '<div class="source-list">';
        uniqueDocs.forEach((doc, index) => {
            html += `<span class="source-badge">${escapeHtml(doc)}</span>`;
        });
        html += '</div>';
        html += '</div>';
    }

    // Ajouter la latence
    if (latency !== null) {
        html += `<div class="message-meta"><img src="../img/hourglass.svg" alt="Durée" class="inline-icon"> Réponse générée en ${latency}ms</div>`;
    }

    messageDiv.innerHTML = html;
    chatMessages.appendChild(messageDiv);

    // Scroller vers le bas
    chatMessages.scrollTop = chatMessages.scrollHeight;
}

// Message système dans le chat
function showSystemMessage(text, type = 'info') {
    addMessage('system', text);
}

// Échapper le HTML pour éviter les injections XSS
function escapeHtml(text) {
    const div = document.createElement('div');
    div.textContent = text;
    return div.innerHTML;
}

// Réinitialiser la conversation (nouvelle session)
async function resetConversation() {
    try {
        await fetch('/api/ai/session/reset', {
            method: 'POST',
            credentials: 'same-origin',
        });
        // Vider l'affichage du chat
        const chatMessages = document.getElementById('chat-messages');
        chatMessages.innerHTML = '';
        document.getElementById('welcome').style.display = 'block';
        await addMessage('system', '💬 Nouvelle conversation démarrée.');
    } catch (error) {
        console.error('Erreur reset session:', error);
    }
}
