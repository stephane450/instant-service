# Bibliotheque graphique partagee

Ce dossier contient les definitions JSON des graphiques reutilisables, hors
du dossier `project`. Ses sous-dossiers sont des toolsets de bibliotheque.

Dans le designer, publier ou deplacer un graphique vers **Bibliotheque**
le range ici sans changer son nom ni reecrire son contenu. Les graphiques
du projet et de la bibliotheque doivent avoir des noms uniques entre eux.

Pour utiliser la meme bibliotheque avec un autre projet, conserver ce dossier
`lib/graphics` a la racine de l'installation et remplacer uniquement `project`.
Le runtime charge les definitions partagees par nom via la meme API securisee.