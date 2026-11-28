# Tuyauteries

`Troncons` contient les tuyaux droits ; `Raccords` contient le coude à 90°,
le té et les réductions. Toutes les formes sont éditables et les instances
peuvent être redimensionnées ou tournées. Le fond est transparent et le repère
est vide par défaut.

Les sections sont des épaisseurs graphiques, pas des diamètres nominaux réels.
Elles correspondent aux raccords des équipements à leur taille d’insertion :

| Section | Équipements |
| --- | --- |
| 12 | Pompes et vannes SCADA |
| 10 | Échangeurs CVC |
| 15 | Cuves SCADA agrandies |

La réduction 12 vers 10 relie les pompes ou vannes aux échangeurs.
La réduction 15 vers 12 relie les cuves aux pompes ou vannes.
Tourner une réduction de 180° pour inverser son sens.

Pour un tronçon horizontal, régler sa longueur en conservant sa hauteur.
Pour un tronçon vertical, régler sa longueur en conservant sa largeur.
Les tronçons 10 et 15 peuvent être tournés de 90° pour un tracé vertical.
Redimensionner les coudes et tés proportionnellement pour conserver des sections
identiques sur leurs branches. Si l’équipement est redimensionné, adapter aussi
la section de son tuyau.

Les extrémités sont ouvertes. L’ancrage se trouve au centre de l’entrée gauche,
ou de l’entrée supérieure du tuyau vertical. Aligner les axes et faire coïncider
les extrémités des tronçons avec les raccords des équipements. Envoyer les tuyaux
à l’arrière-plan pour placer les équipements et leurs brides au-dessus.
