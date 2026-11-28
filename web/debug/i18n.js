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
// Catalogue propre au module ; les libellés partagés restent dans i18n-common.js.
(function () {
    const catalogs = window.InstantServiceI18nCatalogs || (window.InstantServiceI18nCatalogs = { fr: {}, en: {} });
    const pairs = {
        contextTab: ['Contexte', 'Context'],
        alarmsTab: ['Alarmes', 'Alarms'],
        alarmSearch: ['Chemin ou libellé', 'Path or label'],
        alarmState: ['État', 'State'],
        alarmPending: ['Actives à acquitter', 'Active and unacknowledged'],
        activePending: ['Active · non acquittée', 'Active · unacknowledged'],
        activeAcknowledged: ['Active · acquittée', 'Active · acknowledged'],
        clearedPending: ['Disparue · non acquittée', 'Cleared · unacknowledged'],
        closed: ['Clôturée', 'Closed'],
        alarmAcknowledge: ['Acquitter', 'Acknowledge'],
        alarmArchived: ['Historique des disparitions', 'Cleared alarm history'],
        alarmHistoryError: ['Historique indisponible', 'History unavailable'],
        alarmActive: ['Actives', 'Active'],
        alarmNormal: ['Normale', 'Normal'],
        alarmSeverity: ['Gravité', 'Severity'],
        alarmAllSeverities: ['Toutes les gravités', 'All severities'],
        alarmLabel: ['Libellé', 'Label'],
        alarmPath: ['Chemin', 'Path'],
        alarmPriority: ['Priorité', 'Priority'],
        alarmTime: ['Dernier changement', 'Last change'],
        alarmCount: ['{count} sur {total} alarme(s)', '{count} of {total} alarm(s)'],
        alarmEmpty: ['Aucune alarme ne correspond aux filtres.', 'No alarms match the filters.'],
        alarmError: ['Lecture des alarmes indisponible.', 'Unable to read alarms.'],
        emptyCollection: ['Vide (0 élément)', 'Empty (0 items)'],
        collectionSize: ['{count} élément(s)', '{count} item(s)'],
        title: ['Debug · Contexte', 'Debug · Context'], context: ['Explorateur du contexte', 'Context browser'],
        readOnly: ['Lecture seule', 'Read only'],
        path: ['Aller au chemin', 'Go to path'], go: ['Afficher', 'Show'], search: ['Rechercher un chemin, un nom ou un type', 'Search paths, names or types'],
        refresh: ['Actualiser', 'Refresh'], auto: ['Suivre la sélection toutes les 2 s', 'Follow selection every 2 s'],
        object: ['Objet / champ', 'Object / field'], type: ['Type', 'Type'], value: ['Valeur actuelle', 'Current value'], diagnostic: ['Diagnostic acquisition', 'Acquisition diagnostics'],
        limited: ['Résultats limités. Affinez la recherche ou explorez une branche plus précise.', 'Results limited. Refine your search or explore a more specific branch.'],
        denied: ['Accès refusé : les droits debug.view_context et context.read_variables sont requis.', 'Access denied: debug.view_context and context.read_variables are required.'],
        empty: ['Aucune section globale ou aucun résultat dans le contexte actuel.', 'No global sections or matches in the current context.'],
        count: ['{count} élément(s) affiché(s)', '{count} item(s) displayed'],
        more: ['Afficher la suite', 'Show more'], expand: ['Déplier {name}', 'Expand {name}'], collapse: ['Replier {name}', 'Collapse {name}'],
        loading: ['Chargement…', 'Loading…'], unavailable: ['Diagnostic indisponible', 'Diagnostics unavailable'],
        networkError: ['Connexion au serveur impossible. Vérifiez que le serveur est démarré et réessayez.', 'Unable to connect to the server. Check that it is running and try again.'],
        requestError: ['Impossible de charger le contexte. Réessayez.', 'Unable to load the context. Please try again.'],
        watch: ['Actualiser automatiquement {name}', 'Refresh {name} automatically'],
        clearWatches: ['Tout désélectionner', 'Deselect all'],
        refreshAll: ['Actualiser la structure et les valeurs cochées', 'Refresh structure and checked values'],
        pathGone: ['Chemin absent du contexte', 'Path no longer exists in the context'],
        watchedUpdated: ['Sélection lue : {time}', 'Selection read: {time}'],
        notReceived: ['Jamais reçu', 'Never received'],
        updated: ['Lecture : {time}', 'Read: {time}'],
    };
    for (const [key, [fr, en]] of Object.entries(pairs)) { catalogs.fr[`debug.${key}`] = fr; catalogs.en[`debug.${key}`] = en; }
})();
