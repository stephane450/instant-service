# Créer ou modifier un KPI

Un KPI calcule une formule à partir de sources nommées. Exemple : `energie / surface`
donne une consommation par mètre carré si `energie` est en kWh et `surface` en m².

## Renseigner l’indicateur

Choisir un **nom**, l’**unité** du résultat, la **catégorie**, la **périodicité de la
courbe** et le **fuseau horaire**. L’unité est une indication de lecture : saisir
« kWh » ne convertit pas une source en Wh. Prévoir la conversion dans le facteur
ou dans la formule.

La périodicité détermine les intervalles des points de courbe : journalier,
mensuel ou annuel. Elle ne choisit pas la fonction d’agrégation des sources.
Pour un ratio mensuel, chaque source est calculée sur le mois, puis la division
est effectuée. La moyenne de ratios journaliers peut donner un autre résultat.

## Choisir les sources

| Source | Valeur utilisée dans la formule |
| --- | --- |
| Constante | Le nombre saisi, par exemple une surface de 500 m². |
| Historian | Une série de relevés, résumée avec la fonction d’agrégation choisie. |
| Compteur | Sa consommation calculée, selon son mode de mesure. Ne pas ajouter une seconde agrégation d’index. |
| Autre KPI | Le résultat de cet indicateur sur l’intervalle demandé. |

Donner à chaque source un nom de variable distinct utilisable dans la formule,
par exemple `energie`, `surface` ou `temperature`.

## Choisir l’agrégation d’une source Historian

L’agrégation transforme **les relevés d’une série sur un intervalle** en un nombre.
Elle ne regroupe pas plusieurs compteurs par lieu ou par usage.

| Fonction | Ce qu’elle fait | Exemple et unité | Quand la choisir ? |
| --- | --- | --- | --- |
| Dernière valeur | Prend le dernier relevé dans l’intervalle. | Températures 18, 20, 19 °C → 19 °C. | Lire un dernier niveau ou état, pas une consommation. |
| Delta d’index | Soustrait la valeur de début à celle de fin. | Index 1 000 → 1 100 kWh aux bornes → 100 kWh. | Consommation depuis un index cumulatif sans remise à zéro. |
| Somme des relevés | Additionne les quantités, sans pondération par la durée. | Lots de 10, 20 et 30 pièces → 60 pièces. | Chaque relevé est une quantité distincte, pas un index ni une puissance. |
| Moyenne temporelle | Pondère les valeurs par le temps écoulé, avec évolution linéaire entre relevés. | 2 kW à 0 h, 4 kW à 1 h et 4 kW à 3 h → environ 3,67 kW sur ces 3 h. | Niveau moyen, température ou puissance moyenne. |
| Minimum | Retient le plus petit relevé dans l’intervalle. | 2, 4, 8 kW → 2 kW. | Creux mesuré. |
| Maximum | Retient le plus grand relevé dans l’intervalle. | 2, 4, 8 kW → 8 kW. | Pic mesuré, sans prétendre connaître les pics entre relevés. |
| Intégrale (heures) | Cumule valeur × durée, avec évolution linéaire entre relevés. | 2 kW à 0 h, 4 kW à 1 h et 4 kW à 3 h → 11 kWh sur ces 3 h. | Transformer une puissance en énergie ou un débit horaire en volume. |

**Somme et intégrale sont différentes** : additionner des puissances de 2 et
4 kW ne donne pas une énergie. Il faut connaître leur durée et intégrer.
La moyenne temporelle de l’exemple n’est pas la moyenne simple des trois valeurs
`(2 + 4 + 4) / 3 = 3,33` : les deux dernières heures ont plus de poids.

**Delta et somme sont différents** : pour des index de 1 000, 1 040 et 1 100 kWh,
la consommation est 100 kWh, pas 3 140 kWh. Si l’index est remis à zéro, préférer
une source **Compteur** adaptée : le simple delta ne corrige pas cette remise à zéro.

## Lire les sommes et les intégrales

Une **somme** additionne les quantités relevées :

$$
S = \sum_{i=1}^{n} x_i
$$

Le symbole $\sum$ signifie « additionner ». Ici, $x_i$ est la quantité du relevé
$i$ et $n$ le nombre de relevés retenus. Pour trois lots de 10, 20 et 30 pièces :

$$
S = 10+20+30 = 60\;\mathrm{pièces}
$$

Une **intégrale** tient compte du temps pendant lequel les valeurs s’appliquent.
Pour une puissance $P(t)$ en kW et un temps $t$ exprimé en heures, l’énergie est :

$$
E = \int_{t_{\mathrm{début}}}^{t_{\mathrm{fin}}} P(t)\,dt
$$

Le symbole $\int$ représente l’accumulation dans le temps. À puissance constante,
2 kW pendant 3 heures donnent :

$$
E = 2\times 3 = 6\;\mathrm{kWh}
$$

Entre des relevés, l’application suppose une évolution linéaire. L’intégrale
est alors la somme des surfaces des trapèzes. Avec les instants en heures :

$$
E = \sum_{i=1}^{n-1}\frac{P_i+P_{i+1}}{2}(t_{i+1}-t_i)
$$

Chaque terme correspond à l’énergie entre deux points. Les $n$ points incluent
les bornes calculées. Une moyenne temporelle divise cette énergie par la durée :

$$
\overline{P} = \frac{E}{t_{\mathrm{fin}}-t_{\mathrm{début}}}
$$

Elle s’exprime en **kW**, tandis que l’énergie s’exprime en **kWh**. Choisir une
moyenne et choisir une intégrale répond donc à deux questions différentes.

## Période, bornes et absence de données

Dernière valeur, somme, minimum et maximum utilisent les relevés à partir du
début inclus et avant la fin exclue. Un relevé exactement à la fin appartient
à l’intervalle suivant.

Delta, moyenne temporelle et intégrale utilisent les valeurs aux bornes. Une
borne entre deux relevés valides peut être interpolée ; l’application suppose
alors une évolution régulière entre ces relevés. Elle ne prolonge pas la courbe
au-delà des données disponibles. Ces calculs exigent au moins deux points de calcul.

Un grand intervalle sans mesure peut fausser une moyenne ou une intégrale malgré
un résultat numérique. Vérifier la couverture et les avertissements de l’aperçu.
Une carte peut utiliser la portion disponible avec un avertissement ; une source
sans couverture suffisante d’un intervalle de courbe contribue zéro avec un
avertissement. Ce zéro n’est pas une mesure réelle de consommation nulle.

## Transformation, facteur et formule

L’ordre est : **transformation de chaque relevé → agrégation → facteur de source
→ formule du KPI**. Dans la transformation, `value` désigne un relevé brut.
Dans la formule finale, utiliser les noms des sources.

Exemple : des quantités en Wh, agrégées par somme puis multipliées par 0,001,
produisent des kWh. Garder le facteur à 1 si aucune conversion n’est nécessaire.
Éviter de convertir deux fois, dans la transformation puis dans le facteur.

## Vérifier et enregistrer

Utiliser **Aperçu** sur une période connue. Vérifier chaque source, l’unité du
résultat et les avertissements avant **Enregistrer**. **Annuler** abandonne la saisie.
Si la formule est refusée, vérifier les noms des variables, les références
sélectionnées et les divisions par une valeur nulle.
