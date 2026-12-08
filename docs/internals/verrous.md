## Verrous et tâches de fond

Aucune attente de verrou ne peut être infinie, quelle que soit la donnée du
contexte concernée. Cette page décrit les mécanismes qui le garantissent et les
messages à surveiller dans la console.

### Verrous de l'application (`src/lock.rs`)

Tout le code utilise `crate::lock::Mutex` et `crate::lock::RwLock` à la place de
ceux de `std::sync`. Ils ont la même interface et ajoutent trois garanties :

| Garantie | Effet |
| --- | --- |
| Jamais empoisonnés | Une panique sous verrou libère la donnée, qui reste accessible. |
| Durée de détention | Chaque prise exclusive mémorise son heure. |
| Attente bornée | 5 s : l'attente est journalisée avec la durée de détention si elle est connue. 30 s : l'opération qui attend est abandonnée. |

L'abandon est une panique : le déroulement de la pile libère les verrous tenus par
l'opération abandonnée, ce qui rompt un éventuel interblocage. Une exécution de
script abandonnée remet le contexte en état (échéance levée, portées de variables
dépilées) : les exécutions suivantes ne sont pas affectées.

```text
[VERROU] Attente depuis 5.0 s pour un verrou tenu par une opération depuis 6.2 s
[VERROU] Opération abandonnée : attente depuis 30.0 s pour un verrou tenu par une opération depuis 31.2 s
```

### Survie des tâches de fond (`src/supervision.rs`)

Une opération abandonnée ne doit pas arrêter le service. Chaque tâche de fond
journalise l'interruption puis reprend :

| Tâche | Reprise |
| --- | --- |
| Fonctions d'intervalle | Au tick suivant. |
| Drivers d'acquisition | La connexion est relancée après 1 s. |
| Espace d'adressage OPC UA | Construction ou réconciliation rejouée 500 ms plus tard. |
| Pont Historian, écrivain Historian | Au cycle suivant. |
| Observation des plannings | Au tick suivant (1 s). |
| Alertes énergie, purge des sessions IA | Au cycle suivant. |
| Publication des alarmes | La publication suivante est traitée. |
| Requêtes HTTP | Réponse `500` « Opération interrompue », le serveur continue. |

```text
[SUPERVISION] Acquisition 'plc' : cycle interrompu par une panique (…), il sera rejoué
```

### Détenteur bloqué

Abandonner l'attente ne suffit pas si le détenteur ne rend jamais le verrou. Deux
règles l'empêchent :

* **Aucun verrou pendant un `.await`.** Les gardes de `crate::lock` sont déclarées
  dans `clippy.toml` : `cargo clippy -- -W clippy::await_holding_invalid_type` les
  signale.
* **Exécutions limitées.** Une exécution du langage garde le verrou du contexte ;
  son échéance est réglée par `server.execution_timeout_secs` (20 s par défaut).
  Au-delà de 30 s, une opération qui attend le verrou peut être abandonnée avant
  la fin de l’exécution IS. Voir [Durée maximale d'exécution](../language/CONTROL_FLOW.md#durée-maximale-dexécution).

Les lectures OPC UA ne prennent jamais de verrou en attente : voir
[Qualité pendant un verrou](../integrations/OPCUA.md#qualité-pendant-un-verrou).

Les accès disque et réseau faits sous verrou sont bornés : écritures de fichiers
locaux, connexions et écritures TCP de l'Historian avec délais configurés.
