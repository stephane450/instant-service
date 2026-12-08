## Exécution asynchrone

Le langage InstantService permet de lancer des fonctions en parallèle avec `spawn` et d'attendre leur résultat avec `join`.

### spawn

```is
var handle = spawn calculer(10);
```

`spawn` :

* lance la fonction dans un thread séparé ;
* retourne immédiatement un handle ;
* permet au programme appelant de continuer.

### join

```is
var result = join handle;
```

`join` bloque jusqu'à la fin du thread et retourne son résultat.

L'attente est bornée par la [durée maximale](CONTROL_FLOW.md#durée-maximale-dexécution)
de l'exécution qui appelle `join`, car celle-ci garde l'accès au contexte. Si la
tâche n'est pas terminée à temps, `join` échoue avec l'erreur
`join interrompu : la tâche spawn N n'est pas terminée…` ; la tâche continue en
arrière-plan.

Un handle ne peut être joint qu'une seule fois.

### Fire-and-forget

Il est possible de lancer une fonction sans récupérer son handle :

```is
spawn logger("Programme démarré");
```

Le programme principal ne bloque pas sur cet appel.

### Exemple

```is
function calculate(x: int): int {
    return x * 2;
}

function main() {
    var h = spawn calculate(10);

    println("Calcul lancé");

    var result = join h;

    println("Résultat: " + str(result));
}
```

### Exécution parallèle

```is
function main() {
    var h1 = spawn calculate(10);
    var h2 = spawn calculate(20);
    var h3 = spawn calculate(30);

    var r1 = join h1;
    var r2 = join h2;
    var r3 = join h3;

    println(str(r1));
    println(str(r2));
    println(str(r3));
}
```

### Restrictions

`spawn` ne peut être appliqué qu'à un appel de fonction.

`join` ne peut être appliqué qu'à un handle retourné par `spawn`.

Les arguments d'un appel `spawn` sont évalués avant le lancement du thread.

Un thread lancé par `spawn` n'a pas de durée maximale : il peut tourner
indéfiniment (boucle de surveillance, traitement continu…). Le service accepte
jusqu'à 64 tâches IS simultanées et 1 024 handles conservés par contexte. Un
`spawn` utilisé seul comme instruction ne conserve aucun handle.

Chaque thread possède son propre contexte d'exécution.

Les sections globales sont clonées pour chaque thread selon le modèle d'exécution du runtime.

### Attention

Le parallélisme réel implique que des opérations concurrentes doivent être conçues avec précaution afin d'éviter les incohérences d'état.
