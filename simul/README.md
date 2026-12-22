<!--
 * Copyright 2025 Stéphane Berruer
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 -->
# Simulateurs InstantService

Le [générateur DXF](dxf/README.md) produit deux indices d'un plan hospitalier
fictif pour tester l'import et le réimport dans le Designer, sans automate ni serveur.

Les deux simulateurs peuvent tourner en même temps sur la machine de la démo.

| Simulateur | Adresse par défaut | Données de la démo |
| --- | --- | --- |
| [Modbus TCP](#modbus-tcp) | 127.0.0.1:1502 | Tension, courant, puissance et énergie des compteurs CTA et Sous-station |
| [BACnet/IP](#bacnetip) | 127.0.0.1:47808 | Sondes CVC et chambres du plan DXF, états et vitesses d'équipement, programmations horaires |

Lancez les simulateurs dans deux terminaux, puis ouvrez **InstantService Demo**.
L'accueil affiche les kW et les kWh des deux compteurs. **Détail du comptage
électrique** ouvre les mesures triphasées complètes. Les boutons **CTA** et
**Sous-station** ouvrent les synoptiques BACnet. **Communications** affiche
l'état des trois connexions, leur dernière lecture réussie et le nombre de
points en erreur via les objets système InstantService.
Les expressions utilisent les identifiants stables automateCVC,
compteurModbusCTA et compteurModbusSousStation sous communications.

Les commandes ci-dessous partent de la racine du dépôt. **Ctrl+C** arrête le
simulateur du terminal. Un redémarrage réinitialise les valeurs simulées, y
compris les index d'énergie.

## Modbus TCP

Le serveur utilise PyModbus et demande Python 3.10 ou plus récent. Il écoute
sur le port 1502, accessible sans
privilèges administrateur. Préparez l'environnement Python une première fois.

### Windows PowerShell

```powershell
powershell -NoProfile -ExecutionPolicy RemoteSigned -File simul/modbus/start.ps1
```

### Linux et macOS

```sh
sh simul/modbus/start.sh
```

### Centrales de démonstration

[meters.demo.json](modbus/meters.demo.json) configure deux centrales inspirées
des mesures des DIRIS Digiware. Les adresses de registre ci-dessous sont celles
du scénario InstantService.

| Unit ID | Centrale | Variable InstantService |
| --- | --- | --- |
| 10 | CTA | compteurCTA |
| 11 | Sous-station | compteurSousStation |

Chaque connexion lit une trame Modbus 04 de 26 mots à partir de l'adresse
100, toutes les secondes. Les adresses sont exprimées en base zéro.

| Adresse | Mesure | Format |
| --- | --- | --- |
| IR100, IR102, IR104 | Tensions simples L1, L2, L3 en V | FLOAT32:BE |
| IR106, IR108, IR110 | Courants L1, L2, L3 en A | FLOAT32:BE |
| IR112 | Fréquence en Hz | FLOAT32:BE |
| IR114 | Facteur de puissance | FLOAT32:BE |
| IR116 | Puissance active en kW | FLOAT32:BE |
| IR118 | Puissance réactive en kvar | FLOAT32:BE |
| IR120 | Puissance apparente en kVA | FLOAT32:BE |
| IR122 | Index d'énergie active en kWh | FLOAT64:BE |

La puissance et les courants suivent la charge de chaque centrale. Le
simulateur intègre la puissance dans le temps pour calculer les kWh, quelle
que soit la cadence des lectures. Les registres de mesure sont en lecture seule.

### Scénario personnalisé

Ajoutez `--config chemin/mesures.json` à la commande du serveur. Le document
contient une liste `devices`. Chaque centrale possède un `unit_id` unique entre
1 et 247, un nom et une liste `points`. Une liste `points` définie à la racine
sert de table commune aux centrales qui utilisent les mêmes adresses.

Pour une mesure électrique, reprenez un exemple de centrale dans
[meters.demo.json](modbus/meters.demo.json). Choisissez la puissance nominale
(`rated_kw`), la charge relative (`load`), les tension et fréquence nominales,
la plage de facteur de puissance et l'index initial (`initial_kwh`).
Un point associé à une grandeur calculée indique `metric`.

Pour un point indépendant, indiquez `profile`. Cet exemple publie une valeur
triangulaire sur HR40, Unit ID 20.

```json
{
  "devices": [
    {
      "unit_id": 20,
      "name": "Mesure d'essai",
      "points": [
        {
          "table": "HR",
          "address": 40,
          "format": "FLOAT32",
          "order": "BE",
          "profile": { "mode": "triangle", "range": [0, 100], "period_seconds": 30 }
        }
      ]
    }
  ]
}
```

Les profils de charge et les profils indépendants acceptent `fixed`, `sine`,
`triangle` et `square`. Le mode `fixed` produit la borne basse et `square`
bascule à mi-période. Le format peut être UINT16, INT16, UINT32, INT32,
FLOAT32 ou FLOAT64. Les ordres BE, LE, BE_SWAP et LE_SWAP correspondent
au décodage InstantService. Deux points peuvent utiliser la même adresse
dans deux tables distinctes IR et HR.

### Atelier Modbus

Ajoutez `--unit 1` pour retrouver le jeu de tests historique qui couvre les
lectures HR, IR, CO et DI, ainsi que les écritures de registres et de coils.
L'option `--live` fait évoluer HR100, IR100 et CO0 toutes les secondes.

| Adresse InstantService | Valeur témoin |
| --- | --- |
| HR0:UINT16:BE | 4660 |
| HR3:INT16:BE | -42 |
| HR10:FLOAT32:BE, HR12:FLOAT32:LE, HR14:FLOAT32:BE_SWAP, HR16:FLOAT32:LE_SWAP | Environ 123,456 |
| HR20:INT32:BE | -123456 |
| HR24:FLOAT64:BE | 12345,6789 |

Pour changer l'interface ou le port, utilisez `--host` et `--port` et reportez
ces valeurs dans les connexions InstantService.

### Tests Modbus

Avec le Python de l'environnement Modbus, lancez la découverte des tests.
Ils ouvrent un serveur TCP sur un port local temporaire.

```sh
python -B -m unittest discover -s simul/modbus
```

Le guide des connexions, trames et types de données est dans
[Modbus TCP](../docs/integrations/MODBUS.md).

## BACnet/IP

Depuis l’accueil, **Chambres DXF** ouvre le plan de l’aile A. Les vingt
mesures sont fournies par le même simulateur que la CTA. Le fond est déjà
intégré à la vue, sans avoir à générer ou importer un DXF.

Le serveur utilise BACpypes3. Préparez l'environnement Python une première fois.

### Windows PowerShell

```powershell
python -m venv simul/bacnet/.venv
& simul/bacnet/.venv/Scripts/python.exe -m pip install -r simul/bacnet/requirements.txt
& simul/bacnet/.venv/Scripts/python.exe -X utf8 -B simul/bacnet/scheduler.py
```

### Linux et macOS

```sh
sh simul/bacnet/start.sh
```

Le simulateur charge [points.demo.json](bacnet/points.demo.json). Chaque
point définit son type BACnet, son instance, sa plage et son mode
d'évolution. L'option `--points-config` charge un autre fichier JSON.

| Objet | Scénario |
| --- | --- |
| schedule:4 | Horaires CTA, liés à horairesCTA |
| schedule:5 | Horaires Sous-station au centième, liés à horairesSousStation |
| analog-input et binary-value de la démo | Températures, pression, rotation, positions de vannes et états d'équipement |

L'option `--exercise-week-readback` simule une relecture normalisée de la CTA
et un décalage d'un centième sur la Sous-station. Pour changer le port,
utilisez par exemple `--address 127.0.0.1/32:47809` et adaptez la connexion
de démo. Les essais, la structure JSON et le parcours Planning sont
documentés dans le [guide BACnet](bacnet/README.md).
