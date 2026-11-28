// Exemples de code Instant Service

const examples = {
    hello: `// Hello World simple
function main() : void {
    var message = "Hello, Instant Service!";
    println(message);
}`,

    template: `// Exemple de template simple
template Person {
    attribute name: string;
    attribute age: int;
    attribute isAdult: bool;
    
    function greet() : string {
        return "Bonjour, je m'appelle " + self.name;
    }
    
    function checkAge() : void {
        if (self.age >= 18) {
            self.isAdult = true;
            println("Adulte");
        } else {
            self.isAdult = false;
            println("Mineur");
        }
    }
}

function main() : void {
    var person = new Person {
        name: "Alice",
        age: 25,
        isAdult: false
    };
    
    println(person.greet());
    person.checkAge();
}`,

    operators: `// Test des nouveaux opérateurs ! et !=
function main() : void {
    println("=== Test des opérateurs NOT (!) et NotEqual (!=) ===");
    println("");
    
    // Opérateur NOT
    var isTrue = true;
    var isFalse = !isTrue;
    println("!true = " + str(isFalse));
    println("!false = " + str(!false));
    println("");
    
    // Opérateur NotEqual
    var x = 10;
    var y = 20;
    var z = 10;
    
    println("10 != 20 = " + str(x != y));
    println("10 != 10 = " + str(x != z));
    println("");
    
    // Comparaisons avec différents types
    println("\"hello\" != \"world\" = " + str("hello" != "world"));
    println("\"hello\" != \"hello\" = " + str("hello" != "hello"));
    println("");
    
    // Combinaisons
    println("!(10 > 5) = " + str(!(10 > 5)));
    println("!(10 == 20) = " + str(!(10 == 20)));
    println("");
    
    // Utilisation dans conditions
    if (x != y) {
        println("x est différent de y ✓");
    }
    
    if (!false) {
        println("!false est vrai ✓");
    }
    
    if (!(x == y)) {
        println("!(x == y) est vrai ✓");
    }
}`,

    functions: `// Fonctions et types
function add(a: int, b: int) : int {
    return a + b;
}

function multiply(a: float, b: float) : float {
    return a * b;
}

function greet(name: string) : string {
    return "Bonjour " + name + "!";
}

function isEven(n: int) : bool {
    return (n / 2) * 2 == n;
}

function main() : void {
    println("Addition: " + str(add(5, 3)));
    println("Multiplication: " + str(multiply(2.5, 4.0)));
    println(greet("Alice"));
    println("10 est pair: " + str(isEven(10)));
    println("7 est pair: " + str(isEven(7)));
}`,

    loops: `// Boucles et itérations
function main() : void {
    // Boucle while
    println("=== Boucle while ===");
    var i = 0;
    while (i < 5) {
        println("i = " + str(i));
        i = i + 1;
    }
    println("");
    
    // Liste et foreach
    println("=== Foreach sur liste ===");
    var numbers = [1, 2, 3, 4, 5];
    foreach (num in numbers) {
        println("Nombre: " + str(num));
    }
    println("");
    
    // Map et foreach
    println("=== Foreach sur map ===");
    var ages = {"Alice": 25, "Bob": 30, "Charlie": 35};
    foreach (name, age in ages) {
        println(name + " a " + str(age) + " ans");
    }
}`,
};

// Charger un exemple
function loadExample(exampleName) {
    if (examples[exampleName]) {
        return examples[exampleName];
    }
    return null;
}
