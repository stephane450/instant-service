# Consulter le journal du serveur

Le serveur crée automatiquement un fichier par jour UTC, nommé `log/instant-service-AAAA-MM-JJ.log`, dans le dossier de l'application. Avec la distribution lancée depuis `installer/bin`, les journaux se trouvent dans `installer/log/`.

Chaque ligne contient une date UTC lisible, un niveau (`INFO`, `WARNING` ou `ERROR`), un code d'événement, un message et les détails associés. Le suffixe `Z` indique l'heure UTC, indépendamment du fuseau du navigateur ou du serveur.

```text
2026-10-23T16:00:00.000Z [INFO] event="server.starting" message="Démarrage du serveur" "pid"="1234" "version"="0.1.0"
2026-10-23T16:00:02.000Z [INFO] event="server.listening" message="Serveur HTTPS en écoute" "address"="127.0.0.1:3030"
2026-10-23T16:01:00.000Z [INFO] event="auth.login" message="Connexion utilisateur" "username"="alice"
2026-10-23T16:30:00.000Z [INFO] event="auth.logout" message="Fin de session utilisateur" "reason"="logout" "username"="alice"
```

### Événements enregistrés

- Démarrage du serveur, ouverture effective du port HTTPS et arrêt normal.
- Erreurs de configuration, de chargement TLS ou de fonctionnement du serveur HTTPS.
- Connexion réussie après validation du mot de passe et du code MFA si nécessaire.
- Échec du mot de passe ou du code MFA.
- Déconnexion volontaire, expiration ou révocation de session.

Les fins de session précisent leur motif : `logout` (déconnexion), `expired` (expiration), `revoked` (révocation) ou `account_unavailable` (compte supprimé ou désactivé). Une expiration est enregistrée lorsque le serveur la constate, lors d'une requête ou d'une nouvelle connexion. Fermer un onglet ne constitue pas une déconnexion explicite.

Les mots de passe, codes MFA, identifiants de session et cookies ne sont pas enregistrés. Le journal contient les noms des comptes : réserver sa consultation aux personnes autorisées.

### Conservation et accès disque

Le serveur ajoute les événements au fichier correspondant à leur date UTC, y compris après redémarrage. La bascule se fait automatiquement au premier événement du nouveau jour, sans redémarrage. Un événement tardif est ajouté au fichier de sa date d'origine. L'ancien fichier `instant-service.log`, s'il existe, est conservé tel quel.

Il n'y a pas de purge automatique : les fichiers des jours précédents sont conservés. Surveiller l'espace disque ; pour déplacer les journaux en garantissant qu'ils ne reçoivent plus d'écriture, arrêter le serveur avant l'archivage.

Le compte qui exécute le serveur, y compris en service Windows, doit pouvoir créer et écrire le dossier `log/`. Si le journal ne peut pas être ouvert au démarrage, le démarrage est refusé avec un message console. Une erreur d'écriture survenant ensuite est signalée dans la console sans bloquer les opérations utilisateur.

Le journal couvre les événements ci-dessus ; il ne reprend pas automatiquement tous les messages de la console. Un arrêt brutal du processus ne permet pas d'enregistrer un événement d'arrêt normal.
