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
/* Libellés de l'éditeur de dashboards personnels, intégrés aux catalogues existants. */
(function () {
    'use strict';
    const catalogs = window.InstantServiceI18nCatalogs || (window.InstantServiceI18nCatalogs = { fr: {}, en: {} });
    const labels = {
        published: ['Disponible dans la vue occupant', 'Available in occupant view'],
        dashboardScope: ['Périmètre fixé par le dashboard', 'Scope defined by dashboard'],
        noPublicDashboards: ['Aucun dashboard publié pour le moment.', 'No published dashboard yet.'],
        usage_tree: ['Consommations par usage', 'Consumption by usage'],
        view: ['Vue', 'View'], overview: ['Vue d’ensemble', 'Overview'],
        usageTreeHint: ['Une localisation et un usage maximum, sans sélection de compteurs ni comparaison ; inclure les descendants.', 'At most one location and usage, no meter selection or comparison; include descendants.'],
        title: ['Dashboards', 'Dashboards'], create: ['Créer un dashboard', 'Create dashboard'],
        myDashboards: ['Mes dashboards', 'My dashboards'], dashboardSingular: ['Dashboard', 'Dashboard'], dashboardPlural: ['dashboards', 'dashboards'],
        widgets: ['Widgets', 'Widgets'], lastModified: ['Dernière modification', 'Last modified'], actions: ['Actions', 'Actions'],
        searchDashboards: ['Rechercher un dashboard…', 'Search dashboards…'], noDashboards: ['Aucun dashboard pour le moment', 'No dashboards yet'],
        noDashboardResults: ['Aucun dashboard trouvé', 'No dashboards found'], changeSearch: ['Essayez un autre nom ou effacez la recherche.', 'Try another name or clear the search.'],
        empty: ['Créez votre première vue personnalisée.', 'Create your first custom view.'],
        open: ['Ouvrir', 'Open'], edit: ['Modifier', 'Edit'], duplicate: ['Dupliquer', 'Duplicate'], remove: ['Supprimer', 'Delete'],
        name: ['Nom', 'Name'], description: ['Description', 'Description'], save: ['Enregistrer', 'Save'], cancel: ['Annuler', 'Cancel'],
        back: ['Retour à la liste', 'Back to list'], refresh: ['Actualiser', 'Refresh'], apply: ['Appliquer', 'Apply'],
        filters: ['Filtres du dashboard', 'Dashboard filters'], locations: ['Localisations', 'Locations'], usages: ['Usages', 'Usages'],
        meters: ['Compteurs', 'Meters'], kpi: ['KPI existants', 'Existing KPIs'], all: ['Aucune sélection = tous', 'No selection = all'],
        search: ['Rechercher', 'Search'], descendants: ['Inclure les localisations descendantes', 'Include descendant locations'],
        disabled: ['Inclure les compteurs désactivés (historique)', 'Include disabled meters (history)'],
        period: ['Période', 'Period'], month: ['Mois courant', 'Current month'], year: ['Année courante', 'Current year'],
        '30d': ['30 derniers jours', 'Last 30 days'], custom: ['Personnalisée', 'Custom'], from: ['Début', 'From'], to: ['Fin incluse', 'To (inclusive)'],
        timezone: ['Fuseau horaire', 'Time zone'], comparison: ['Comparaison', 'Comparison'], none: ['Aucune', 'None'],
        previous: ['Période précédente', 'Previous period'], previousYear: ['Même période N−1', 'Same period last year'],
        palette: ['Ajouter un widget', 'Add widget'], card: ['Carte KPI', 'KPI card'], line: ['Courbe', 'Line chart'],
        bar: ['Barres', 'Bar chart'], donut: ['Donut', 'Donut'], pie: ['Camembert', 'Pie chart'], table: ['Tableau', 'Table'],
        configure: ['Configurer', 'Configure'], source: ['Données', 'Data'], grouping: ['Répartition', 'Breakdown'],
        meter: ['Par compteur', 'By meter'], location: ['Par localisation', 'By location'], usage: ['Par usage', 'By usage'], time: ['Dans le temps', 'Over time'],
        depth: ['Niveau de localisation (0 = racine)', 'Location level (0 = root)'], daily: ['Journalière', 'Daily'],
        monthly: ['Mensuelle', 'Monthly'], yearly: ['Annuelle', 'Yearly'], granularity: ['Périodicité', 'Frequency'],
        decimals: ['Décimales', 'Decimal places'], legend: ['Afficher la légende', 'Show legend'], inherit: ['Suivre le dashboard', 'Follow dashboard'],
        override: ['Personnaliser', 'Customize'], local: ['Réglages locaux', 'Local settings'],
        fixed: ['Périmètre fixé par le KPI', 'Scope defined by KPI'], preview: ['Aperçu', 'Preview'],
        add: ['Ajouter', 'Add'], width: ['Largeur', 'Width'], height: ['Hauteur', 'Height'],
        loading: ['Chargement…', 'Loading…'], retry: ['Réessayer', 'Retry'], noData: ['Aucune donnée', 'No data'],
        noMeters: ['Aucun compteur ne correspond aux filtres.', 'No meters match the filters.'],
        partial: ['Données partielles', 'Partial data'], complete: ['Disponible', 'Available'],
        partialShort: ['Partiel', 'Partial'],
        partialHint: ['Certaines mesures ne couvrent pas toute la période. Les valeurs disponibles restent affichées, sans extrapolation. Voir la couverture des sources pour le détail.', 'Some measurements do not cover the full period. Available values are displayed without extrapolation. See source coverage for details.'],
        partialDistribution: ['Répartition sur les données disponibles : certains compteurs ou certaines périodes sont incomplets. Les pourcentages portent uniquement sur les valeurs mesurées.', 'Distribution of available data: some meters or periods are incomplete. Percentages use measured values only.'],
        stale: ['Valeurs non actualisées', 'Values not refreshed'], value: ['Valeur', 'Value'], unit: ['Unité', 'Unit'],
        reference: ['Référence', 'Reference'], change: ['Variation', 'Change'], quality: ['Qualité', 'Quality'],
        details: ['Données et sources', 'Data and sources'], coverage: ['Couverture des sources', 'Source coverage'], samples: ['Relevés', 'Samples'],
        updated: ['Dernière lecture réussie', 'Last successful read'], adjusted: ['Bornes adaptées au calendrier ou à la date actuelle', 'Bounds adjusted to calendar or current date'],
        confirmDelete: ['Supprimer ce dashboard ? Cette action est définitive.', 'Delete this dashboard? This cannot be undone.'],
        confirmLeave: ['Abandonner les modifications non enregistrées ?', 'Discard unsaved changes?'],
        copied: ['Copie de', 'Copy of'], limit: ['Limite atteinte', 'Limit reached'],
        first: ['Précédent', 'Previous'], next: ['Suivant', 'Next'],
        objective: ['Objectif', 'Target'], target: ['Cible', 'Target value'],
        attained: ['Atteint', 'Achieved'], missed: ['Non atteint', 'Missed'], incompatible_period: ['Période non comparable', 'Incompatible period'],
        unavailable: ['Indisponible', 'Unavailable'], noWidgets: ['Ajoutez un widget depuis la palette.', 'Add a widget from the palette.'],
        renamed: ['Renommer', 'Rename'], editing: ['Édition', 'Editing'],
        saveCopy: ['Enregistrer une copie', 'Save a copy'], reload: ['Recharger la version enregistrée', 'Reload saved version'],
        selection: ['Sélection', 'Selection'], clearSelection: ['Effacer la sélection', 'Clear selection'],
        noResults: ['Aucun résultat', 'No results'], visualization: ['Visualisation', 'Visualization'],
        dragHint: ['Glisser pour déplacer · Échap pour annuler', 'Drag to move · Escape to cancel'],
        contributors: ['Compteurs contributeurs', 'Contributing meters'],
        firstReading: ['Premier relevé', 'First reading'], lastReading: ['Dernier relevé', 'Last reading'],
        readingStatus: ['État de lecture', 'Read status'], readingsAvailable: ['Relevés disponibles', 'Readings available'],
        noCoverage: ['Aucune information de couverture disponible.', 'No coverage information available.'],
        autoscale: ['Ajuster l’axe vertical aux valeurs (sans imposer le zéro)', 'Fit the vertical axis to values (without forcing zero)'],
        percentages: ['Afficher les pourcentages', 'Show percentages'],
        percentages_none: ['Non', 'Off'], percentages_legend: ['Dans la légende', 'In the legend'],
        percentages_chart: ['Sur le graphique', 'On the chart'], percentages_both: ['Graphique et légende', 'Chart and legend'],
        advancedFilters: ['Options avancées', 'Advanced options'], activeFilters: ['actif(s)', 'active'],
        allShort: ['Tous', 'All'], all_locations: ['Toutes les localisations', 'All locations'],
        all_usages: ['Tous les usages', 'All usages'], all_meters: ['Tous les compteurs', 'All meters'],
        resetFilters: ['Réinitialiser', 'Reset'], filtersPending: ['Modifications à appliquer', 'Changes to apply'],
        scopeHelp: ['Choisissez un lieu ou un usage. Précisez les compteurs seulement si nécessaire.', 'Choose a location or usage. Select specific meters only when needed.'],
        warning: ['Attention', 'Warning'],
        comparisonPartial: ['Comparaison partielle', 'Partial comparison'],
        comparisonPartialHint: ['Calcul sur les valeurs mesurées disponibles ; la couverture de la période courante ou de référence est incomplète. Aucun prorata ni projection.', 'Calculated from available measured values; the current or reference period has incomplete coverage. No extrapolation or projection.'],
        comparisonMissing: ['Pourcentage indisponible : une valeur courante ou de référence est absente.', 'Percentage unavailable: a current or reference value is missing.'],
        comparisonZero: ['Pourcentage indisponible : la valeur de référence est nulle.', 'Percentage unavailable: the reference value is zero.'],
        barPercentageHint: ['Pourcentages du total des valeurs mesurées ; la référence utilise son propre total. Les étiquettes qui se chevauchent restent accessibles dans les infobulles.', 'Percentages of the total measured values; the reference uses its own total. Overlapping labels remain available in tooltips.'],
        percentageHint: ['Les parts inférieures à 5 % et les étiquettes qui se chevaucheraient restent lisibles dans les infobulles et, si activée, la légende ; elles sont masquées sur le graphique.', 'Slices below 5% and labels that would overlap remain available in tooltips and, when enabled, the legend; they are hidden on the chart.'],
    };
    for (const [key, [fr, en]] of Object.entries(labels)) {
        catalogs.fr[`energy.dashboards.${key}`] = fr;
        catalogs.en[`energy.dashboards.${key}`] = en;
    }
    window.EnergyDashboardText = (key) => window.InstantServiceI18n?.tr(`energy.dashboards.${key}`, {}, labels[key]?.[0] || key) || labels[key]?.[0] || key;
})();
