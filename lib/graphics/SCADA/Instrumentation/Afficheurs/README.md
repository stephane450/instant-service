# Afficheurs de valeurs

Afficheurs communs à la supervision et au CVC, au format compact 160 × 80 :
température, pression, pression différentielle, vitesse de ventilateur en tr/min,
commande de ventilateur en %, débit d’air, humidité et puissance thermique.

Chaque symbole contient quatre textes indépendants :

| Identifiant | Usage |
| --- | --- |
| `label` | Grandeur mesurée |
| `value` | Valeur, non renseignée par défaut (`—`) |
| `unit` | Unité modifiable |
| `tag` | Repère de l’instrument |

Dans les propriétés d’une instance, les substitutions de texte permettent
d’afficher une valeur de présentation, de changer l’unité ou de personnaliser
le repère. Aucun affichage n’est raccordé au runtime par défaut.

Pour une mesure dynamique, créer une copie adaptée du symbole et configurer
le binding texte de sa forme `value` sur la donnée souhaitée. Ne pas définir
de substitution littérale sur `value` pour cette instance : une substitution
remplace le binding texte. Les autres textes restent personnalisables.

Le fond est transparent et le point d’ancrage est le coin supérieur gauche.
Conserver les proportions lors du redimensionnement pour éviter de déformer
les chiffres. La couleur du trait décoratif distingue la famille de mesure ;
elle ne représente pas un état, une qualité de donnée ou une alarme.
