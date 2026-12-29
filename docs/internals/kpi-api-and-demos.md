# Référence technique KPI et jeux de démonstration

Document destiné aux développeurs et intégrateurs. Le guide utilisateur est
[KPI configurables](../energy/KPI.md).

Les tests KPI utilisent les compteurs de `examples/demo/config/`, les indicateurs
de `tests/fixtures/energy/kpis.json` et les générateurs de `examples/demo/scripts/`.
Depuis la racine du dépôt, exécuter `node --test "tests/*.test.cjs"` avec Node 24.
Les scénarios Playwright et QuestDB nécessitent leurs services de test.
Les anciennes commandes qui citent `project/scripts/` plus bas nécessitent
des scripts locaux exclus du dépôt.

## Démo chaudière et objectifs sur deux ans

Le compteur **Chaudière - consommation de démonstration** mesure un index en kWh.
La catégorie **Chaudière - objectifs** contient trois KPI mensuels en UTC :

1. consommation par DJU, sans objectif ;
2. le même ratio avec une cible fixe **≤ 100 kWh/DJU** ;
3. le même ratio avec une cible **≤ référence N−1 × 0,95**.

Les DJU sont calculés à partir de la température extérieure, base 18 °C :
`intégrale(max(18 − température, 0)) / 24`. La chaudière suit les besoins
climatiques ; la seconde année est plus douce. Les ratios et objectifs sont
calculés par le moteur réel, jamais injectés comme résultats préfabriqués.

Depuis la racine du projet, après démarrage de QuestDB :

```powershell
node examples/demo/scripts/seed-boiler-demo.cjs --dry-run
node examples/demo/scripts/seed-boiler-demo.cjs
```

Le générateur déterministe `examples/demo/scripts/boiler-demo.cjs` fournit **35 042
relevés horaires**, sur deux séries isolées :
`boiler_demo.values.energy_index` et `boiler_demo.values.temperature`, du
**1er octobre 2024 à 00:00 UTC au 1er octobre 2026 à 00:00 UTC** (bornes incluses).
Le script utilise l'API HTTP ILP de QuestDB configurée sur le serveur, écrit par
lots et vérifie les nombres de points ainsi que les bornes après chargement.
Il sait reprendre un chargement interrompu et ne réécrit pas un préfixe déjà
chargé ; une incohérence est signalée, sans suppression ni écrasement.
Il ne modifie ni les autres séries, ni les configurations.

Pour les essais :

| Période UTC | Ratio chaudière | Cible fixe | Cible N−1 à −5 % |
| --- | --- | --- | --- |
| Janvier 2026 | 92 kWh/DJU | 100 : atteint | 95 : atteint |
| Février 2026 | 102,9 kWh/DJU | 100 : non atteint | 99,75 : non atteint |

Ouvrir la courbe du **1er octobre 2025 au 1er octobre 2026** pour comparer les deux
modes. La cible historique est atteinte six mois sur douze. Sur la première année,
la référence historique manque volontairement ; la cible fixe reste disponible.
Une sous-période de mois permet de vérifier le statut incomplet et l'absence
de cible tracée pour ce fragment. Les champs de date de l'interface suivent
l'heure locale du navigateur ; les dates ci-dessus sont en UTC.

La conservation effective de QuestDB doit couvrir ces deux ans ; le script
ne modifie pas la politique de rétention. Les déclarations de contexte sont dans
`project/templates/BoilerDemoValues.is` et `project/global/boiler_demo.is`.

## Essai avec QuestDB

Le projet contient un jeu isolé : `project/templates/KpiDemoValues.is`,
`project/global/kpi_demo.is`, `project/config/kpis.json` et
`project/data/kpi-demo.json`. Les configurations énergie existantes sont enrichies
de quatre niveaux (1 et 2 de T30 et T31), de nouveaux usages et de 19 compteurs,
sans supprimer les trois compteurs d'origine. Les données sont synthétiques mais
réellement enregistrées dans QuestDB ; les KPI lisent les compteurs configurés,
pas des résultats préfabriqués dans l'interface.

1. Démarrer QuestDB et vérifier `config/historian_config.json`.
2. Depuis la racine du workspace, lancer `node project/scripts/seed-kpi-demo.cjs --year`.
3. Lancer l’application.
4. Ouvrir Energy Manager, panneau KPI, période personnalisée.
5. Choisir du **11 octobre 2026 à 00:00 UTC au 12 octobre 2026 à 00:00 UTC**.
   Les champs de date de l'interface utilisent l'heure locale du navigateur.
6. Calculer et vérifier les résultats ci-dessous.

Le script utilise l'API HTTP ILP de QuestDB et sa configuration existante. Il ajoute
175 220 relevés horaires sur 20 séries annuelles, uniquement sur `kpi_demo.annuel.*`.
Les 500 relevés de la journée initiale sous `kpi_demo.mesures.*` sont conservés.
Le mode sans `--year` recharge seulement cette journée initiale. Un second
lancement ne réécrit pas les séries déjà présentes et ajoute seulement celles qui
manquent ; aucun autre historique n'est supprimé ou modifié.

### Année complète

Les compteurs et les KPI sont reliés aux séries annuelles : sélectionner du
**12 octobre 2025 à 00:00 UTC au 12 octobre 2026 à 00:00 UTC**, ou une sous-période
pour comparer les saisons, mois, semaines et jours. L'API utilise les bornes
`from=1760227200000&to=1791763200000` pour l'année complète.

Le profil combine chauffage saisonnier, éclairage et production en heures ouvrées,
activité réduite la nuit et le week-end, température extérieure et consommation d'eau.
Les index sont croissants et les parents suivent la somme de leurs sous-compteurs.
La journée du 11 octobre conserve les consommations de l’exemple ci-dessous.

| Compteur général | Consommation annuelle |
| --- | --- |
| T30 niveaux 1-2 | 166 520,07 kWh |
| T31 niveaux 1-2 | 222 937,94 kWh |
| Ensemble des nouveaux niveaux | 389 458,01 kWh |

Le profil est décrit dans `project/data/kpi-demo-year.json`, généré par le module
`project/scripts/kpi-demo-year.cjs` et écrit par lots de 5 000 relevés. Les valeurs
DSL de `kpi_demo.annuel` correspondent aux index finaux pour éviter un faux retour à
zéro à la reprise de l'enregistrement. La rétention serveur reste de 365 jours :
les premières données de cet intervalle fixe pourront naturellement expirer ensuite.

Les nouveaux compteurs généraux T30/T31 couvrent seulement les niveaux 1 et 2 du
jeu d'essai, pas les compteurs de niveau 0 déjà présents. Les sous-compteurs
éclairage et CVC portent aussi l'usage Électricité, ce qui permet au mécanisme
existant de les exclure du total électrique de leur parent. Le compteur de contrôle
par puissance est classé dans un usage séparé pour ne pas doubler l'énergie mesurée.

| Bâtiment / niveau | Général | Éclairage | CVC |
| --- | --- | --- | --- |
| T30 niveau 1 | 240 kWh | 96 kWh | 144 kWh |
| T30 niveau 2 | 480 kWh | 192 kWh | 288 kWh |
| T30 niveaux 1-2 | 720 kWh | 288 kWh | 432 kWh |
| T31 niveau 1 | 360 kWh | 120 kWh | 240 kWh |
| T31 niveau 2 | 600 kWh | 240 kWh | 360 kWh |
| T31 niveaux 1-2 | 960 kWh | 360 kWh | 600 kWh |

Les compteurs eau et production mesurent respectivement 360 L et 120 pièces dans
T30, 960 L et 240 pièces dans T31. L'historique peut être consulté depuis les
compteurs dans l'Energy Manager, indépendamment du panneau KPI.

| KPI | Résultat attendu |
| --- | --- |
| Consommation | 240 kWh |
| Énergie par pièce | 2 kWh/pièce |
| Eau par pièce | 3 L/pièce |
| Coût énergétique par pièce | 0,60 €/pièce |
| Degrés-jours intégrés, base 18 | 8 °C·jour |
| Énergie par degré-jour | 30 kWh/(°C·jour) |
| Énergie par intégration de puissance | 240 kWh |
| Division par zéro | Indisponible, avec erreur |
| T30 niveaux 1-2 | 720 kWh |
| T31 niveaux 1-2 | 960 kWh |
| T30 énergie par pièce | 6 kWh/pièce |
| T31 énergie par pièce | 4 kWh/pièce |
| Total T30 + T31 niveaux 1-2 | 1 680 kWh |
| Part du niveau 1 dans T30 | 33,3333 % |
| T30 niveau 1 chauffage / 600 m² | 0,24 kWh/m² |

Les valeurs présentes dans le contexte DSL correspondent à la fin du jeu d'essai.
Les nouveaux compteurs provisionnent leurs abonnements périodiques via le mécanisme
énergie existant au redémarrage de l'application. Leurs valeurs DSL restent fixes
après le jeu d'essai : elles n'émulent pas une production en marche. Les sources
libres, comme la température de l'exemple, doivent être abonnées explicitement
dans la configuration Historian pour une utilisation réelle.

## Parc électrique de 856 compteurs

La table des compteurs dispose de filtres cumulables : recherche dans le nom et le
chemin contexte, localisation (avec ses descendants), usage, état activé/désactivé
et compteur général/sous-compteur. Le sélecteur de localisation présente des branches
dépliables ; chaque usage affiche sa couleur à côté de son nom, dans les choix et
dans la sélection courante. Le nombre visible est affiché et une commande
réinitialise la sélection. Les critères sont conservés lors des rafraîchissements
et modifications de compteurs, sans masquer les actions sur les lignes visibles.

`node project/scripts/seed-energy-demo.cjs --expand` conserve les 300 compteurs du
premier parc et ajoute 556 compteurs TD. T30 et T31 gagnent les niveaux S1, 3 et 4 ;
T32 reprend les six niveaux (S1, 0, 1, 2, 3 et 4). Chaque bâtiment compte 56 TD et
278 compteurs TD, soit 168 TD et 834 compteurs TD, plus les 22 autres compteurs
précédents : **856 compteurs**. La hiérarchie reste bâtiment → niveau → général TD
→ éclairage, prises de courant et un ou deux départs CVC. Les identifiants,
localisations et historiques des 56 premiers TD sont conservés.
Tous les nouveaux compteurs sont électriques en kWh ; les généraux égalent la somme
de leurs départs. Le chauffage suit les saisons, les prises et l'éclairage les horaires
ouvrés, et le second départ CVC simule notamment la climatisation.

La période reste du 12 octobre 2025 au 12 octobre 2026 UTC, avec 8 761 points par
compteur TD : **7 306 674 relevés** au total, isolés sous `energy_demo.*`.
L'extension ajoute **4 871 116 relevés** sans réécrire les 2 435 558 relevés du
premier parc. Les généraux des 56 premiers TD conservent leurs consommations
annuelles de **4 143 251,45 kWh**.
Les trois compteurs d'origine et leurs historiques ne sont pas réensemencés.

`--expand --dry-run` affiche le parc étendu sans écriture. Une fois le parc étendu,
le chargeur le reconnaît également sans `--expand`, pour ne pas revenir à 300
compteurs. Il écrit par lots de 5 000
points et ne remplace pas les relevés existants. Il reprend les séries interrompues
quand leur historique constitue un préfixe horaire continu, puis contrôle les comptages,
dates et configurations avant de les mettre à jour. QuestDB peut rendre les derniers
lots visibles avec un décalage : si le contrôle final échoue immédiatement après l'écriture,
relancer le script ; les points déjà présents seront ignorés.

`project/data/energy-demo-fleet.json` donne les index et consommations attendus.
`EnergyDemoTd.is` et le global généré `energy_demo.is` initialisent les index de fin
d'année. Un redémarrage charge les nouvelles instances et leurs abonnements.
Les valeurs restent fixes ensuite ; la rétention de 365 jours s'applique toujours.

## API et droits

- `GET /api/kpi/config` : configuration.
- `PUT /api/kpi/config` : validation et sauvegarde complète.
- `GET /api/kpi/evaluate?from=1791676800000&to=1791763200000` : calcul enregistré.
- `POST /api/kpi/evaluate?from=...&to=...` : aperçu d'une configuration JSON non sauvegardée.

Les dates API sont en millisecondes depuis l'époque Unix. La réponse contient
`results` et `coverage`. Toutes les dépendances utilisent la même période demandée.

Le module `energy_manager` doit être activé. La lecture demande `energy.view`,
la sauvegarde `energy.edit_meters`. Une configuration contenant des chemins libres
demande aussi `context.read_variables`. Le droit `energy.view_public` seul n'ouvre
pas l'accès à ces KPI génériques.

## API de consultation et de courbes

`GET /api/kpi/public?from=...&to=...` accepte `energy.view_public` ou `energy.view`.
Les bornes sont en millisecondes. La réponse contient les catégories, noms, unités et
valeurs, ainsi qu'un indicateur de couverture partielle. Elle n'expose aucune formule,
source, chemin Historian ou erreur interne. Une valeur indisponible est `null`.
Cet endpoint calcule exclusivement la configuration enregistrée sur le serveur ; il
n'accepte ni aperçu ni modification. Les droits des API de configuration et d'édition
restent inchangés.

L'API de tendance ajoute `objective`, contenant `definition`, `samples` et
`comparisons` (cible, référence, écarts et statut par intervalle). Les évaluations
de cartes ajoutent `results[].objective`. Ces champs sont absents des résultats
sans objectif.

API de lecture, avec `energy.view` ou `energy.view_public` :

- `GET /api/kpi/trend-tags` : catalogue de noms, unites, categories, periodicites
  et fuseaux, sans formules ni chemins des sources.
- `GET /api/kpi/{id}/trend?from=MS&to=MS` : `samples` au format `[timestamp, value]`,
  `provisional` (dates des intervalles partiels), unite, periodicite et fuseau.
- `GET /api/energy/meters/{id}/period-samples?from=MS&to=MS&calculation_period=monthly&timezone=Europe/Paris`
  : consommation sur les memes intervalles calendaires.

