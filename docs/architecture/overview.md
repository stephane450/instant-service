## Découvrir InstantService

InstantService permet de créer et de piloter des applications automatisées : programmes, interfaces de supervision, planifications et échanges avec les équipements.

### Choisir son outil

| Besoin | Outil et documentation |
| --- | --- |
| Écrire ou modifier un programme | [Éditeur intégré](../designer/EDITEUR_AVANCE.md) et [langage IS](../language/SYNTAX.md) |
| Créer une interface de supervision | Designer et [expressions d'affichage](../designer/EXPRESSIONS.md) |
| Programmer des horaires et des états | [Planifications](../schedulers/STATESCHEDULERS.md) et [jours fériés](../schedulers/HOLIDAYS.md) |
| Connecter des équipements | [Acquisition](../internals/acquisition-architecture.md), [Modbus TCP](../integrations/MODBUS.md) et [client OPC UA](../integrations/opcua-acquisition.md) |
| Exposer des données à un client OPC UA | [Serveur OPC UA](../integrations/OPCUA.md) |
| Consulter les historiques | [Courbes historiques](../internals/historian-trend-component.md) |
| Suivre les performances et les anomalies | [KPI](../energy/KPI.md) et [alertes Energy](../energy/ENERGY_ALERTS.md) |
| Gérer le serveur et les accès | [Configuration](../server/CONFIGURATION.md) et [utilisateurs et profils](../internals/rights-and-auth.md) |
| Examiner les valeurs du projet | [Explorateur de contexte](../internals/context-debug.md) |

### Les données du projet

Les programmes, les interfaces et les équipements utilisent les données du même projet. Une modification autorisée d'une valeur peut donc être visible dans plusieurs écrans et agir sur les équipements associés.

Le dossier `project/` contient les éléments de l'application :

| Emplacement | Contenu |
| --- | --- |
| `context.is` | Déclarations principales du projet |
| `code/` | Fichiers de programme ; `startup.json` indique ceux chargés au démarrage |
| `functions/` | Fonctions utilisateur |
| `global/` | Sections globales et objets partagés |
| `templates/` | Modèles d'objets réutilisables |
| `views/` | Vues graphiques du Designer |

Le langage IS sert à programmer le comportement de l'application. Les expressions du Designer servent aux affichages et animations ; leur syntaxe est documentée séparément.

### Modifier une application en fonctionnement

L'éditeur permet d'appliquer certaines modifications sans redémarrer le serveur. Consulter l'analyse d'impact avant de modifier un élément utilisé ailleurs. L'action **Créer une version…** conserve volontairement une définition dans l'historique ; une exécution seule ne crée pas de version.

### Administrer l'installation

La configuration du serveur définit les modules disponibles et leurs paramètres. Les profils déterminent les actions accessibles à chaque utilisateur. Les fonctions d'acquisition, d'historisation et d'assistance IA nécessitent leurs propres réglages ; suivre les guides correspondants avant leur utilisation.
