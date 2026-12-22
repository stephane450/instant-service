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
   **horairesSousStation** sur `127.0.0.1:47808`. Dans un autre projet, associez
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

## Tester la relecture d'un hebdomadaire normalisé

Lancez le simulateur avec le mode de relecture de test.

```sh
python -X utf8 scheduler.py --exercise-week-readback
```

Dans un second terminal, lancez le test d'intégration dédié.

```sh
cargo test --bin instant-service acquisition_bacnet_week_verifies_normalized_simulator_readback -- --ignored
```

Le test vérifie que la publication accepte la fusion de transitions redondantes
sur **schedule:4** et signale le décalage d'un centième sur **schedule:5**.

Pour reproduire la vérification dans **Planning**, utilisez ces deux
calendriers de la démo.

| Calendrier InstantService | Objet du simulateur | Publication attendue |
| --- | --- | --- |
| horairesCTA | schedule:4 — Horaires CTA | La publication aboutit lorsque le simulateur réencode le retour au défaut en NULL. |
| horairesSousStation | schedule:5 — Horaires Sous-station | La publication signale un écart si la première transition du lundi est décalée d'un centième. |

Pour le second cas, configurez le lundi avec l'état 1 de **08:00:15.25**
à **08:00:45.50**, puis publiez avec le mode de test activé.

## Animer les synoptiques CTA et Sous-station

Le simulateur charge [points.demo.json](points.demo.json) au lancement.

### Chambres du plan DXF

La connexion `automateCVC` lit toutes les cinq secondes les sondes de
l’aile A. Les entrées analogiques 100 à 109 donnent les températures en °C
et 110 à 119 les humidités relatives en %. Chaque série suit le même ordre,
de A-O09 à A-O13 puis de A-E09 à A-E13.

Dans **Chambres DXF**, A-O11 descend périodiquement sous 20 °C (bleu) et
A-E12 dépasse 24 °C (rouge). Les températures affichées entre 20 et 24 °C
inclus sont en vert. Une température indisponible grise la chambre.
La qualité de l’humidité est contrôlée séparément.

### Autres équipements
Démarrez-le sur le port par défaut. Dans le runtime de la démo InstantService,
les boutons **Accueil**, **CTA** et **Sous-station** ouvrent les vues correspondantes. La connexion
`automateCVC` relève les mesures toutes les cinq secondes. Les valeurs sont
affichées dès le premier relevé de bonne qualité.
Les vitesses de rotation varient sur quatre points BACnet. Chaque instance
transmet sa mesure à la propriété vitesse du symbole et affiche 0 tr/min
lorsque l'équipement est à l'arrêt.
Les ventilateurs et les circulateurs passent au vert en marche et au bleu
à l'arrêt. Les vannes sont vertes au-dessus de 5 % d'ouverture et bleues
en dessous de ce seuil ou au seuil. Les symboles reprennent leur état
standard si la mesure est indisponible.


La température extérieure est commune aux deux vues. Les templates IS
`MesuresCTA` et `MesuresSousStation` regroupent les autres points sous
`cta` et `sousStation`. Par exemple, la pression
de soufflage est acquise sur `analog-input:13/present-value` et affichée depuis
`cta.pressionSoufflage.data`.

Pour utiliser un scénario personnalisé, lancez
`python -X utf8 scheduler.py --points-config mon-scenario.json`.
Chaque entrée de `points` indique `type`, `instance`, `name`, `range`
(deux bornes), `mode` et, pour les modes animés, `period_seconds`.
Un `analog-input` peut aussi préciser une unité BACnet avec `units`.
Les types `analog-input` et `multi-state-value` acceptent `fixed`, `sine`,
`triangle` et `square`. Un `binary-value` utilise 0 ou 1 avec `fixed` ou
`square`. Le mode `fixed` utilise la borne basse et le mode `square`
bascule d'une borne à l'autre à mi-période. Le simulateur refuse les noms
et identifiants en double, y compris ceux des objets fournis d'origine.

L'en-tête affiche le libellé courant de la programmation locale, via
current_state_name sur horairesCTA ou horairesSousStation. Le serveur publie
les changements par WebSocket. Le champ etatProgrammation de chaque
template reste disponible pour consulter le code BACnet relu sur l'automate.
