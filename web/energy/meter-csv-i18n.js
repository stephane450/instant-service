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
/* Libellés de l’atelier CSV Energy. Les codes de diagnostic restent indépendants de la langue. */
(function () {
    const catalogs = window.InstantServiceI18nCatalogs || (window.InstantServiceI18nCatalogs = { fr: {}, en: {} });
    Object.assign(catalogs.fr, {
    "energy.csv.import": "Importer CSV / coller",
    "energy.csv.template": "Modèle CSV",
    "energy.csv.scope": "Périmètre d’export",
    "energy.csv.all": "Tous les compteurs",
    "energy.csv.filtered": "Résultats filtrés",
    "energy.csv.selected": "Sélection",
    "energy.csv.ancestors": "Inclure les ancêtres",
    "energy.csv.export": "Exporter CSV",
    "energy.csv.copy": "Copier le tableau",
    "energy.csv.references": "Exporter les référentiels",
    "energy.csv.selectVisible": "Sélectionner les compteurs visibles",
    "energy.csv.selectMeter": "Sélectionner {name}",
    "energy.csv.selectionCount": "{count} sélectionnés",
    "energy.csv.help": "CSV UTF-8 avec en-têtes ; séparateur point-virgule, virgule ou tabulation. Un identifiant connu est mis à jour ; nouveau ou vide, il crée un compteur. Les colonnes absentes sont conservées. Aucune suppression de compteur.",
    "energy.csv.blankHelp": "Une cellule parent ou localisation vide retire le rattachement. Les alertes absentes ou vides sont conservées ; [] les supprime. Usages : usage_ids ou usage_names (noms exacts), séparés par | ; une seule colonne renseignée par ligne. Pour créer une branche, renseignez les identifiants des parents.",
    "energy.csv.file": "Fichier CSV UTF-8",
    "energy.csv.paste": "Contenu CSV ou tableau copié depuis Excel",
    "energy.csv.report": "Télécharger le rapport",
    "energy.csv.validate": "Valider et prévisualiser",
    "energy.csv.apply": "Appliquer l’import",
    "energy.csv.summary": "{created} créations · {updated} modifications · {unchanged} inchangés",
    "energy.csv.line": "Ligne",
    "energy.csv.created": "Création",
    "energy.csv.updated": "Modification",
    "energy.csv.unchanged": "Inchangé",
    "energy.csv.limit": "Les détails affichent les {count} premières lignes ; toutes les lignes sont validées.",
    "energy.csv.invalid": "Import refusé : corrigez les erreurs et recalculez l’aperçu.",
    "energy.csv.applied": "Import appliqué.",
    "energy.csv.emptySelection": "Aucun compteur dans ce périmètre.",
    "energy.csv.exported": "Export terminé. Parents extérieurs au périmètre : {count}."
});
    Object.assign(catalogs.en, {
    "energy.csv.import": "Import CSV / paste",
    "energy.csv.template": "CSV template",
    "energy.csv.scope": "Export scope",
    "energy.csv.all": "All meters",
    "energy.csv.filtered": "Filtered results",
    "energy.csv.selected": "Selection",
    "energy.csv.ancestors": "Include ancestors",
    "energy.csv.export": "Export CSV",
    "energy.csv.copy": "Copy table",
    "energy.csv.references": "Export reference lists",
    "energy.csv.selectVisible": "Select visible meters",
    "energy.csv.createUsages": "Create unknown usages entered by name (default color)",
    "energy.csv.proposedUsage": "Proposed usage: {name} (color {color}). Enable usage creation and validate again to include it in the import.",
    "energy.csv.usageToCreate": "Usage to create: {name} (color {color}). Created when applying the import.",
    "energy.csv.selectMeter": "Select {name}",
    "energy.csv.selectionCount": "{count} selected",
    "energy.csv.help": "UTF-8 CSV with headers; semicolon, comma or tab separator. Known IDs are updated; new or blank IDs create meters. Omitted columns are preserved. No meters are deleted.",
    "energy.csv.blankHelp": "A blank parent or location cell removes the assignment. Omitted or blank alerts are preserved; [] clears them. Usages: usage_names, separated by |. Location: location_name. Use exact, unique names. Legacy usage_ids and location_id columns are still accepted. Use explicit parent IDs when creating a branch.",
    "energy.csv.file": "UTF-8 CSV file",
    "energy.csv.paste": "CSV content or table copied from Excel",
    "energy.csv.report": "Download report",
    "energy.csv.validate": "Validate and preview",
    "energy.csv.apply": "Apply import",
    "energy.csv.summary": "{created} created · {updated} updated · {unchanged} unchanged",
    "energy.csv.line": "Line",
    "energy.csv.created": "Created",
    "energy.csv.updated": "Updated",
    "energy.csv.unchanged": "Unchanged",
    "energy.csv.limit": "Details show the first {count} rows; all rows are validated.",
    "energy.csv.invalid": "Import rejected: correct the errors and preview again.",
    "energy.csv.applied": "Import applied.",
    "energy.csv.emptySelection": "No meters in this scope.",
    "energy.csv.exported": "Export complete. Parents outside this scope: {count}."
});
})();
