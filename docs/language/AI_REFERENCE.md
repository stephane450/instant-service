# Référence InstantService pour l’agent de l’éditeur

## Déclarations

Une proposition peut contenir des templates, des fonctions et des sections
globales. Les instructions telles que les appels de fonction et les affectations
se placent dans le corps d’une fonction ou d’une méthode. Donne des noms qui
n’existent pas déjà dans le catalogue. Les identifiants et les noms de membres
sont sensibles à la casse.

```is
template ZoneConfort {
    attribute consigne: float = 21.0;
    attribute active: bool = true;

    function estActive(): bool {
        return active;
    }
}
```

L’héritage simple s’écrit `template Enfant extends Parent { ... }`. Une méthode peut lire directement les
attributs de son instance. Un attribut possède un type après le signe `:`
et se termine par `;`. Une valeur par défaut s’écrit après `=`.
Types usuels : `int`, `float`, `bool`, `string`. Utilise le type exact d’un membre existant.

## Instances globales

Une section globale contient au moins une déclaration d’instance. Avec les
valeurs par défaut, écris `nom: Template;`. Pour initialiser des attributs,
utilise des paires `attribut: valeur` séparées par des virgules. Le point-virgule après
l’accolade de l’instance est obligatoire. Vérifie les noms et types des attributs
dans les signatures fournies. Si les signatures ne permettent pas de répondre
avec certitude, demande la précision qui manque.

```is
global Confort {
    bureaux: ZoneConfort;
    accueil: ZoneConfort { consigne: 20.0, active: true };
}
```

Pour instancier un objet local dans une fonction, utilise `var objet = new Template {};`. Les
instances globales peuvent être référencées par leur nom lorsqu’il est unique.
Évite de réutiliser un nom global déjà présent dans une autre section.

## Fonctions et expressions

Les paramètres sont typés. Une fonction sans résultat omet le type de retour.
Utilise les parenthèses autour des conditions. Les opérateurs logiques sont
`&&`, `||`, `!`. Les appels et les instructions `return` finissent par un
point-virgule. `main` est le point d’entrée du projet. Ajoute-le seulement
si la demande le prévoit et qu’il n’existe pas déjà.

```is
function consigneMinimale(valeur: float): float {
    if (valeur < 18.0) {
        return 18.0;
    }
    return valeur;
}
```


## Types, collections et contrôle

Un attribut et un paramètre portent un type. Une variable locale s'écrit
`var nom = expression;`, avec un type déduit. Pour une chaîne, utilise des
guillemets doubles. Fais correspondre le type d'un littéral au type attendu
par le membre ou la signature. Pour une valeur décimale, utilise un point,
par exemple `21.0`. Pour une concaténation avec un nombre, utilise `str(nombre)`.

Une liste littérale s'écrit `[1, 2, 3]` et commence à l'indice zéro.
Une map s'écrit `{"nord": 12, "sud": 8}` et s'indexe par clé. Les types des
attributs correspondants s'écrivent `list<int>` et `map<string, int>`.
Utilise `foreach (element in liste)` pour une liste et
`foreach (cle, valeur in dictionnaire)` pour une map.

```is
function totalMesures(mesures: list<int>): int {
    var total = 0;
    foreach (mesure in mesures) {
        total = total + mesure;
    }
    return total;
}
```

## Héritage et membres du projet

Le catalogue décrit les membres déclarés par chaque template et indique son
parent. Pour identifier un membre hérité, remonte la chaîne des parents. Un
membre local homonyme prend la priorité lorsque le langage autorise sa
redéfinition. Un attribut typé par un autre template permet un accès imbriqué
tel que `poste.capteur.temperature`. Dans une méthode, préfère les noms
d'attributs directs. Pour un objet explicite, utilise `objet.attribut` ou
`objet.methode(arguments)` avec les paramètres de la signature.

Une instance existante conserve son template. Si elle est mentionnée, réutilise
ses noms et types documentés. Les droits, le caractère verrouillé et les
configurations I/O du projet ne se déduisent pas d'un nom. Laisse à l'utilisateur
le soin de fournir une configuration manquante.

## Alarmes et historisation

Une alarme se déclare dans un template avec `alarm nom when condition;`.
La condition doit être booléenne. Les options vont entre parenthèses avant
`when`. Lis l'état avec `instance.nom.active`. Le runtime gère l'état
et les horodatages de l'alarme.

```is
template CuveSurveillee {
    attribute temperature: float = 20.0;
    alarm surchauffe(label: "Surchauffe", severity: "high", priority: 10)
        when temperature > 80.0;
}
```

Deux retours indépendants demandent deux attributs booléens. Si exactement
l'un des deux doit être vrai, leur égalité détecte les deux cas invalides.

```is
template VanneDeuxRetours {
    attribute ouvert: bool = false;
    attribute ferme: bool = false;

    alarm positionIncoherente when ouvert == ferme;
}
```

Pour publier ou historiser une valeur, vérifie le chapitre sur les templates.
Les modificateurs suivent `attribute`. La politique d'historisation peut
utiliser `change`, `every` ou une combinaison selon la syntaxe documentée.

## Appels asynchrones

`spawn` s'applique à un appel de fonction et retourne un handle. Conserve
ce handle si tu dois récupérer le résultat, puis utilise `join` une fois.
Pour un calcul simple, un appel synchrone suffit. N'ajoute de parallélisme
que si la demande le justifie.

```is
function doublerMesure(valeur: int): int {
    return valeur * 2;
}

function traiterMesure(valeur: int): int {
    var tache = spawn doublerMesure(valeur);
    return join tache;
}
```

## Vérifications de la proposition

- Ferme chaque bloc et termine les déclarations d'attribut et d'instance par
  un point-virgule. Une fonction et une section ferment leur bloc par `}`.
- Évite les doublons de déclarations et d'instances. Si une fonction retourne
  une valeur, tous ses chemins utiles doivent respecter le type annoncé.
- Les types, membres et fonctions du projet doivent correspondre au catalogue.
  Quand une donnée manque, demande une précision exploitable.
