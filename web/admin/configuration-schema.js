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
(() => {
    /**
     * Catalogue des formulaires. `path` désigne une propriété des structures Rust
     * ServerConfig / OpcuaServerConfig ; le serveur reste la source de validation.
     * Pour ajouter un champ : déclarer son chemin, son type et son aide ici.
     * `nullable` transforme une saisie vide en null, notamment pour les chemins OPC UA.
     * Les propriétés absentes du catalogue sont conservées par le contrôleur.
     */
    const text = (path, label, help = '') => ({ path, label, help, type: 'text' });
    const bool = (path, label, help = '') => ({ path, label, help, type: 'checkbox' });
    const number = (path, label, max = Number.MAX_SAFE_INTEGER, options = {}) => ({ path, label, type: 'number', max, min: 1, step: '1', ...options });
    const list = (path, label, help) => ({ path, label, help, type: 'list' });
    const select = (path, label, options) => ({ path, label, type: 'select', options });
    const schemas = {
        server: [
            ['Réseau', [
                text('server.host', 'Adresse d’écoute', 'Adresse IP, par exemple 127.0.0.1 ou 0.0.0.0.'),
                number('server.port', 'Port HTTPS', 65535),
            ]],
            ['Langage IS', [
                number('server.execution_timeout_secs', 'Durée maximale d’exécution IS (secondes)', 4294967295, {
                    help: '20 secondes par défaut. Appliqué après redémarrage du service.',
                }),
            ]],
            ['Tailles d’envoi', [
                number('server.max_view_size_mb', 'Taille maximale d’une vue (Mio)', 4096, {
                    help: '32 Mio par défaut. Une vue contenant un fond de plan DXF pèse souvent plusieurs Mio. Appliqué après redémarrage du service.',
                }),
                number('server.max_designer_proposal_mb', 'Taille maximale d’une proposition du Designer (Mio)', 4096, {
                    help: '20 Mio par défaut, images et capture de revue comprises. Appliqué après redémarrage du service.',
                }),
                number('server.max_dxf_upload_mb', 'Taille maximale d’un fichier DXF importé (Mio)', 4096, {
                    help: '256 Mio par défaut. Appliqué après redémarrage du service.',
                }),
            ]],
            ['Interface', [
                select('ui.default_language', 'Langue par défaut', ['fr', 'en']),
                bool('ui.allow_language_selection', 'Autoriser le choix de la langue'),
            ]],
            ['Modules', [
                ...[
                    ['editor', 'Éditeur'],
                    ['designer', 'Designer et runtime'],
                    ['schedulers', 'Planificateurs'],
                    ['assistant', 'Assistant'],
                    ['admin', 'Administration'],
                    ['acquisition', 'Acquisition'],
                    ['energy_manager', 'Energy Manager'],
                    ['runtime_debug_bar', 'Barre de diagnostic du runtime'],
                    ['debug', 'Explorateur de contexte'],
                ].map(([key, label]) => bool(
                    `modules.${key}`,
                    label,
                    key === 'admin'
                        ? 'Désactiver ce module supprime aussi l’accès à cette configuration après redémarrage.'
                        : '',
                )),
            ]],
            ['Certificats HTTPS', [
                text('security.certificate_path', 'Chemin du certificat', 'Chemin relatif au dossier pki/. Seul le chemin est enregistré.'),
                text('security.private_key_path', 'Chemin de la clé privée', 'Chemin relatif au dossier pki/. Aucun contenu de clé n’est affiché.'),
            ]],
            ['Protection des connexions', [
                number('security.persistent_login_max_duration_hours', 'Durée maximale des connexions persistantes (heures)', 8760, {
                    help: 'De 1 à 8760 heures, 168 par défaut (7 jours). Appliqué dès l’enregistrement ; une augmentation ne prolonge pas les connexions existantes.',
                }),
                bool('security.login_rate_limit.enabled', 'Limiter les tentatives de connexion'),
                number('security.login_rate_limit.max_attempts', 'Nombre maximal de tentatives', 4294967295),
                number('security.login_rate_limit.window_seconds', 'Fenêtre de comptage (secondes)', 31536000),
                number('security.login_rate_limit.lockout_seconds', 'Durée du verrouillage (secondes)', 31536000),
            ]],
            ['CORS — paramètres avancés', [
                text('cors.allow_origin', 'Origines autorisées', '* ou origines HTTP(S) séparées par des virgules, sans chemin.'),
                text('cors.allow_methods', 'Méthodes autorisées', '* ou liste explicite : GET, POST, PUT, DELETE, OPTIONS. Avec des origines explicites, les méthodes et en-têtes doivent aussi être explicites.'),
                text('cors.allow_headers', 'En-têtes autorisés', '* ou liste explicite : Content-Type, Authorization.'),
            ]]
        ],
        opcua: [
            ['Serveur', [
                bool('enabled', 'Activer le serveur OPC UA'),
                text('endpoint', 'Endpoint', 'Format : opc.tcp://hote:port, sans chemin. IPv6 non pris en charge par le parseur actuel.'),
                text('server_name', 'Nom du serveur'),
                text('namespace_uri', 'URI du namespace', 'Par exemple urn:instantservice:context.'),
            ]],
            ['Sécurité', [
                select('security.mode', 'Mode de sécurité', ['None', 'Sign', 'SignAndEncrypt']),
                select('security.policy', 'Politique de sécurité', ['None', 'Basic128Rsa15', 'Basic256', 'Basic256Sha256']),
                bool('security.allow_anonymous', 'Autoriser les connexions anonymes', 'Sans accès anonyme, SignAndEncrypt est requis. Les comptes doivent disposer du droit opcua.connect.'),
                bool('security.anonymous_write', 'Autoriser les écritures anonymes', 'Donne aux clients anonymes la possibilité de modifier les variables exposées.'),
                { ...text('security.certificate_path', 'Chemin du certificat', 'Relatif à pki/. Laisser vide pour le comportement automatique du serveur.'), nullable: true },
                { ...text('security.private_key_path', 'Chemin de la clé privée', 'Relatif à pki/. Laisser vide pour le comportement automatique du serveur.'), nullable: true },
            ]],
            ['Variables', [
                bool('expose_all_variables', 'Exposer toutes les variables du contexte', 'La création automatique et la réconciliation de l’espace d’adressage dépendent de cette option.'),
                number('uncertain_after_secs', 'Qualité Uncertain après un verrou de (secondes)', 3600, {
                    help: 'Pendant qu’une donnée est verrouillée, sa dernière valeur reste publiée. Au-delà de ce délai, elle passe en UncertainLastUsableValue pour signaler aux clients qu’elle n’est plus rafraîchie. Pris en compte au prochain démarrage d’InstantService.',
                }),
            ]],
        ],
        ai: [
            ['Assistant IA', [
                bool('enabled', 'Activer le service IA'),
                text('ollama_url', 'URL du serveur Ollama'),
                text('ollama_model', 'Modèle de génération'),
                text('embedding_model', 'Modèle de représentation vectorielle'),
                number('ollama_timeout_secs', 'Délai maximal Ollama (secondes)'),
            ]],
            ['Documents et stockage', [
                text('to_ingest_path', 'Dossier des documents à ingérer'),
                text('indexed_path', 'Dossier des documents indexés'),
                text('database_path', 'Base de données SQLite'),
                text('tokenizer_path', 'Fichier du tokenizer'),
                list('supported_formats', 'Formats de documents', 'Extensions séparées par des virgules : pdf, txt, md.'),
            ]],
            ['Découpage des documents', [
                number('chunk_size', 'Taille des fragments (tokens)'),
                number('chunk_overlap', 'Recouvrement des fragments (tokens)', Number.MAX_SAFE_INTEGER, { min: 0 }),
            ]],
            ['Recherche documentaire', [
                number('top_k', 'Nombre de résultats documentaires'),
                number('min_similarity', 'Similarité minimale des documents', 1, { min: 0, step: 'any' }),
                number('top_k_knowledge', 'Nombre de résultats de connaissances'),
                number('min_similarity_knowledge', 'Similarité minimale des connaissances', 1, { min: 0, step: 'any' }),
            ]],
            ['Recherche hybride', [
                bool('hybrid_search', 'Activer la recherche hybride'),
                number('bm25_weight', 'Poids de la recherche BM25', 1, { min: 0, step: 'any' }),
                number('bm25_k1', 'Saturation des termes BM25 (k1)', Number.MAX_SAFE_INTEGER, { min: 0.000001, step: 'any' }),
                number('bm25_b', 'Normalisation des longueurs BM25 (b)', 1, { min: 0, step: 'any' }),
            ]],
        ],
        historian: [
            ['Historisation', [bool('enabled', 'Activer l’historisation')]],
            ['Connexion QuestDB', [
                text('questdb.ilp_address', 'Adresse ILP', 'Format hôte:port, par exemple 127.0.0.1:9009.'),
                text('questdb.pg_address', 'Adresse PostgreSQL', 'Format hôte:port, par exemple 127.0.0.1:8812.'),
            ]],
            ['Pool de connexions', [
                number('questdb.pool.max_size', 'Nombre maximal de connexions'),
                number('questdb.pool.connect_timeout_ms', 'Délai de connexion au pool (ms)'),
                number('questdb.pool.wait_timeout_ms', 'Délai d’attente du pool (ms)'),
                number('questdb.pool.create_timeout_ms', 'Délai de création de connexion (ms)'),
                number('questdb.pool.recycle_timeout_ms', 'Délai de recyclage de connexion (ms)'),
            ]],
            ['Écriture des données', [
                number('writer.batch_size', 'Taille des lots'),
                number('writer.flush_interval_ms', 'Intervalle d’envoi (ms)'),
                number('writer.retry_attempts', 'Nombre de tentatives d’écriture'),
                number('writer.connect_timeout_ms', 'Délai de connexion en écriture (ms)'),
                number('writer.write_timeout_ms', 'Délai maximal d’écriture (ms)'),
                number('writer.retry_delay_ms', 'Délai entre les tentatives (ms)', Number.MAX_SAFE_INTEGER, { min: 0 }),
            ]],
            ['Conservation des données', [
                bool('retention.enabled', 'Activer la rétention'),
                number('retention.days', 'Durée de conservation (jours)', 4294967295),
            ]],
        ]

    };
    window.InstantServiceConfigurationSchemas = schemas;
})();
