## Configurer et exploiter l'acquisition terrain

L'acquisition échange les valeurs des équipements avec les objets du projet. Activer le module `acquisition`, puis configurer les connexions et les points associés.

### Créer une connexion et ses points

1. Choisir le protocole et renseigner les paramètres de connexion : [Modbus TCP](../integrations/MODBUS.md) ou [OPC UA](../integrations/opcua-acquisition.md).
2. Ajouter un point avec sa connexion, son adresse terrain et son chemin dans le contexte.
3. Choisir la direction : lecture, écriture ou bidirectionnelle ; régler si nécessaire la mise à l'échelle et le deadband.
4. Vérifier le bilan, puis choisir **Valider et appliquer**.

Le type IO est déduit du chemin choisi. Un chemin non encore déclaré peut être enregistré, mais le point reste signalé **Type IO non résolu** tant que sa déclaration est absente.

Les mesures utilisent les types `IoInt`, `IoFloat`, `IoString` et `IoBool`. Le programme accède à la valeur par `.data`, à la qualité par `.quality` et aux dates par `.emission_time` et `.reception_time` (microsecondes Unix).

```is
global sensors {
    temperature: IoFloat;
    pump_status: IoBool;
}
```

### Modifier plusieurs points

La recherche, le filtre par connexion et la pagination permettent de travailler sur de grandes listes. Les modifications restent dans un brouillon jusqu'à **Valider et appliquer**. Changer de page ne les perd pas. **Abandonner** revient à la dernière configuration chargée ; **Actualiser** conserve un brouillon déjà modifié.

Le brouillon est perdu à la fermeture du navigateur. Le bilan d'application présente les ajouts, modifications et suppressions. En cas de conflit avec une autre modification du projet, conserver les changements souhaités, abandonner, actualiser puis les ressaisir.

### Importer, exporter ou coller un tableau

Utiliser le modèle téléchargeable ou un export pour préparer les données. L'export couvre tout le brouillon ou les résultats filtrés, toutes pages comprises, selon le choix effectué. Le CSV est en UTF-8 avec BOM, séparé par des points-virgules ; la copie utilise des tabulations. L'import accepte aussi les virgules et les cellules entre guillemets.

Colonnes du modèle : `id`, `connection_id`, `context_path`, `address`, `direction`, `deadband`, `io_type`, `description`, `scaling_enabled`, `raw_min`, `raw_max`, `eng_min`, `eng_max`, `clamp`.

Les en-têtes sont obligatoires ; leur ordre peut changer. Connexion, chemin et adresse sont requis. Les autres champs prennent leurs valeurs par défaut s'ils sont omis. **Une ligne remplace tous les réglages du point** : partir d'un export complet pour préserver ses options.

- **Mettre à jour et ajouter** conserve les points absents du tableau.
- **Remplacer** supprime les points absents dans le périmètre choisi : tout le projet ou une connexion. Un tableau vide avec ses seuls en-têtes peut donc vider ce périmètre.

Un identifiant connu met à jour le point ; un identifiant vide ou inconnu en ajoute un. Les doublons et les points hors du périmètre bloquent l'import. Vérifier l'aperçu et le bilan avant de confirmer. La confirmation modifie le brouillon ; **Valider et appliquer** reste nécessaire.

### Vérifier la mise en service

Le droit `acquisition.view` permet de consulter les états. Le droit `acquisition.edit_mappings` permet de modifier et valider les points.

La validation contrôle le brouillon sans contacter les équipements. Elle signale les erreurs et permet d'accéder au champ concerné. Elle ne garantit pas que l'équipement est joignable ou que le nœud OPC UA existe.

Le diagnostic distingue l'état de connexion de celui des points et indique le dernier échange réussi. Une connexion peut fonctionner alors qu'un point est mal configuré. Les diagnostics portent sur la configuration appliquée, même si un brouillon est ouvert. Les états sont actualisés automatiquement mais ne constituent pas un historique persistant.

En Modbus, une mauvaise qualité conserve la dernière donnée et ses derniers horodatages valides ; une nouvelle lecture réussie actualise la mesure. Une ancienne valeur ne doit donc pas être interprétée comme une mesure récente.

### Générer ou parcourir les adresses terrain

L'assistant utilise les paramètres enregistrés de la connexion et prépare des propositions de points :

- **Modbus** : générer de 1 à 1000 adresses à partir d'une zone, d'une adresse initiale, d'un pas et d'un format. Cette génération ne contacte pas l'équipement.
- **OPC UA** : parcourir les enfants du nœud choisi, puis explorer les branches utiles. Un avertissement indique si la limite de parcours est atteinte ; affiner alors le nœud parent.

La sélection est conservée entre les branches. Vérifier les chemins proposés avant l'ajout ; un doublon de chemin bloque l'opération. L'assistant ne crée pas les déclarations IO dans le programme.

**Lire les valeurs sélectionnées** effectue une lecture ponctuelle de 1 à 100 adresses et affiche la valeur, l'erreur éventuelle et l'heure de lecture. Cet aperçu ne modifie pas les mesures du contexte et n'applique pas la mise à l'échelle.

**Annuler** empêche l'intégration des résultats tardifs. Une opération réseau déjà engagée peut continuer jusqu'à sa réponse ou son délai d'expiration ; l'acquisition active continue. L'ajout des propositions au brouillon doit ensuite être confirmé par **Valider et appliquer**.

### Utiliser l’assistant IA

Le bouton **Assistant IA** prépare une proposition de modification de l’acquisition. Relire le détail avant de confirmer l’application. Si le brouillon manuel contient des modifications, le valider ou l’abandonner avant d’appliquer la proposition.
