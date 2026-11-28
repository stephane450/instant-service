## Fonctions Built-in

Ce document décrit les **fonctions natives** disponibles dans le langage.

Les fonctions built-in sont des fonctions fournies directement par le runtime du langage. Elles peuvent être appelées depuis les scripts sans déclaration préalable.

> **Important :** une fonction built-in est différente d'un **type builtin**.
> Par exemple, `len()`, `str()` et `sqrt()` sont des fonctions built-in, tandis que `StateScheduler` et `Holidays` sont des types builtin permettant de déclarer des instances.

---

#### Fonctions d'affichage

##### `print(valeur)`

Affiche une valeur sans retour à la ligne.

* **Paramètres** : `any`
* **Retourne** : `void`
* **Type** : procédure

```javascript
print("Hello ");
print("World");

// Affiche : Hello World
```

##### `println(valeur)`

Affiche une valeur suivie d'un retour à la ligne.

* **Paramètres** : `any`
* **Retourne** : `void`
* **Type** : procédure

```javascript
println("Hello World");

// Affiche : Hello World
```

---

#### Fonctions sur les chaînes

##### `len(valeur)`

Retourne la longueur ou le nombre d'éléments d'une valeur supportant cette opération.

La fonction accepte notamment :

* `string`

* `list`

* `map`

* `range`

* **Retourne** : `int`

```javascript
var message = "Bonjour";
var taille = len(message);

println(str(taille)); // 7
```

Avec une liste :

```javascript
var nombres = [1, 2, 3, 4, 5];

println(str(len(nombres))); // 5
```

Avec une map :

```javascript
var ages = {
    "Alice": 25,
    "Bob": 30
};

println(str(len(ages))); // 2
```

Avec un `range` :

```javascript
var r = range(10, 20);

println(str(len(r))); // 10
```

---

##### `concat(string1, string2)`

Concatène deux chaînes de caractères.

* **Paramètres** : `string`, `string`
* **Retourne** : `string`

```javascript
var prenom = "Jean";
var nom = "Dupont";

var complet = concat(prenom, nom);

println(complet);
// JeanDupont
```

L'opérateur `+` peut également être utilisé pour concaténer des chaînes :

```javascript
var message = "Hello" + " " + "World";

println(message);
// Hello World
```

---

#### Fonctions de conversion

##### `str(valeur)`

Convertit une valeur en chaîne de caractères.

* **Paramètres** : `any`
* **Retourne** : `string`

```javascript
var nombre = 42;
var texte = str(nombre);

println(texte);
// 42
```

Exemple avec un nombre décimal :

```javascript
var decimal = 3.14;
var texte = str(decimal);

println(texte);
// 3.14
```

Cette fonction est également utile pour afficher des valeurs non textuelles avec `print()` ou `println()`.

---

##### `num(string)`

Convertit une chaîne de caractères en nombre.

* **Paramètres** : `string`
* **Retourne** : `float`
* **Erreur** : si la chaîne ne peut pas être convertie en nombre

```javascript
var texte = "123.45";
var valeur = num(texte);

println(str(valeur));
// 123.45
```

Une chaîne représentant un entier est également acceptée :

```javascript
var texte = "42";
var valeur = num(texte);

println(str(valeur));
// 42.0
```

---

#### Fonctions mathématiques

Les fonctions mathématiques acceptent des valeurs numériques (`int` ou `float`).

##### `abs(x)`

Retourne la valeur absolue de `x`.

* **Paramètres** : `int` ou `float`
* **Retourne** : `float`

```javascript
var negatif = 0 - 15.5;
var positif = abs(negatif);

println(str(positif));
// 15.5
```

---

##### `min(a, b)`

Retourne la plus petite des deux valeurs.

* **Paramètres** : deux nombres
* **Retourne** : `float`

```javascript
var petit = min(10, 25);
// 10

var petit2 = min(3.5, 2.1);
// 2.1
```

---

##### `max(a, b)`

Retourne la plus grande des deux valeurs.

* **Paramètres** : deux nombres
* **Retourne** : `float`

```javascript
var grand = max(10, 25);
// 25

var grand2 = max(3.5, 2.1);
// 3.5
```

---

##### `sqrt(x)`

Retourne la racine carrée d'un nombre.

* **Paramètres** : `int` ou `float`
* **Retourne** : `float`
* **Erreur** : si `x` est négatif

```javascript
var racine = sqrt(16);

println(str(racine));
// 4.0
```

```javascript
var racine = sqrt(2);

println(str(racine));
// 1.41421...
```

---

##### `pow(base, exposant)`

Retourne `base` élevée à la puissance `exposant`.

* **Paramètres** : deux nombres
* **Retourne** : `float`

```javascript
var resultat = pow(2, 10);
// 1024.0

var carre = pow(5, 2);
// 25.0

var cube = pow(3, 3);
// 27.0
```

---

#### Fonctions sur les collections

##### `add(liste, element)`

Ajoute un élément à une liste.

* **Paramètres** : `list`, `element`
* **Retourne** : `void`

```javascript
var nombres = [1, 2, 3];

add(nombres, 4);
add(nombres, 5);

println(str(nombres));
// [1, 2, 3, 4, 5]
```

##### `add(map, cle, valeur)`

Ajoute une entrée à une map.

* **Paramètres** : `map`, `key`, `value`
* **Retourne** : `void`

```javascript
var ages = {
    "Alice": 25
};

add(ages, "Bob", 30);
add(ages, "Charlie", 35);

println(str(ages));
// {"Alice": 25, "Bob": 30, "Charlie": 35}
```

`add()` est donc une fonction surchargée dont le comportement dépend du type de collection fourni.

---

##### `removeat(liste, index)`

Supprime l'élément situé à l'index indiqué.

* **Paramètres** : `list`, `int`
* **Retourne** : `list`

```javascript
var nombres = [10, 20, 30, 40];

removeat(nombres, 1);

println(str(nombres));
// [10, 30, 40]
```

---

##### `keys(map)`

Retourne la liste des clés d'une map.

* **Paramètres** : `map`
* **Retourne** : `list`

```javascript
var ages = {
    "Alice": 25,
    "Bob": 30,
    "Charlie": 35
};

var noms = keys(ages);

foreach (nom in noms) {
    println(nom);
}
```

---

##### `values(map)`

Retourne la liste des valeurs d'une map.

* **Paramètres** : `map`
* **Retourne** : `list`

```javascript
var ages = {
    "Alice": 25,
    "Bob": 30,
    "Charlie": 35
};

var ages_list = values(ages);

var total = 0;

foreach (age in ages_list) {
    total = total + age;
}

println("Somme: " + str(total));
// Somme: 90
```

---

#### Fonction `range`

##### `range(fin)`

Génère une séquence numérique allant de `0` à `fin - 1`.

* **Retourne** : `Range`

```javascript
var r = range(5);

foreach (i in r) {
    println(str(i));
}

// 0
// 1
// 2
// 3
// 4
```

---

##### `range(debut, fin)`

Génère une séquence allant de `debut` à `fin - 1`.

```javascript
var r = range(5, 10);

foreach (i in r) {
    println(str(i));
}

// 5
// 6
// 7
// 8
// 9
```

---

##### `range(debut, fin, pas)`

Génère une séquence avec un pas personnalisé.

```javascript
var r = range(0, 20, 3);

foreach (i in r) {
    println(str(i));
}

// 0
// 3
// 6
// 9
// 12
// 15
// 18
```

##### Caractéristiques de `Range`

`range()` retourne un objet `Range` qui produit les valeurs à la demande.

La séquence n'est donc pas matérialisée sous forme d'une liste complète en mémoire.

L'utilisation d'un `range` reste ainsi efficace pour les grandes séquences :

```javascript
var somme = 0;

foreach (i in range(1, 1000001)) {
    somme = somme + i;
}
```

Le `Range` utilise une quantité de mémoire constante par rapport au nombre de valeurs générées.

---

### Exemples d'utilisation

#### Calcul mathématique

Les fonctions built-in peuvent être combinées avec les fonctions utilisateur :

```javascript
function calculer_distance(
    x1: float,
    y1: float,
    x2: float,
    y2: float
): float {

    var dx = x2 - x1;
    var dy = y2 - y1;

    var distance = sqrt(pow(dx, 2) + pow(dy, 2));

    return distance;
}

var dist = calculer_distance(0, 0, 3, 4);

println(str(dist));
// 5.0
```

---

#### Formatage de messages

```javascript
template Person {

    attribute name: string;
    attribute age: int;

    function introduce() {

        var msg = concat("Je m'appelle ", name);
        msg = concat(msg, " et j'ai ");
        msg = concat(msg, str(age));
        msg = concat(msg, " ans");

        println(msg);
    }
}
```

---

#### Validation d'une valeur

```javascript
function valider_positif(valeur: float): float {

    if (valeur < 0) {
        return abs(valeur);
    }

    return valeur;
}
```

---

### Tableau récapitulatif

| Fonction   | Paramètres              | Retourne | Description                          |
| ---------- | ----------------------- | -------- | ------------------------------------ |
| `print`    | `any`                   | `void`   | Affiche sans retour à la ligne       |
| `println`  | `any`                   | `void`   | Affiche avec retour à la ligne       |
| `len`      | `string/list/map/range` | `int`    | Retourne la taille                   |
| `concat`   | `string, string`        | `string` | Concatène deux chaînes               |
| `str`      | `any`                   | `string` | Convertit en chaîne                  |
| `num`      | `string`                | `float`  | Convertit en nombre                  |
| `abs`      | `number`                | `float`  | Valeur absolue                       |
| `min`      | `number, number`        | `float`  | Minimum                              |
| `max`      | `number, number`        | `float`  | Maximum                              |
| `sqrt`     | `number`                | `float`  | Racine carrée                        |
| `pow`      | `number, number`        | `float`  | Exponentiation                       |
| `add`      | `list, element`         | `void`   | Ajoute un élément à une liste        |
| `add`      | `map, key, value`       | `void`   | Ajoute une entrée à une map          |
| `removeat` | `list, index`           | `list`   | Supprime un élément                  |
| `keys`     | `map`                   | `list`   | Retourne les clés                    |
| `values`   | `map`                   | `list`   | Retourne les valeurs                 |
| `range`    | `end`                   | `Range`  | Génère une séquence `[0..end-1]`     |
| `range`    | `start, end`            | `Range`  | Génère une séquence `[start..end-1]` |
| `range`    | `start, end, step`      | `Range`  | Génère une séquence avec un pas      |

---

### Fonctions built-in et types builtin

Le langage distingue deux notions.

#### Fonctions built-in

Les fonctions built-in sont appelées directement :

```javascript
var taille = len("Bonjour");
var texte = str(42);
var racine = sqrt(16);
```

Elles fournissent des opérations natives au langage.

#### Types builtin

Dans une section `global`, utilisez `instance: Type;` pour les valeurs par défaut, ou `instance: Type { champ: expression, ... };` pour renseigner des champs. Dans une fonction, utilisez `new Type { champ: expression, ... }` pour les types que le script peut créer.

| Type | Création | Champs acceptés dans l’initialiseur |
| --- | --- | --- |
| `StateScheduler` | Déclaration globale ou `new StateScheduler { ... }` | `description: string`, `holidays: Holidays`, tous deux facultatifs |
| `Holidays` | Déclaration globale ou `new Holidays {}` | Aucun |
| `IoInt`, `IoFloat`, `IoString`, `IoBool` | Déclaration globale, `new` ou attribut de template | `data` du type correspondant, `quality: int`, `emission_time: int`, `reception_time: int`, tous facultatifs |
| `Alarm` | Déclaration `alarm` dans un template | Options dans les parenthèses de la déclaration |
| `SystemCommunications`, `Communication` | Création automatique par le runtime | Aucun |

Les [types primitifs, listes et maps](TYPES.md) s’initialisent par expression. Un `range` s’obtient avec [`range(...)`](#fonction-range).

##### `StateScheduler` et `Holidays`

```is
global schedules {
    heating: StateScheduler {
        description: "Chauffage",
        holidays: frenchHolidays
    };
    frenchHolidays: Holidays;
}

function setup_schedule() {
    frenchHolidays.add_date("2026-01-01");
    heating.add_state(0, "Réduit", "#4a5568");
    heating.add_state(1, "Normal", "#38a169", true);
    heating.add_interval(2, 8, 0, 18, 0, 1);
    heating.add_holidays_interval(2, 10, 0, 16, 0, 0, null, null);
}
```

- `description` remplace le libellé chargé ou, à défaut, le nom de l’instance globale.
- `holidays` attend l’instance elle-même, par exemple `holidays: frenchHolidays`. Le calendrier peut être déclaré après le scheduler ou dans une autre section globale. Plusieurs schedulers peuvent partager la même instance et voient alors les modifications de ses dates.
- Pour changer le calendrier après la création, utilisez `heating.set_holidays(frenchHolidays)` ou `heating.holidays = frenchHolidays;`. Pour le détacher, utilisez `heating.clear_holidays()`.
- Les états et les plages horaires se configurent par méthode, comme dans `setup_schedule()`, ou via la configuration persistée. Dans l’exemple, `2` désigne le mercredi (`0` pour lundi) et les deux `null` laissent la plage fériée sans bornes de dates. Pour lire l’état calculé dans le script, utilisez `heating.get_current_state()`.
- Une déclaration globale `Holidays` charge la configuration persistée associée au nom de l’instance, si elle existe. Ajoutez des dates avec `add_date("AAAA-MM-JJ")` et utilisez `save()` pour enregistrer le calendrier nommé.

##### Mesures `IoInt`, `IoFloat`, `IoString` et `IoBool`

| Type | Type de `data` | Valeur par défaut |
| --- | --- | --- |
| `IoInt` | `int` | `0` |
| `IoFloat` | `float` | `0.0` |
| `IoString` | `string` | `""` |
| `IoBool` | `bool` | `false` |

Les métadonnées `quality`, `emission_time` et `reception_time` valent `0` par défaut. Pour une valeur de départ ordinaire, renseignez `data`. Les métadonnées exposées aux interfaces externes sont en lecture seule.

```is
template Sensor {
    attribute temperature: IoFloat { data: 21.5 };
    attribute enabled: IoBool;
}

global measurements {
    sensor: Sensor;
    counter: IoInt { data: 10 };
}

function read_measurements() {
    var label = new IoString { data: "Local technique" };
    println(label.data);
    println(counter.data);
}
```

##### `Alarm`

Utilisez `alarm nom(options) when condition;` dans un template. Les options facultatives sont `label: string`, `normal_label: string`, `fault_label: string`, `severity: string` et `priority: int`. Sans option, utilisez `alarm nom when condition;`. Le runtime crée l’instance en lecture seule pour chaque instance du template. Voir [Alarmes](ALARMS.md) pour un exemple et les propriétés calculées.

##### `SystemCommunications` et `Communication`

Le runtime crée `system.communications`, accessible aussi via `communications`, puis y expose un objet `Communication` en lecture seule pour chaque connexion configurée. Dans le DSL, référencez ces objets directement à partir de leur chemin. Le type racine existe aussi sans connexion configurée.

```is
function read_plc_state(): string {
    return communications.plc.state;
}
```

Cet exemple suppose une connexion dont l’identifiant est `plc`. La clé du chemin est l’identifiant de configuration. Si cet identifiant ne peut pas servir d’identifiant DSL ou commence par `_connection_`, utilisez `_connection_` suivi des octets UTF-8 de l’identifiant encodés en hexadécimal minuscule. Par exemple, `plc-1` devient `_connection_706c632d31`.

| Type | Champs disponibles en lecture sur chaque connexion |
| --- | --- |
| `string` | `connection_id`, `name`, `protocol`, `state`, `errors`, `diagnostic_code`, `last_success` |
| `bool` | `enabled` |
| `int` | `point_count`, `error_count` |

---

### Notes techniques

* Les fonctions mathématiques retournent des `float`.
* `print()` et `println()` sont des procédures et retournent `void`.
* `num()` peut générer une erreur d'exécution lorsque la conversion échoue.
* `sqrt()` génère une erreur lorsque son argument est négatif.
* `range()` retourne un `Range` et ne crée pas une liste contenant l'ensemble des valeurs.
* `add()` est surchargée pour les listes et les maps.
* Les fonctions built-in sont enregistrées par le runtime et sont disponibles sans déclaration dans le script.

