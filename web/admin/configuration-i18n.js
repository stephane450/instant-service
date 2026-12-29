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
/* Catalogue de la page de configuration. Les clés restent stables ; le français
 * des descripteurs sert uniquement de correspondance avec les champs existants. */
'use strict';
(() => {
    // Une entrée unique par texte évite de désynchroniser les deux langues.
    const messages = {
        uploadSizes: ["Tailles d’envoi", "Upload limits"],
        maxViewSize: ["Taille maximale d’une vue (Mio)", "Maximum view size (MiB)"],
        maxViewSizeHelp: ["32 Mio par défaut. Une vue contenant un fond de plan DXF pèse souvent plusieurs Mio. Appliqué après redémarrage du service.", "Defaults to 32 MiB. A view with a DXF background often takes up several MiB. Takes effect after the service restarts."],
        maxDesignerProposal: ["Taille maximale d’une proposition du Designer (Mio)", "Maximum Designer proposal size (MiB)"],
        maxDesignerProposalHelp: ["20 Mio par défaut, images et capture de revue comprises. Appliqué après redémarrage du service.", "Defaults to 20 MiB, including images and the review screenshot. Takes effect after the service restarts."],
        maxDxfUpload: ["Taille maximale d’un fichier DXF importé (Mio)", "Maximum DXF upload size (MiB)"],
        maxDxfUploadHelp: ["256 Mio par défaut. Appliqué après redémarrage du service.", "Defaults to 256 MiB. Takes effect after the service restarts."],
        title: ["Configuration des serveurs", "Server configuration"],
        pageTitle: ["Configuration des serveurs - Instant Service", "Server configuration - Instant Service"],
        intro: ["Préparez les réglages du prochain démarrage. Les serveurs en cours d’exécution conservent leurs paramètres actuels.", "Prepare settings for the next startup. Running servers keep their current settings."],
        notice: ["Chaque enregistrement conserve la version précédente dans un fichier .json.bak. Les changements nécessitent un redémarrage, sauf la durée maximale des connexions persistantes, appliquée immédiatement.", "Each save keeps the previous version in a .json.bak file. Changes require a restart, except the maximum persistent login duration, which applies immediately."],
        checking: ["Vérification des droits…", "Checking permissions…"],
        tabs: ["Serveur à configurer", "Server to configure"],
        web: ["Serveur web", "Web server"],
        opcua: ["Serveur OPC UA", "OPC UA server"],
        admin: ["Administration", "Administration"],
        network: ["Réseau", "Network"],
        isLanguage: ["Langage IS", "IS language"],
        executionTimeout: ["Durée maximale d’exécution IS (secondes)", "Maximum IS execution time (seconds)"],
        executionTimeoutHelp: ["20 secondes par défaut. Appliqué après redémarrage du service.", "20 seconds by default. Applies after restarting the service."],
        interface: ["Interface", "Interface"],
        modules: ["Modules", "Modules"],
        certificates: ["Certificats HTTPS", "HTTPS certificates"],
        loginProtection: ["Protection des connexions", "Login protection"],
        persistentMax: ["Durée maximale des connexions persistantes (heures)", "Maximum persistent login duration (hours)"],
        persistentMaxHelp: ["De 1 à 8760 heures, 168 par défaut (7 jours). Appliqué dès l’enregistrement ; une augmentation ne prolonge pas les connexions existantes.", "From 1 to 8760 hours, default 168 (7 days). Applied on save; increasing the limit does not extend existing logins."],
        cors: ["CORS — paramètres avancés", "CORS — advanced settings"],
        server: ["Serveur", "Server"],
        security: ["Sécurité", "Security"],
        variables: ["Variables", "Variables"],
        host: ["Adresse d’écoute", "Listen address"],
        hostHelp: ["Adresse IP, par exemple 127.0.0.1 ou 0.0.0.0.", "IP address, for example 127.0.0.1 or 0.0.0.0."],
        port: ["Port HTTPS", "HTTPS port"],
        defaultLanguage: ["Langue par défaut", "Default language"],
        allowLanguage: ["Autoriser le choix de la langue", "Allow language selection"],
        editor: ["Éditeur", "Editor"],
        designer: ["Designer et runtime", "Designer and runtime"],
        schedulers: ["Planificateurs", "Schedulers"],
        assistant: ["Assistant", "Assistant"],
        acquisition: ["Acquisition", "Acquisition"],
        energy: ["Energy Manager", "Energy Manager"],
        debugBar: ["Barre de diagnostic du runtime", "Runtime diagnostic bar"],
        debug: ["Explorateur de contexte", "Context explorer"],
        adminHelp: ["Désactiver ce module supprime aussi l’accès à cette configuration après redémarrage.", "Disabling this module also removes access to this configuration after restart."],
        certificatePath: ["Chemin du certificat", "Certificate path"],
        certificateHelp: ["Chemin relatif au dossier pki/. Seul le chemin est enregistré.", "Path relative to the pki/ directory. Only the path is saved."],
        privateKeyPath: ["Chemin de la clé privée", "Private key path"],
        privateKeyHelp: ["Chemin relatif au dossier pki/. Aucun contenu de clé n’est affiché.", "Path relative to the pki/ directory. Key contents are never displayed."],
        loginEnabled: ["Limiter les tentatives de connexion", "Limit login attempts"],
        loginAttempts: ["Nombre maximal de tentatives", "Maximum attempts"],
        loginWindow: ["Fenêtre de comptage (secondes)", "Counting window (seconds)"],
        loginLockout: ["Durée du verrouillage (secondes)", "Lockout duration (seconds)"],
        corsOrigin: ["Origines autorisées", "Allowed origins"],
        corsOriginHelp: ["* ou origines HTTP(S) séparées par des virgules, sans chemin.", "* or comma-separated HTTP(S) origins, without a path."],
        corsMethods: ["Méthodes autorisées", "Allowed methods"],
        corsMethodsHelp: ["* ou liste explicite : GET, POST, PUT, DELETE, OPTIONS. Avec des origines explicites, les méthodes et en-têtes doivent aussi être explicites.", "* or an explicit list: GET, POST, PUT, DELETE, OPTIONS. Explicit origins also require explicit methods and headers."],
        corsHeaders: ["En-têtes autorisés", "Allowed headers"],
        corsHeadersHelp: ["* ou liste explicite : Content-Type, Authorization.", "* or an explicit list: Content-Type, Authorization."],
        opcuaEnabled: ["Activer le serveur OPC UA", "Enable OPC UA server"],
        endpoint: ["Endpoint", "Endpoint"],
        endpointHelp: ["Format : opc.tcp://hote:port, sans chemin. IPv6 non pris en charge par le parseur actuel.", "Format: opc.tcp://host:port, without a path. IPv6 addresses are not supported."],
        serverName: ["Nom du serveur", "Server name"],
        namespace: ["URI du namespace", "Namespace URI"],
        namespaceHelp: ["Par exemple urn:instantservice:context.", "For example urn:instantservice:context."],
        securityMode: ["Mode de sécurité", "Security mode"],
        securityPolicy: ["Politique de sécurité", "Security policy"],
        anonymous: ["Autoriser les connexions anonymes", "Allow anonymous connections"],
        anonymousHelp: ["Sans accès anonyme, SignAndEncrypt est requis. Les comptes doivent disposer du droit opcua.connect.", "Without anonymous access, SignAndEncrypt is required. Accounts must have the opcua.connect permission."],
        anonymousWrite: ["Autoriser les écritures anonymes", "Allow anonymous writes"],
        anonymousWriteHelp: ["Donne aux clients anonymes la possibilité de modifier les variables exposées.", "Allows anonymous clients to modify exposed variables."],
        automaticPathHelp: ["Relatif à pki/. Laisser vide pour le comportement automatique du serveur.", "Relative to pki/. Leave empty for automatic server behavior."],
        exposeVariables: ["Exposer toutes les variables du contexte", "Expose all context variables"],
        exposeVariablesHelp: ["La création automatique et la réconciliation de l’espace d’adressage dépendent de cette option.", "Automatic address space creation and synchronization depend on this option."],
        uncertainAfter: ["Qualité Uncertain après un verrou de (secondes)", "Uncertain quality after a lock of (seconds)"],
        uncertainAfterHelp: ["Pendant qu’une donnée est verrouillée, sa dernière valeur reste publiée. Au-delà de ce délai, elle passe en UncertainLastUsableValue pour signaler aux clients qu’elle n’est plus rafraîchie. Pris en compte au prochain démarrage d’InstantService.", "While data is locked, its last value is still published. After this delay, it switches to UncertainLastUsableValue to tell clients it is no longer refreshed. Applied at the next InstantService startup."],
        networkError: ["Impossible de joindre le serveur. Vérifiez votre connexion puis réessayez.", "Unable to reach the server. Check your connection and try again."],
        sessionError: ["Impossible de vérifier la session. Réessayez.", "Unable to verify your session. Please try again."],
        forbidden: ["Accès refusé. Le droit admin.manage_configuration et un mot de passe à jour sont requis.", "Access denied. The admin.manage_configuration permission and an up-to-date password are required."],
        conflict: ["La configuration a changé. Rechargez-la avant d’enregistrer.", "The configuration has changed. Reload it before saving."],
        dirty: ["Modifications non enregistrées", "Unsaved changes"],
        clean: ["Aucune modification en attente", "No pending changes"],
        save: ["Enregistrer pour le prochain démarrage", "Save for next startup"],
        reload: ["Recharger depuis le fichier", "Reload from file"],
        confirmReload: ["Abandonner les modifications non enregistrées et recharger le fichier ?", "Discard unsaved changes and reload the file?"],
        reloaded: ["Configuration rechargée depuis le fichier.", "Configuration reloaded from file."],
        confirmDisableAdmin: ["Après redémarrage, le module Administration et ses API seront désactivés. Il faudra modifier le fichier manuellement pour le réactiver. Enregistrer ?", "After restart, the Administration module and its APIs will be disabled. You will need to edit the file manually to enable it again. Save?"],
        saved: ["Configuration enregistrée. ", "Configuration saved. "],
        backup: ["Version précédente sauvegardée dans le fichier .json.bak. ", "Previous version saved in the .json.bak file. "],
        restart: ["Redémarrez le service pour appliquer ces réglages.", "Restart the service to apply these settings."],
        busy: ["Opération en cours…", "Operation in progress…"],
        aiTab: ["Assistant IA", "AI assistant"],
        historianTab: ["Historisation", "Historian"],
        aiEnabled: ["Activer le service IA", "Enable AI service"],
        ollamaUrl: ["URL du serveur Ollama", "Ollama server URL"],
        ollamaModel: ["Modèle de génération", "Generation model"],
        embeddingModel: ["Modèle de représentation vectorielle", "Embedding model"],
        ollamaTimeout: ["Délai maximal Ollama (secondes)", "Ollama timeout (seconds)"],
        aiStorage: ["Documents et stockage", "Documents and storage"],
        ingestPath: ["Dossier des documents à ingérer", "Documents ingestion folder"],
        indexedPath: ["Dossier des documents indexés", "Indexed documents folder"],
        databasePath: ["Base de données SQLite", "SQLite database"],
        tokenizerPath: ["Fichier du tokenizer", "Tokenizer file"],
        formats: ["Formats de documents", "Document formats"],
        formatsHelp: ["Extensions séparées par des virgules : pdf, txt, md.", "Comma-separated extensions: pdf, txt, md."],
        chunking: ["Découpage des documents", "Document chunking"],
        chunkSize: ["Taille des fragments (tokens)", "Chunk size (tokens)"],
        chunkOverlap: ["Recouvrement des fragments (tokens)", "Chunk overlap (tokens)"],
        retrieval: ["Recherche documentaire", "Document retrieval"],
        topK: ["Nombre de résultats documentaires", "Document results count"],
        similarity: ["Similarité minimale des documents", "Minimum document similarity"],
        topKKnowledge: ["Nombre de résultats de connaissances", "Knowledge results count"],
        knowledgeSimilarity: ["Similarité minimale des connaissances", "Minimum knowledge similarity"],
        hybrid: ["Recherche hybride", "Hybrid search"],
        hybridEnabled: ["Activer la recherche hybride", "Enable hybrid search"],
        bm25Weight: ["Poids de la recherche BM25", "BM25 search weight"],
        bm25K1: ["Saturation des termes BM25 (k1)", "BM25 term saturation (k1)"],
        bm25B: ["Normalisation des longueurs BM25 (b)", "BM25 length normalization (b)"],
        historianEnabled: ["Activer l’historisation", "Enable historian"],
        questdb: ["Connexion QuestDB", "QuestDB connection"],
        ilpAddress: ["Adresse ILP", "ILP address"],
        ilpHelp: ["Format hôte:port, par exemple 127.0.0.1:9009.", "Host:port format, for example 127.0.0.1:9009."],
        pgAddress: ["Adresse PostgreSQL", "PostgreSQL address"],
        pgHelp: ["Format hôte:port, par exemple 127.0.0.1:8812.", "Host:port format, for example 127.0.0.1:8812."],
        pool: ["Pool de connexions", "Connection pool"],
        poolSize: ["Nombre maximal de connexions", "Maximum connections"],
        poolConnect: ["Délai de connexion au pool (ms)", "Pool connection timeout (ms)"],
        poolWait: ["Délai d’attente du pool (ms)", "Pool wait timeout (ms)"],
        poolCreate: ["Délai de création de connexion (ms)", "Connection creation timeout (ms)"],
        poolRecycle: ["Délai de recyclage de connexion (ms)", "Connection recycling timeout (ms)"],
        writer: ["Écriture des données", "Data writing"],
        batchSize: ["Taille des lots", "Batch size"],
        flushInterval: ["Intervalle d’envoi (ms)", "Flush interval (ms)"],
        retryAttempts: ["Nombre de tentatives d’écriture", "Write attempts"],
        writerConnect: ["Délai de connexion en écriture (ms)", "Writer connection timeout (ms)"],
        writeTimeout: ["Délai maximal d’écriture (ms)", "Write timeout (ms)"],
        retryDelay: ["Délai entre les tentatives (ms)", "Retry delay (ms)"],
        retention: ["Conservation des données", "Data retention"],
        retentionEnabled: ["Activer la rétention", "Enable retention"],
        retentionDays: ["Durée de conservation (jours)", "Retention period (days)"],
    };
    const catalogs = window.InstantServiceI18nCatalogs ||= { fr: {}, en: {} };
    const keys = new Map();
    for (const [id, [fr, en]] of Object.entries(messages)) {
        const key = `configuration.${id}`;
        catalogs.fr[key] = fr;
        catalogs.en[key] = en;
        keys.set(fr, key);
    }

    // Les valeurs techniques (chemins JSON, modes et politiques OPC UA) ne sont
    // jamais traduites. Le contrôleur conserve les champs DOM pendant la traduction.
    window.InstantServiceConfigurationText = {
        key: source => keys.get(source),
        tr: source => window.InstantServiceI18n?.tr(keys.get(source), {}, source) ?? source,
    };
})();
