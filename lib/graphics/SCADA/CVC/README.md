# Symboles CVC

La bibliothèque est organisée par fonction de l’équipement, puis par famille.
Les fichiers JSON contiennent des formes natives éditables, un repère `tag`
modifiable, un point d’ancrage et une miniature. Les instances se redimensionnent
dans le designer avec leurs poignées.

```text
CVC/
├── Thermique/
│   └── Echangeurs/           Échangeurs à plaques et tubulaires
├── TraitementAir/
│   ├── Batteries/            Batteries chaudes et froides à eau
│   ├── Gaines/               Tronçons droits, coude, dérivation et réduction
│   ├── Filtres/              Filtre à panneau plissé et filtre à poches
│   ├── Recuperation/         Récupérateur air-air à plaques, flux croisés
│   └── Ventilation/          Ventilateur à intégrer dans une gaine
└── Instrumentation/
    ├── Temperature/          Sondes à immersion, en gaine et d’ambiance
    ├── Pression/             Sonde de pression différentielle
    └── Humidite/             Sonde d’humidité ambiante
```

Les équipements communs restent dans `SCADA/Equipements/Pompes`,
`SCADA/Equipements/Entrainements`, `SCADA/Vannes` et `SCADA/Stockage` :
ils peuvent être utilisés dans les installations CVC sans être dupliqués ici.

Les futurs générateurs (chaudières, groupes froids, pompes à chaleur) se rangent
dans `Thermique/Production`. Les futures centrales de traitement d’air, filtres
et registres se rangent sous `TraitementAir`, dans leurs familles respectives.
Les nouveaux instruments se rangent par grandeur mesurée sous `Instrumentation`.

Pour composer une CTA, insérer les tronçons de `TraitementAir/Gaines`, les
redimensionner à la largeur et à la hauteur voulues, puis les envoyer à
l’arrière-plan avec la commande du designer. Placer ensuite les équipements
au-dessus. Les gaines ont un fond transparent, des extrémités ouvertes et des
parois gris bleu discrètes. Le repère est vide par défaut pour ne pas encombrer
le fond ; il peut être renseigné dans les substitutions de texte du symbole.

La gaine horizontale mesure 600 × 160 à l’insertion, avec l’ancrage au centre
de son entrée gauche. La gaine verticale mesure 160 × 400 et s’ancre au centre
de son entrée supérieure. Le coude et la dérivation en T utilisent une section
de 160 ; la réduction passe de 200 à 100. Les trois raccords s’ancrent au centre
de leur entrée gauche. Les dimensions restent ajustables ; conserver les
proportions du coude pour garder sa courbure circulaire. Pour raccorder les
tronçons, aligner leurs extrémités et harmoniser leurs sections.

La sonde de température en gaine ne contient
pas de gaine : son ancrage est au niveau du raccord de montage, à poser sur
la paroi. Le ventilateur de gaine ne contient ni raccord de gaine ni socle :
son ancrage est au centre de la roue. Ces deux symboles ont un fond transparent.
La sonde à immersion conserve sa conduite de contexte.

Les couleurs chaudes et froides distinguent les circuits ou le type de batterie ;
elles ne représentent pas un état de fonctionnement. Les niveaux et indications
sont illustratifs : aucune liaison à une donnée du runtime n’est prédéfinie.
