## Sections globales

Les sections globales permettent de déclarer des instances de templates accessibles globalement dans le programme.

### Déclaration

```is
global application {
    config: Config;
    database: Database;
}
```

Les instances sont automatiquement créées et accessibles par leur nom.

```is
function main() {
    println(config.host);
    database.connect();
}
```

Il n'est pas nécessaire d'utiliser `new` pour les instances déclarées dans une section globale.

### Initialisation

Les instances globales sont créées à partir des valeurs par défaut de leur template.

```is
template Config {
    attribute port: int = 3000;
    attribute debug: int = 0;
}

global application {
    config: Config;
}
```

`config.port` vaut donc `3000` à l'initialisation.

### Accès depuis les fonctions

Les fonctions peuvent accéder directement aux instances globales.

```is
function print_config() {
    println(str(config.port));
}

function main() {
    print_config();
}
```

### Accès depuis les méthodes

Les méthodes de templates peuvent également accéder aux instances globales disponibles dans leur contexte.

```is
template Service {
    attribute name: string;

    function start() {
        if (config.debug == 1) {
            println("DEBUG: " + name);
        }
    }
}
```

### Modification

Les instances globales sont des objets normaux et leurs attributs publics peuvent être modifiés directement.

```is
function main() {
    config.debug = 1;
}
```

Les méthodes peuvent également modifier leur état.

### Cas d'utilisation

Les sections globales sont particulièrement adaptées à :

* la configuration ;
* les ressources partagées ;
* certains états applicatifs ;
* les services ou équipements accessibles globalement.

Il est préférable d'éviter d'y placer des données temporaires ou strictement locales.

### Limitation

Une déclaration globale correspond à une instance nommée.

Le mécanisme ne constitue pas un système de collection globale automatique.
