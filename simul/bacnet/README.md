# Tester StateScheduler avec un automate BACnet/IP local

Depuis le dossier `simul/bacnet` sur macOS ou Linux :

```sh
sh start.sh
```

Au premier lancement, le script crée `.venv` dans ce dossier et installe les
dépendances depuis [requirements.txt](requirements.txt). Avec un environnement
Python déjà activé, vous pouvez aussi lancer `python -m pip install -r requirements.txt`
puis `python scheduler.py`.

Le simulateur écoute sur **127.0.0.1:47808**. Gardez cette commande ouverte
pendant le test. **Ctrl+C** arrête le simulateur. Les modifications BACnet sont
en mémoire et le redémarrage rétablit les valeurs initiales. L'option
`--address` permet de changer le port, par exemple `127.0.0.1/32:47809`.

## Vérifier les secondes et les centièmes dans Planning

1. Dans le projet de démonstration, **schedule:5** est déjà associé à
   **calendrier4** sur `127.0.0.1:47808`. Dans un autre projet, associez
   l'objet entier à un StateScheduler de test sans plages datées ni plages
   dans **Périodes spéciales**. Un chargement BACnet conserve ces plages locales.
2. Dans **Planning**, sélectionnez cette instance et cliquez sur **Charger
   depuis BACnet**. Du lundi au vendredi, l'état **1** est prévu de
   **08:00:15.25** à **08:00:45.50**. Vérifiez les deux bornes dans
   **Intervalles configurés**.
3. Modifiez la plage du lundi. Par exemple, supprimez-la et recréez-la avec
   un début à **08:00:16.75** et la même heure de fin.
4. Cliquez sur **Publier le planning local vers BACnet** et attendez la
   confirmation de relecture. Rechargez depuis BACnet et vérifiez que le
   lundi commence bien à **08:00:16.75** et que le mardi commence toujours
   à **08:00:15.25**.

La plage dure environ 30 secondes. Pour vérifier le transfert, comparez les
bornes enregistrées et relues. La vue d'état instantané dépend de l'heure réelle
et de la cadence des relevés.

## Lancer le test Rust d'interopérabilité existant

Le simulateur fournit aussi **schedule:4** et les trois points simples
attendus par ce test. Laissez le simulateur tourner et lancez dans un
second terminal :

```sh
cargo test --bin instant-service acquisition_bacnet_interoperates_with_bacpypes3 -- --ignored
```

Si le port a changé, transmettez le même endpoint au test dans la variable
`BACNET_SIMULATOR_ENDPOINT`.
