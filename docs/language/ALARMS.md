# Alarmes

Une déclaration `alarm` crée une instance du type builtin `Alarm` en lecture seule. Le mot-clé `when` introduit la condition qui rend l’alarme active. Les options de configuration sont facultatives.

```is
template Cuve {
    attribute temperature: float = 20.0;
    alarm surchauffe(
        label: "Température cuve",
        normal_label: "Température normale",
        fault_label: "Température trop élevée",
        severity: "high",
        priority: 10
    ) when temperature > 80.0;
}
```

| Propriété | Type | Valeur |
| --- | --- | --- |
| active | bool | Condition évaluée |
| state | string | normal ou active |
| label | string | Libellé général, avec le nom de la déclaration par défaut |
| normal_label, fault_label | string | Libellés facultatifs, avec le libellé général par défaut |
| display_label | string | Libellé adapté à l’état courant |
| severity | string | Gravité configurée, medium par défaut |
| priority | int | Priorité configurée, 0 par défaut |
| timestamp | int | Horodatage de l’état initial ou de la dernière transition |
| activated_at | int | Dernière activation, ou 0 avant la première |
| cleared_at | int | Dernier retour à la normale, ou 0 avant le premier |

Les horodatages sont exprimés en microsecondes Unix. Une réévaluation qui conserve le même état conserve aussi les horodatages.

Dans un script, lire par exemple `cuve.surchauffe.active` ou `cuve.surchauffe.display_label`. Dans un synoptique, sélectionner le chemin d’une propriété d’une instance globale. Les propriétés sont disponibles dans le sélecteur de variables, l’instantané et les mises à jour WebSocket.

Le runtime évalue la condition après l’initialisation, puis après une écriture sur un attribut référencé dans `when`, y compris via une référence partagée. Les alarmes de tous les ancêtres s’appliquent. Une déclaration homonyme dans un descendant remplace celle de l’ancêtre.
