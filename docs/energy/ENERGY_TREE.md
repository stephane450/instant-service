# Organiser les compteurs Energy en arborescence

Pour créer les référentiels et comprendre les modes de mesure et le sous-comptage,
consultez le [guide des compteurs, usages et localisations](ENERGY_METERS.md).

Le sélecteur **Grille | Arborescence** de l’onglet Compteurs affiche une seule
présentation à la fois, sur toute la largeur disponible. La grille reste la vue
initiale ; la préférence choisie est conservée dans le navigateur lorsque le
stockage local est disponible.

## Structure de l’arbre

L’arbre représente les liens entre chaque compteur et son compteur parent. Les localisations et
les usages sont des informations et des critères de filtrage ; ils ne créent pas
de niveaux artificiels dans la filiation.

```text
Général bâtiment A                         4 descendants
├── Général étage 1                       2 descendants
│   ├── Chauffage étage 1                 0 descendant
│   └── Éclairage étage 1                 0 descendant
└── Ventilation bâtiment A                0 descendant
Général bâtiment B                        …
```

Chaque ligne comporte :

| Colonne | Contenu |
| --- | --- |
| Sélection | Case à cocher partagée avec la grille et l’export CSV. |
| Compteur et filiation | Guides verticaux et coudes de filiation, bouton déplier/replier, nom et description sous le nom lorsqu’elle est renseignée. |
| Usage | Badges colorés et édition directe de la liste des usages. |
| Localisation | Chemin complet ; clic pour sélectionner une autre localisation. |
| Unité et état | Unité du compteur et case d’activation directement modifiable. |
| Branche | Nombre total de descendants et nombre exclu par les filtres. |
| Actions | Bouton Modifier ouvrant l’éditeur de compteur existant. |

Les traits de liaison permettent de suivre la filiation entre les compteurs,
y compris lorsque des filtres sont appliqués ou que l’arbre comporte plusieurs pages.

Les racines et les enfants d’un même parent sont triés par nom, avec tri numérique
naturel, puis par identifiant pour départager les noms identiques. Plusieurs
racines sont normales : un compteur sans parent n’est pas considéré en erreur.

## Filtres et sélection

La recherche et les filtres de localisation, usage, état et rôle sont communs aux
deux vues. Un changement de présentation ne les remet pas à zéro et ne modifie
pas la sélection.

Lorsque les filtres excluent un parent d’un compteur correspondant :

- son chemin d’ancêtres est conservé et déplié pour situer le résultat ;
- les ancêtres hors filtre sont atténués et portent la mention « Ancêtre hors filtre » ;
- leurs cases à cocher sont désactivées : le contexte ne devient pas un résultat ;
- les branches sans résultat et sans ancêtre nécessaire ne sont pas affichées.

Par exemple, le filtre « Chauffage » conserve Général bâtiment A et Général étage
1, mais masque Éclairage et Ventilation. Le nombre de descendants d’une branche
reste le nombre réel ; la mention « hors filtre » explique les descendants absents.
Ce nombre n’inclut pas les lignes simplement repliées.

Le bouton **Sélectionner les résultats filtrés** ajoute tous les résultats à la
sélection, y compris ceux situés dans une branche repliée ou une autre page.
Les ancêtres de contexte ne sont pas ajoutés. Les compteurs déjà sélectionnés
restent sélectionnés lorsqu’un filtre les masque ; le total de sélection commun
reste affiché dans l’atelier CSV.

L’export « Résultats filtrés » exporte les résultats, sans ajouter implicitement
les ancêtres. L’option CSV « Inclure les ancêtres » reste disponible.

## Isoler une branche

Le bouton **Isoler la branche** est proposé pour tout compteur possédant des
descendants, même si les filtres les masquent tous. Il efface la recherche et
les filtres de localisation, usage, état et rôle, puis limite le périmètre au
compteur choisi et à tous ses descendants, pas seulement ses enfants directs.

La branche est entièrement dépliée, avec pagination au-delà de 200 lignes. Le
compteur devient une racine de représentation : ses ancêtres extérieurs ne sont
pas affichés et sa filiation réelle reste inchangée. Un bandeau « Branche isolée :
[nom] » reste visible dans les deux présentations. Les nouveaux filtres s’appliquent
à l’intérieur de ce périmètre. **Tous les compteurs** et la réinitialisation des
filtres effacent le périmètre et les autres critères. Si le compteur isolé est
supprimé, le périmètre est automatiquement retiré à l’actualisation.

La sélection n’est pas effacée. L’export des résultats filtrés et la sélection des
résultats respectent la branche isolée ; l’export du projet entier garde son
sens habituel. Cette isolation est locale à la page et n’est pas persistée comme
la préférence Grille / Arborescence.

## Navigation et volumes importants

Les racines sont initialement dépliées d’un niveau. Les boutons permettant de déplier ou replier une branche sont accessibles au clavier. Les commandes
Tout déplier / Tout replier agissent sur la projection affichée. Lorsqu’un filtre
change les résultats, leurs chemins sont dépliés ; une actualisation identique
conserve les branches repliées par l’utilisateur.

L’affichage présente au maximum 200 lignes dépliées par page. Utilisez la pagination
pour parcourir les suivantes. Les filtres, les nombres de descendants et la sélection
prennent en compte tous les compteurs, y compris ceux des autres pages. Dans une
hiérarchie très profonde, le décalage visuel est limité. Les identifiants et les
numéros de niveau ne sont pas affichés dans les lignes de l’arborescence.

Un parent absent ou un cycle dans une ancienne configuration est signalé sur la
ligne concernée. La branche est isolée uniquement dans la représentation pour
rester navigable ; aucune filiation n’est réécrite automatiquement.

## Modifier les compteurs

Les modifications sont enregistrées immédiatement après validation par le serveur.
Le message d’état annonce l’enregistrement ou l’erreur. Il n’y a pas de brouillon
persistant local ni de bouton général « Enregistrer ».

### Déplacer les branches

Une poignée à droite du nom permet de glisser un compteur sur son nouveau parent.
La ligne cible est mise en évidence. Le déplacement modifie uniquement le parent
du compteur déplacé : tous ses descendants conservent leurs liens internes et
suivent donc leur branche. La zone en pointillés permet de remettre une branche
à la racine. Les autres propriétés ne sont ni copiées ni héritées du parent.

Un compteur ne peut pas devenir son propre parent ni être déplacé sous l’un de
ses descendants. La vérification locale est complétée par la validation du graphe
côté serveur. Une cible peut être un ancêtre de contexte hors filtre ; un compteur
hors filtre ne peut pas être la source d’un déplacement.

Au clavier, cliquer sur la poignée sélectionne uniquement ce compteur et place
le focus dans le choix du nouveau parent. Choisir le parent puis utiliser
**Déplacer vers ce parent**. La liste comprend tous les compteurs du projet, noms
et identifiants, même ceux exclus par les filtres ou repliés.

Pour un déplacement groupé, sélectionner plusieurs compteurs puis utiliser cette
même commande. Si un parent et certains de ses descendants sont sélectionnés,
seules les branches supérieures sont rattachées au nouveau parent. Cela évite
d’aplatir leur hiérarchie. Le glisser-déposer déplace toujours la seule branche
saisie avec la poignée, indépendamment de la sélection.

### Modifier les usages, la localisation et l’activation

- **Modifier les usages** ouvre les cases des usages dans la ligne, sans dialogue.
  Choisir au moins un usage, puis appliquer. La liste remplace les usages actuels.
- Cliquer sur la localisation ouvre un sélecteur dans la cellule ; son changement
  est enregistré. « Sans localisation » retire le rattachement. Échap ferme
  l’édition par une actualisation sans changer la valeur.
- La case d’activation est enregistrée au changement ; elle ne propage pas son
  état aux descendants.

Le panneau **Agir sur la sélection** permet de déplacer les branches, d’affecter
une localisation, de remplacer les usages et d’activer ou désactiver plusieurs
compteurs en une seule transaction. La sélection comprend aussi les compteurs
sélectionnés actuellement masqués ; son total reste affiché dans la barre CSV.
Les ancêtres de contexte restent en lecture seule pour l’édition directe.

## Enregistrement et annulation

Vous devez disposer du droit de modification des compteurs pour enregistrer vos
changements. Une opération groupée est enregistrée en une seule fois : si elle
est refusée, aucun des compteurs concernés n’est modifié. Les règles d’alerte et
les autres paramètres des compteurs sont conservés.

Si une autre personne a modifié les mêmes informations entre-temps, l’opération
est refusée et les données sont actualisées. Vérifiez les valeurs affichées avant
de recommencer. Attendez la fin d’un enregistrement avant de lancer une autre
modification.

Cliquez sur **Annuler la dernière modification** pour revenir aux valeurs
précédentes de la dernière opération, y compris lorsqu’elle concernait plusieurs
compteurs. Une modification de configuration intervenue depuis, dans une autre
fenêtre ou via un autre outil, empêche l’annulation. Dans ce cas, un message est
affiché et les données sont actualisées.

Seule la dernière opération peut être annulée. Cette possibilité est perdue à la
fermeture de la page. Si l’annulation n’a pas pu être préparée, le bouton reste
indisponible, même lorsque la modification a bien été enregistrée.

Si l’enregistrement réussit mais que l’affichage ne peut pas être actualisé, un
message distinct vous en informe. Actualisez les données avant de recommencer
l’opération pour éviter de l’appliquer deux fois.

## Voir aussi

Pour préparer des modifications dans un tableur, consultez le guide
[Importer et exporter les compteurs Energy en CSV](ENERGY_CSV.md).
