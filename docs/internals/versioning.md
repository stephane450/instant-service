# Conserver et restaurer les versions des définitions

Les templates, fonctions et sections globales peuvent être archivés à la demande. Une modification appliquée à chaud ne crée pas automatiquement de version.

## Créer une version

1. Appliquer le code souhaité depuis l'éditeur.
2. Ouvrir le menu contextuel de la définition et choisir **Créer une version…**.
3. Ajouter, si nécessaire, un commentaire permettant d'identifier la modification.

Un nouveau numéro est attribué et le badge de version est mis à jour. L'historique est conservé dans `project/.history/` ; inclure ce dossier dans les sauvegardes du projet.

## Restaurer une version

1. Cliquer sur le badge pour consulter l'historique.
2. Choisir une version pour charger son code dans l'éditeur.
3. Exécuter ce code pour l'appliquer. L'analyse d'impact reste applicable.
4. Créer éventuellement une nouvelle version avec un commentaire.

Le badge reflète la version correspondant au contenu courant. Il disparaît si le contenu modifié ne correspond plus à la version archivée.

## Ce qui est conservé

L'historique conserve les définitions et leurs valeurs initiales déclarées. Il ne sauvegarde pas les valeurs courantes des objets en fonctionnement. Restaurer une définition ne constitue donc pas une restauration complète de l'état de l'application.
