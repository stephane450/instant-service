## Structures de contrôle

### if

Les parenthèses autour de la condition sont obligatoires.

```is
if (age >= 18) {
    println("Majeur");
}
```

### if / else

```is
if (age >= 18) {
    println("Majeur");
} else {
    println("Mineur");
}
```

Les conditions peuvent utiliser des expressions booléennes ou numériques.

```is
if (score > 50 && age >= 18) {
    println("Accès autorisé");
}
```

### while

```is
var i = 0;

while (i < 10) {
    println(str(i));
    i = i + 1;
}
```

Les parenthèses sont obligatoires.

### foreach sur une liste

```is
var numbers = [10, 20, 30];

foreach (n in numbers) {
    println(str(n));
}
```

### foreach sur une map

Une map utilise deux variables : la clé et la valeur.

```is
var ages = {
    "Alice": 25,
    "Bob": 30
};

foreach (name, age in ages) {
    println(name + ": " + str(age));
}
```

### foreach sur un range

```is
foreach (i in range(1, 11)) {
    println(str(i));
}
```

Un range peut également utiliser un pas :

```is
foreach (i in range(0, 20, 3)) {
    println(str(i));
}
```

Les ranges sont générés sans créer une liste complète en mémoire.

### Itération sur des templates

Lorsqu'une liste contient des templates, l'itération permet de modifier les instances correspondantes.

```is
template Point {
    attribute x: int;
    attribute y: int;
}

var points = [
    new Point { x: 1, y: 2 },
    new Point { x: 3, y: 4 }
];

foreach (p in points) {
    p.x = p.x * 10;
}
```

### Limitations

Le langage ne possède pas :

* de boucle `for` classique ;
* de `break` ;
* de `continue` ;
* de `switch/case` ;
* d'opérateur ternaire `? :`.

Pour les boucles comptées, utiliser `foreach` avec `range`.

### Durée maximale d'exécution

Une exécution (fonction d'intervalle, `main`, appel depuis l'interface ou l'API)
garde l'accès exclusif au contexte jusqu'à sa fin. Pour que les autres
traitements (OPC UA, acquisition, interface) ne restent jamais bloqués, elle est
limitée à **20 secondes**. Au-delà, elle s'arrête avec l'erreur :

```text
Exécution interrompue : durée maximale de 20 s dépassée (boucle sans fin ?)
```

La limite est vérifiée à chaque tour de `while` et à chaque appel de fonction.
Les tâches lancées par `spawn` ne sont pas limitées : elles ont leur propre
contexte et peuvent tourner indéfiniment. Un `join` attend au plus jusqu'à
l'échéance de l'exécution qui l'appelle (voir [ASYNC](ASYNC.md#join)).
