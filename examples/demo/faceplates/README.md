# Faceplates

Chaque fichier JSON de ce dossier décrit un faceplate associé à un template IS et à un graphique de `project/views` ou `lib/graphics`.

Les définitions sont gérées par l’API du designer. Le dessin source reste dans sa bibliothèque graphique ; son édition directe est réservée au mode Faceplate.

## Pompe de circulation

[pump-supervision.json](pump-supervision.json) associe le template `FaceplatePump` au graphique [PumpSupervision](../views/PumpSupervision.json). Il présente un schéma de pompe et de moteur, l’état de marche et la vitesse en tr/min.

Les mappings relient `running` à l’indicateur de marche et `motor.speed` à l’affichage numérique. Les expressions relatives `this.running` adaptent le libellé et les couleurs à l’instance choisie. Dans le Designer, insérer le faceplate pour `faceplate_demo.pump` ou `faceplate_demo.pump2`.

L’illustration est schématique ; elle n’affiche aucune mesure de pression, de débit ou de puissance absente du template. Le petit exemple `pump-faceplate-demo.json` reste disponible pour les essais.
