## Schedulers

#### Vue d'ensemble

Le système de planification d'InstantService permet d'associer des **états à des périodes temporelles** et de déterminer automatiquement l'état actif à un instant donné.

Les mécanismes de planification sont intégrés au runtime InstantService et peuvent être utilisés par différents composants de la plateforme.

Le système comprend notamment :

* `StateScheduler` ;
* les états numériques ;
* les intervalles hebdomadaires ;
* les intervalles avec période de validité ;
* les intervalles liés aux jours fériés ;
* les états par défaut ;
* la persistance JSON ;
* l'API REST ;
* l'interface Web ;
* l'intégration OPC UA.

---

### Configurer un premier planning

Déclarez une instance globale de `StateScheduler` dans le projet IS. Elle apparaît dans **Planning** après chargement du projet. Utilisez le sélecteur pour l'ouvrir, puis créez les états dans **États disponibles**. Donnez à chaque état une valeur entière, un nom et une couleur. Cochez **Par défaut** pour l'état attendu en dehors des plages.

Pour une plage récurrente, restez dans **Hebdomadaire** et utilisez **Ajouter un intervalle** ou peignez la grille avec l'état sélectionné. Pour une fermeture ponctuelle, ouvrez **Modifier les exceptions**, ajoutez une période et deux transitions, par exemple `08:00 → Réduit` et `18:00 → Rendre la main`. Enregistrez puis vérifiez l'état courant ou interrogez le planning à une date donnée depuis IS.

### StateScheduler

`StateScheduler` est le principal type builtin de planification.

Il permet de définir un ensemble d'états et de leur associer des intervalles temporels.

Exemple :

```javascript
global schedules {
    heating: StateScheduler;
}
```

Un scheduler peut ensuite contenir des états comme :

```text
15 → Hors-gel
20 → Confort
25 → Boost
```

et des périodes :

```text
Lundi
08:00 → 18:00 → état 20
18:00 → 22:00 → état 15
```

Le scheduler détermine ensuite l'état correspondant à un jour et une heure donnés.

---

### États

Un état est identifié par une valeur numérique.

Il peut également posséder :

* un nom ;
* une couleur ;
* éventuellement le statut d'état par défaut.

Exemple conceptuel :

```text
Valeur    Nom          Couleur
--------------------------------
15        Hors-gel     #95a5a6
20        Confort      #e74c3c
25        Boost        #f39c12
```

Les états sont propres à chaque instance de `StateScheduler`.

Deux schedulers peuvent donc définir des ensembles d'états différents.

---

### Intervalles temporels

Les intervalles représentent les périodes pendant lesquelles un état doit être actif.

Un intervalle hebdomadaire est défini par :

```text
jour
heure début
minute début
heure fin
minute fin
état
```

Exemple :

```text
Lundi 08:00 → 18:00 → état 20
```

Les bornes des plages peuvent inclure des secondes et des centièmes,
par exemple `08:00:15.25`. La fin est exclue. Utilisez `24:00` comme fin
de journée. Dans le JSON, chaque borne conserve `hour` et `minute`.
Les champs facultatifs `second` et `hundredth` valent zéro en leur absence.
Une borne `{"hour":8,"minute":0,"second":15,"hundredth":25}` représente
08:00:15.25. Les fichiers qui contiennent uniquement `hour` et `minute`
gardent leur précision à la minute.

La numérotation des jours est :

| Valeur | Jour     |
| -----: | -------- |
|    `0` | Lundi    |
|    `1` | Mardi    |
|    `2` | Mercredi |
|    `3` | Jeudi    |
|    `4` | Vendredi |
|    `5` | Samedi   |
|    `6` | Dimanche |

---

### Résolution d'un état

Le StateScheduler évalue d'abord la période de validité globale. En dehors de ses bornes inclusives, il renvoie l'état par défaut, éventuellement `null`. Dans la période, il applique la première exception active selon la priorité et l'ordre de la liste. Une exception qui rend la main laisse la suivante prendre effet. Lorsque toutes les exceptions ont rendu la main, le planning de base reprend.

Un jour reconnu par le calendrier `Holidays` associé utilise les plages fériées du planning de base. Les autres jours utilisent les intervalles ordinaires, avec leurs éventuelles bornes de dates. `get_current_state()` revient à l'état par défaut quand aucune plage ne s'applique. `get_state_at_date()` peut renvoyer `null` pour une plage libre à l'intérieur de la période valide.

---

### Intervalles avec dates

Un scheduler peut également limiter un intervalle à une période calendaire.

Exemple :

```text
01/10/2025 → 31/03/2026
```

Cela permet notamment de créer des plannings saisonniers.

Conceptuellement :

```mermaid
flowchart TD
    I["Intervalle hebdomadaire<br/>Jour : lundi<br/>Heure : 08:00 → 18:00<br/>État : 20"] --> V1[2025-10-01]
    V1 --> V2[2026-03-31]
```

Un intervalle n'est applicable que lorsque la date courante se trouve dans sa période de validité.

---

### Jours fériés

Le système de planification peut intégrer le type builtin `Holidays`.

Une instance `Holidays` permet d'identifier les dates considérées comme jours fériés.

Un `StateScheduler` peut alors posséder des intervalles spécifiques aux jours fériés.

```mermaid
flowchart TD
    D[Date] --> H[Holidays]
    H -->|Férié| HI[Holiday interval]
    H -->|Normal| WI[Weekly interval]
    HI --> E[État]
    WI --> E
```

Les intervalles spécifiques aux jours fériés sont destinés à prendre priorité sur les intervalles hebdomadaires normaux lorsqu'ils sont applicables.

---

### État par défaut

Un scheduler peut définir un état par défaut.

Cet état est utilisé lorsqu'aucun intervalle applicable ne correspond à la date et à l'heure demandées.

Exemple :

```text
État par défaut = 15 (Hors-gel)
```

Si aucun intervalle n'est actif :

```mermaid
flowchart TD
    G[get_current_state] --> A[Aucun intervalle]
    A --> D[État par défaut]
    D --> V["15"]
```

Si aucun état par défaut n'est défini, la résolution peut retourner `null` lorsqu'aucun état ne correspond.

---

### Méthodes du template StateScheduler

Les signatures ci-dessous s'appellent sur une instance, par exemple `chauffage.get_current_state()`. Les arguments entre crochets sont facultatifs. Les méthodes de modification renvoient `void`, sauf indication contraire.

#### Lire et identifier un planning

| Méthode | Résultat et usage |
|---|---|
| `get_current_state()` | `int` ou `null`. Calcule l'état à l'heure locale du serveur. Utilise l'état par défaut quand aucune plage ne s'applique. |
| `get_state(day: int, hour: int, minute: int)` | `int` ou `null`. Interroge le jour hebdomadaire demandé avec la date locale d'aujourd'hui pour les règles calendaires. |
| `get_state_at_date(day: int, hour: int, minute: int, date: string)` | `int` ou `null`. Interroge une date `AAAA-MM-JJ` précise. Fournissez aussi le jour de semaine correspondant, car l'API reçoit les deux séparément. |
| `get_state_at_time(day: int, time: string, date: string)` | `int` ou `null`. Variante de `get_state_at_date` avec une heure précise, par exemple `"08:00:15.25"`. |
| `get_description()` | `string`. Renvoie le libellé affiché dans le sélecteur. |
| `set_description(description: string)` | Modifie le libellé. Le champ `description` offre aussi un accès en lecture et en écriture. |
| `get_bacnet_schedule_mismatch()` | `bool` ou `null`. Indique l'écart du dernier relevé BACnet. `null` signifie qu'aucun relevé n'est disponible. |

Dans les méthodes horaires, `day` va de `0` pour lundi à `6` pour dimanche.
`get_state` et `get_state_at_date` interrogent la minute indiquée à la seconde
et au centième zéro. Utilisez `get_state_at_time` pour interroger un instant
plus précis. À l'intérieur de la période de validité, ces trois méthodes
peuvent renvoyer `null` pour une plage libre. Pour une simulation qui doit
appliquer le défaut, traitez ce cas dans le script.

#### Modifier les états

| Méthode | Usage |
|---|---|
| `add_state(value: int, name: string, color: string [, is_default: bool])` | Ajoute un état. Utilisez une couleur telle que `"#38a169"`. Passez `true` pour désigner cet état comme défaut. |
| `update_state(value: int, name: string, color: string [, is_default: bool])` | Modifie le nom, la couleur et le statut par défaut de l'état identifié par sa valeur. L'argument omis vaut `false`. |
| `remove_state(value: int)` | Supprime un état et les intervalles qui y font référence. Les transitions d'exception correspondantes rendent la main. |
| `clear_states()` | Vide la palette des états. Utilisez aussi `clear()` si vous souhaitez vider les plages et les exceptions. |
| `states_count()` | `int`. Nombre d'états définis. |
| `get_states_json()` | `string`. Palette des états au format JSON. |

#### Modifier les intervalles, calendriers et exceptions

Dans le tableau suivant, `plage` désigne les six arguments `day: int, start_hour: int, start_minute: int, end_hour: int, end_minute: int, state: int`. La fin d'une plage est exclue. Les deux arguments de date sont à fournir pour les variantes datées. Utilisez une date `AAAA-MM-JJ` ou `null` pour chaque borne ouverte.

| Méthode | Usage |
|---|---|
| `add_interval(plage)` | Ajoute une plage hebdomadaire. Un chevauchement est refusé. |
| `add_interval_overwrite(plage)` | Ajoute la plage et remplace les portions hebdomadaires qui se chevauchent. |
| `add_interval_with_dates(plage, start_date, end_date)` | Ajoute une plage ordinaire limitée à des dates inclusives. |
| `add_interval_overwrite_with_dates(plage, start_date, end_date)` | Version avec remplacement des parties recouvertes. |
| `add_holidays_interval(plage, start_date, end_date)` | Ajoute une plage utilisable les jours du calendrier `Holidays` associé. |
| `add_holidays_interval_overwrite(plage, start_date, end_date)` | Version avec remplacement des parties fériées recouvertes. |
| `add_timed_interval(day: int, start: string, end: string, state: int, start_date: string, end_date: string, holiday: bool, overwrite: bool)` | Ajoute une plage avec des heures `HH:MM`, `HH:MM:SS` ou `HH:MM:SS.cc`. Une date vide laisse la borne ouverte. `holiday` sélectionne les plages fériées et `overwrite` autorise le découpage des plages recouvertes. |
| `set_holidays(calendar: Holidays)` | Associe un calendrier partagé. L'affectation au champ `holidays` est également disponible. |
| `get_holidays()` | Renvoie l'instance `Holidays` associée, ou aucune valeur si le planning n'en a pas. |
| `clear_holidays()` | Détache le calendrier. |
| `set_exceptions_json(json: string)` | Remplace les exceptions à partir d'un tableau JSON et conserve la période de validité. |
| `configure_exceptions_json(json: string)` | Remplace les exceptions et la période de validité à partir d'un objet JSON. |
| `clear()` | Vide les intervalles ordinaires, les plages fériées et les exceptions. Les états et la période de validité restent disponibles. |
| `len()` | `int`. Compte les intervalles ordinaires et fériés. |
| `is_empty()` | `bool`. Vrai si le planning ne contient ni intervalle ordinaire, ni plage fériée, ni exception. |

#### Charger, enregistrer et exporter

| Méthode | Usage |
|---|---|
| `load_from_json(json: string)` | Charge les intervalles, états, exceptions et la période de validité dans l'instance existante. Appelez `save()` pour les enregistrer. |
| `load_from_file(path: string)` | Charge le planning depuis un fichier et en fait la source utilisée par `save()`. |
| `save()` | Enregistre le planning dans son fichier source ou dans un fichier de configuration par défaut si aucune source n'est connue. |
| `save_to_file(path: string)` | Enregistre une copie dans le fichier indiqué. |
| `to_json()` | `string`. Exporte une vue du planning, qui peut inclure le dernier relevé BACnet pour consultation. Ce relevé n'est pas persisté par `save()`. |

### API REST

Les instances `StateScheduler` déclarées globalement sont automatiquement exposées par l'API REST.

Exemple :

```javascript
global schedules {
    heating: StateScheduler;
}
```

Utilisez le nom technique de l'instance tel qu'il apparaît dans la liste de l'API, indépendamment de son libellé dans l'éditeur.

La liste des schedulers disponibles est accessible via :

```http
GET /api/schedulers
```

Une méthode peut être appelée avec :

```http
POST /api/schedulers/{name}/{method}
```

avec les arguments dans :

```json
{
    "args": []
}
```

Pour calculer l'état du lundi 12 janvier 2026 à 10 h 30, envoyez la requête suivante avec une session autorisée.

```http
POST /api/schedulers/heating/get_state_at_date
Content-Type: application/json

{"args":[0,10,30,"2026-01-12"]}
```

Pour une modification prise en charge par la sauvegarde REST, comme l'ajout d'un intervalle ou la mise à jour des exceptions, ajoutez `"persist": true` au corps de la requête.

Pour ajouter une plage hebdomadaire le lundi de 08:00:15.25 à 08:00:45.50,
passez les deux horaires sous forme de chaînes. Les dates vides laissent la
plage sans limite de dates. Les deux booléens sélectionnent ici une plage
ordinaire et la vérification des chevauchements.

```http
POST /api/schedulers/heating/add_timed_interval
Content-Type: application/json

{"args":[0,"08:00:15.25","08:00:45.50",1,"","",false,false],"persist":true}
```

Interrogez ensuite le planning au début de la plage.

```http
POST /api/schedulers/heating/get_state_at_time
Content-Type: application/json

{"args":[0,"08:00:15.25","2026-01-12"]}
```

---

### Interface Web

Une interface Web dédiée aux schedulers est disponible.

Elle permet notamment de :

* sélectionner une instance ;
* visualiser le planning ;
* ajouter des intervalles ;
* modifier des intervalles ;
* supprimer des intervalles ;
* gérer les états ;
* définir l'état par défaut ;
* importer une configuration JSON ;
* exporter une configuration JSON ;
* gérer les intervalles des jours fériés.

Le sélecteur des schedulers est trié par libellé, selon la langue de l'interface,
avec un ordre naturel pour les nombres (par exemple, « Zone 2 » avant « Zone 10 »).
Il affiche la description, ou le nom si la description est absente ou vide.
Si plusieurs instances ont le même libellé, leur nom est ajouté entre parenthèses :
« Chauffage (chauffage_rdc) », « Chauffage (chauffage_etage) ».
L'identification des instances reste basée sur leur nom. Au premier chargement,
la première instance de la liste triée est sélectionnée.

Pour ouvrir directement un scheduler depuis un synoptique ou un favori, passer
son **nom technique** (et non sa description) dans le paramètre d'URL `scheduler` :

```text
/schedulers/?scheduler=chauffage_rdc
```

Le nom doit être encodé comme une valeur de paramètre d'URL si nécessaire
(par exemple avec `encodeURIComponent` lors de la construction du lien).
La sélection cible le nom exact, y compris sa casse, même si plusieurs schedulers
ont la même description. Sans ce paramètre, ou avec une valeur vide, la première
instance triée reste sélectionnée. Si le nom est introuvable, un avertissement
indique le nom demandé et celui du premier scheduler sélectionné à sa place.
Si aucun scheduler n'est disponible, le message habituel l'indique.
Le paramètre définit la sélection initiale ; le sélecteur reste utilisable ensuite.

L'interface utilise directement l'API REST.

Elle ne possède donc pas une configuration scheduler indépendante.

```mermaid
flowchart BT
    S[StateScheduler] --> R[API REST]
    R --> W[Interface Web]
```

---

### Persistance

La configuration d'un scheduler peut être représentée en JSON.

Elle peut être :

* chargée depuis une chaîne JSON ;
* chargée depuis un fichier ;
* sauvegardée dans un fichier ;
* exportée en JSON.

Exemple conceptuel :

```json
{
    "intervals": [],
    "holidays_interval": [],
    "states": [],
    "exceptions": [],
    "effective_period": { "start": "2026-01-01", "end": null }
}
```

Les méthodes de persistance sont :

```text
load_from_json()
load_from_file()
save()
save_to_file()
to_json()
```

La persistance permet notamment de conserver les configurations de planification en dehors du programme IS.

---

### Modifications partagées

Les modifications d'un planning depuis l'interface Web, un programme ou l'API portent sur le même planning. Elles sont visibles depuis les autres accès autorisés.


### Intégration OPC UA

Lorsqu'un scheduler est mappé vers OPC UA, l'intégration utilise l'instance existante du runtime.

Le scheduler n'est pas recréé pour OPC UA.

```mermaid
flowchart TD
    S[StateScheduler] --> M[OPC UA Mapping]
    M --> O[OPC UA Server]
```

Les détails de l'intégration OPC UA sont documentés séparément.

---

### Validation

Les opérations de modification du scheduler doivent respecter les règles de validation du type `StateScheduler`.

Notamment :

* les jours doivent être compris entre `0` et `6` ;
* les heures vont de `0` à `23`, avec `24:00` réservé à la fin de journée ;
* les minutes et les secondes vont de `0` à `59` ;
* les centièmes vont de `0` à `99` ;
* l'heure de début doit être antérieure à l'heure de fin ;
* les intervalles incompatibles ou chevauchants doivent être refusés selon les règles du scheduler ;
* les valeurs d'états doivent correspondre aux états définis lorsque cette contrainte s'applique ;
* les dates doivent respecter le format attendu.

Les validations sont appliquées quelle que soit l'origine de l'opération.

Ainsi, une opération provenant du langage et une opération provenant de l'API REST doivent respecter les mêmes règles métier.

---

### Exemple en langage IS

Exécutez cette configuration une première fois sur une instance vide. Les modifications suivantes peuvent être faites dans **Planning** ou depuis un script.

```is
global plannings {
    chauffage: StateScheduler;
    fermetures: Holidays;
}

function main() {
    chauffage.set_description("Chauffage atelier");
    chauffage.add_state(0, "Réduit", "#4a5568", true);
    chauffage.add_state(1, "Confort", "#38a169");
    chauffage.add_interval(0, 8, 0, 18, 0, 1);

    fermetures.add_date("2026-01-05");
    chauffage.set_holidays(fermetures);
    chauffage.add_holidays_interval(0, 10, 0, 12, 0, 0, null, null);

    // Lundi ordinaire : Confort (1).
    println(chauffage.get_state_at_date(0, 10, 30, "2026-01-12"));
    // Lundi férié : Réduit (0).
    println(chauffage.get_state_at_date(0, 10, 30, "2026-01-05"));

    chauffage.save();
}
```

Associez `Holidays` lors de l'initialisation du projet si le calendrier vient d'une instance IS partagée. Les dates du calendrier et les plages du StateScheduler sont configurées séparément.

Pour limiter le planning à janvier et imposer l'état `0` de 10 h à 12 h le lundi 12 janvier, passez le JSON suivant sous forme de chaîne à `configure_exceptions_json`, puis appelez `save()`. À midi, l'état `null` rend la main au planning ordinaire.

```json
{
  "exceptions": [
    {
      "calendar": {"type": "date_range", "start": "2026-01-12", "end": "2026-01-12"},
      "priority": 2,
      "transitions": [
        {"time": "10:00:00", "state": 0},
        {"time": "12:00:00", "state": null}
      ]
    }
  ],
  "effective_period": {"start": "2026-01-01", "end": "2026-01-31"}
}
```

### Différence entre Scheduler et StateScheduler

Le terme **scheduler** désigne le mécanisme général de planification.

`StateScheduler` désigne le type builtin concret fourni par InstantService.

```mermaid
flowchart TD
    Sc[Scheduler] --> St[StateScheduler]
    St --> E[États]
    St --> I[Intervalles]
    St --> C[Calendrier]
    St --> J[Jours fériés]
    St --> P[Persistance]
```

La documentation générale des schedulers décrit donc l'architecture et les concepts.

La documentation décrit l'API et le comportement détaillé du type.


## Exceptions horaires

Dans **Exceptions horaires**, configurez une date, une période inclusive ou les jours du calendrier `Holidays` associé. Les calendriers BACnet importés sont conservés dans le fichier local et restent utilisables hors connexion.

Chaque exception contient des transitions horaires et une priorité de 1 à 16. La priorité 1 est la plus forte. À priorité égale, la première exception active de la liste l'emporte. **Rendre la main**, représenté par un état `null`, laisse l'exception suivante s'appliquer ou reprend le planning de base. Les transitions se réinitialisent chaque jour et peuvent préciser les centièmes de seconde.

Depuis un script, `set_exceptions_json` remplace la liste des exceptions. `configure_exceptions_json` enregistre ensemble `exceptions` et `effective_period`. Une borne `start` ou `end` à `null` laisse la période ouverte de ce côté.

## Transfert BACnet

**Charger depuis BACnet** et **Publier le planning local vers BACnet** portent sur le même ensemble de propriétés.

| Propriété | Contenu transféré |
|---|---|
| `Weekly_Schedule` | La semaine type, avec ses secondes et centièmes. |
| `Schedule_Default` | L'état par défaut et son type BACnet. Un défaut `NULL` est conservé après rechargement du fichier. |
| `Exception_Schedule` | Les dates ou références de calendrier, les transitions, les priorités, l'ordre à priorité égale et les restitutions `NULL`. |
| `Effective_Period` | Les deux bornes de validité, éventuellement ouvertes. |
| `Calendar.Date_List` | Les règles des calendriers référencés. L'import en conserve une copie locale. La publication peut écrire sur un objet `Calendar` existant après confirmation. |

Le chargement lit et valide la configuration complète avant de sauvegarder le fichier local. Si une lecture échoue, y compris celle du dernier calendrier, le planning précédent reste utilisable. Les plages datées et fériées de l'ancien modèle local sont conservées au chargement. Pour les publier, convertissez-les en exceptions horaires.

La publication prépare les écritures avant d'en envoyer une et vérifie chaque propriété modifiée par relecture. Modifier un `Calendar` partagé demande une confirmation distincte. Si sa liste de dates diffère et que l'autorisation est refusée, aucune propriété n'est écrite. Si l'équipement applique une écriture puis perd l'acquittement, le diagnostic indique que son résultat est indéterminé. Si la relecture échoue après acquittement, le diagnostic précise cette étape. Dans les deux cas, les écritures suivantes s'arrêtent et le diagnostic liste les propriétés déjà vérifiées. Une nouvelle publication relit l'équipement avant de reprendre. [Guide BACnet](../integrations/BACNET.md)

### Repérer une divergence

La barre d'actions affiche le planning sélectionné et le nombre de divergences. Le sélecteur indique **BACnet** pour les plannings liés et **Divergence BACnet** pour ceux dont le dernier relevé diffère du calcul local. Cliquez sur **Divergences** pour ouvrir la liste filtrée, ou recherchez un planning par nom ou description. La liste s'actualise toutes les 30 secondes.

Le panneau BACnet affiche les deux valeurs et l'heure du relevé. **Comparer les horloges** compare l'heure civile du serveur et celle de l'équipement.

### Contrôler une divergence BACnet depuis IS

Appelez la méthode sur le StateScheduler lié au planning BACnet. Par exemple, avec l'instance `chauffage` du guide :

```is
println(chauffage.get_bacnet_schedule_mismatch());
```

| Retour | Signification |
|---|---|
| `true` | L'état calculé localement diffère du `Present_Value` au moment du dernier relevé. |
| `false` | Les deux états concordent. |
| `null` | Aucun relevé BACnet n'est disponible pour la comparaison. |

La méthode consulte le dernier relevé déjà disponible. Pour examiner un décalage d'horloge, utilisez **Comparer les horloges** dans le panneau BACnet.
