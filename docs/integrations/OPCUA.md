## Configuration du serveur OPC UA

> Note de documentation : cette documentation a été générée et retravaillée avec l’aide de l’IA avant sa validation finale et son commit.

Ce document explique comment configurer le serveur OPC UA d'InstantService afin d'exposer les variables du contexte à des clients OPC UA externes.

### Vue d'ensemble

Les types `IoInt`, `IoFloat`, `IoString` et `IoBool` exposent `.data`, `.quality`,
`.emission_time` et `.reception_time` via OPC UA, REST et WebSocket. Par exemple,
le NodeId OPC UA de `sensors.temperature.data` est `ns=<namespace>;s=sensors_temperature_data`.
La qualité et les deux horodatages sont en lecture seule. Les horodatages sont des
entiers 64 bits en OPC UA.

Le serveur OPC UA d'InstantService expose automatiquement les sections globales et leurs instances sous forme d'une hiérarchie OPC UA :

```text
Objects/
├── Section1/
│   ├── Instance1/
│   │   ├── attribut1
│   │   ├── attribut2
│   │   └── attribut3
│   └── Instance2/
│       ├── attribut1
│       └── attribut2
└── Section2/
    └── Instance3/
        └── attribut1
```

Les clients OPC UA tels que UAExpert ou Prosys peuvent parcourir les variables exposées et les lire.

Les nœuds sont exposés comme variables OPC UA ; leur écriture est soumise aux
autorisations décrites dans la section [Sécurité](#sécurité).

---

### Configuration

**Fichier :** `config/opcua_server_config.json`

#### Structure

```json
{
  "enabled": true,
  "endpoint": "opc.tcp://127.0.0.1:4840",
  "expose_all_variables": true,
  "namespace_uri": "urn:instantservice:context",
  "security": {
    "allow_anonymous": false,
    "anonymous_write": false,
    "certificate_path": "own/cert.der",
    "mode": "SignAndEncrypt",
    "policy": "Basic256Sha256",
    "private_key_path": "private/private.pem"
  },
  "server_name": "InstantService OPC UA Server",
  "uncertain_after_secs": 10
}
```

Les valeurs du tableau ci-dessous sont celles utilisées par la configuration intégrée
lorsque le fichier est absent. Le fichier livré avec le projet active le serveur sur
`127.0.0.1:4840` avec `SignAndEncrypt` et `Basic256Sha256`, et désactive les connexions
anonymes. Vérifier le fichier effectivement chargé par le déploiement.

#### Paramètres généraux

| Champ                  | Type     | Défaut                         | Description                                      |
| ---------------------- | -------- | ------------------------------ | ------------------------------------------------ |
| `enabled`              | `bool`   | `false`                        | Active ou désactive le serveur OPC UA.           |
| `endpoint`             | `string` | `opc.tcp://0.0.0.0:4840`       | Adresse d'écoute du serveur OPC UA.              |
| `server_name`          | `string` | `InstantService OPC UA Server` | Nom du serveur présenté aux clients.             |
| `namespace_uri`        | `string` | `urn:instantservice:context`   | URI du namespace personnalisé.                   |
| `expose_all_variables` | `bool`   | `true`                         | Expose les sections globales et leurs variables. |
| `uncertain_after_secs` | `u64`    | `10`                           | Délai de verrou (1 à 3600 s) avant le passage en Uncertain. |

---

### Sécurité

La section `security` contrôle le niveau de sécurité OPC UA.

| Champ                | Type             | Valeur intégrée | Description |
| -------------------- | ---------------- | --------------- | ----------- |
| `allow_anonymous`    | `bool`           | `true`          | Autorise les clients anonymes. |
| `anonymous_write`    | `bool`           | `false`         | Autorise les écritures des clients anonymes. |
| `mode`               | `string`         | `None`          | Mode de sécurité : `None`, `Sign` ou `SignAndEncrypt`. |
| `policy`             | `string`         | `None`          | Politique : `None`, `Basic128Rsa15`, `Basic256` ou `Basic256Sha256`. |
| `certificate_path`   | `string \| null` | `null`          | Chemin du certificat du serveur, ou `null` pour le certificat généré par le SDK. |
| `private_key_path`   | `string \| null` | `null`          | Chemin de la clé privée, ou `null` pour la clé générée par le SDK. |

`allow_anonymous` contrôle l'ouverture de session, pas la visibilité des nœuds.
Les comptes InstantService sont acceptés uniquement avec `SignAndEncrypt` et une
politique reconnue (`Basic128Rsa15`, `Basic256` ou `Basic256Sha256`). Ils doivent
disposer du droit `opcua.connect`. Si l'anonyme est désactivé, cette configuration
est nécessaire pour qu'un client puisse se connecter.

Les connexions anonymes peuvent lire les variables exposées. Leur écriture est
refusée par défaut ; `anonymous_write: true` l'autorise. Pour un compte
InstantService, l'écriture requiert aussi le droit `context.write_variables`.
Les droits d'écriture du compte sont revérifiés à chaque requête d'écriture.

#### Développement

Pour un essai local, une configuration sans sécurité peut être utilisée si les
connexions anonymes sont autorisées :

```json
"security": {
  "allow_anonymous": true,
  "anonymous_write": false,
  "mode": "None",
  "policy": "None"
}
```

#### Production

Pour une utilisation en production, utiliser :

```json
"security": {
  "mode": "SignAndEncrypt",
  "policy": "Basic256Sha256",
  "certificate_path": "certs/server_cert.der",
  "private_key_path": "certs/server_key.pem"
}
```

---

### Génération du certificat serveur

Le serveur peut générer automatiquement un certificat auto-signé au premier démarrage
(`create_sample_keypair(true)`), stocké dans `pki/own/cert.der` et `pki/private/private.pem`.

**Limitation connue :** ce certificat auto-généré par la crate `opcua` ne contient pas
l'extension X.509 **Basic Constraints**. Des clients stricts comme UAExpert refusent alors la
connexion avec l'erreur `BadCertificateBasicConstraintsMissing`.

Pour générer un certificat complet (avec Basic Constraints, Key Usage, Extended Key Usage et
Subject Alternative Name), utiliser le script fourni à la racine du projet, qui s'appuie sur
OpenSSL :

```powershell
# Windows
.\generate-opcua-cert.ps1
```

```bash
# Linux / macOS
./generate-opcua-cert.sh
```

Le script :

* détecte automatiquement le hostname et les adresses IP locales pour le `Subject Alternative
  Name` (en plus de l'`ApplicationUri` `urn:InstantService`) ;
* génère une paire clé/certificat RSA 2048 bits auto-signée, valable 365 jours par défaut ;
* écrit le certificat dans `pki/own/cert.der` et la clé privée (PKCS#8) dans
  `pki/private/private.pem` — les chemins par défaut utilisés par le serveur ;
* sauvegarde les fichiers existants en `.bak` avant de les remplacer.

Paramètres utiles :

| Script       | Paramètre                | Description                                              |
| ------------ | ------------------------ | --------------------------------------------------------- |
| `.ps1`/`.sh` | `-Days` / `DAYS`         | Durée de validité en jours (défaut `365`).                |
| `.ps1`/`.sh` | `-ApplicationUri` / `APPLICATION_URI` | URI d'application du certificat (doit correspondre à celle utilisée par le serveur). |
| `.ps1`/`.sh` | `-AdditionalSan` / `ADDITIONAL_SAN`   | Entrées SAN supplémentaires, ex. `"DNS:monserveur.local","IP:10.0.0.5"`. |
| `.ps1`       | `-PkiDir`                | Dossier PKI cible (défaut `./pki`).                       |

Après régénération, redémarrer le serveur OPC UA et ré-approuver ("trust") le nouveau
certificat côté client (son empreinte a changé).

---

### Exemples de configuration

#### Configuration de développement

```json
{
  "enabled": true,
  "endpoint": "opc.tcp://127.0.0.1:4840",
  "server_name": "InstantService Dev",
  "namespace_uri": "urn:instantservice:context",
  "security": {
    "allow_anonymous": true,
    "anonymous_write": false,
    "mode": "None",
    "policy": "None"
  },
  "expose_all_variables": true
}
```

#### Configuration sécurisée de production

```json
{
  "enabled": true,
  "endpoint": "opc.tcp://0.0.0.0:4840",
  "server_name": "InstantService Production Server",
  "namespace_uri": "urn:mycompany:instantservice",
  "security": {
    "allow_anonymous": false,
    "anonymous_write": false,
    "mode": "SignAndEncrypt",
    "policy": "Basic256Sha256",
    "certificate_path": "certs/server_cert.der",
    "private_key_path": "certs/server_key.pem"
  },
  "expose_all_variables": true
}
```

Pour autoriser les comptes de la plateforme en production, attribuer également
le droit `opcua.connect` à leur profil. Les utilisateurs inactifs ou qui doivent
changer leur mot de passe ne peuvent pas se connecter. L'authentification OPC UA
utilise les comptes et mots de passe InstantService ; elle ne demande pas de TOTP.

---

### Organisation des variables

Les variables sont organisées automatiquement selon les sections globales du contexte InstantService.

Une structure de contexte telle que :

```text
global Production {
    PLC1 : Automate
    PLC2 : Automate
}

global Maintenance {
    Status : SystemState
}
```

est exposée sous une structure OPC UA correspondante :

```text
Objects/
├── Production/
│   ├── PLC1/
│   │   ├── temperature
│   │   └── running
│   └── PLC2/
│       ├── temperature
│       └── running
└── Maintenance/
    └── Status/
        ├── online
        └── last_check
```

La structure OPC UA reflète donc l'organisation des sections globales et des instances du contexte InstantService.

---

### Correspondance des types

| Type InstantService | Type OPC UA                         |
| ------------------- | ----------------------------------- |
| `int`               | `Int32`                             |
| `float`             | `Double`                            |
| `bool`              | `Boolean`                           |
| `string`            | `String`                            |
| Autres types        | `String` (représentation textuelle) |

---

### Démarrage

Le serveur OPC UA est initialisé au démarrage d'InstantService. Il accepte les
connexions lorsque :

```json
"enabled": true
```

est présent dans `opcua_server_config.json`.

Le serveur peut être lancé avec :

Lancer l’exécutable InstantService depuis le dossier d’installation, ou démarrer le service Windows installé.

Exemple de logs :

```text
[INFO] Démarrage du serveur OPC UA
[INFO]   Endpoint: opc.tcp://0.0.0.0:4840
[INFO]   Namespace enregistré avec l'index: 2
[INFO]   Exposition de 2 sections globales...
[INFO]   Variables exposées avec succès
[INFO] ✓ Serveur OPC UA démarré sur 0.0.0.0:4840
```

---

### Connexion avec un client OPC UA

#### UAExpert

1. Ouvrir **Servers → Add...**
2. Ajouter l'endpoint :

```text
opc.tcp://localhost:4840
```

3. Sélectionner le mode de sécurité correspondant à la configuration.
4. Naviguer dans `Objects/`.
5. Explorer les sections, instances et attributs.

Avec la configuration de développement ci-dessus, sélectionner `None`. Avec la
configuration livrée, choisir `SignAndEncrypt` et `Basic256Sha256`.

#### Prosys OPC UA Browser

1. Ouvrir **Connect...**
2. Sélectionner l'endpoint OPC UA.
3. Choisir le niveau de sécurité approprié.
4. Explorer l'arbre `Objects/`.

---

### Lecture des variables

Les variables exposées peuvent être consultées par les clients OPC UA.

Par exemple, avec UAExpert :

1. Naviguer vers :

```text
Objects/Production/PLC1/temperature
```

2. Ajouter la variable à la vue de données.
3. Observer sa valeur.

Les valeurs exposées correspondent au contexte InstantService.

#### Qualité pendant un verrou

Chaque lecture accède à la donnée sans jamais attendre. Si la donnée est
momentanément verrouillée (évaluation en cours, enregistrement d'un planning,
transfert BACnet), le serveur renvoie la dernière valeur lue, toujours en `Good`.
Le client ne voit donc ni valeur vide ni fausse transition. Un changement
survenu pendant le verrou est notifié au premier échantillonnage qui suit sa
libération.

Si le verrou dure plus de `uncertain_after_secs` secondes (10 par défaut), la
dernière valeur est publiée en `UncertainLastUsableValue` et la console affiche :

```text
[OPC UA] section.instance.champ : verrou occupé depuis plus de 10 s, dernière valeur publiée en Uncertain
```

À la libération, la valeur repasse en `Good` et le retour est journalisé.
Ce délai est mesuré par variable, au fil des échantillonnages des clients. Une
écriture attend au plus 250 ms que la donnée se libère ; au-delà, elle est refusée
avec `BadResourceUnavailable` au lieu d'être perdue en silence.

---

### Écriture des variables

Les nœuds OPC UA sont actuellement exposés comme variables en lecture/écriture.
Cette possibilité technique est soumise aux autorisations décrites dans la
section [Sécurité](#sécurité) : les écritures anonymes sont désactivées par
défaut et un compte doit disposer du droit `context.write_variables`.

Par exemple, dans UAExpert :

1. Naviguer vers :

```text
Objects/Production/PLC1/running
```

2. Choisir **Write Value...**
3. Entrer :

```text
true
```

ou :

```text
false
```

4. Valider.

---

### Bonnes pratiques

#### Sécurité

* En développement : `mode: "None"` peut être utilisé.
* En production : privilégier `SignAndEncrypt` avec `Basic256Sha256`.
* Utiliser `generate-opcua-cert.ps1` / `.sh` pour générer un certificat valide (avec Basic
  Constraints) plutôt que de dépendre du certificat auto-généré par défaut.
* Ne pas versionner les clés privées dans Git.
* Stocker les certificats et clés dans un emplacement protégé.
* Utiliser des chemins relatifs lorsque cela convient au déploiement.

#### Performance

| Nombre approximatif de variables | Conseil                                                               |
| -------------------------------: | --------------------------------------------------------------------- |
|                            < 100 | Configuration par défaut généralement suffisante                      |
|                         100–1000 | Adapter les souscriptions des clients aux besoins                       |
|                           > 1000 | Évaluer les besoins de souscription et les optimisations applicatives |

#### Nommage

Privilégier :

* des sections explicites : `Production`, `Maintenance`, `Supervision` ;
* des instances significatives : `PLC1`, `Sensor_Zone1`, `MainPump` ;
* des attributs explicites : `temperature`, `running`, `pressure`.

---

### Références

* OPC Foundation — Unified Architecture
* UAExpert
* Prosys OPC UA Browser

### Publication des attributs

Le modificateur `published` expose les attributs aux interfaces de données.
Les listes et maps sont exposées en OPC UA comme des chaînes JSON en lecture seule.
Les champs des objets contenus sont filtrés selon la même règle.
Les droits d’accès existants continuent de s’appliquer.
