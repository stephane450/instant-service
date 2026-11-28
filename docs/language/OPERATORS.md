## Opérateurs

### Arithmétiques

| Opérateur | Description              |
| --------- | ------------------------ |
| `+`       | Addition / concaténation |
| `-`       | Soustraction             |
| `*`       | Multiplication           |
| `/`       | Division                 |

```is
var sum = 10 + 5;
var difference = 10 - 5;
var product = 10 * 5;
var quotient = 10 / 5;
```

La concaténation de chaînes utilise également `+`.

```is
var message = "Hello" + " " + "World";
```

### Comparaison

| Opérateur | Description       |
| --------- | ----------------- |
| `<`       | Inférieur         |
| `>`       | Supérieur         |
| `<=`      | Inférieur ou égal |
| `>=`      | Supérieur ou égal |
| `==`      | Égal              |
| `!=`      | Différent         |

Les comparaisons produisent une valeur booléenne.

```is
var a = 5 < 10;
var b = 5 == 5;
var c = 5 != 3;
```

### Logique

| Opérateur | Description |   |    |
| --------- | ----------- | - | -- |
| `&&`      | ET          |   |    |
| `         |             | ` | OU |
| `!`       | NON         |   |    |

```is
var result = (5 > 0) && (10 > 5);
var other = (5 < 0) || (10 > 5);
var inverse = !result;
```

Les opérateurs `&&` et `||` utilisent une évaluation en court-circuit.

### Opérateurs unaires

La négation numérique utilise `-`.

```is
var value = -10;
```

La négation booléenne utilise `!`.

```is
var active = true;
var inactive = !active;
```

### Accès aux objets

Le point `.` permet d'accéder à un attribut ou d'appeler une méthode.

```is
var x = point.x;
var area = rectangle.calculer_aire();
```

### Priorité

De la plus forte à la plus faible :

1. `()`
2. `.`
3. `*`, `/`
4. `+`, `-`
5. `<`, `>`, `<=`, `>=`, `==`, `!=`
6. `&&`
7. `||`

```is
var result = 2 + 3 * 4;
var result2 = (2 + 3) * 4;
```
