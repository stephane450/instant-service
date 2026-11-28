# Modifier un projet depuis l'éditeur

L'arborescence donne accès aux sections globales, aux templates et aux fonctions. Sélectionner un élément pour ouvrir son code.

- **Exécuter / Déployer** applique les modifications au projet en cours.
- **Rechercher les références**, dans le menu contextuel, affiche les éléments qui utilisent la sélection.
- **Créer une version…** archive volontairement la définition courante, avec un commentaire facultatif.
- Le badge de version donne accès à l'historique et au code des versions précédentes.

Si une suppression ou un renommage touche un élément encore utilisé, le panneau d'impact indique les références à corriger. Annuler, corriger les dépendances, puis réessayer.

Consulter le [guide de l'éditeur](../designer/EDITEUR_AVANCE.md), l'[analyse d'impact](hot-reload-impact.md) et la [gestion des versions](versioning.md).

## Assistant de code

Dans le panneau **Assistant IA**, choisir **Ollama · Local** pour garder la
génération sur le serveur local, ou **ChatGPT · Mon forfait** pour utiliser un
compte ChatGPT éligible. Depuis l'éditeur ouvert sur la même machine que le
serveur, **Continuer avec ChatGPT** ouvre la page officielle de connexion et
d'autorisation. Choisir ensuite un modèle proposé par ce compte.

Le navigateur retient le fournisseur et le modèle préférés. Les jetons ChatGPT sont conservés côté serveur dans un coffre chiffré par
utilisateur. La connexion peut être retrouvée après un redémarrage. Le bouton
**Déconnecter** efface la connexion locale et tente de révoquer le jeton
renouvelable auprès de ChatGPT.

Chaque proposition s'appuie sur le corpus complet de docs/language et les
métadonnées du projet. En mode ChatGPT, la demande et ce contexte sont envoyés
à OpenAI. La prévisualisation IS s'effectue dans InstantService et l'insertion
dans Monaco intervient uniquement via **Mettre dans le brouillon**.

Pour modifier un élément existant, ouvre son code dans l'explorateur et choisis
**Modifier l'élément ouvert**. L'assistant reçoit le texte du modèle Monaco,
y compris les modifications locales. La comparaison affiche les différences
sur la même déclaration. L'insertion conserve l'élément sélectionné et peut
être annulée dans Monaco. Après une nouvelle saisie ou un changement de cible,
génère une nouvelle proposition avant de l'insérer.
