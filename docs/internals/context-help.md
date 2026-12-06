# Aide contextuelle dans l’application web

Tous les guides de `docs/energy/` sont disponibles depuis les écrans Energy.
Les aides des dialogues sont séparées dans `docs/energy/dialogs/` : un fichier
pour le compteur, un pour l’usage, un pour la localisation et un par représentation
de widget (carte, courbe, barres, anneau, camembert, tableau et consommations par usage).
Le dialogue KPI dispose aussi de `docs/energy/dialogs/KPI.md`. Chaque source
Historian propose une explication courte de l’agrégation sélectionnée et un bouton
qui ouvre directement la section détaillée du guide KPI.
Le même formulaire de création et de modification utilise son unique guide dédié.
Le panneau latéral affiche le guide choisi sans quitter la consultation. Il est non modal :
l’application reste utilisable. « Fermer l’aide » ou Échap ferme le panneau
et remet le focus sur son bouton d’ouverture.

Dans un dialogue natif, le panneau est rattaché au dialogue actif et affiché en
popover manuel dans la couche supérieure du navigateur. La fermeture de l’aide
ne ferme pas le formulaire et n’efface pas sa saisie. Le changement de représentation
d’un widget met à jour son bouton Aide pour ouvrir le guide correspondant.

## Modifier et compiler pendant le développement

Les sources éditoriales sont les Markdown déclarés dans `tools/help-guides.json`.
Depuis la racine du dépôt, après une modification :

```sh
node tools/build-help.cjs
```

Prérequis : Node.js et Pandoc dans le PATH. Sous Windows, le script reconnaît
aussi `C:/Program Files/Pandoc/pandoc.exe`. La variable d’environnement `PANDOC`
permet d’indiquer un autre exécutable.

Rouvrir ensuite l’aide dans le navigateur. Chaque ouverture recharge le fichier.
Les pages de `web/help/` sont des artefacts générés : ne pas les modifier à la main.
Elles sont conservées dans le dépôt pour permettre le lancement et le packaging
sans installer les outils documentaires. Régénérer et inclure leur modification
avec celle du Markdown. Le packaging existant copie déjà tout le dossier `web/`.

## Responsabilités

### Formules mathématiques

Écrire les formules en syntaxe TeX dans les Markdown : `$x_i$` dans une phrase,
ou `$$` sur des lignes séparées pour une formule centrée. Par exemple :

```tex
$$
E = \int_0^T P(t)\,dt
$$
```

Le compilateur utilise `--mathml` : sommes, intégrales, fractions et indices
deviennent du MathML natif. Aucun script ou accès Internet n’est nécessaire
dans l’iframe. Conserver les expressions à saisir dans l’éditeur en blocs de
code et expliquer les symboles, unités et bornes à côté des formules.

### Composants

- `tools/help-guides.json` déclare les identifiants, sources, destinations et titres des guides de tous les modules.
- `tools/build-help.cjs` convertit ces sources en HTML autonome avec Pandoc.
- `web/common/help-document.css` présente le document (titres, tableaux, code).
- `web/common/help-panel.js` et `.css` gèrent le panneau, le chargement, les erreurs,
  le focus et les réponses devenues obsolètes après fermeture ou changement de guide.
- `web/help/guides.js` est le catalogue généré des titres et URL ; il ne contient aucun texte éditorial.
- `web/common/help-bindings.js` relie les boutons `data-help-guide` au panneau.
  Ce branchement commun ne connaît ni Energy ni les onglets ou données métier.

Le HTML est affiché dans une iframe qui autorise les ressources de même origine
et interdit les scripts. Le guide reçoit sa propre URL Blob pour que ses ancres
natives défilent dans ce document, indépendamment de l’URL de base de la page
hôte. Les liens vers d’autres pages sont désactivés avant l’affichage.
Aucun CDN ni service distant n’est nécessaire. Les routes statiques existantes
servent le HTML, par exemple `/help/energy/readings.html`.

## Ajouter un parcours

Le Designer utilise le guide `designer.expressions`, compilé depuis
`docs/designer/EXPRESSIONS.md`. Les boutons `?` des expressions et du formulaire
de binding ouvrent le panneau commun sans quitter le designer. Depuis une règle
d’état, l’aide cible directement la section `pilotage-des-états-par-règles`.
Les textes d’aide et les exemples restent dans le Markdown ; le bouton possède
un libellé accessible traduit dans le catalogue i18n commun.

Déclarer un guide dans le manifeste avec un identifiant `module.sujet`, compiler,
puis ajouter son bouton dans le module :

```html
<button type="button" data-help-guide="energy.readings"
        aria-controls="contextHelpPanel" aria-expanded="false">
    <i data-lucide="book-open" aria-hidden="true"></i><span>Aide</span>
</button>
```

Dans la page du module, charger `/common/help-panel.css`, puis les scripts suivants
en fin de `body`, dans cet ordre :

```html
<script src="/common/help-panel.js"></script>
<script src="/help/guides.js"></script>
<script src="/common/help-bindings.js"></script>
```

Ce branchement crée une seule instance de panneau par page et fonctionne aussi
avec les boutons ajoutés dynamiquement. Aucun contrôleur JavaScript propre au
module n’est nécessaire. Les titres et URL sont issus du manifeste, sans copie
dans le code des modules. Chaque guide reste sous `docs/<module>/` et son HTML
sous `web/help/<module>/`.

L’attribut facultatif `data-help-anchor="identifiant-de-section"` ouvre le
guide directement sur une section. Utiliser
l’identifiant produit par Pandoc dans le HTML généré. Le sommaire continue de
donner accès aux autres sections du même guide.

La page StateScheduler utilise le guide `schedulers.web`, compilé depuis
`docs/schedulers/WEB_GUIDE.md`. La barre d’actions ouvre le guide complet.
Le détail BACnet, le dialogue des exceptions et l’éditeur des jours fériés
ouvrent leurs sections respectives.

## Contextes Energy

| Écran ou action | Guide | Section initiale |
| --- | --- | --- |
| En-tête Energy | README | Vue d’ensemble |
| Localisations | ENERGY_METERS | Organiser les localisations |
| Usages | ENERGY_METERS | Définir les usages |
| Compteurs | ENERGY_METERS | Guide complet |
| Arborescence | ENERGY_TREE | Guide complet |
| Import et export des compteurs | ENERGY_CSV | Guide complet |
| Données | ENERGY_READINGS | Guide complet |
| KPI | KPI | Guide complet |
| Alertes | ENERGY_ALERTS | Guide complet |
| Dashboards | ENERGY_DASHBOARDS | Guide complet |
| Administration des dashboards | ENERGY_DASHBOARDS_ADMIN | Guide complet |
| Vue occupant | ENERGY_DASHBOARDS | Qualité et lecture des graphiques |
| Alertes de la vue occupant | ENERGY_ALERTS | Consulter les alertes |

Les références vers d’autres Markdown restent du texte non navigable dans le
panneau, conformément à la règle de navigation. Chaque guide est accessible
par le bouton de son écran. Les diagrammes Mermaid
nécessiteront aussi une étape dédiée de génération ; ils ne sont pas exécutés
dans l’iframe. Les images référencées par chemins relatifs doivent également
être copiées et leurs URL résolues avant de déployer des guides illustrés.

## Vérification de l’extension à d’autres modules

```sh
node --test tests/help-build.test.cjs
node tests/context-help.browser.cjs
```

Le premier test vérifie aussi récursivement la couverture de `docs/energy/dialogs/`
et l’absence de références aux documents internes dans les guides utilisateur.
Il compile deux guides de modules distincts dans un dossier isolé
et vérifie le catalogue, les tableaux, la mise en forme et le refus des collisions
d’identifiants ou de destinations. Pandoc est requis.

Le second utilise Chromium (`ENERGY_TEST_CHROME` peut indiquer son exécutable).
Il vérifie tous les boutons contextuels Energy et de la vue occupant, leurs
sections initiales et le maintien du document d’aide dans l’iframe. Il vérifie
les sept représentations dans le configurateur de widget réel, le panneau visible
au-dessus du dialogue natif et la conservation du formulaire après fermeture.
Les sept fonctions d’agrégation du formulaire de source KPI sont également
parcourues, avec vérification de l’aide ciblée et de la conservation des champs.
Il vérifie
ensuite un bouton Planning ajouté dynamiquement, le clic sur son
enfant HTML, le titre issu du catalogue, le partage du panneau et le retour du
focus au bon déclencheur. Le guide Planning de ce test est une fixture.
