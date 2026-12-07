# Communications système

La section intégrée `system` contient automatiquement une instance `communications`.
Les chemins de liaison ne contiennent pas le nom de section :

```text
communications.test.state
communications.test.enabled
communications.test.error_count
```

Ces variables sont disponibles dans le concepteur, les scripts et les abonnements WebSocket.
Elles sont en lecture seule, y compris via une référence depuis une instance utilisateur.
Les connexions désactivées restent visibles avec l’état `stopped`.

| Champ | Type | Description |
| --- | --- | --- |
| connection_id | string | Identifiant stable de la connexion |
| name | string | Nom affiché |
| protocol | string | Identifiant du protocole |
| enabled | bool | Activation configurée |
| state | string | État : `stopped` (arrêtée), `idle` (sans point), `waiting` (en attente), `connected` (connectée) ou `error` (en erreur) |
| errors | string | Erreurs de transport, séparées par un point-virgule |
| diagnostic_code | string | Code de diagnostic ; vide si absent |
| last_success | string | Dernier échange réussi en UTC au format RFC 3339 ; vide si absent |
| point_count | int | Nombre de points configurés dans les correspondances d’acquisition |
| error_count | int | Nombre de points en erreur |

Une connexion `connected` peut avoir des points en erreur. Établir la connexion
ne renseigne pas `last_success` : il faut un échange de données réussi.
Les secrets et la configuration propre au protocole ne sont pas exposés.

Le segment sous `communications` correspond exactement à l'identifiant de connexion.
Choisissez un identifiant IS comme `automateCVC` ou compteur_1. Une lettre sans
accent ou un trait de soulignement doit ouvrir l'identifiant, suivie de lettres
sans accent, de chiffres ou de traits de soulignement. Les mots réservés et le
préfixe `_connection_` sont interdits. Le nom affiché peut contenir des espaces,
des accents et de la ponctuation. Un changement du nom affiché conserve les liaisons.

Pour corriger un identifiant déjà enregistré, remplacez l'identifiant dans
`acquisition_connections.json` et ses références dans `acquisition_mappings.json`,
puis mettez à jour les liaisons des vues concernées. Une connexion dont
l'identifiant est invalide reste arrêtée jusqu'à correction.
La section et ses types sont gérés par le moteur d’exécution et ne sont pas sauvegardés en fichiers IS.

## Inspection et complétion

Dans l’explorateur de contexte, ouvrir `system`, puis `communications`, puis la connexion.
Cocher les champs ou l’instance pour lire leurs valeurs lors des rafraîchissements.
Les états, les erreurs et les codes de diagnostic suivent les changements de la communication.

Dans Monaco, `communications.` propose les connexions et `communications.test.` propose
leurs attributs typés. Les ajouts et suppressions sont pris en compte au prochain
rafraîchissement des métadonnées de l’éditeur.
