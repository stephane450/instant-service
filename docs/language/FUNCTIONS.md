## Fonctions

### Déclaration

```is
function nom(param1: type1, param2: type2): type_retour {
    // corps
    return valeur;
}
```

Le type de retour peut être omis pour une fonction sans valeur de retour.

### Fonction avec retour

```is
function double(x: int): int {
    return x * 2;
}
```

### Fonction sans retour

```is
function afficher(message: string) {
    println(message);
}
```

### Fonction main

`main` constitue le point d'entrée du programme.

Elle est exécutée au démarrage et lors du relancement du contexte lorsqu'elle est définie.
Elle est facultative : un projet neuf ou contenant uniquement des déclarations peut fonctionner sans `main`.

```is
function main() {
    println("Programme démarré");
}
```

### Return

`return` est utilisable dans une fonction.

```is
function square(x: int): int {
    return x * x;
}
```

### Méthodes

Une fonction déclarée dans un template constitue une méthode et peut accéder directement aux attributs de l'instance.

```is
template Rectangle {
    attribute width: int;
    attribute height: int;

    function area(): int {
        return width * height;
    }
}
```

### Fonction verrouillée

Le mot-clé `locked` empêche la redéfinition d'une fonction pendant un hot reload.

```is
locked function critical_utility(x: int): int {
    return x * 2;
}
```

Une fonction verrouillée peut être remplacée lors du démarrage initial du serveur.
