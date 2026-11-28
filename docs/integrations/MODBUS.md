## Configuration du driver Modbus TCP

> Note de documentation : cette documentation a été générée et retravaillée avec l'aide de l'IA avant sa validation finale et son commit.

Ce document explique comment configurer une connexion Modbus TCP afin d'acquérir ou d'écrire des données d'équipements industriels (automates, variateurs, capteurs...) vers/depuis le contexte InstantService.

### Vue d'ensemble

Chaque connexion Modbus TCP définit :
- les paramètres réseau (hôte, port, unit id) ;
- des **trames de lecture** groupées, chacune avec sa propre cadence de poll ;
- des **règles d'écriture** par plage d'adresses, choisissant le code fonction adapté à l'équipement.

Les mappings associés à la connexion référencent une **adresse textuelle Modbus** (voir ci-dessous) et un chemin du contexte IS (`context_path`), avec direction (lecture/écriture/bidirectionnel), mise à l'échelle (scaling) et deadband optionnels.

Chaque mapping doit aussi choisir un `io_type` : `int`, `float`, `string` ou `bool`. Le contexte cible doit utiliser respectivement `IoInt`, `IoFloat`, `IoString` ou `IoBool` ; la valeur native est accessible via `.data`, avec `.quality`, `.emission_time` et `.reception_time` comme métadonnées. Le type doit correspondre à la valeur décodée **après scaling** (un scaling actif produit un flottant). Les anciens mappings sans `io_type` ne sont plus acceptés.

### Grammaire de l'adresse textuelle

```
<Préfixe><Adresse>[.<Bit>][:<Format>[:<Ordre>]][@frame_id]
```

Seul `<Préfixe><Adresse>` est obligatoire. Les autres éléments sont optionnels et ont des valeurs par défaut (voir tableaux ci-dessous).

#### 1. Préfixe (type de donnée Modbus)

| Préfixe | Type Modbus | Code fonction lecture | Lecture seule ? | Format autorisé | Index de bit |
|---|---|---|---|---|---|
| `CO` ou `COIL` | Coil | 0x01 (Read Coils) | non (écriture possible) | aucun (toujours booléen) | non applicable |
| `DI` | Discrete Input | 0x02 (Read Discrete Inputs) | oui | aucun (toujours booléen) | non applicable |
| `HR` | Holding Register | 0x03 (Read Holding Registers) | non (écriture possible) | oui | oui (`.N`) |
| `IR` | Input Register | 0x04 (Read Input Registers) | oui | oui | oui (`.N`) |

#### 2. Adresse

Entier `0`-`65535` correspondant à l'offset du registre/coil (convention 0-based, pas la notation Modicon 5 chiffres type `40001`).

#### 3. Bit optionnel — `.<Bit>`

Uniquement sur `HR`/`IR`, et uniquement si le format tient sur 1 registre (`UINT16`/`INT16`, le défaut). Permet de lire un bit précis à l'intérieur du registre.

| Exemple | Signification |
|---|---|
| `HR100` | Registre 100 entier (UINT16) |
| `HR100.3` | Bit n°3 du registre 100 (booléen) |

#### 4. Format — `:<Format>` (HR/IR uniquement, défaut `UINT16`)

| Format | Taille (registres 16 bits) | Type résultant | Remarque |
|---|---|---|---|
| `UINT16` | 1 | Entier non signé | Défaut si omis |
| `INT16` | 1 | Entier signé | |
| `UINT32` | 2 | Entier non signé | |
| `INT32` | 2 | Entier signé | |
| `FLOAT32` | 2 | Flottant simple précision | Format le plus courant pour les mesures |
| `FLOAT64` | 4 | Flottant double précision | Écriture non supportée |
| `STRING<n>` | ⌈n/2⌉ | Chaîne de caractères | `n` = nombre de caractères, ex. `STRING10`. Écriture non supportée |

#### 5. Ordre des mots/octets — `:<Ordre>` (uniquement si le format occupe ≥ 2 registres, défaut `BE`)

| Ordre | Mot de poids fort | Octets dans chaque registre | Cas d'usage typique |
|---|---|---|---|
| `BE` | 1er registre | normal | Convention la plus répandue |
| `LE` | 2ᵉ registre | normal | Automates inversant l'ordre des mots |
| `BE_SWAP` | 1er registre | octets inversés | Équipements avec "byte swap" (ex. certains variateurs) |
| `LE_SWAP` | 2ᵉ registre | octets inversés | Combinaison des deux inversions |

En cas de doute sur l'ordre à utiliser pour un équipement donné, comparer la valeur lue à une valeur connue et ajuster : c'est le réglage le plus souvent mal deviné sur un nouvel équipement.

#### 6. Suffixe `@frame_id` (désambiguïsation)

Uniquement nécessaire si plusieurs trames de lecture (`read_frames`) se chevauchent sur la même adresse — dans ce cas, préciser l'`id` de la trame à utiliser pour ce mapping (voir section suivante). Sans chevauchement, ce suffixe est inutile.

#### Exemples complets

| Adresse textuelle | Lecture | Décomposition |
|---|---|---|
| `HR100` | Registre 100, entier non signé | Préfixe `HR`, format par défaut `UINT16` |
| `HR104:FLOAT32` | Registres 104-105, flottant | Préfixe `HR`, format `FLOAT32` (2 registres), ordre par défaut `BE` |
| `HR104:FLOAT32:BE_SWAP` | Registres 104-105, flottant avec octets inversés | Format `FLOAT32`, ordre `BE_SWAP` |
| `COIL12` | Coil 12, booléen | Préfixe `COIL`, pas de format (implicite) |
| `DI5` | Discrete input 5, booléen, lecture seule | Préfixe `DI` |
| `HR100.3` | Bit 3 du registre 100, booléen | Préfixe `HR`, bit `.3` |
| `HR104:FLOAT32@fast_block` | Registres 104-105, flottant, forcé sur la trame `fast_block` | Suffixe `@frame_id` pour lever une ambiguïté |

### Trames de lecture (regroupement réseau)

Les `read_frames` groupent plusieurs adresses contiguës en une seule requête réseau, chacune avec son propre code fonction, sa plage (`start`/`quantity`) et sa **cadence de poll indépendante** — par exemple une trame critique toutes les 200 ms et un relevé complet toutes les 5 secondes sur la même connexion.

Chaque adresse de mapping est résolue **une seule fois au démarrage** vers la trame qui la couvre. Si aucune trame ne couvre l'adresse, le mapping concerné est simplement ignoré (un seul message de log), sans affecter le reste de la connexion. De même, si une trame échoue (timeout, exception Modbus), seuls les mappings qui en dépendent sont affectés.

### Règles d'écriture

Les `write_rules` définissent, par plage d'adresses, quel code fonction utiliser (`write_single_register` vs `write_multiple_registers`, `write_single_coil` vs `write_multiple_coils`) — utile car certains équipements n'acceptent qu'une des deux formes selon la plage mémoire. Contrairement aux lectures, les écritures ne sont jamais groupées : chaque écriture est individuelle, déclenchée par une détection de changement du contexte à une cadence dédiée (`write_poll_ms`).

### Configuration de connexion (exemple)

```json
{
  "host": "192.168.1.10",
  "port": 502,
  "unit_id": 1,
  "write_poll_ms": 1000,
  "read_frames": [
    { "id": "fast", "function": "holding_registers", "start": 100, "quantity": 4, "poll_ms": 200 },
    { "function": "holding_registers", "start": 100, "quantity": 200, "poll_ms": 5000 }
  ],
  "write_rules": [
    { "range": [100, 119], "function": "write_multiple_registers" },
    { "range": [200, 201], "function": "write_single_register" }
  ]
}
```

#### Champs de connexion

| Champ | Description | Défaut |
|---|---|---|
| `host` | Adresse IP ou nom d'hôte de l'équipement | — |
| `port` | Port TCP Modbus | `502` |
| `unit_id` | Identifiant esclave Modbus | — |
| `write_poll_ms` | Cadence de détection des changements à écrire | `1000` |
| `read_frames[].id` | Identifiant optionnel (désambiguïsation `@frame_id`) | absent |
| `read_frames[].function` | `coils` / `discrete_inputs` / `holding_registers` / `input_registers` | — |
| `read_frames[].start` / `quantity` | Plage de registres couverte par la trame | — |
| `read_frames[].poll_ms` | Cadence de poll propre à cette trame | — |
| `write_rules[].range` | Plage `[start, end]` inclusive | — |
| `write_rules[].function` | `write_single_coil` / `write_single_register` / `write_multiple_coils` / `write_multiple_registers` | — |
