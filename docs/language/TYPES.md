## Types

### Types primitifs

#### int

```is
var value = 42;
var negative = -10;
```

#### float

```is
var temperature = 21.5;
var coefficient = 3.14;
```

#### string

```is
var name = "Alice";
var empty = "";
```

#### bool

```is
var active = true;
var disabled = false;

var result = 5 > 3;
```

#### void

`void` représente l'absence de valeur de retour d'une fonction.

```is
function afficher(message: string) {
    println(message);
}
```

### Templates

Les templates représentent les types objets du langage.

```is
template Point {
    attribute x: int = 0;
    attribute y: int = 0;
}

var p = new Point { x: 10, y: 20 };
```

### Listes

Une liste est une collection dynamique d'éléments typés.

```is
var numbers = [10, 20, 30];

var first = numbers[0];

numbers[1] = 99;
```

Une liste peut être vide :

```is
var values = [];
```

Les types des éléments sont déduits lors de la création.

Pour un attribut de template, le type peut être déclaré explicitement :

```is
attribute items: list<string>;
```

### Maps

Une map associe des clés à des valeurs.

```is
var ages = {
    "Alice": 25,
    "Bob": 30
};

var age = ages["Alice"];

ages["Alice"] = 26;
```

Une map vide :

```is
var values = {};
```

Pour un attribut :

```is
attribute scores: map<string, int>;
```

### Types imbriqués

Un attribut peut utiliser un template comme type.

```is
template Address {
    attribute street: string;
    attribute city: string;
}

template Person {
    attribute name: string;
    attribute address: Address;
}
```

Utilisation :

```is
var address = new Address {
    street: "Main Street",
    city: "Paris"
};

var person = new Person {
    name: "Alice",
    address: address
};

println(person.address.city);
```
