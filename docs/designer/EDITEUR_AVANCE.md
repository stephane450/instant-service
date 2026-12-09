## Fonctionnalités de l'éditeur : vue d'ensemble, contexte et sécurité des modifications

L'éditeur intégré (Monaco + arbre de projet) est le poste de travail principal pour
développer une application InstantService. Au-delà de la simple saisie de code, il donne
accès à l'ensemble du projet en cours d'exécution, permet d'inspecter et de modifier l'état
du contexte en direct, et protège l'utilisateur contre les effets de bord d'une modification
appliquée à chaud. Ce document couvre trois familles de fonctionnalités :

* les **fonctionnalités globales de l'éditeur** (arborescence du projet, bibliothèque de
  fichiers, exécution, complétion) ;
* la **manipulation du contexte et de ses vues** (état runtime en direct, variables
  publiées, vues du designer IHM) ;
* la **sécurité des modifications à chaud** (analyse d'impact, recherche de références,
  versionning).

### Fonctionnalités globales de l'éditeur

L'éditeur organise le projet autour de trois zones principales : une arborescence du projet
à gauche, l'éditeur de code Monaco au centre, et un panneau de sortie en bas.

```mermaid
flowchart LR
    subgraph Arborescence
        S[Sections globales et instances]
        T[Templates]
        Fn[Fonctions]
        F[Fichiers de la bibliothèque]
    end
    subgraph Editeur["Éditeur Monaco"]
        C[Code de l'élément sélectionné]
    end
    subgraph Sortie
        O[Résultat d'exécution]
        Imp[Panneau d'impact]
    end
    Arborescence -- sélection --> Editeur
    Editeur -- Exécuter / Prévisualiser --> Sortie
```

* **Arborescence du projet** : regroupe les sections globales et leurs instances, les
  templates et les fonctions, avec leur numéro de version quand il est connu. Elle est mise à jour automatiquement.
* **Bibliothèque de fichiers** : les fichiers de code du projet (`project/code/`) peuvent être
  créés, ouverts, renommés, dupliqués ou supprimés depuis un panneau dédié, et marqués comme
  chargés automatiquement au démarrage du serveur.
* **Exécution et prévisualisation** : le bouton *Exécuter* applique le code de l'élément
  actuellement édité au contexte (rechargement à chaud). Le résultat s'affiche dans le
  panneau de sortie ; en cas de risque détecté, un panneau d'impact s'intercale avant
  correction des dépendances (voir plus bas).
* **Aide à la saisie** : l'éditeur propose une complétion et une documentation contextuelle
  construites à partir des métadonnées réelles du projet en cours (fonctions natives, types
  builtin, templates définis par l'utilisateur, instances globales), ainsi qu'une
  bibliothèque d'exemples de code prêts à l'emploi pour découvrir le langage.
* **Redémarrage du contexte** : une action dédiée permet de recharger l'ensemble du projet
  (fichiers actifs au démarrage, `context.is`, sections globales) sans redémarrer le
  processus serveur — utile pour repartir d'un état propre après une série de modifications.

### Manipulation du contexte et de ses vues

Le contexte représente l'état runtime réellement en cours d'exécution : instances vivantes,
valeurs de leurs attributs, sections globales chargées. L'éditeur expose cet état et permet
de le manipuler directement, sans passer par une modification de code.

```mermaid
flowchart TD
    A[Contexte runtime en cours d'exécution] --> B[Snapshot périodique]
    B --> C[Arborescence du projet à jour]
    A --> D[Variables publiées]
    D --> E[Valeurs actuelles affichées]
    E --> F{Modification manuelle ?}
    F -- oui --> G[Nouvelle valeur appliquée directement au contexte]
    F -- non --> D
```

* **Instantané du contexte (snapshot)** : l'éditeur interroge périodiquement l'état courant
  (sections, instances, templates, fonctions, avec leur version) pour tenir l'arborescence à
  jour sans action de l'utilisateur.
* **Variables publiées** : les attributs d'instances pouvant faire l'objet d'un affichage ou
  d'une liaison (binding) sont listés avec leur valeur actuelle, rafraîchie en continu.
* **Modification directe d'une variable** : une valeur peut être changée depuis l'éditeur et
  appliquée immédiatement à l'instance vivante correspondante, sans passer par une
  modification de code ni un rechargement à chaud — utile pour tester un comportement ou
  ajuster un réglage en cours de fonctionnement.
* **Vues du designer IHM** : indépendamment du code du langage InstantService, le projet
  contient des vues graphiques (`project/views/`) définies par le Designer IHM. L'éditeur
  permet de lister, ouvrir, enregistrer, renommer et supprimer ces vues, chacune associée à
  un nom et un titre qui lui sont propres. Ces vues consomment les mêmes variables publiées
  que celles exposées par le contexte, ce qui garantit une cohérence entre ce que l'on
  observe dans l'éditeur et ce qui s'affiche dans l'interface finale.

#### Fond de plan DXF

L'outil **Fond de plan DXF** de la palette de dessin du designer (icône de plan, après
l'outil Image) pose un plan d'architecte (DXF
ASCII) en fond de synoptique. Le fichier est lu une seule fois par le serveur, puis
nettoyé dans un aperçu avant d'être figé en image :

* **calques** : chaque calque est listé avec sa couleur et son nombre d'éléments ; ceux
  qui étaient gelés ou éteints dans AutoCAD sont masqués d'office. Le filtre, puis *Tout
  masquer* / *Tout afficher*, agit sur les seuls calques filtrés ;
* **couleurs** : la pastille d'un calque (ou *Couleur du calque* après un clic sur
  l'aperçu) impose une couleur à tout ce qui est tracé sur ce calque, blocs compris ; le
  bouton ↺ rend la couleur d'AutoCAD. Les substitutions sont enregistrées dans la recette ;
* **types d'entités** : hachures, cotes, textes, points… se masquent d'un coup ;
* **clic sur l'aperçu** : propose de masquer le bloc, le calque ou le type de l'élément
  cliqué (mobilier, sanitaires, cartouche…) ;
* **recadrage** : *Recadrer* puis glisser sur l'aperçu garde la seule portion utile du
  plan ; *Cadre automatique* revient à l'emprise des éléments visibles, débarrassée des
  entités égarées loin du dessin ;
* **rendu** : largeur de l'image, épaisseur des traits, taille minimale des textes,
  couleur de fond, et assombrissement des traits blancs dessinés pour le fond noir
  d'AutoCAD.

Le fond est inséré comme une image SVG verrouillée, sous toutes les autres formes, et
enregistré dans le JSON de la vue. Il garde sa **recette** (`dxfImport` : calques, blocs
et types masqués, couleurs substituées, cadre, options) : le bouton **Réimporter** de ses propriétés rouvre
un DXF, par exemple un nouvel indice du plan, avec les mêmes réglages et le même cadre,
de sorte que le plan retombe exactement sous les éléments du synoptique. Les calques
apparus depuis le dernier import sont signalés *nouveau* ; les calques ou blocs de la
recette absents du nouveau fichier sont listés sous l'aperçu.

Limites : le DXF binaire et le DWG ne sont pas lus (enregistrer le plan en DXF ASCII
depuis AutoCAD) ; seul l'espace objet est importé ; les types de ligne, épaisseurs,
images raster, MLINE et tableaux ne sont pas rendus, et sont comptés dans le *Rapport de
lecture*. Les tailles maximales d'un DXF envoyé et d'une vue enregistrée se règlent dans
la configuration du serveur (`server.max_dxf_upload_mb`, `server.max_view_size_mb`, voir
[CONFIGURATION](../server/CONFIGURATION.md)).

### Pourquoi les fonctionnalités de sécurité des modifications existent

InstantService applique les modifications de code en direct sur le runtime en cours
d'exécution (rechargement à chaud) : un template, une fonction ou une section globale
redéfinie prend effet immédiatement, sans redémarrage. Ce fonctionnement est puissant, mais il
expose un risque : renommer ou supprimer un élément encore utilisé ailleurs dans le projet
peut casser silencieusement d'autres parties de l'application.

Ces trois fonctionnalités forment un même filet de sécurité, chacune répondant à un besoin
distinct :

* **Analyse d'impact** — éviter de casser le projet en supprimant ou renommant un élément
  encore utilisé ; déclenchée automatiquement, juste avant chaque exécution.
* **Recherche de références** — savoir « qui utilise cet élément » à tout moment, pour
  naviguer dans le projet ; disponible à la demande, depuis le menu contextuel.
* **Versionning** — conserver un historique explicite des versions d'un élément, avec
  possibilité de retour arrière ; déclenché à la demande, par une action volontaire de
  l'utilisateur.

### Analyse d'impact avant rechargement à chaud

Avant d'appliquer une modification, l'éditeur vérifie automatiquement si l'élément modifié a
perdu un nom (suppression ou renommage) encore référencé ailleurs dans le projet. Si c'est le
cas, l'exécution est suspendue et un panneau récapitule les éléments qui seraient cassés,
avec un accès direct à chacun d'eux dans l'arbre du projet.

Un changement qui ne fait qu'ajouter ou modifier le contenu d'un élément (sans faire
disparaître de nom) n'interrompt jamais l'exécution : seul un nom qui disparaît, alors qu'il
est encore utilisé, entraîne un blocage par l’analyse d’impact.

```mermaid
flowchart TD
    A[Modification dans l'éditeur] --> B[Exécuter]
    B --> C{Un nom encore utilisé a-t-il disparu ?}
    C -- non --> D[Rechargement à chaud appliqué directement]
    C -- oui --> E[Panneau d'impact : éléments concernés, cliquables]
    E --> F[Annuler et corriger les références]
    F --> A
```

### Recherche de références

Indépendamment de toute modification, l'utilisateur peut à tout moment demander « qui utilise
cet élément ? » depuis le menu contextuel d'un template, d'une fonction ou d'une instance
globale. Le résultat est une liste de tous les endroits du projet qui s'y réfèrent
actuellement, chacun permettant d'accéder directement à l'élément correspondant dans l'arbre.

Cette fonctionnalité s'apparente à un « rechercher toutes les références » d'environnement de
développement classique : elle sert à comprendre les dépendances internes d'un projet avant
d'entreprendre une modification, plutôt qu'à valider une modification déjà en cours.

```mermaid
flowchart TD
    A[Clic droit sur un template, une fonction ou une instance] --> B[Rechercher les références]
    B --> C[Liste des éléments qui l'utilisent actuellement]
    C --> D[Accès direct à chaque référence dans l'arbre]
```

### Versionning explicite des définitions

Chaque template, fonction ou section globale peut afficher un numéro de version, incrémenté
uniquement lorsque l'utilisateur choisit explicitement de créer une version (action « Créer
une version... », avec un commentaire optionnel). Un rechargement à chaud ordinaire ne crée
jamais de version à lui seul : il met simplement à jour le contenu courant.

L'utilisateur peut consulter l'historique des versions archivées, relire le code d'une version
antérieure, puis le restaurer en l'exécutant comme n'importe quelle autre modification. Ce
modèle rapproche le versionning d'un commit volontaire (à la manière d'un contrôle de source),
plutôt que d'une trace automatique de chaque changement.

```mermaid
sequenceDiagram
    actor Utilisateur
    participant Editeur
    participant Historique

    Utilisateur->>Editeur: Modifie puis Exécute
    Editeur->>Editeur: Rechargement à chaud (aucune version créée)

    Utilisateur->>Editeur: Créer une version... (+ commentaire)
    Editeur->>Historique: Archive l'état actuel sous un nouveau numéro
    Historique-->>Editeur: Numéro de version attribué
    Editeur-->>Utilisateur: Badge de version mis à jour

    Utilisateur->>Historique: Consulte l'historique d'un élément
    Historique-->>Utilisateur: Liste des versions archivées
    Utilisateur->>Editeur: Recharge le code d'une version choisie
    Utilisateur->>Editeur: Exécute (= restauration)
```

### Vue d'ensemble

```mermaid
flowchart LR
    subgraph Global["Fonctionnalités globales"]
        Arbo[Arborescence / bibliothèque]
        Exec[Exécution / complétion]
    end
    subgraph Contexte["Contexte et vues"]
        Snap[Snapshot / variables publiées]
        Vues[Vues du designer IHM]
    end
    subgraph Securite["Sécurité des modifications"]
        M[Modification] --> I[Analyse d'impact]
        R[Recherche de références] -.-> M
        V[Versionning] -.-> M
    end
    Global --> Securite
    Contexte --> Securite
    I --> RT[Runtime InstantService]
    V --> H[(Historique des versions)]
```

Ces fonctionnalités partagent la même vision : donner à l'utilisateur une vue directe et
manipulable du projet en cours d'exécution, tout en le gardant en confiance face à un moteur
qui applique les changements en direct — en rendant visibles les dépendances entre éléments et
en donnant la maîtrise du moment où une version est figée.
