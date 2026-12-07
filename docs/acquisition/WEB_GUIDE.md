# Configurer l’acquisition terrain

Une **connexion** décrit comment joindre un équipement. Un **mapping**
associe une adresse de cet équipement à un point du contexte du projet.

## Connexions

1. Dans **Connexions**, cliquez sur **Nouvelle connexion**.
2. Saisissez un identifiant conforme à la [règle d’identification](#identifiants)
   et un nom qui vous aide à reconnaître l’équipement.
3. Choisissez le protocole et renseignez ses paramètres. En Modbus TCP,
   indiquez l’hôte, le port, l’Unit ID et les trames de lecture nécessaires.
   En BACnet/IP, indiquez l’adresse et le port de l’équipement.
4. Cochez **Activée**, puis enregistrez.

La colonne **Diagnostic connexion** indique l’état de la liaison. Si une
valeur manque alors que la connexion est établie, consultez le diagnostic
du mapping correspondant.

## Identifiants

L’**identifiant** est la clé utilisée par les mappings et les expressions.
Il se compose de lettres ASCII, de chiffres et du caractère `_`.
Il commence par une lettre ou par `_`. Les mots réservés du langage IS
et le préfixe `_connection_` sont interdits.

| Valeur | Résultat |
| --- | --- |
| `automateCVC` ou `compteur_1` | Identifiant accepté |
| `automate-cvc`, `1compteur` ou `café` | Identifiant refusé |
| `if` ou `_connection_123` | Identifiant réservé |
| **Centrale Énergie – Nord** | Nom affiché accepté |

Le **nom affiché** reste libre et peut contenir des espaces, des accents et
de la ponctuation. Le changer conserve les liaisons existantes. Par exemple,
une connexion identifiée par `automateCVC` expose
`communications.automateCVC.state` dans les bindings.

Une connexion enregistrée avec un identifiant invalide reste arrêtée.
Pour la corriger dans la configuration du projet, remplacez l’identifiant
dans `acquisition_connections.json`, ses références dans
`acquisition_mappings.json` et dans les bindings des vues concernées.

## Mappings

1. Dans **Mappings**, choisissez **Nouveau mapping** ou **Assistant de
   création** pour parcourir les points d’une connexion.
2. Renseignez la connexion, l’adresse terrain, le chemin du contexte et le
   type de mesure. Pour alimenter un affichage, choisissez **Lecture**.
3. Enregistrez le mapping dans le brouillon, puis cliquez sur
   **Valider et appliquer**.

| Exemple d’adresse | Utilisation |
| --- | --- |
| `IR116:FLOAT32:BE` | Lire une puissance sur un registre d’entrée Modbus |
| `analog-input:10/present-value` | Lire la valeur courante d’une sonde BACnet |
| `schedule:4` | Lier un planning BACnet entier à un StateScheduler |

Pour une mesure mappée sur `compteurCTA.puissanceActive`, une vue
peut afficher `compteurCTA.puissanceActive.data`. La propriété
`compteurCTA.puissanceActive.quality` indique la qualité de la mesure.
La mise à l’échelle convertit la valeur brute en unité d’ingénierie.
Le **deadband** filtre les petites variations.

## Vérifier un relevé

- Vérifiez que la connexion est activée et consultez son diagnostic.
- Contrôlez l’adresse, la trame de lecture éventuelle, le type et le sens
  du mapping. Utilisez **Vérifier l’adresse** lorsque cette commande est
  disponible pour le protocole.
- Si le mapping est en brouillon, validez et appliquez les modifications.
  Vérifiez ensuite sa dernière lecture et les erreurs signalées.
