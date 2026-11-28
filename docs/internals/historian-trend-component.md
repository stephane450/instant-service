# Composant de courbes historiques

La page `/trends/` consulte les historiques bruts de variables. Le mode generique necessite
`context.read_variables`. Les icones de courbe dans la grille des compteurs et la vue
occupant ouvrent `/trends/?meter=<id>`, avec selection automatique du compteur.
Depuis la vue occupant, `from` et `to` (millisecondes Unix) reprennent la periode affichee.

Ce mode compteur accepte `energy.view` ou `energy.view_public`, masque l'ajout de variables
arbitraires et utilise uniquement `/api/energy/meters/<id>/trend` et
`/api/energy/meters/<id>/samples?from=...&to=...`. La source est resolue cote serveur;
aucun chemin de contexte ni catalogue generique n'est expose. Les compteurs cumulatifs
appliquent leur `unit_per_count` a l'index. Les puissances et debits sont affiches
dans leur `input_unit` en mode mesure instantanee, sans integration. Les modes
consommation utilisent `consumption_unit` et `integration_factor`, fournis dans
les metadonnees du compteur, pour convertir l'integrale en heures. Par exemple,
`W` vers `kWh` utilise `0.001`, `L/min` vers `m³` utilise `0.06`.
Les compteurs estimes n'ont pas de courbe mesuree. Historian doit etre actif.

## Configurations personnelles de courbes

La barre « Configurations personnelles » de `/trends/` est aussi disponible dans
le volet embarque. « Enregistrer sous… » cree une configuration ou une copie ;
« Mettre a jour », « Renommer » et « Supprimer » agissent sur la configuration
ouverte. Le titre est limite a 120 caracteres. Les changements non enregistres
sont signales, avec confirmation avant de rappeler une autre configuration.
« Nouvelle configuration » quitte la sauvegarde ouverte sans la supprimer,
vide les courbes et retablit une periode glissante d'une heure. Les modifications
en cours doivent etre abandonnees explicitement. La selection, le lien URL vers
la sauvegarde et l'indicateur de modifications sont alors reinitialises.

Une configuration memorise jusqu'a huit courbes ordonnees, leurs couleurs, les
unites saisies pour les variables, le mode de mesure et la temporalite :

- **Periode glissante** : conserve une duree et recalcule les bornes jusqu'a
  maintenant a chaque rappel.
- **Dates fixes** : conserve exactement les deux horodatages affiches.

Les releves ne sont jamais sauvegardes avec la configuration. Les metadonnees
des compteurs et KPI sont relues depuis les catalogues autorises ; les unites,
coefficients et periodes de calcul de ces sources restent ceux du projet courant.
Une source absente ou inaccessible bloque le rappel avec un message explicite,
sans appliquer une selection partielle ni modifier la sauvegarde.

La base de configurations personnelles
`project/data/trends/configurations.sqlite`
est creee automatiquement ; elle doit etre incluse dans les sauvegardes du
projet, mais est exclue de Git car elle contient des preferences personnelles.
Chaque enregistrement appartient a l'utilisateur authentifie : il est
accessible depuis ses autres navigateurs, mais pas depuis un autre compte.
Il n'y a pas de partage entre utilisateurs dans cette premiere version.

API (session authentifiee et droit `context.read_variables`, `energy.view` ou
`energy.view_public` requis ; ces routes n'accordent aucun droit de lecture
supplementaire sur les mesures) :

- `GET /api/trends/configurations` : configurations de l'utilisateur courant.
- `POST /api/trends/configurations` : creation, reponse 201 avec un ID UUID.
- `PUT /api/trends/configurations/{id}` : remplacement de sa configuration.
- `DELETE /api/trends/configurations/{id}` : suppression, reponse 204.

Les mutations sur un ID appartenant a un autre utilisateur renvoient 404.
Le titre, la periode, le mode, les identifiants de sources et les couleurs
sont controles cote serveur. Une indisponibilite du stockage renvoie 503 et
est journalisee ; le dialogue reste ouvert si l'enregistrement echoue.
Le parametre URL `configuration=<id>` permet de rappeler sa configuration,
y compris lors du passage entre le mode variables et le mode Energy.

## Navigateur de tags

Le bouton **Parcourir les tags** propose recherche, branches
repliables et selection multiple, avec huit courbes maximum. Les selections utilisent
les IDs et non les noms, pour conserver les tags homonymes distincts.

En mode compteur, le catalogue `GET /api/energy/trend-tags` accepte `energy.view` ou
`energy.view_public`. Il retourne uniquement les compteurs mesures avec ID, nom, unite
et chemin de localisation; les lectures restent controlees par les endpoints Energy.
Le mode generique utilise `/api/historian/paths` et exige `context.read_variables`, comme
la lecture de chaque serie. Les droits existants sont globaux par action, pas par tag.
Aucune nouvelle gestion de droits individuels sur les tags n'est introduite ici.

Le catalogue est rechargé à chaque ouverture.

## Connexions QuestDB

Les courbes, les calculs Energy et les alertes nécessitent une connexion disponible à QuestDB. Une indisponibilité est signalée lors de la consultation.

Les réglages de QuestDB sont définis dans [la configuration Historian](../../config/historian_config.json).
Les règles d’enregistrement des variables sont déclarées dans les templates avec
[`historized`](../language/TEMPLATES.md#historisation).
Les champs omis utilisent les valeurs par defaut ci-dessous, y compris lorsqu'un ancien
JSON ne contient pas le bloc `questdb.pool`. Les changements prennent effet apres
redemarrage du serveur ; le fichier n'est pas recharge a chaque consultation.

| Champ | Defaut | Effet |
| --- | --- | --- |
| `questdb.pool.max_size` | `4` | Nombre maximal de connexions PostgreSQL par pool, partage entre courbes, Energy et alertes |
| `questdb.pool.connect_timeout_ms` | `5000` | Delai de connexion TCP PostgreSQL |
| `questdb.pool.wait_timeout_ms` | `5000` | Attente maximale d'une connexion disponible dans le pool |
| `questdb.pool.create_timeout_ms` | `5000` | Delai maximal de creation d'une connexion, incluant son initialisation PostgreSQL |
| `questdb.pool.recycle_timeout_ms` | `5000` | Delai maximal de recyclage d'une connexion existante |
| `writer.batch_size` | `1000` | Nombre maximal de points par lot automatique |
| `writer.flush_interval_ms` | `1000` | Intervalle entre les flushs automatiques |
| `writer.retry_attempts` | `3` | Nombre total de tentatives par lot, premiere tentative comprise |
| `writer.connect_timeout_ms` | `5000` | Delai de connexion TCP ILP, par adresse resolue |
| `writer.write_timeout_ms` | `5000` | Timeout des operations d'ecriture TCP ILP |
| `writer.retry_delay_ms` | `100` | Base du delai entre tentatives : base avant la deuxieme, deux fois la base avant la troisieme, etc. |

Les tailles, intervalles, nombres de tentatives et timeouts doivent etre strictement
positifs. `writer.retry_delay_ms` peut valoir zero pour supprimer l'attente entre les
tentatives. Une valeur invalide provoque une erreur de chargement ; au demarrage, le
serveur signale cette erreur et revient a la configuration par defaut, Historian desactive.
Les timeouts TCP ne limitent pas la resolution DNS ni la duree totale d'un lot.

En cas d’échec d’envoi, les points restent en attente en mémoire. Un arrêt du serveur peut perdre ces points non transmis.

ILP/TCP ne fournit pas d'accuse de reception par lot : une coupure pendant un envoi peut
laisser le resultat partiel inconnu. Le rejeu peut donc produire des doublons ; ce mecanisme
ne garantit pas une livraison exactement une fois, ni une persistance durable cote QuestDB
au seul retour d'un flush TCP. Le buffer en attente reste en memoire.

## API de lecture

- `GET /api/historian/paths` : chemins historiques et abonnements enregistres.
- `GET /api/historian/samples?path=...&from=...&to=...` : bornes Unix en millisecondes,
  reponse `{ path, samples: [[timestamp_ms, valeur_ou_null], ...] }`, ordre chronologique.
- Les valeurs non numeriques, non finies ou de qualite non Good sont representees par
  `null`. L'affichage ne pretend pas convertir les unites.
- Au-dela de 20 000 points, la requete est refusee (422), sans troncature silencieuse.
  Une periode plus courte est alors necessaire. Historian desactive renvoie 503.
