## Expressions du Designer IHM

### Important

Le système d'expressions décrit dans ce document est **distinct du langage InstantService**.

Il est utilisé exclusivement dans le Designer IHM, notamment pour :

* les bindings ;
* les animations ;
* les propriétés dynamiques des composants.

Les expressions mettent à jour l’affichage à partir des valeurs du contexte.

### Binding simple

Un chemin de variable peut être utilisé directement :

```text
monitoring.temperature
```

Le composant affiche ou utilise directement cette valeur.

### Symboles et faceplates

Les bindings libres d'un faceplate peuvent utiliser les variables du contexte,
les propriétés du symbole (`props.nom`) et les champs relatifs du template
(`this.champ`) et les variables spéciales décrites ci-dessous. Le navigateur
de tags propose ces sources et décrit les variables spéciales dans la langue
de l’interface. Une sélection est insérée immédiatement dans le champ d’expression.

```text
this.temperature > props.seuil && monitoring.enabled
```

Pour un faceplate lié à `batterie1`, `this.temperature` devient
`batterie1.temperature`. La même définition fonctionne donc pour plusieurs
instances, sans modifier ses expressions. Les références dans les chaînes
entre guillemets restent des textes littéraux.

Les actions **Affecter une variable** et **Inverser un booléen** utilisent aussi
le navigateur. Leur cible peut être un chemin du contexte ou un champ relatif
`this.champ`, mais pas une expression ni une propriété `props.*` : les
propriétés du symbole sont des valeurs d'entrée, pas des cibles d'écriture.

Une action peut être portée directement par une instance de symbole, dont le
cadre devient alors interactif. Les événements propagés, comme le clic, le
double-clic ou le clic droit, déclenchent aussi les actions des parents : une
action sur un enfant ne masque pas celle du symbole. Leur coexistence reste
un choix de conception de la vue.

#### Variables spéciales en lecture seule

| Variable | Valeur | Exemple |
| --- | --- | --- |
| `$faceplate` | Nom de la définition de faceplate | `Vanne de régulation` |
| `$instance` | Chemin complet de l’instance liée | `atelier.circuit.vanne` |
| `$state` | Nom de l’état courant du symbole | `Ouvert` |

Ces trois variables sont des chaînes de caractères. Elles peuvent servir dans
les textes, propriétés et bindings du symbole et de ses éléments. Le contexte
est propre à chaque incorporation ; un symbole imbriqué utilise son propre
contexte. `this.champ` continue à désigner les données de l’instance liée.

Exemple de texte dynamique :

```text
$faceplate + " — " + $instance + " : " + $state
```

Entre guillemets, `"$state"` reste le texte littéral `$state`.
Ces valeurs ne sont pas des cibles d’écriture et ne sont pas proposées pour
les actions d’affectation de variable.

**`$state` est interdit dans les règles d’activation d’état**, y compris via
une propriété de symbole qui le référence. Un message explicite signale cet
usage pour éviter une dépendance circulaire. `$faceplate` et `$instance`
restent utilisables dans ces règles.

#### Pilotage des états par règles

Chaque règle associe un état à une expression booléenne. Les règles sont
évaluées de haut en bas : **la première expression qui vaut `true` gagne**.
Si aucune ne correspond, le symbole affiche son état par défaut.

| Priorité | État | Expression d’activation |
| --- | --- | --- |
| 1 | Défaut | `this.defaut` |
| 2 | Ouvert | `this.position >= 95` |
| 3 | Fermé | `this.position <= 5` |
| 4 | En mouvement | `this.position > 5 && this.position < 95` |

Les boutons **Monter** et **Descendre** modifient la priorité. Les règles
peuvent être ajoutées et supprimées ; il n’y a pas de limite à deux états.

Le pilotage suit cette priorité :

1. Règles définies dans la faceplate : dans son éditeur, désélectionner les
   formes puis ouvrir **Bindings → Pilotage de l’état de la faceplate**.
2. Sans règles dans la faceplate, binding défini sur le symbole à l’incorporation.
3. Sans binding à ces deux niveaux, état choisi manuellement.

Lorsqu’un pilotage est défini dans la faceplate, l’incorporation affiche ce
comportement en lecture seule avec un lien vers sa définition. Les expressions
utilisant `this.champ` sont résolues pour chaque instance liée.

#### Binding d’état textuel

Le binding **state** d'une instance de symbole peut aussi recevoir un texte contenant
le nom exact ou l'identifiant d'un état. Il est également disponible dans la
liste des bindings sous **state**. Par exemple,
`monitoring.etat` peut fournir `"Alarme"`, ou une expression constante
`"Alarme"` peut être saisie directement. Un nom inconnu affiche l'état par
défaut ; une valeur non textuelle conserve l'état courant.

Le contenu et les bindings sont actualisés sans rouvrir la vue, y compris
pour les symboles imbriqués et les faceplates. Sans binding d'état, le
sélecteur d'état statique conserve son fonctionnement habituel.

Les mappings IS existants restent prioritaires sur les bindings libres d'une
même propriété graphique. Retirer le mapping permet de définir ou modifier
son binding libre ; les autres propriétés restent indépendantes.

### Expressions arithmétiques

```text
temp.value * 1.8 + 32
```

```text
(max.value + min.value) / 2
```

```text
count.value * 100 / total.value
```

### Comparaisons

```text
status.value == "running"
```

```text
level.value >= threshold.value
```

```text
counter.value != 0
```

### Expressions logiques

```text
temperature.value > 25 && humidity.value < 60
```

```text
alarm.value || warning.value
```

```text
!pump.enabled
```

### Opérateurs

#### Arithmétiques

| Opérateur | Opération | Exemple | Résultat |
| --- | --- | --- | --- |
| `+` | Addition | `7 + 3` | `10` |
| `-` | Soustraction | `7 - 3` | `4` |
| `*` | Multiplication | `7 * 3` | `21` |
| `/` | Division | `7 / 2` | `3.5` |
| `%` | Reste de la division | `7 % 3` | `1` |
| `**` | Puissance : élève le nombre de gauche à la puissance de droite | `2 ** 3` | `8` |

`**` ne multiplie pas les deux nombres : `2 ** 3` signifie `2 × 2 × 2`.
Il est équivalent à `pow(2, 3)`. Une puissance peut aussi être fractionnaire :
`9 ** 0.5` donne `3`.

#### Comparaison

Une comparaison renvoie un booléen : `true` (vrai) ou `false` (faux).

| Opérateur | Comparaison | Exemple | Résultat |
| --- | --- | --- | --- |
| `==` | Égal à | `5 == 5` | `true` |
| `!=` | Différent de | `5 != 5` | `false` |
| `<` | Strictement inférieur à | `3 < 5` | `true` |
| `>` | Strictement supérieur à | `3 > 5` | `false` |
| `<=` | Inférieur ou égal à | `5 <= 5` | `true` |
| `>=` | Supérieur ou égal à | `4 >= 5` | `false` |

Pour comparer un texte, utiliser des guillemets : `"marche" == "marche"`
donne `true`.

#### Logiques

Ces exemples utilisent des valeurs booléennes.

| Opérateur | Opération | Exemple | Résultat |
| --- | --- | --- | --- |
| `&&` | ET : les deux conditions doivent être vraies | `true && false` | `false` |
| `\|\|` | OU : au moins une condition doit être vraie | `true \|\| false` | `true` |
| `!` | NON : inverse le booléen | `!false` | `true` |

#### Groupement

| Opérateur | Utilisation | Exemple | Résultat |
| --- | --- | --- | --- |
| `( )` | Regroupe un calcul pour le réaliser en premier | `(2 + 3) * 4` | `20` |

Sans parenthèses, `2 + 3 * 4` donne `14` : la multiplication passe avant
l’addition. Les parenthèses permettent de rendre explicite le calcul souhaité.

### Fonctions mathématiques

Les fonctions disponibles comprennent :

```text
abs(x)
ceil(x)
floor(x)
round(x)
min(a, b)
max(a, b)
sqrt(x)
pow(x, y)
sin(x)
cos(x)
tan(x)
```

Exemple :

```text
round(temperature.value * 10) / 10
```

### Conversion de température

Pour une propriété `text` :

```text
round(temp.celsius * 1.8 + 32) + "°F"
```

### Visibilité conditionnelle

Pour une propriété `visibility` :

```text
status.value == "active"
```

Une valeur `true` rend le composant visible ; `false` le masque.

### Pourcentage

```text
round(progress.value / total.value * 100) + "%"
```

### Animation

Exemple de transformation :

```text
"rotate(" + (angle.value % 360) + " 100 100)"
```

### Détection automatique

Le Designer distingue automatiquement :

```text
monitoring.temperature
```

d'une expression telle que :

```text
monitoring.temperature * 1.8 + 32
```

Une référence simple est traitée comme un binding direct.

Une expression contenant des opérateurs ou fonctions est évaluée dynamiquement.

### Variables

Les chemins utilisent la notation pointée :

```text
instance.field.subfield
```

Les chaînes de caractères utilisent des guillemets simples ou doubles.

### Ternaire

L'opérateur ternaire `? :` **n'est pas supporté**.

Il ne faut donc pas utiliser :

```text
level.value > 80 ? "high" : "low"
```

Pour obtenir un comportement conditionnel, utiliser plusieurs bindings ou mécanismes conditionnels du Designer.

### Différence avec le langage IS

Le langage IS et ce langage d'expressions ne doivent pas être considérés comme une seule syntaxe.

|                         | Langage IS               | Expressions Designer  |
| ----------------------- | ------------------------ | --------------------- |
| Usage                   | Programmation du système | Bindings / animations |
| `var`                   | Oui                      | Non                   |
| Templates               | Oui                      | Non                   |
| Fonctions utilisateur   | Oui                      | Non                   |
| `%`                     | Non documenté            | Oui                   |
| `**`                    | Non documenté            | Oui                   |
| Fonctions mathématiques | Selon les fonctions IS disponibles | Oui          |
| Ternaire                | Non                      | Non                   |

Pour configurer un affichage, utilisez la syntaxe et les fonctions présentées
dans ce guide ; les instructions et fonctions utilisateur du langage IS ne
sont pas disponibles dans ces champs.
