# Intégration BACnet/IP

Le driver `bacnet_ip` lit périodiquement les propriétés d'un équipement BACnet/IP en UDP IPv4. Il utilise `rustbac-client`, `rustbac-core` et `rustbac-datalink` **0.4.1**, versions verrouillées dans [Cargo.lock](../../Cargo.lock). La couverture se détermine par la réponse de l'équipement et le type de valeur reçu. Un nom reconnu permet de construire une requête, même si l'équipement n'implémente pas la propriété demandée.

## Configuration et adresses

L'option `endpoint` contient l'IPv4 et le port distants, par exemple `192.168.1.40:47808`. Le port doit être non nul. `poll_ms` vaut 5 000 ms par défaut, avec un minimum de 100 ms. Le driver utilise une socket locale sur un port éphémère. Le délai configuré dans le client pour une réponse est de deux secondes. Les lectures individuelles sont séquentielles, ce qui peut allonger un cycle.

- `analog-input:1/present-value` lit la valeur d'une entrée analogique.
- `multi-state-value:5/74` désigne la même propriété que `multi-state-value:5/number-of-states`.
- `device:123/local-time` lit l'heure locale de l'équipement.
- `proprietary-128:7/512` interroge un type et une propriété par leurs identifiants numériques.
- `schedule:2` lie l'objet entier à un StateScheduler. `schedule:2/present-value` crée un point d'acquisition ordinaire.

Les noms sont en minuscules avec des tirets. Les instances vont de 0 à 4 194 302. La forme `proprietary-N` accepte les codes objet de 0 à 1023 et sert aussi de forme numérique pour les types standard. Un numéro de propriété décimal est analysé comme un `u32`. Les adresses de propriété envoient un `ReadProperty` sans indice de tableau. Les mappings sont en direction `read`. Une erreur de lecture ou un échec de conversion dégrade la qualité du point.

## Propriétés utiles par famille

Les propriétés ci-dessous sont des exemples de lecture, selon l'équipement, sa révision et les options de l'objet. Le tableau des noms reconnus en fin de page donne leurs identifiants. Sur un équipement donné, l'assistant affiche les valeurs qu'il a effectivement pu lire et convertir.

| Famille | Propriétés à rechercher |
|---|---|
| Métadonnées de tous les objets | `object-identifier`, `object-name`, `object-type`, `description`, `profile-name` |
| État et diagnostic des points | `status-flags`, `event-state`, `out-of-service`, `reliability`, `event-enable`, `acked-transitions`, `event-detection-enable` |
| Analog Input, Output, Value et Large Analog Value | `present-value`, `units`, `min-pres-value`, `max-pres-value`, `resolution`, `cov-increment`, `high-limit`, `low-limit`, `deadband`, `relinquish-default` si applicable |
| Binary Input, Output et Value | `present-value`, `active-text`, `inactive-text`, `polarity`, `change-of-state-count`, `elapsed-active-time`, `feedback-value`, `relinquish-default` si applicable |
| Multi-state Input, Output et Value | `present-value`, `number-of-states`, `relinquish-default` si applicable. `state-text` est un tableau |
| Objets de valeur spécialisés | `present-value` pour entier, entier positif, texte, bits, octets, date ou heure concrète. Les DateTime composites et les motifs BACnet avec jokers demandent un traitement dédié |
| Device | `system-status`, `model-name`, `vendor-name`, `vendor-identifier`, `serial-number`, `firmware-revision`, `application-software-version`, `protocol-version`, `protocol-revision`, `protocol-object-types-supported`, `protocol-services-supported`, `local-date`, `local-time`, `location`, `utc-offset`, `database-revision`, `max-apdu-length-accepted`, `segmentation-supported`, `max-segments-accepted`, `apdu-timeout`, `number-of-apdu-retries` |
| Calendar et Schedule | `present-value`, `schedule-default` selon le type reçu. Le lien StateScheduler échange `weekly-schedule`, `exception-schedule`, `effective-period` et les `date-list` des Calendar référencés |
| Trend Log, Trend Log Multiple et Event Log | `enable`, `buffer-size`, `record-count`, `total-record-count`, `log-interval`, `logging-type`, `stop-when-full` selon l'objet. `log-buffer` exige un lecteur de journaux |
| Command, Loop, Program et File | `all-writes-successful`, `in-process`, `setpoint`, `controlled-variable-value`, `program-state`, `reason-for-halt`, `file-size`, `file-type`, `file-access-method` selon l'objet |
| Averaging, Accumulator et Pulse Converter | `average-value`, `minimum-value`, `maximum-value`, `attempted-samples`, `valid-samples`, `present-value`, `count`, `pulse-rate` selon l'objet |
| Event Enrollment, Notification Class, Life Safety Point et Zone | `event-type`, `notification-class`, `notify-type`, `present-value`, `mode`, `silenced`, `tracking-value` selon l'objet |
| Structured View, Group et Global Group | `node-type` pour Structured View. Les références aux membres et les valeurs groupées sont structurées |
| Access Door, Lighting Output et Timer | `present-value`, `door-status`, `lock-status`, `door-alarm-state`, `instantaneous-power`, `power`, `timer-running`, `timer-state` selon l'objet |
| Network Port | `network-type`, `network-number`, `network-interface-name`, `bacnet-ip-udp-port`, `link-speed`, `ip-address`, `mac-address`. Les deux dernières sont en hexadécimal si elles sont reçues comme chaînes d'octets |

## Conversion des valeurs

| Valeur BACnet | Valeur d'acquisition |
|---|---|
| Boolean | Booléen |
| Enumerated sur `present-value` ou `relinquish-default` de Binary Input, Output ou Value | Booléen pour 0 ou 1. Les autres valeurs sont invalides |
| Autres Enumerated, Unsigned, Signed | Entier. Les énumérations gardent leur valeur numérique |
| Real et Double finis | Nombre flottant |
| CharacterString | Texte |
| ObjectIdentifier | Texte `type:instance` |
| BitString sur `status-flags` | Masque entier à quatre bits. Bit 0 = IN_ALARM, bit 1 = FAULT, bit 2 = OVERRIDDEN, bit 3 = OUT_OF_SERVICE |
| Autre BitString valide | Texte de bits dans l'ordre BACnet, par exemple `100001`, sans bits de remplissage |
| OctetString | Texte hexadécimal minuscule sans séparateurs, par exemple `c0a80001` |
| Date et Time concrets | Texte `AAAA-MM-JJ` ou `HH:MM:SS.cc`. Les composantes année, mois, jour et heure doivent être concrètes et valides. Le jour de la semaine n'entre pas dans la conversion |
| Null, Constructed et ContextTagged | Pas de conversion générique en point d'acquisition. Certaines structures sont traitées par la découverte et les Schedule |

## Découverte et Schedule

L'assistant accepte une instance Device connue ou envoie un `Who-Is` unicast à l'adresse configurée et attend son `I-Am`. Il lit `object-list` (76) et `object-name` (77), puis affiche au plus 1 000 objets, Schedule en tête. Pour un objet, il lit `property-list` (371) et sonde aussi `object-name`, `object-type` et `object-identifier`. Si la lecture de `property-list` échoue, il sonde un ensemble de propriétés courantes. Les listes, tableaux et autres valeurs structurées sont écartés du parcours des points lorsqu'ils sont filtrés ou que leur conversion scalaire échoue. La saisie manuelle reste disponible pour un identifiant numérique absent de l'assistant.

Le lien `schedule:N` lit `present-value` (85), `schedule-default` (174) et `weekly-schedule` (123). La semaine contient sept journées ordonnées du lundi au dimanche, avec des transitions heure/état. Les états acceptés à la lecture sont `Null`, Boolean, Signed, Unsigned et Enumerated, dans la plage d'un entier signé 32 bits pour les états numériques.

Le polling actualise la vue de l'équipement. Les deux actions de l'éditeur transfèrent ensemble la semaine, l'état par défaut, les exceptions, la période de validité et les calendriers référencés.

- **Charger depuis BACnet** lit toutes les propriétés avant d'enregistrer la configuration locale. Les transitions de la semaine et des exceptions conservent leurs secondes et centièmes. La grille les regroupe par heure et la liste des intervalles affiche les bornes exactes. Les plages locales datées et fériées sont conservées.
- **Publier le planning local vers BACnet** prépare toutes les écritures avant d'en envoyer une, transmet les horaires à la même précision et vérifie chaque propriété modifiée par relecture. Le planning local utilise `NULL` dans les plages hebdomadaires libres pour laisser s'appliquer `Schedule_Default`. Le serveur signale les plages locales datées et fériées à convertir en exceptions avant publication.
- Les exceptions acceptent les motifs de date, les plages ouvertes ou fermées et les motifs mois/semaine/jour. Les calendriers référencés sont copiés localement à l'import. Un numéro d'instance cible un `Calendar` existant à la publication. Un numéro vide intègre les dates à l'exception.
- La modification des listes de dates partagées demande une confirmation distincte. En cas d'échec, le diagnostic indique la propriété concernée et les écritures déjà vérifiées.

Le panneau compare le résultat du StateScheduler à `Present_Value` à l'heure du relevé. La liste marque les plannings dont le dernier relevé diverge. **Comparer les horloges** lit `Local_Date` et `Local_Time` et affiche l'écart d'heure civile, qui peut provenir d'un fuseau différent. La méthode locale `get_bacnet_schedule_mismatch()` renvoie `true`, `false` ou `null` lorsqu'aucun relevé n'est disponible. Une règle de supervision peut utiliser cette information pour signaler un écart persistant.

### Connexion du projet de démonstration

La démo inclut la connexion `essai-bacnet` vers le
[simulateur BACnet/IP du dépôt](../../simul/bacnet/README.md) sur
`127.0.0.1:47808`. Elle associe `schedule:4` à `cal` et `schedule:5` à
`calendrier4`. Pour tester l'aller-retour des horaires au centième, ouvrez
`calendrier4` dans **Planning**, chargez `schedule:5` depuis BACnet, puis
publiez le planning local vers le simulateur.



## Diagnostic d'acquisition

Le diagnostic d'un mapping BACnet indique la lecture en échec, notamment les délais dépassés, les erreurs de transport ou de décodage et les refus de l'équipement. Pour un refus de service, il conserve le service ainsi que la classe et le code BACnet numériques reçus et, quand rustbac les reconnaît, leurs noms. Un refus de propriété confirme que l'appareil a répondu. Une perte de communication apparaît au niveau de la connexion. Le diagnostic courant disparaît lors d'une lecture réussie ou du rétablissement de la connexion.

La compétence Acquisition reçoit ces diagnostics avec les identifiants de connexion et de mapping. Elle peut ainsi distinguer un équipement qui ne répond plus, une propriété absente et une valeur reçue que le driver ne sait pas convertir.

## Capacités de la bibliothèque

Le client Rust permet aussi les lectures et écritures groupées, les abonnements COV, les lectures de plages de journaux, les services d'alarmes, les transferts de fichiers, la création et la suppression d'objets, les modifications de listes, la synchronisation horaire et des opérations BBMD/Foreign Device. Il contient également des clients pour IPv6 et BACnet/SC. Le driver utilise le transport UDP IPv4 direct, la découverte ciblée, `ReadProperty` individuel et l'écriture dédiée de la semaine. Chacun des autres services cités demande une intégration dans le projet pour être utilisable depuis l'acquisition.

## Catalogue des types d'objets

Le tableau liste tous les noms compris par le driver. **rustbac** indique un nom fourni par la bibliothèque, **driver** un nom ajouté localement. Un appareil peut exposer d'autres codes via la forme `proprietary-N`.

| Code | Nom dans l’adresse | Source |
|---:|---|---|
| 0 | `analog-input` | rustbac |
| 1 | `analog-output` | rustbac |
| 2 | `analog-value` | rustbac |
| 3 | `binary-input` | rustbac |
| 4 | `binary-output` | rustbac |
| 5 | `binary-value` | rustbac |
| 6 | `calendar` | rustbac |
| 7 | `command` | rustbac |
| 8 | `device` | rustbac |
| 9 | `event-enrollment` | rustbac |
| 10 | `file` | rustbac |
| 11 | `group` | rustbac |
| 12 | `loop` | rustbac |
| 13 | `multi-state-input` | rustbac |
| 14 | `multi-state-output` | rustbac |
| 15 | `notification-class` | rustbac |
| 16 | `program` | rustbac |
| 17 | `schedule` | rustbac |
| 18 | `averaging` | rustbac |
| 19 | `multi-state-value` | rustbac |
| 20 | `trend-log` | rustbac |
| 21 | `life-safety-point` | rustbac |
| 22 | `life-safety-zone` | rustbac |
| 23 | `accumulator` | rustbac |
| 24 | `pulse-converter` | rustbac |
| 25 | `event-log` | rustbac |
| 26 | `global-group` | rustbac |
| 27 | `trend-log-multiple` | rustbac |
| 28 | `load-control` | driver |
| 29 | `structured-view` | rustbac |
| 30 | `access-door` | rustbac |
| 31 | `timer` | driver |
| 32 | `access-credential` | driver |
| 33 | `access-point` | driver |
| 34 | `access-rights` | driver |
| 35 | `access-user` | driver |
| 36 | `access-zone` | driver |
| 37 | `credential-data-input` | driver |
| 38 | `network-security` | driver |
| 39 | `bitstring-value` | driver |
| 40 | `characterstring-value` | driver |
| 41 | `date-pattern-value` | driver |
| 42 | `date-value` | driver |
| 43 | `datetime-pattern-value` | driver |
| 44 | `datetime-value` | driver |
| 45 | `integer-value` | driver |
| 46 | `large-analog-value` | driver |
| 47 | `octetstring-value` | driver |
| 48 | `positive-integer-value` | driver |
| 49 | `time-pattern-value` | driver |
| 50 | `time-value` | driver |
| 51 | `notification-forwarder` | driver |
| 52 | `alert-enrollment` | driver |
| 53 | `channel` | driver |
| 54 | `lighting-output` | driver |
| 55 | `binary-lighting-output` | driver |
| 56 | `network-port` | driver |
| 57 | `elevator-group` | driver |
| 58 | `escalator` | driver |
| 59 | `lift` | driver |
| 60 | `staging` | driver |
| 61 | `audit-log` | driver |
| 62 | `audit-reporter` | driver |
| 63 | `color` | driver |
| 64 | `color-temperature` | driver |

## Catalogue des propriétés nommées

Le tableau liste tous les noms compris par le driver. Tout autre identifiant peut être saisi en décimal. Les propriétés entièrement structurées peuvent être adressées, mais leur prise en charge comme mesure dépend de la valeur renvoyée et des conversions décrites plus haut.

Les noms locaux `location` et `list-of-object-property-references` utilisent les codes standard 58 et 54. `rustbac-core` 0.4.1 leur associe respectivement 56 et 78, qui désignent en fait `local-date` et `object-property-reference`. Les mappings exprimés par numéro gardent leur numéro. [Identifiants BACnet dans BACnet Stack](https://github.com/bacnet-stack/bacnet-stack/blob/master/src/bacnet/bacenum.h)

| Code | Nom dans l’adresse | Source |
|---:|---|---|
| 0 | `acked-transitions` | rustbac |
| 4 | `active-text` | rustbac |
| 9 | `all-writes-successful` | driver |
| 10 | `apdu-segment-timeout` | driver |
| 11 | `apdu-timeout` | rustbac |
| 12 | `application-software-version` | rustbac |
| 15 | `change-of-state-count` | driver |
| 17 | `notification-class` | rustbac |
| 21 | `controlled-variable-value` | driver |
| 22 | `cov-increment` | rustbac |
| 23 | `date-list` | rustbac |
| 24 | `daylight-savings-status` | driver |
| 25 | `deadband` | rustbac |
| 28 | `description` | rustbac |
| 29 | `description-of-halt` | driver |
| 31 | `device-type` | driver |
| 32 | `effective-period` | rustbac |
| 33 | `elapsed-active-time` | driver |
| 35 | `event-enable` | rustbac |
| 36 | `event-state` | rustbac |
| 37 | `event-type` | driver |
| 38 | `exception-schedule` | rustbac |
| 40 | `feedback-value` | driver |
| 41 | `file-access-method` | driver |
| 42 | `file-size` | driver |
| 43 | `file-type` | driver |
| 44 | `firmware-revision` | rustbac |
| 45 | `high-limit` | rustbac |
| 46 | `inactive-text` | rustbac |
| 47 | `in-process` | driver |
| 48 | `instance-of` | driver |
| 52 | `limit-enable` | rustbac |
| 54 | `list-of-object-property-references` | driver |
| 56 | `local-date` | driver |
| 57 | `local-time` | driver |
| 58 | `location` | driver |
| 59 | `low-limit` | rustbac |
| 62 | `max-apdu-length-accepted` | rustbac |
| 65 | `max-pres-value` | rustbac |
| 69 | `min-pres-value` | rustbac |
| 70 | `model-name` | rustbac |
| 72 | `notify-type` | rustbac |
| 73 | `number-of-apdu-retries` | rustbac |
| 74 | `number-of-states` | driver |
| 75 | `object-identifier` | rustbac |
| 76 | `object-list` | rustbac |
| 77 | `object-name` | rustbac |
| 78 | `object-property-reference` | driver |
| 79 | `object-type` | rustbac |
| 81 | `out-of-service` | rustbac |
| 84 | `polarity` | driver |
| 85 | `present-value` | rustbac |
| 87 | `priority-array` | rustbac |
| 88 | `priority-for-writing` | driver |
| 90 | `program-change` | driver |
| 91 | `program-location` | driver |
| 92 | `program-state` | driver |
| 96 | `protocol-object-types-supported` | driver |
| 97 | `protocol-services-supported` | driver |
| 98 | `protocol-version` | rustbac |
| 99 | `read-only` | driver |
| 100 | `reason-for-halt` | driver |
| 102 | `recipient-list` | rustbac |
| 103 | `reliability` | rustbac |
| 104 | `relinquish-default` | rustbac |
| 106 | `resolution` | rustbac |
| 107 | `segmentation-supported` | rustbac |
| 108 | `setpoint` | driver |
| 110 | `state-text` | driver |
| 111 | `status-flags` | rustbac |
| 112 | `system-status` | rustbac |
| 113 | `time-delay` | rustbac |
| 117 | `units` | rustbac |
| 118 | `update-interval` | rustbac |
| 119 | `utc-offset` | driver |
| 120 | `vendor-identifier` | driver |
| 121 | `vendor-name` | rustbac |
| 123 | `weekly-schedule` | rustbac |
| 124 | `attempted-samples` | driver |
| 125 | `average-value` | driver |
| 126 | `buffer-size` | rustbac |
| 130 | `event-time-stamps` | rustbac |
| 131 | `log-buffer` | rustbac |
| 132 | `log-device-object-property` | rustbac |
| 133 | `enable` | rustbac |
| 134 | `log-interval` | rustbac |
| 135 | `maximum-value` | driver |
| 136 | `minimum-value` | driver |
| 137 | `notification-threshold` | driver |
| 139 | `protocol-revision` | rustbac |
| 141 | `record-count` | rustbac |
| 142 | `start-time` | rustbac |
| 143 | `stop-time` | rustbac |
| 144 | `stop-when-full` | driver |
| 145 | `total-record-count` | rustbac |
| 146 | `valid-samples` | driver |
| 155 | `database-revision` | rustbac |
| 156 | `direct-reading` | driver |
| 160 | `mode` | driver |
| 163 | `silenced` | driver |
| 164 | `tracking-value` | driver |
| 167 | `max-segments-accepted` | driver |
| 168 | `profile-name` | driver |
| 174 | `schedule-default` | rustbac |
| 177 | `count` | driver |
| 186 | `pulse-rate` | driver |
| 197 | `logging-type` | driver |
| 208 | `node-type` | driver |
| 222 | `state-description` | driver |
| 226 | `door-alarm-state` | driver |
| 231 | `door-status` | driver |
| 233 | `lock-status` | driver |
| 235 | `secured-status` | driver |
| 342 | `bit-mask` | driver |
| 344 | `is-utc` | driver |
| 353 | `event-detection-enable` | driver |
| 366 | `channel-number` | driver |
| 370 | `write-status` | driver |
| 371 | `property-list` | driver |
| 372 | `serial-number` | driver |
| 379 | `instantaneous-power` | driver |
| 384 | `power` | driver |
| 397 | `timer-running` | driver |
| 398 | `timer-state` | driver |
| 400 | `ip-address` | driver |
| 412 | `bacnet-ip-udp-port` | driver |
| 420 | `link-speed` | driver |
| 423 | `mac-address` | driver |
| 424 | `network-interface-name` | driver |
| 425 | `network-number` | driver |
| 427 | `network-type` | driver |
| 431 | `current-command-priority` | driver |

Implémentation dans [le driver](../../src/acquisition/drivers/bacnet.rs), [le parseur et les conversions](../../src/acquisition/drivers/bacnet/address.rs), [l'assistant](../../src/acquisition/drivers/bacnet/assistance.rs) et [le lien StateScheduler](../../src/acquisition/drivers/bacnet/schedule_link.rs).
