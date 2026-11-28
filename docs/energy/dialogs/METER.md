# Créer ou modifier un compteur

Ce dialogue définit la mesure d’un compteur et son classement. Il sert aussi
à modifier un compteur existant ; vérifier alors les valeurs déjà renseignées.

## Identifier et classer le compteur

| Champ | Utilisation |
| --- | --- |
| Nom | Un nom reconnaissable, par exemple « Électricité bâtiment A ». |
| Description | Des précisions utiles à l’équipe : équipement, périmètre ou particularités. |
| Unité du résultat | L’unité de consommation affichée : kWh, m³, L… |
| Usages | Sélectionner au moins un usage. |
| Localisation | Choisir le lieu, ou laisser sans localisation. |
| Compteur parent | Choisir le compteur qui englobe celui-ci, ou aucun pour une racine. |

Le parent de comptage et la localisation sont deux choix indépendants.
Ne pas placer un compteur sous lui-même ou sous l’un de ses descendants.

## Choisir le mode de mesure

| Mode | Quand l’utiliser ? | Réglages à vérifier |
| --- | --- | --- |
| Index cumulatif | Le relevé augmente au fil de la consommation. | Source, chemin, poids d’une unité. |
| Puissance ou débit à intégrer | La mesure est une puissance ou un débit instantané. | Unité mesurée, unité du résultat, facteur proposé. |
| Consommation par période | Chaque relevé représente le total d’un jour, mois ou an. | Période couverte et fuseau horaire. |
| Estimé | Préparer un compteur sans mesure. | La formule d’estimation n’est pas évaluée dans cette version. |

Pour une consommation par période, fournir une quantité par période dans les relevés
ou par une série existante. La valeur représente toute la période ; elle n’est
pas répartie automatiquement sur des périodes plus fines.

## Choisir la source et les unités

**Collecter depuis le contexte** : renseigner le chemin de la variable existante
et la cadence de collecte en secondes. Demander le chemin à l’administrateur
si vous ne le connaissez pas.

**Utiliser une série QuestDB existante** : renseigner le chemin exact de la série
déjà alimentée. Ce choix ne crée pas de collecte supplémentaire.

Pour un index cumulatif, un poids de **1** conserve l’unité des relevés.
Pour des impulsions, saisir la quantité représentée par une impulsion.

Pour une puissance ou un débit, vérifier le facteur proposé après avoir choisi
les deux unités. Exemple : une mesure en kW peut produire une consommation en kWh.
Ne remplacer le facteur que si vous connaissez la conversion attendue. Pour une
unité hors catalogue, renseigner la quantité produite par une valeur mesurée de
1 pendant une heure.

## Alertes et activation

Les règles d’alerte surveillent ce compteur. Vérifier pour chaque règle les
seuils, la période et l’unité. **Activé** permet d’inclure le compteur dans les
vues habituelles ; désactiver ne supprime pas ses relevés.

## Valider une création ou une modification

Cliquer sur **Enregistrer**. En cas de refus, vérifier le nom, l’unité, les usages,
le chemin requis par le mode de mesure et les valeurs signalées.
**Annuler** abandonne les changements du dialogue.

Modifier une unité ou un mode change la lecture des résultats : vérifier ensuite
une période connue. L’enregistrement du compteur ne réécrit pas ses relevés bruts.
