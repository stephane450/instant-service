# Fonctionnement interne du service Windows

Pour installer et gérer un service, consulter le
[guide de configuration](../server/CONFIGURATION.md).

### Paramètre `--service` de l'exécutable

Le script crée le service avec :

```text
sc.exe create <ServiceName> binPath= "<chemin_absolu>\instant-service.exe --service" start= auto DisplayName= "<DisplayName>"
```

Le flag `--service` bascule l'exécutable en mode SCM (voir `service_windows.rs`) : au
lieu de démarrer directement un runtime tokio classique, le processus s'enregistre
auprès du SCM, répond aux évènements `Stop`/`Shutdown`, puis lance le runtime.

`server_config.json` n'est volontairement **jamais** passé en argument : le premier
argument positionnel de l'exécutable est interprété comme le fichier projet IS à
exécuter (voir `startup::load_project_context`), pas comme un chemin de configuration
JSON. Le passer ferait planter le service en tentant de parser `server_config.json`
comme un script IS. La configuration serveur est chargée séparément
(`ServerConfig::load_or_create`) au démarrage du serveur web.


Le SCM Windows démarre les services avec un répertoire courant `System32`, et la clé de
registre `WorkingDirectory` n'a aucun effet pour un service générique `OWN_PROCESS`.
L'exécutable ancre donc systématiquement (tous modes, toutes plateformes) son
répertoire de travail sur son propre emplacement au tout début de `main()`, garantissant
la résolution correcte des chemins relatifs (`config/`, `project/`, etc.).

