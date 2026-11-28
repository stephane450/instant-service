# Utilisateurs, profils et droits d’accès

L’accès aux fonctions de la plateforme dépend du compte connecté et des profils qui lui sont attribués. Les utilisateurs et les profils sont propres au projet.

## Première connexion

Lorsqu’aucun fichier d’utilisateurs n’existe, le compte initial est `admin` avec le mot de passe `admin`. Le changement de mot de passe est obligatoire avant d’accéder aux fonctions protégées.

## Gérer les accès

Depuis la console d’administration, créer ou modifier les utilisateurs et les profils, puis attribuer les profils aux comptes concernés. Un utilisateur peut avoir plusieurs profils : ses droits sont le cumul des droits accordés par ces profils.

Le droit `admin.view` ou `admin.manage_profiles` permet de consulter la console ; `admin.manage_profiles` est nécessaire pour modifier les comptes et profils. Un compte désactivé ne peut pas se connecter.

Les droits intégrés correspondent aux actions des modules : consulter, modifier, déployer ou administrer. Des droits personnalisés peuvent également être définis dans le projet et ajoutés aux profils. Le catalogue des droits intégrés est en lecture seule.

Lorsqu’une nouvelle fonction ajoute un droit, l’attribuer explicitement aux profils concernés : les profils existants ne sont pas élargis automatiquement.

## Navigation entre les modules

La barre de navigation et les raccourcis de l’accueil affichent uniquement les modules activés auxquels le compte a accès. Le droit de consultation du module contrôle aussi la visibilité de son lien : par exemple `editor.view`, `designer.view`, `schedulers.view` ou `acquisition.view`.

Pour un utilisateur chargé uniquement des horaires, attribuer `schedulers.view` et `schedulers.edit_intervals`. Il verra le Planning et pourra modifier les plages, sans lien vers les autres modules. Aucun droit supplémentaire de navigation n’est nécessaire.

L’accès Energy avec le seul droit `energy.view_public` ouvre la vue occupant. L’explorateur Debug exige à la fois `debug.view_context` et `context.read_variables`. Un module désactivé reste masqué, quels que soient les droits du compte.

Lorsqu’un seul outil est accessible depuis l’accueil, il s’ouvre directement. Les vérifications d’accès restent appliquées lorsqu’une adresse est saisie directement.

## Connexion et session

Se connecter avec son identifiant et son mot de passe. Si la double authentification TOTP est activée sur le compte, saisir également le code de l’application d’authentification. Le défi de connexion expire après cinq minutes.

La durée de session est configurable par projet et vaut huit heures par défaut. Elle est prolongée à chaque utilisation. Un rechargement à chaud du projet ne met pas fin à la session.

La création d’une session classique exige une preuve interne produite après vérification du mot de passe et du code TOTP si la double authentification est activée. Les gestionnaires de requêtes ne peuvent pas créer une session en fournissant simplement un nom d’utilisateur.

Chaque session établie produit un événement `auth.login` dans le journal avec `username` et `persistent` : `false` pour une session classique, `true` pour une session issue d’une connexion persistante, y compris lors d’une reconnexion automatique. Ce champ décrit le mode réellement accordé par le serveur. Aucun jeton ni identifiant de session n’est journalisé.

Les WebSocket, avec une session classique ou persistante, vérifient la session, le compte et les droits actuels avant chaque message client, avant l’envoi de données et toutes les secondes. Une session révoquée ou expirée, un compte désactivé ou le retrait du droit de lecture interrompt le flux. Le droit d’écriture est réévalué pour chaque message client. Les contrôles périodiques et les envois serveur ne prolongent pas la durée d’inactivité de la session.

### Connexions persistantes

La case « Rester connecté sur cet appareil », décochée par défaut, demande une reconnexion automatique après fermeture du navigateur ou expiration de la session classique, y compris après redémarrage du serveur. Le serveur ne l’accorde qu’avec le droit effectif `security.persistent_login`, après vérification du mot de passe et du code TOTP si la double authentification est activée, et sans changement de mot de passe obligatoire. Sans ce droit, la connexion reste classique et un message l’indique. Les erreurs et refus apparaissent dans la bannière fixe en bas de l’écran. Si la persistance est refusée après une connexion réussie, cliquer sur **Continuer** pour rejoindre la destination demandée ; le message reste visible jusqu’à cette action.

Dans **Administration > Configuration des serveurs > Protection des connexions**, la durée maximale est exprimée en heures : 168 par défaut (7 jours), de 1 à 8760. Elle part de l’authentification initiale et n’est jamais prolongée par l’activité. Ce réglage est appliqué dès l’enregistrement, contrairement aux autres paramètres serveur : une réduction raccourcit aussi les connexions existantes ; une augmentation ne les prolonge pas.

Retirer le droit de tous les profils du compte révoque ses connexions persistantes. Un autre profil accordant encore ce droit les conserve. Réattribuer le droit ne restaure pas les connexions révoquées. La fiche utilisateur propose aussi **Révoquer les connexions persistantes**, sans retirer le droit et sans fermer les sessions classiques. La révocation demande une confirmation dans le dialogue standard de l’application, puis affiche un dialogue de confirmation de réussite ; ses erreurs utilisent la bannière. La désactivation, la suppression du compte et le changement de mot de passe les invalident également. La déconnexion ferme la connexion persistante de l’appareil courant. Les sessions issues d’une connexion persistante vérifient ces conditions à chaque requête.

Le jeton de reconnexion est distinct du jeton de session et conservé dans un cookie `HttpOnly`, `Secure`, `SameSite=Lax`. Seules des empreintes SHA-256 sont conservées dans `project/security/persistent_logins.sqlite`. Le jeton est renouvelé lors d’une reconnexion, avec une tolérance de 30 secondes pour les requêtes simultanées d’un même navigateur. Ne pas restaurer cette base depuis une ancienne sauvegarde : cela pourrait restaurer des connexions révoquées. Sa suppression invalide toutes les connexions persistantes.

Réserver ce droit aux appareils de confiance et aux profils limités au besoin métier. Cette option ne contourne ni les droits métier, ni les restrictions des cookies tiers dans une supervision intégrée en iframe.

#### Création et fonctionnement du jeton

Le jeton est un secret aléatoire créé par le serveur. Il n’est calculé ni à partir du nom d’utilisateur, ni à partir du mot de passe.

##### 1. Génération de 32 octets aléatoires

La fonction `token` de [persistent.rs](../../src/rights/persistent.rs) génère le jeton :

```rust
fn token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    use base64::Engine;
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}
```

1. Le serveur prépare un tableau de 32 octets.
2. `OsRng` le remplit avec le générateur aléatoire cryptographique du système d’exploitation.
3. Le serveur encode ces octets en Base64 compatible URL, sans remplissage `=`.

Le résultat est une chaîne de 43 caractères, représentant 256 bits d’aléa. Le Base64 est un encodage, pas un chiffrement : il transforme les octets en texte transportable dans un cookie.

Deux connexions du même utilisateur produisent donc des jetons indépendants.

##### 2. Enregistrement de l’empreinte

Lors de la création de l’autorisation dans [persistent.rs](../../src/rights/persistent.rs), le serveur génère le jeton puis calcule son empreinte :

```rust
SHA256(jeton)
```

Dans SQLite, il conserve notamment :

| Champ | Contenu |
|---|---|
| `id` | UUID de référence interne |
| `username` | Compte concerné |
| `token_hash` | Empreinte SHA-256 du jeton, pas le jeton lui-même |
| `created_at` | Date de création |
| `expires_at` | Échéance absolue |
| `credentials` | Empreinte de l’état du mot de passe et du MFA |

L’UUID est une référence interne distincte du jeton secret. Il sert à rattacher les sessions à l’autorisation persistante, même après rotation du jeton.

L’enregistrement doit réussir avant que le jeton soit remis au navigateur.

##### 3. Transmission du jeton dans un cookie

Le jeton original est envoyé dans le cookie `is_persistent`, configuré dans [persistent_login.rs](../../src/rest/persistent_login.rs) :

- `HttpOnly` : le JavaScript de la page ne peut pas le lire ;
- `Secure` : il est envoyé uniquement en HTTPS ;
- `SameSite=Lax` : son envoi entre sites est limité ;
- `Max-Age` : sa conservation est bornée par l’échéance restante.

Le navigateur le renvoie ensuite automatiquement au serveur lorsque les règles du cookie le permettent.

##### 4. Validation et renouvellement lors d’une reconnexion

Le serveur reçoit le jeton et recalcule son SHA-256 pour retrouver l’autorisation correspondante. Il vérifie ensuite :

- qu’elle existe encore et n’est pas expirée ;
- que le compte est actif ;
- qu’il possède toujours le droit de persistance ;
- que l’état du mot de passe et du MFA correspond toujours.

Le serveur crée ensuite une session rattachée à l’autorisation persistante et génère un nouveau jeton aléatoire avec la même fonction. L’ancien reste accepté pendant 30 secondes pour gérer les requêtes simultanées du navigateur.

La rotation ne repousse jamais l’échéance absolue.

#### Validation centralisée côté serveur

Les requêtes HTTP et les WebSocket utilisent la même validation des autorisations persistantes : présence en base, expiration, compte actif, droit effectif et état du mot de passe et du MFA. Pour une session existante, le serveur vérifie aussi que l’autorisation appartient à son utilisateur. Une erreur de stockage ou de verrouillage du contexte empêche la validation.

Les lectures brutes du stockage sont privées au module Rust : les appelants ne peuvent pas omettre une partie des vérifications après avoir retrouvé un jeton. Une autorisation devenue inéligible est révoquée durablement lors de son contrôle. Le navigateur transmet uniquement ses cookies ; il ne décide jamais de la validité de l’autorisation.

#### Protection du jeton

Le jeton fonctionne comme une clé d’accès temporaire : une personne qui en vole la valeur peut tenter de l’utiliser sans connaître le mot de passe. Il est donc aléatoire, protégé dans un cookie, limité dans le temps et révocable côté serveur. Le stockage de son empreinte seule évite qu’une lecture de la base fournisse directement des jetons utilisables.

## Comprendre un refus d’accès

- Une session absente ou expirée nécessite une nouvelle connexion (erreur 401).
- Un compte connecté peut recevoir un refus si un droit manque ou si un changement de mot de passe reste obligatoire (erreur 403).

Demander à l’administrateur de vérifier les profils du compte et les droits de l’action concernée. Les droits de lecture du contexte donnent un accès global aux variables ; ils ne constituent pas un filtrage variable par variable.
