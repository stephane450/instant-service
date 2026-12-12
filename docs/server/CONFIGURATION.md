# Configurer le serveur

Le [journal du serveur](JOURNALISATION.md) enregistre les démarrages et les événements de connexion dans un fichier quotidien `log/instant-service-AAAA-MM-JJ.log` (date UTC).

Les configurations principales sont réparties dans `server_config.json`,
`opcua_server_config.json`, `ai_config.json` et `historian_config.json`.

### Interface d’administration

Lorsque le module `admin` est activé, **Administration → Configuration des serveurs**
(`/admin/configuration.html`) permet de modifier graphiquement les paramètres web,
OPC UA, IA et d’historisation. Les modifications sont appliquées au prochain démarrage du service.
L’interface présente les valeurs enregistrées sur disque, pas un état de la
configuration en cours d’exécution.

Exception : dans **Protection des connexions**, `security.persistent_login_max_duration_hours`
est appliqué dès l'enregistrement. Cette limite absolue vaut 168 heures par défaut
(7 jours), entre 1 et 8760 heures. Sa réduction raccourcit les connexions persistantes
existantes ; son augmentation ne les prolonge pas. L'activité ne repousse jamais
l'échéance initiale. Voir [Connexions persistantes](../internals/rights-and-auth.md#connexions-persistantes)
pour les droits, la révocation et les précautions d'utilisation.

La lecture **et** l’écriture exigent le droit `admin.manage_configuration`.
Le droit `admin.view` ne suffit pas. Pour un projet existant, un utilisateur
possédant `admin.manage_profiles` doit attribuer ce nouveau droit au profil voulu
via **Droits & Utilisateurs**. Les profils existants ne sont pas modifiés
automatiquement. Un nouveau profil d’administration créé lors de l’initialisation inclut ce
droit. Les droits sensibles tels que `security.persistent_login` restent à attribuer
explicitement et ne sont pas inclus dans le profil d'administration initial.

Chaque enregistrement valide les paramètres côté serveur, préserve les champs
inconnus et conserve une copie exacte de la version précédente dans
`<nom_du_fichier>.json.bak`, à côté du fichier actif.
Cette sauvegarde est remplacée à l’enregistrement suivant. Une modification
concurrente provoque un refus : rechargez le fichier avant de recommencer.
L’absence d’un fichier OPC UA, IA ou historien permet de partir des valeurs par
défaut, sans création avant le premier enregistrement.

L’onglet **Assistant IA** configure Ollama, les chemins de documents et de stockage,
le tokenizer, les formats (`pdf`, `txt`, `md`), le découpage en tokens et les réglages
de recherche documentaire, de connaissances et BM25. Les chemins sont enregistrés
tels que saisis ; leur adaptation au mode service reste effectuée au démarrage.

L’onglet **Historisation** configure QuestDB (ILP, PostgreSQL), le pool de
connexions, l’écriture et la rétention. Le champ `questdb.rest_url` reste conservé
dans le JSON mais n’est pas affiché dans le formulaire. Les politiques
d’enregistrement se déclarent sur les attributs avec
[`historized`](../language/TEMPLATES.md#historisation).

Les dossiers personnalisés OPC UA ne sont pas proposés dans l’interface. Leurs
valeurs existantes sont conservées lors des enregistrements. Les certificats et
clés restent gérés sur disque ; l’interface configure uniquement leurs chemins.
Les origines CORS explicites exigent des listes explicites de méthodes et
d’en-têtes, pour rester compatibles avec les cookies de session.

Après modification de l’adresse, du port ou des certificats, reconnectez-vous à
l’adresse HTTPS appropriée après redémarrage. Désactiver `modules.admin` retire
l’accès à l’administration au prochain démarrage ; sa réactivation nécessite
alors une modification manuelle de `server_config.json`.

### Configuration principale

Le serveur cherche `config/server_config.json` (ou `../config/server_config.json`
en mode service depuis `bin/`). Un fichier présent mais invalide ou illisible
interrompt le démarrage avec son chemin et la cause de l'erreur ; aucune
configuration par défaut ne le remplace. Seul un fichier absent est créé avec
les valeurs par défaut. Les erreurs de création interrompent aussi le démarrage.

Les URL affichées utilisent l'hôte et le port de cette configuration : `https://`
pour le serveur web et `wss://` pour WebSocket. Le certificat et la clé TLS sont
chargés avant l'initialisation des modules web.

Fichier :

```text
server_config.json
```

Exemple :

```json
{
  "server": {
    "host": "127.0.0.1",
    "port": 3000,
    "execution_timeout_secs": 20,
    "max_view_size_mb": 32,
    "max_dxf_upload_mb": 256,
    "max_designer_proposal_mb": 20
  },
  "cors": {
    "allow_origin": "*",
    "allow_methods": "*",
    "allow_headers": "*"
  },
  "security": {
    "persistent_login_max_duration_hours": 168,
    "certificate_path": "own/web_cert.pem",
    "private_key_path": "private/web_key.pem",
    "login_rate_limit": {
      "enabled": true,
      "max_attempts": 5,
      "window_seconds": 300,
      "lockout_seconds": 900
    }
  },
  "modules": {
    "editor": true,
    "designer": true,
    "schedulers": true,
    "assistant": true,
    "admin": false,
    "acquisition": false,
    "runtime_debug_bar": true
  }
}
```

### Serveur

#### host

Adresse d'écoute du serveur.

Défaut :

```text
127.0.0.1
```

Pour écouter sur toutes les interfaces :

```text
0.0.0.0
```

#### port

Port TCP du serveur.

Défaut :

```text
3000
```

#### Délai d'exécution IS

Dans l’administration, ouvre **Serveur web → Langage IS**, ou renseigne
`server.execution_timeout_secs` dans `config/server_config.json`. La valeur est
un nombre entier de secondes strictement positif. Le réglage vaut **20** par
défaut et prend effet après redémarrage du service.

Par exemple, dans l’objet `server`, ajoute `"execution_timeout_secs": 60` pour
donner une minute à chaque exécution IS. Une tâche lancée par `spawn` n’a pas
d’échéance propre. L’attente d’un `join` partage l’échéance de l’appelant.
Les opérations qui attendent le contexte gardent leur propre délai de verrou
de 30 secondes.

#### Tailles d’envoi

Dans l’administration, ouvre **Serveur web → Tailles d’envoi**, ou renseigne
dans l’objet `server` :

- `max_view_size_mb` : taille maximale, en Mio, d’une vue enregistrée depuis le
  designer. **32** par défaut. Une vue qui intègre un fond de plan DXF pèse
  souvent plusieurs Mio ;
- `max_dxf_upload_mb` : taille maximale, en Mio, d’un fichier DXF envoyé à
  l’import de fond de plan. **256** par défaut ;
- `max_designer_proposal_mb` : taille maximale, en Mio, de la requête JSON de
  proposition de l’assistant du Designer, images et capture de revue comprises.
  **20** par défaut. Le Designer lit la limite active avant de joindre les images.

Ces valeurs sont des entiers strictement positifs et prennent effet après
redémarrage du service. Une requête plus grosse est refusée avec le statut 413.

### CORS

Les paramètres CORS sont :

* `allow_origin`
* `allow_methods`
* `allow_headers`

La valeur `*` autorise toutes les valeurs correspondantes.

Avec `allow_origin` = `*`, les requêtes cross-origin sont acceptées mais **sans** cookie de
session. Pour qu'un front hébergé sur une autre origine puisse s'authentifier, lister
explicitement ses origines (séparées par des virgules) : `allow_credentials` est alors
activé automatiquement.

Le WebSocket (`/ws`) n'est pas concerné par CORS : il n'accepte que les connexions dont
l'en-tête `Origin` désigne le serveur lui-même (protection contre le détournement de
WebSocket depuis un site tiers).

### Modules

Chaque module peut être activé ou désactivé indépendamment.

| Module           |  Défaut | Fonction                         |
| ---------------- | ------: | -------------------------------- |
| `editor`         |  `true` | Éditeur IS, hot reload, contexte |
| `designer`       |  `true` | Designer et runtime IHM          |
| `schedulers`     |  `true` | Planificateurs et StateScheduler |
| `assistant`      |  `true` | Assistant IA et RAG              |
| `admin`          | `false` | Administration et métriques      |
| `acquisition`    | `false` | Acquisition terrain (connexions/mappings Modbus, BACnet, ...) |
| `runtime_debug_bar` | `true` | Barre de debug du runtime viewer (erreurs WebSocket) |

Un module désactivé bloque son interface et ses routes HTTP.

L'activation d'un module ne donne aucun accès en soi : chaque fonctionnalité exige aussi un droit
accordé via les profils utilisateurs (`project/security/rights_config.json`, voir
[rights-and-auth.md](../internals/rights-and-auth.md)).

### Sécurité (TLS du serveur web)

Le serveur web est toujours servi en HTTPS. Les chemins du certificat et de la clé privée
sont relatifs au dossier `pki/` (même convention que `opcua_server_config.json`) :

| Champ                | Défaut                   | Fonction                              |
| -------------------- | ------------------------ | ------------------------------------- |
| `certificate_path`   | `own/web_cert.pem`       | Certificat du serveur web (PEM).      |
| `private_key_path`   | `private/web_key.pem`    | Clé privée du serveur web (PEM).      |

Au démarrage, le serveur génère automatiquement un certificat HTTPS autosigné s’il est absent et conserve la clé existante si elle est utilisable. La génération est annoncée dans la console et le journal. Le certificat HTTPS et celui d’OPC UA utilisent des fichiers distincts. Pour utiliser un certificat fourni par votre organisation, renseignez les chemins de son certificat PEM et de la clé correspondante.

### Limitation des tentatives de connexion

La section `security.login_rate_limit` limite les tentatives répétées de connexion
et de vérification du code d’authentification à deux facteurs.

| Champ             | Défaut | Fonction                                                     |
| ----------------- | -----: | ------------------------------------------------------------ |
| `enabled`         | `true` | Active la limitation.                                        |
| `max_attempts`    |    `5` | Nombre d'échecs tolérés dans la fenêtre avant verrouillage.  |
| `window_seconds`  |  `300` | Fenêtre de comptage des échecs (secondes).                   |
| `lockout_seconds` |  `900` | Durée du verrouillage une fois le seuil atteint (secondes).  |

Fonctionnement :

* le compteur est tenu **par adresse IP cliente**, et non par utilisateur, pour qu'un tiers
  ne puisse pas verrouiller un compte (ex. `admin`) en échouant volontairement ;
* sont comptés comme échecs : identifiant inconnu, mot de passe invalide, compte inactif,
  défi MFA invalide ou expiré, code TOTP invalide ;
* une connexion réussie remet le compteur à zéro ;
* une adresse verrouillée reçoit `429 Too Many Requests` (« Trop de tentatives de
  connexion, réessayez dans N s »), avant toute vérification du mot de passe ;
* les compteurs sont conservés en mémoire : un redémarrage du service les réinitialise.

Derrière un reverse proxy, tous les clients apparaissent avec l'adresse du proxy : la
limitation s'applique alors globalement.

Si la section est absente, les valeurs par défaut s'appliquent. Les paramètres actifs sont
affichés dans la console au démarrage.

### Configuration IA

Fichier :

```text
config/ai_config.json
```

Configuration par défaut :

```json
{
  "enabled": true,
  "to_ingest_path": "documents/to_ingest",
  "indexed_path": "documents/indexed",
  "database_path": "data/ai/index.db",
  "ollama_url": "http://localhost:11434",
  "ollama_model": "qwen3:8b",
  "embedding_model": "nomic-embed-text:latest",
  "tokenizer_path": "data/ai/tokenizer.json",
  "chunk_size": 512,
  "chunk_overlap": 128,
  "supported_formats": [
    "pdf",
    "txt",
    "md"
  ],
  "top_k": 5,
  "ollama_timeout_secs": 30,
  "min_similarity": 0.60,
  "top_k_knowledge": 20,
  "min_similarity_knowledge": 0.50,
  "hybrid_search": true,
  "bm25_weight": 0.3,
  "bm25_k1": 1.2,
  "bm25_b": 0.75
}
```

### Modèle LLM

Le modèle de génération par défaut est :

```text
qwen3:8b
```

Il est exécuté via Ollama.

URL par défaut :

```text
http://localhost:11434
```

### Embeddings

Le modèle d'embedding par défaut est :

```text
nomic-embed-text:latest
```

Le tokenizer configuré doit être compatible avec le modèle utilisé.

### RAG

Les principaux paramètres sont :

| Paramètre                  | Défaut |
| --------------------------- | -----: |
| `top_k`                     |    `5` |
| `min_similarity`            | `0.60` |
| `top_k_knowledge`           |   `20` |
| `min_similarity_knowledge`  | `0.50` |
| `hybrid_search`             | `true` |
| `bm25_weight`               |  `0.3` |
| `bm25_k1`                   |  `1.2` |
| `bm25_b`                    | `0.75` |

La recherche hybride combine la recherche vectorielle et BM25.

Chaque connaissance de la base de connaissance est indexée comme un chunk unique et
condensé (titre + contenu), contrairement à un document classique découpé en plusieurs
chunks selon `chunk_size`/`chunk_overlap`. Un texte condensé produit généralement des
scores de similarité plus faibles et moins discriminants qu'un passage de document
détaillé : `top_k_knowledge` et `min_similarity_knowledge` permettent donc de calibrer
séparément la recherche sur la base de connaissance (filet plus large, seuil plus bas)
sans dégrader la précision de la recherche documentaire classique.

Selon le type de requête, ces paramètres s'appliquent ainsi :

- **RAG documentaire seul** : filtre par `min_similarity`, coupe à `top_k`.
- **Base de connaissance seule** : filtre par `min_similarity_knowledge`, coupe à
  `top_k_knowledge`.
- **Requête globale (RAG + base de connaissance combinés)** : chaque chunk est filtré
  par le seuil de sa propre source (`min_similarity` pour un chunk documentaire,
  `min_similarity_knowledge` pour un chunk de connaissance), puis la liste fusionnée et
  triée par score est coupée avec le `top_k` classique (pas de cumul des deux `top_k`).

Dans Instant Assistant, choisissez le mode avec le sélecteur **Documentaire /
Connaissances / Les deux** au-dessus du bouton d’envoi.

### Chunking

Les documents sont découpés en chunks selon :

```text
chunk_size = 512
chunk_overlap = 128
```

Les formats acceptés par défaut sont :

```text
pdf
txt
md
```

### Démarrage

Lancer l’exécutable InstantService depuis le dossier d’installation, ou démarrer le service Windows installé.

Les fichiers de configuration sont créés automatiquement s'ils n'existent pas.

Le serveur indique au démarrage :

* son adresse d'écoute ;
* l'état des modules ;
* les informations de démarrage nécessaires.

### Modification de configuration

Les modifications nécessitent un redémarrage du serveur, sauf la durée maximale
des connexions persistantes, appliquée dès l’enregistrement.

Les documents et topics de l'assistant sont gérés depuis l'interface d'administration lorsqu'elle est activée.

## Installation en tant que service Windows

Sur Windows, InstantService peut être installé comme service géré par le Service
Control Manager (SCM), avec démarrage automatique au boot, plutôt que lancé
manuellement en console.

Scripts fournis (racine du projet, ou `bin/` dans le package installeur) :

* `install-service.ps1` / `install-service.bat` : installation du service.
* `uninstall-service.ps1` / `uninstall-service.bat` : désinstallation du service.

Ces scripts nécessitent les droits administrateur et doivent être exécutés depuis le
dossier contenant `bin/` (avec `instant-service.exe`) et `config/` (avec
`server_config.json`).

### Paramètres de `install-service.ps1`

| Paramètre       | Défaut                                                | Rôle                                                    |
| --------------- | ------------------------------------------------------ | -------------------------------------------------------- |
| `-ServiceName`  | `InstantService`                                       | Nom interne du service (`sc.exe`, `Get-Service`, etc.)  |
| `-DisplayName`  | `Instant Service`                                      | Nom affiché dans la console des services Windows        |
| `-Description`  | `Serveur de services industriels avec IA et OPC UA`    | Description affichée dans les propriétés du service      |

Les trois paramètres sont optionnels : lancé sans aucun argument, le script installe le
service avec les valeurs par défaut ci-dessus (`InstantService` / `Instant Service` /
description par défaut). Ils ne sont utiles que pour personnaliser le nom ou installer
plusieurs instances côte à côte.

Exemples :

```powershell
# Installation avec les valeurs par défaut (InstantService)
.\install-service.ps1

# Personnalisation du nom et du nom affiché uniquement
.\install-service.ps1 -ServiceName "InstantServiceProd" -DisplayName "Instant Service (Prod)"

# Personnalisation complète des trois paramètres
.\install-service.ps1 -ServiceName "InstantServiceTest" -DisplayName "Instant Service (Test)" -Description "Instance de test"
```

`install-service.bat` relaie tous ses arguments (`%*`) vers `install-service.ps1` :

```bat
REM Valeurs par défaut, depuis l'explorateur ou une invite non-admin (élévation demandée)
install-service.bat

REM Avec paramètres, depuis une invite cmd.exe
install-service.bat -ServiceName "InstantServiceProd" -DisplayName "Instant Service (Prod)"
```

### Mode service

Le script d’installation configure automatiquement l’option `--service`.
Utilisez les scripts fournis pour installer le service, puis les commandes de
la section « Gestion et désinstallation du service » pour le piloter.

Ne passez pas `server_config.json` en argument de l’exécutable : l’argument
positionnel attend un fichier projet `.is`. La configuration serveur est lue
automatiquement dans le dossier `config/`.

### Autres paramètres de ligne de commande

En dehors du mode service, l'exécutable accepte :

| Argument       | Rôle                                                                                   |
| -------------- | --------------------------------------------------------------------------------------- |
| *(aucun)*      | Charge `project/context.is` par défaut                                                 |
| `<fichier.is>` | Argument positionnel : chemin du fichier projet IS à exécuter                            |
| `--debug-ast`  | Affiche l'AST du projet chargé, en plus de son exécution                                |
| `--server-only`| Démarre uniquement le serveur web, sans charger de fichier projet (contexte vide)        |
| `--service`    | *(Windows uniquement)* Bascule en mode service piloté par le SCM                        |

Un service Windows démarré sans `--server-only` ni fichier projet explicite charge donc
`project/context.is` par défaut, comme en mode console.

### Résilience et répertoire de travail

Le script configure également la description et le redémarrage automatique en cas
d'échec :

```text
sc.exe description <ServiceName> "<Description>"
sc.exe failure <ServiceName> reset= 86400 actions= restart/60000/restart/60000/restart/60000
```

Ce qui redémarre le service 60 secondes après un crash (jusqu'à 3 tentatives), avec
remise à zéro du compteur d'échecs après 24h (86400 s) de fonctionnement stable.

Les chemins relatifs de configuration et de projet sont résolus depuis le dossier
de l’exécutable, y compris en mode service. Vérifiez que le compte du service
possède les droits d’accès aux fichiers et dossiers utilisés.

### Gestion et désinstallation du service

```powershell
Get-Service InstantService       # Statut
Start-Service InstantService     # Démarrer
Stop-Service InstantService      # Arrêter
Restart-Service InstantService   # Redémarrer
```

`uninstall-service.ps1` accepte le même paramètre `-ServiceName` (défaut
`InstantService`), arrête le service s'il est en cours d'exécution puis le supprime via
`sc.exe delete`. Les fichiers de l'application ne sont pas supprimés. Comme pour
l'installation, ce paramètre est optionnel et n'est nécessaire que pour un service
installé sous un nom personnalisé.

Exemples :

```powershell
# Désinstalle le service par défaut (InstantService)
.\uninstall-service.ps1

# Désinstalle un service installé sous un nom personnalisé
.\uninstall-service.ps1 -ServiceName "InstantServiceProd"
```

```bat
REM Équivalent via le script batch
uninstall-service.bat
uninstall-service.bat -ServiceName "InstantServiceProd"
```
