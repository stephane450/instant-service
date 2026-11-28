## Syntaxe du langage InstantService

### Vue d'ensemble

Le langage InstantService (IS) est un langage propriétaire de template orienté objet.

Il ne s'agit pas de JavaScript.

### Commentaires

Les commentaires sur une ligne utilisent `//`.

```is
// Commentaire
var value = 42;
```

Les commentaires multilignes ne sont pas supportés.

### Variables

Une variable est déclarée avec `var`.

```is
var x = 42;
var name = "Alice";
var active = true;
```

Le type est déterminé dynamiquement à partir de la valeur initiale.

Une variable doit avoir été déclarée avant de pouvoir être réassignée.

```is
var x = 10;

x = 20;
```

`let` n'est pas un mot-clé du langage.

### Instructions

Les instructions se terminent par `;`.

```is
var x = 10;
x = 20;
println(str(x));
```

Les déclarations de blocs ne prennent pas de point-virgule :

```is
template Point {
}

function main() {
}

if (x > 0) {
}

while (x < 10) {
}
```

### Identificateurs

Un identificateur :

* commence par une lettre ou `_` ;
* peut contenir des lettres, chiffres et `_` ;
* est sensible à la casse.

```is
var variable = 10;
var _temp = 20;
var myVariable2 = 30;
```

Exemples invalides :

```is
var 2variable = 10;
var mon-var = 20;
```

### Mots-clés réservés

```text
var
if
else
while
foreach
in
function
return
template
extends
attribute
locked
alarm
when
global
new
spawn
join
int
float
string
bool
void
list
map
range
```

### Structure générale

Un programme peut notamment contenir :

1. des templates ;
2. des sections globales ;
3. des fonctions ;
4. une fonction `main`.

Exemple :

```is
template Point {
    attribute x: int = 0;
    attribute y: int = 0;
}

global application {
    point: Point;
}

function double(x: int): int {
    return x * 2;
}

function main() {
    var p = new Point { x: 10, y: 20 };
    println(str(p.x));
}
```
