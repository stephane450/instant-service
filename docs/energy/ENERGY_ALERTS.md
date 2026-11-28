# alertes et notifications Energy

Les alertes permettent de surveiller les consommations et les anomalies des
compteurs. Leur historique et leur journal restent disponibles après un redémarrage.

Une **règle** décrit une condition à surveiller. Une **occurrence** est un épisode
déclenché par cette règle. Plusieurs dépassements successifs peuvent donc produire
plusieurs occurrences, chacune avec son acquittement et son journal.

## Choisir la surveillance adaptée

| Je veux détecter… | Grandeur | Exemple |
| --- | --- | --- |
| Un débit d'eau anormal | Débit moyen | Plus de 100 L/h sur les 30 dernières minutes. |
| Un écart entre général et sous-comptage | Débit non comptabilisé | Plus de 2 kWh/h non expliqués par les enfants directs. |
| Une quantité excessive | Consommation | Plus de 10 L depuis minuit. |
| Une activité insuffisante en fin de journée | Consommation, minimum journalier | Moins de 10 L, contrôle à partir de 18 h. |
| Une remise à zéro ou un index suspect | Baisse d'index | Toute baisse, ou seulement une baisse supérieure à une tolérance. |

Les règles nécessitent un compteur mesuré, cumulatif ou de puissance. Le mode
estimé n'est pas pris en charge. Pour préparer les sources, consultez le
[guide des compteurs, usages et localisations](ENERGY_METERS.md).

## Créer une première alerte

Exemple : surveiller un compteur d'eau en litres et signaler un débit moyen
supérieur à 100 L/h sur 30 minutes, pendant au moins 5 minutes.

1. Ouvrez le compteur dans **Compteurs**, puis sa section **Règles d'alerte**.
2. Ajoutez une règle nommée **Débit d'eau élevé** et activez-la.
3. Choisissez **Débit moyen**, une comparaison de maximum et le seuil `100`.
4. Choisissez une fenêtre glissante de **30 minutes** et un maintien de **5 minutes**.
5. Pour éviter les oscillations, définissez un seuil de réarmement de `80` L/h.
6. Configurez, si nécessaire, un délai entre déclenchements de **15 minutes**.
7. Enregistrez le compteur. Vérifiez que l'historique couvre la fenêtre et que
   l'évaluateur dispose de données récentes.

La règle ne compare pas le dernier index à 100 : elle calcule une consommation
sur 30 minutes, puis la rapporte à une heure. Une consommation de 60 L sur cette
fenêtre donne **120 L/h**.

## Notifications dans l'application

Le signalement Energy est consultable dans l'onglet **Alertes** et dans la
synthèse de la vue occupant. Le module conserve les épisodes côté serveur, même
si aucun navigateur n'est ouvert. Une occurrence n'est pas une notification
éphémère : elle reste consultable dans l'historique.

L'onglet Alertes se rafraîchit automatiquement toutes les **30 secondes** lorsqu'il
est actif ; une actualisation manuelle permet de relire les données. L'évaluation
côté serveur suit elle aussi un cycle de 30 secondes. Le délai d'affichage dépend
donc de la collecte, de la disponibilité des points dans QuestDB, du cycle
d'évaluation et du rafraîchissement de la page ; le maintien s'ajoute à ces délais.

## Consulter les alertes

Dans Energy Manager, ouvrez l’onglet **Alertes**. Le choix **Afficher** propose :

- **En cours** : les anomalies encore actives ;
- **À acquitter** : les occurrences dont la prise en compte reste à confirmer ;
- **Historique** : les occurrences conservées, y compris celles terminées.

Filtrez par nom de compteur et par dates, puis actualisez la liste. Les dates
portent sur le déclenchement. Utilisez les commandes de pagination pour parcourir
les résultats. Chaque ligne indique le compteur, la règle, la valeur déclenchante,
la condition et l’état d’acquittement. Ouvrez le détail pour consulter le journal.

Dans la vue occupant, la synthèse au-dessus des consommations permet d’ouvrir
une liste **En cours** ou **Historique**. Vous pouvez consulter les 30 derniers
jours, les 90 derniers jours ou toute la période, par pages de 30 occurrences.
Cette vue permet la consultation ; l’acquittement se fait dans Energy Manager.

## Configurer une règle

Dans l’onglet **Compteurs**, ouvrez l’éditeur du compteur et la section
**Règles d’alerte**. Choisissez la grandeur à surveiller, le seuil et les réglages
de période et de temporisation, puis enregistrez le compteur.

| Grandeur surveillée | Signification | Unité du seuil |
| --- | --- | --- |
| Débit moyen | Consommation moyenne par heure sur une fenêtre glissante. | Unité du compteur par heure. |
| Débit non comptabilisé | Débit du parent moins celui de ses sous-compteurs directs. | Unité du compteur par heure. |
| Consommation | Quantité consommée sur une fenêtre glissante ou depuis le début de la journée. | Unité du compteur. |
| Baisse d’index | Diminution entre deux index cumulatifs successifs, en tenant compte du facteur du compteur. | Unité du compteur. |

Pour un maximum, l’alerte se déclenche strictement au-dessus du seuil ; pour un
minimum, strictement en dessous. La durée de maintien impose que la condition
reste vérifiée sans interruption avant le déclenchement. Une valeur normale ou
des données insuffisantes remettent cette temporisation à zéro.

Le délai entre épisodes limite les nouveaux déclenchements après réarmement.
Le seuil de réarmement facultatif permet d’éviter des déclenchements répétés
lorsque la valeur oscille près du seuil : il détermine la valeur à atteindre pour
terminer l'épisode par un retour à la normale.

### Comprendre les seuils et les temporisations

| Réglage | Effet |
| --- | --- |
| Seuil de maximum | Déclenchement si `valeur > seuil`, jamais à égalité. |
| Seuil de minimum | Déclenchement si `valeur < seuil`, jamais à égalité. |
| Maintien | Durée de condition continue avant de créer une occurrence. |
| Réarmement d'un maximum | Retour à la normale si `valeur <= seuil de réarmement`. |
| Réarmement d'un minimum | Retour à la normale si `valeur >= seuil de réarmement`. |
| Délai entre déclenchements | Intervalle minimal depuis le déclenchement précédent. |

Sans seuil de réarmement distinct, le seuil de déclenchement sert aussi au retour
à la normale. Pour un maximum, le seuil de réarmement doit être inférieur ou égal
au seuil principal ; pour un minimum, supérieur ou égal. Les seuils sont finis,
positifs ou nuls.

**Comprendre le calcul — hystérésis.** Avec un maximum de 100 et un réarmement à 80,
une alerte active reste ouverte à 90 ; elle se termine à 80 ou moins. Le maintien
ne s'applique pas au retour à la normale. Il est mesuré sur les dates des
observations historiques, et non sur le temps passé à laisser la page ouverte.

Le délai entre déclenchements ne prolonge pas une occurrence et ne remplace pas
le maintien. Avec un déclenchement à 10 h et un délai de 15 minutes, une nouvelle
occurrence ne peut pas être créée avant 10 h 15, même si l'épisode précédent s'est
terminé à 10 h 02. Si les 15 minutes sont déjà écoulées au retour à la normale,
aucune attente supplémentaire n'est ajoutée à ce titre.

### Comment les valeurs sont calculées

**Comprendre le calcul.** La consommation est le delta pondéré d'un index cumulatif,
ou l'intégrale trapézoïdale d'une puissance. Le débit moyen vaut :

```text
débit_par_heure = consommation_sur_la_fenêtre / durée_de_la_fenêtre_en_heures
débit_non_comptabilisé = débit_parent - somme(débits_des_enfants_directs_activés)
baisse_index = (index_précédent - index_suivant) × coefficient_du_compteur
```

Le débit non comptabilisé exige au moins un enfant direct actif, des unités
identiques et des fenêtres couvertes pour tous les participants. Les usages ne
filtrent pas ces enfants. Les petits-enfants ne sont pas soustraits une seconde fois.
Un résultat négatif peut révéler un sous-comptage supérieur au parent.

Les unités des règles reprennent le libellé du compteur, avec `/h` pour les
débits. Aucune conversion physique n'est déduite de ce texte. Pour une puissance,
vérifiez que les points bruts sont en kW et que les seuils correspondent à
l'énergie intégrée ou à son débit horaire, et non à une comparaison directe du
dernier point de puissance.

### Choisir la période et l’unité

Une fenêtre glissante surveille une durée précédant chaque évaluation, par exemple
les dernières 24 heures. Une journée civile commence à minuit dans le fuseau choisi
et peut durer 23 ou 25 heures lors des changements d’heure.

La journée civile est disponible uniquement pour la grandeur **Consommation**.
Une fenêtre glissante doit couvrir au moins deux fois la cadence d'échantillonnage
configurée du compteur. Avec une cadence de 60 secondes, sa durée minimale est
120 secondes ; cela ne garantit pas que les mesures seront réellement disponibles.

Pour une règle journalière, l’heure de début de contrôle est une heure locale.
Pour surveiller un minimum quotidien, choisissez par exemple 18 h afin de ne pas
signaler un manque de consommation dès le début de la journée. Une heure inexistante
au changement d’heure est décalée à la première minute locale valide ; une heure
présente deux fois utilise sa première occurrence.

Le maintien doit pouvoir se terminer avant la fin de la journée selon les
réglages de contrôle. Avant l'heure choisie, aucune condition journalière n'est
évaluée ; la quantité comparée après cette heure reste celle depuis minuit.

Exemple : sur un compteur en litres, surveillez une consommation supérieure à
10 L depuis le début de la journée, maintenue une minute. Pour le même seuil sur
un compteur en mètres cubes, saisissez 0,01 m³ : il n’y a pas de conversion implicite.

### Surveiller une baisse d’index

Ce type de règle est réservé aux compteurs cumulatifs. La baisse est signalée
immédiatement, sans durée de maintien ni seuil de réarmement. Un seuil nul signale
toute baisse ; un seuil positif tolère les baisses inférieures ou égales à ce seuil.

La reprise de croissance ne termine pas l’incident. Après contrôle du compteur,
validez explicitement le nouvel index observé depuis l’action proposée sur
l’incident actif. Vous pouvez ajouter un commentaire. Cette validation clôture
l’incident et figure dans le journal ; elle ne remplace pas l’acquittement.

## Acquitter et comprendre l’état d’une alerte

Ouvrez le détail d’une occurrence, ajoutez éventuellement un commentaire
(2 000 caractères maximum), puis cliquez sur **Acquitter**. Votre compte est
associé à cette prise en compte. Un acquittement déjà enregistré conserve son
auteur et son commentaire initial.

L’acquittement confirme la prise en compte de l’alerte. Une anomalie en cours reste
active après acquittement. À l’inverse, un retour à la normale termine une occurrence
même si elle n’a pas encore été acquittée. Un nouveau dépassement crée une nouvelle
occurrence, à acquitter séparément.

| État | Sens | Action habituelle |
| --- | --- | --- |
| Active, non acquittée | Anomalie en cours, prise en compte non confirmée. | Contrôler puis acquitter. |
| Active, acquittée | Anomalie toujours présente, prise en compte confirmée. | Poursuivre le traitement. |
| Terminée, non acquittée | Épisode terminé, prise en compte encore attendue. | Examiner puis acquitter. |
| Terminée, acquittée | Épisode terminé et pris en compte. | Consulter le journal si nécessaire. |

Pour une baisse d'index, **Valider le nouvel index** clôture l'incident ;
**Acquitter** confirme sa prise en compte. Les deux actions sont indépendantes.

L’historique conserve les noms, paramètres, valeur et unité au déclenchement.
L’heure de déclenchement correspond à la mesure qui satisfait la temporisation ;
l’heure de détection correspond à sa prise en compte par le serveur. Le journal
retrace le déclenchement, le retour à la normale, l’acquittement et la clôture.

Modifier ou désactiver une règle, changer sa source ou modifier un sous-compteur
participant au calcul du débit non comptabilisé peut terminer l’épisode ouvert.
Le motif est distinct d’un retour à la normale. Les occurrences historiques restent
conservées. Une alerte journalière se termine à la fin de sa journée, même si sa
condition n’est pas revenue à la normale.

## Droits nécessaires

La consultation détaillée nécessite l’accès Energy. L’acquittement et la validation
d’un nouvel index nécessitent aussi le droit d’acquittement des alertes. La
configuration des règles nécessite le droit de modification des compteurs.
Si une action manque, demandez à votre administrateur de vérifier votre profil
dans **Droits & Utilisateurs**. Les droits d’acquittement doivent être attribués
explicitement aux profils existants.

| Action | Droits |
| --- | --- |
| Historique détaillé, journal et santé | `energy.view` |
| Synthèse et historique occupant | `energy.view` ou `energy.view_public` |
| Acquitter ou valider un nouvel index | `energy.view` et `energy.acknowledge_alerts` |
| Configurer les règles sur un compteur | `energy.edit_meters` |

La vue occupant ne montre ni les commentaires, ni l’identité des opérateurs,
ni le journal privé des occurrences.

## Données manquantes et interruptions

Si l’historisation est désactivée, le panneau indique que l’évaluation des alertes
est désactivée ; l’historique et le journal restent consultables.

Après une interruption, les mesures encore disponibles permettent de retrouver
les épisodes intermédiaires. Les données déjà supprimées par la rétention ne
peuvent pas être reconstituées. Un rattrapage trop important est signalé comme
indisponible. Des données insuffisantes interrompent la temporisation de
déclenchement, mais ne terminent pas une alerte déjà active.

**Comprendre le calcul.** Les calculs de fenêtres utilisent des bornes exactes ou
interpolées entre des points valides, sans extrapolation. Ils refusent une baisse
d'index dans la fenêtre, même si le calcul de consommation général sait traiter
une remise à zéro. Une alerte de baisse d'index est donc utile en complément.

Les points non numériques, non finis ou de qualité autre que Good sont écartés.
Un intervalle entre points valides supérieur à deux fois la cadence retenue,
ou un dernier point trop ancien selon cette même limite, rend les données
inexploitables. Pour un chemin partagé, la cadence retenue est la plus lente
des compteurs activés qui l'utilisent. Ce contrôle de lacunes est plus strict
que l'intégration générique d'une source Historian de KPI.

Les fenêtres glissantes sont rejouées par pas de 30 secondes jusqu'à la dernière
mesure commune aux participants. La lecture est limitée à moins de 100 000 points
par participant et le rejeu glissant à 100 000 observations. Atteindre ces limites
signale une indisponibilité ; le système ne transforme pas ce cas en consommation nulle.

Si le registre est indisponible, consultez le message affiché et contactez
l’administrateur si le problème persiste.

## Conserver l’historique

Les alertes et leur suivi restent consultables dans l’historique. Demander à l’administrateur de prévoir les sauvegardes des mesures, des règles et de cet historique.

## Diagnostic et vérification d'une règle

| Symptôme | Vérification |
| --- | --- |
| Pas de déclenchement | Compteur et règle activés, sens de comparaison, unité, maintien et délai entre déclenchements. |
| Règle sans données | Chemin, Historian, fraîcheur, cadence, couverture et éventuelle baisse d'index. |
| Débit non comptabilisé indisponible | Enfants directs actifs, unités identiques et données disponibles pour chacun. |
| Alerte toujours active après acquittement | L'acquittement ne clôture pas l'anomalie ; vérifier le seuil de réarmement. |
| Baisse d'index toujours active après reprise | Contrôler puis valider explicitement le nouvel index. |
| Date de déclenchement antérieure à la détection | Épisode retrouvé par rejeu historique après une interruption. |
| Aucun e-mail reçu | Le module fournit actuellement un signalement dans l'IHM, sans envoi e-mail intégré. |

Pour vérifier une règle, utilisez un compteur de démonstration avec une série
maîtrisée. Contrôlez successivement un dépassement trop bref, un dépassement
maintenu, l'acquittement pendant l'épisode, puis le retour au seuil de réarmement.
Vérifiez les dates et transitions dans le journal. Pour une règle journalière,
contrôlez aussi l'heure locale de début de surveillance et la clôture en fin de journée.
