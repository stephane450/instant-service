## Templates

Les templates sont les principaux types objets du langage InstantService.

Ils permettent de définir :

* des attributs typés ;
* des valeurs par défaut ;
* des méthodes ;
* de l'héritage ;
* des alarmes ;
* des types imbriqués.

### Déclaration

```is
template Person {
    attribute name: string = "Unknown";
    attribute age: int = 0;
}
```

### Attributs

Les attributs doivent déclarer leur type.

```is
template Config {
    attribute host: string = "localhost";
    attribute port: int = 3000;
    attribute timeout: float = 30.0;
}
```

#### Accès public

Les attributs sont **publics**.

Le langage n'impose aucune encapsulation.

Un attribut peut donc être lu et modifié directement :

```is
var config = new Config {};

println(config.host);

config.host = "server.local";
config.port = 8080;
```

Les méthodes ne sont donc pas nécessaires pour modifier les attributs.

#### Historisation

Le modificateur `historized` active l’enregistrement d’un attribut dans QuestDB
lorsque le module Historian est activé. La règle s’applique à toutes les instances
globales du template, y compris les instances héritées et imbriquées.

```is
template Mesures {
    attribute published historized temperature: IoFloat;
    attribute historized(change, 0.5) pression: IoFloat;
    attribute historized(every 60s) compteur: IoInt;
    attribute historized(every 10s or change 2%) charge: IoFloat;
}
```

| Déclaration | Enregistrement |
| --- | --- |
| `historized` | Sur changement de valeur. |
| `historized(change, 0.5)` | Quand la différence absolue avec le dernier point enregistré dépasse `0.5`. |
| `historized(every 60s)` | Périodiquement, toutes les 60 secondes. |
| `historized(every 10s or change 2%)` | Quand la différence dépasse 2 % ou au bout de 10 secondes depuis le dernier point. |

Les intervalles sont des entiers positifs en `s` ou `ms`. Le relevé périodique
s’effectue toutes les 100 ms, ce qui limite la résolution des enregistrements
périodiques. Un seuil absolu ou en pourcentage est réservé aux types numériques.
Les types `int`, `float`, `bool`, `string` et `Io*` sont pris en charge.
Pour un type `Io*`, le chemin de la série désigne l’attribut lui-même et la
mesure contient sa donnée et sa qualité. Un changement de qualité déclenche un
enregistrement, quel que soit le mode. Le point garde l’horodatage du relevé
par l’historien.

`published` reste indépendant de `historized`. Par exemple, un attribut interne
peut être enregistré et consulté avec les droits de lecture de l’historien.
La règle se modifie sur le template, par déploiement, sans surcharge dans un
bloc `global`.

Les séries déclarées utilisent les chemins courts, par exemple `blinker.value`.
Dans l’onglet **Attributs** de l’éditeur graphique, la colonne **Historisation**
permet de choisir le mode, l’intervalle et le seuil pour chaque attribut.
Enregistre le réglage dans la boîte de dialogue, puis déploie le template
pour l’appliquer.

### Publication des attributs

Un attribut déclaré sans `published` reste utilisable dans le code IS, par
exemple dans une méthode du template. Le Viewer et les autres consommateurs
externes ne peuvent le lire qu’après publication du champ et déploiement du
template. Déclare uniquement les attributs que le consommateur doit lire.

```is
template Equipement {
    attribute published actif: bool = false;
    attribute cycleInterne: int = 0;
}
```

Un faceplate lié à une instance d’`Equipement` peut utiliser `this.actif` dans
une liaison graphique. Il ne peut pas lire `this.cycleInterne`. La publication
rend la valeur accessible. Une liaison graphique est aussi nécessaire pour
qu’elle pilote une forme, un libellé ou un état.

### Création d'instance

```is
var point = new Point {
    x: 10,
    y: 20
};
```

Les attributs non spécifiés utilisent leur valeur par défaut lorsqu'une valeur par défaut est définie.

```is
template Point {
    attribute x: int = 0;
    attribute y: int = 0;
}

var origin = new Point {};
```

### Héritage

Un template peut hériter d'un seul parent.

```is
template Vehicle {
    attribute brand: string = "Unknown";
    attribute year: int = 2024;
}

template Car extends Vehicle {
    attribute doors: int = 4;
}
```

Les attributs hérités sont accessibles directement.

```is
var car = new Car {
    brand: "Toyota",
    year: 2025,
    doors: 4
};

println(car.brand);
```

### Méthodes

```is
template Rectangle {
    attribute width: int;
    attribute height: int;

    function area(): int {
        return width * height;
    }

    function perimeter(): int {
        return 2 * (width + height);
    }
}
```

Utilisation :

```is
var rectangle = new Rectangle {
    width: 10,
    height: 5
};

var area = rectangle.area();
```

### Modification des attributs

Les méthodes peuvent modifier directement les attributs.

```is
template Counter {
    attribute value: int = 0;

    function increment() {
        value = value + 1;
    }
}
```

Mais l'accès direct reste également possible :

```is
var counter = new Counter {};

counter.value = 10;
counter.increment();
```

### Templates imbriqués

Un attribut peut être d'un autre type template.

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

### Template verrouillé

`locked template` protège un template contre sa redéfinition pendant un hot reload.

```is
locked template Config {
    attribute host: string = "localhost";
    attribute port: int = 3000;
}
```

Un template verrouillé peut être remplacé lors du chargement initial du serveur.

Le statut `locked` est exposé dans le snapshot du contexte.

### Limitations

Le langage supporte :

* l'héritage simple ;
* les attributs publics ;
* les méthodes ;
* les alarmes.

Il ne supporte pas :

* l'héritage multiple ;
* les interfaces ;
* les traits ;
* les modificateurs d'accès.
