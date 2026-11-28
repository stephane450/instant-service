# Client OPC UA comme driver d’acquisition

Le protocole `opcua` est disponible dans le registre et les API d’acquisition, à côté de `modbus_tcp`. C'est le client OPC UA terrain d'InstantService ; l'ancien client et son mapping dédié ont été retirés. Les connexions et mappings se configurent dans l'interface Acquisition et sont enregistrés dans `project/config/acquisition_connections.json` et `project/config/acquisition_mappings.json`. Le serveur OPC UA intégré conserve sa configuration séparée.

## Connexion

Exemple d’entrée dans `project/config/acquisition_connections.json` (tableau `connections`) :

```json
{
  "id": "opcua-local",
  "name": "Serveur InstantService local",
  "protocol": "opcua",
  "enabled": true,
  "config": {
    "endpoint": "opc.tcp://127.0.0.1:4840",
    "poll_ms": 1000,
    "reconnect_ms": 5000,
    "security_mode": "SignAndEncrypt",
    "trust_server_certs": false
  }
}
```

Activer le module `acquisition`. `authentication` vaut `anonymous` par défaut. Pour une connexion authentifiée, choisir `username`, renseigner `username` et `password`, et sélectionner `security_mode: "SignAndEncrypt"`. Ces paramètres sont aussi utilisés par le parcours des nœuds et la prévisualisation. `security_mode` accepte `None`, `Sign` et `SignAndEncrypt`. Les deux derniers utilisent `Basic256Sha256` et doivent correspondre à l’endpoint serveur. Les souscriptions ne sont pas implémentées dans ce driver.

La PKI client est séparée de celle du serveur : `pki/acquisition-opcua` dans le répertoire de configuration actif. `pki_dir` permet de choisir un autre répertoire. Le SDK génère la paire certificat/clé à la première utilisation. Avec le chiffrement, approuver les certificats dans les magasins de confiance respectifs du client et du serveur. `trust_server_certs: true` permet l’approbation automatique côté client ; les contrôles de validité restent actifs.

## Génération et confiance des certificats

Le script client utilise l’URI `urn:instantservice:acquisition:opcua`, commune au
polling et à l’assistance, et écrit dans `pki/acquisition-opcua/own/cert.der` et
`pki/acquisition-opcua/private/private.pem`. Les anciens fichiers sont sauvegardés
en `.bak`. Arrêter le service avant de régénérer une paire puis le redémarrer.

```powershell
# Générer le certificat client.
.\generate-opcua-client-cert.ps1
# PKI client personnalisée (doit correspondre au champ pki_dir de la connexion).
.\generate-opcua-client-cert.ps1 -PkiDir "D:\InstantService\pki-client"
```

Sous Linux/macOS : `bash ./generate-opcua-client-cert.sh` ; les variables
`PKI_DIR`, `DAYS` et `ADDITIONAL_SAN` permettent de personnaliser la génération.
Ce script Bash génère la paire ; l’approbation des certificats reste manuelle.

Le SDK embarqué attend dans `trusted` le nom exact `CN [empreinte SHA1 en minuscules].der`.
Copier simplement `cert.der` ne suffit pas. Un fichier du même nom dans `rejected`
provoque `BadSecurityChecksFailed`, même si le certificat est aussi dans `trusted`.
Les certificats publics doivent être approuvés manuellement dans les magasins respectifs.

## Mappings

Le certificat serveur doit couvrir le nom ou l’adresse de l’endpoint dans ses SAN. Le certificat exemple généré par le SDK ne couvre pas forcément `127.0.0.1` ; utiliser un certificat adapté ou un nom couvert par celui-ci.

Exemple dans `project/config/acquisition_mappings.json` (tableau `mappings`) :

```json
{
  "id": "temperature-opcua",
  "connection_id": "opcua-local",
  "address": "ns=2;s=sensors_source_data",
  "context_path": "sensors.acquired",
  "direction": "read",
  "io_type": "float",
  "deadband": 0.0
}
```

Pour une section `global sensors` contenant `source: IoFloat`, le serveur intégré expose son champ `data` avec l’identifiant `sensors_source_data`. Vérifier l’index de namespace annoncé par le serveur ; `2` est un exemple. Pour un essai en boucle locale, utiliser une mesure source et une mesure acquise distinctes.

- `read` : serveur vers mesure du contexte, avec horodatages d’acquisition.
- `write` : contexte vers serveur, uniquement lorsque la commande change. Le nœud doit être lisible (pour déterminer son type) et accessible en écriture. Une écriture refusée reste à réessayer.
- `bidirectional` : la première lecture après connexion initialise la mesure locale. Ensuite, une modification locale est prioritaire sur la lecture du cycle ; une commande en échec n’est pas écrasée par cette lecture. Après reconnexion, la valeur serveur initialise à nouveau la mesure.

Les types scalaires booléen, chaîne, entiers signés/non signés et Float/Double sont pris en charge. Les débordements entiers, tableaux et types complexes sont refusés. L’écriture conserve le type OPC UA du nœud. Le scaling linéaire s’utilise avec les mesures flottantes : raw → engineering en lecture, transformation inverse en écriture. Le deadband compare les valeurs engineering.

Le signal d’arrêt interrompt les attentes de polling et de reconnexion. Une requête déjà engagée peut retarder l’arrêt jusqu’à sa réponse ou l’expiration de son délai.

## Authentification du serveur intégré

Dans `config/opcua_server_config.json`, `security.allow_anonymous` autorise l’anonyme (par défaut `true`). `security.anonymous_write` autorise ses écritures (par défaut `false`). Les connexions anonymes peuvent parcourir et lire les variables exposées.

Pour accepter les comptes de la plateforme, configurer `security.mode: "SignAndEncrypt"` avec `security.policy: "Basic256Sha256"`, puis attribuer le droit **opcua.connect — Se connecter au serveur OPC UA** à un profil de l’utilisateur dans l’administration. Les comptes désactivés ou devant changer leur mot de passe sont refusés. Les mots de passe sont vérifiés contre les hachages existants ; aucun mot de passe serveur supplémentaire n’est stocké. OPC UA utilise l’identifiant et le mot de passe du compte, sans étape TOTP.

L’écriture nécessite également `context.write_variables`. Les changements de comptes et de profils sont pris en compte aux prochaines authentifications, et les droits d’écriture sont revérifiés à chaque requête Write. Une session déjà ouverte conserve ses accès en lecture jusqu’à sa fermeture. Les modifications de configuration du serveur nécessitent un redémarrage. Avec un endpoint `None` ou `Sign`, seul l’anonyme est proposé ; désactiver l’anonyme exige donc de configurer `SignAndEncrypt`.

Les identifiants du client d’acquisition sont ceux du serveur distant, indépendamment des comptes locaux. Le champ mot de passe est masqué dans le formulaire ; les identifiants de connexion restent enregistrés dans le fichier de configuration du projet, à protéger comme les autres secrets de connexion.
