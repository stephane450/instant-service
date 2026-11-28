# Appliquer une modification en sécurité

Avant d'appliquer une modification à chaud, l'éditeur vérifie si une suppression ou un renommage concerne un élément encore utilisé. Le panneau d'impact liste les références concernées et permet d'accéder aux éléments à corriger.

Une suppression ou un renommage encore référencé est refusé. Annuler l'opération, corriger les dépendances, puis réessayer. Ce contrôle concerne aussi la suppression d'une section globale.

Les ajouts et les modifications qui ne font disparaître aucun nom ne sont pas bloqués par cette analyse ; ils restent soumis à la validation du programme.

## Récupérer après un échec de démarrage

Si le projet échoue à la validation ou à l'exécution, ouvrir l'élément fautif, le corriger puis cliquer sur **Déployer**, avec les redéfinitions autorisées.

Les corrections de plusieurs éléments peuvent être accumulées. Après une tentative de déploiement, la réouverture d'un élément reprend son brouillon, même si le projet ne peut pas encore être activé. La prévisualisation ne conserve pas de brouillon et n'exécute pas le programme.

Ces brouillons sont perdus au redémarrage ou au relancement du contexte tant que le projet n'a pas pu être validé et sauvegardé. Conserver séparément les corrections nécessaires avant de relancer.

Le projet complet doit être valide avant activation. Après validation, le déploiement initialise et sauvegarde le projet corrigé, puis exécute `main()`. Une erreur dans `main()` est signalée sans perdre la correction sauvegardée.
