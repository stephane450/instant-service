[English](README.md) | [Français](README.fr.md)

# InstantService

**Du terrain au navigateur.**

Plateforme open source d’automatisation industrielle, de supervision Web (SCADA) et de gestion énergétique, destinée notamment aux installations industrielles et à la gestion technique du bâtiment (GTB).

Développé principalement en **Rust**, InstantService réunit l’acquisition des données, la logique applicative, la représentation graphique et l’analyse énergétique autour d’un même modèle objet industriel.

![Rust](https://img.shields.io/badge/Rust-backend-orange) ![License](https://img.shields.io/badge/license-Apache%202.0-blue) ![Status](https://img.shields.io/badge/status-active%20development-lightgrey) [![Télécharger la dernière version Windows x64 (ZIP)](https://img.shields.io/github/v/release/stephane450/instant-service?label=Windows%20x64%20ZIP&color=0078D4)](https://github.com/stephane450/instant-service/releases/latest/download/instant-service-windows-x64.zip)

[Modèle objet](#une-installation-un-modèle-partagé) · [Supervision](#supervision-web-et-faceplates) · [Plans DXF](#plans-dxf-de-grande-envergure) · [Énergie](#energy-manager) · [Démarrer](#démarrer) · [Documentation](#documentation)

![Designer Web : synoptique CTA, bibliothèque graphique et propriétés](docs/screenshots/designer-current.png)

*Capture de l’application locale avec les données de démonstration du projet, le 14 octobre 2026.*

## Une installation, un modèle partagé

Une pompe, une CTA, un capteur ou un compteur sont décrits comme des objets réutilisables, avec leurs attributs, leur comportement et leurs représentations graphiques. Le mapping relie les attributs aux données du terrain : la logique et les interfaces manipulent les objets plutôt que les adresses Modbus, les NodeId OPC UA ou les objets BACnet.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/architecture-fr-dark.svg">
  <img alt="Architecture fonctionnelle InstantService : acquisition Modbus, OPC UA et BACnet" src="docs/screenshots/architecture-fr-light.svg">
</picture>
</p>

Les types industriels `IoInt`, `IoFloat`, `IoBool` et `IoString` associent une valeur, une qualité et un horodatage. Le langage, les planificateurs, l’IHM et les services partagent les instances du runtime.


## Automatisation avec le langage IS

IS est un langage métier intégré au runtime InstantService. Il propose des templates, l’héritage simple, des attributs typés, des fonctions, des méthodes, des alarmes et des sections globales, ainsi que l’exécution parallèle avec `spawn` / `join`.

Exemple tiré du [projet de test fourni](examples/demo/).

```text
template FaceplatePump {
    attribute running: bool = false;
    attribute motor: FaceplateMotor;
}

global faceplate_demo {
    pump: FaceplatePump {
        running: true,
        motor: new FaceplateMotor {}
    };
    pump2: FaceplatePump {
        motor: new FaceplateMotor {}
    };
}
```

`FaceplateMotor` est défini séparément dans le projet. Ces instances peuvent être utilisées par la logique applicative, l’acquisition et les faceplates.

L’éditeur IS intégré permet de modifier le code avec hot reload. Le mot-clé `locked` permet de protéger les définitions critiques.

[Syntaxe IS](docs/language/SYNTAX.md) · [Templates](docs/language/TEMPLATES.md) · [Types](docs/language/TYPES.md) · [Alarmes](docs/language/ALARMS.md)

## Supervision Web et faceplates

Le Designer intégré au navigateur permet de composer des synoptiques SVG avec des propriétés dynamiques, des bindings, des animations et des actions. La bibliothèque graphique comprend notamment des équipements CVC, des vannes, des tuyauteries, des gaines et de l’instrumentation.

Un faceplate associe un template IS à une représentation graphique réutilisable. Les expressions relatives, telles que `this.running` ou `this.motor.speed`, sont résolues dans le contexte de l’instance sélectionnée.

![Faceplate de pompe : état de marche, vitesse moteur et mapping IS](docs/screenshots/faceplate-supervision.png)

*Une même représentation peut être utilisée pour `faceplate_demo.pump` et `faceplate_demo.pump2`.*

Le runtime IHM utilise WebSocket Pub/Sub : les clients s’abonnent aux données nécessaires à leurs vues, avec heartbeat, reconnexion, cache et replay.

[Designer](docs/designer/EDITEUR_AVANCE.md) · [Expressions](docs/designer/EXPRESSIONS.md) · [Bibliothèque graphique](lib/graphics/README.md) · [WebSocket](docs/architecture/WEBSOCKET.md)

## Plans DXF de grande envergure

Le Designer transforme les plans DXF ASCII en fonds vectoriels SVG. Le moteur Rust conserve la géométrie en mémoire pour prévisualiser le filtrage des calques, des blocs et des textes sans relire le fichier. Le [plan hospitalier de démonstration](simul/dxf/README.md) compte plus de 370 000 primitives graphiques.

| Import DXF | Supervision des chambres |
|:---:|:---:|
| [![Aperçu du plan hospitalier complet et sélection des calques dans le Designer](docs/screenshots/dxf-plan.png)](docs/screenshots/dxf-plan.png) | [![Température et humidité relative dans dix chambres de l’aile A](docs/screenshots/dxf-supervision.png)](docs/screenshots/dxf-supervision.png) |

*Depuis l’accueil de la démo, ouvrez **Chambres DXF**. Le [simulateur BACnet/IP](simul/README.md#bacnetip) anime les températures et l’humidité relative des dix chambres de la [vue Demo_DXF](examples/demo/views/Demo_DXF.json).*

## Historian et acquisition industrielle

L’acquisition Modbus, OPC UA et BACnet alimente les attributs du modèle objet. Le serveur OPC UA intégré permet également d’exposer les sections globales et leurs instances à des applications externes. L’intégration BACnet s’appuie sur la bibliothèque Rust `rustbac-client`. REST et WebSocket complètent ces interfaces.

L’Historian s’appuie sur QuestDB pour conserver les séries temporelles. Les attributs à enregistrer sont déclarés avec `historized` dans le modèle IS.

[Modbus](docs/integrations/MODBUS.md) · [OPC UA](docs/integrations/OPCUA.md) · BACnet · [Historisation](docs/language/TEMPLATES.md#historisation)

## Energy Manager

L’Energy Manager exploite les historiques pour analyser les consommations et la performance énergétique.

![Vue Occupant : historique de consommation et alertes superposées](docs/screenshots/energy-occupant-alert-overlay.png)

- **Comptage et sous-comptage** : localisations hiérarchiques, usages, index cumulés, intégration des puissances et reste à compter sans double comptage.
- **Historiques et comparaisons** : jusqu’à huit séries, consommations cumulées ou journalières et export CSV.
- **KPI configurables** : formules combinant constantes, relevés Historian, compteurs et autres KPI ; recalcul par intervalle et signalement des couvertures partielles.
- **Dashboards personnels** : widgets configurables, conservés par compte et projet.
- **Alertes persistantes** : seuils, fenêtres temporelles, hystérésis selon les règles, registre SQLite ; acquittement distinct du retour à la normale et validation explicite des baisses d’index.
- **Vue Occupant** : consultation en lecture seule selon les droits de l’utilisateur.

[Documentation Energy](docs/energy/README.md) · [KPI](docs/energy/KPI.md) · [Dashboards](docs/energy/ENERGY_DASHBOARDS.md) · [Alertes](docs/energy/ENERGY_ALERTS.md)

## Planification et administration

Les objets `StateScheduler` permettent de définir des plannings hebdomadaires à plusieurs états, des périodes de validité, des programmations saisonnières et des intervalles spécifiques aux jours fériés. Le type `Holidays` complète les calendriers.

Le mapping entre `StateScheduler` et les objets `Schedule` BACnet prend en charge les horaires hebdomadaires (`Weekly_Schedule`) et les exceptions calendaires (`Exception_Schedule`). Il rapproche ainsi la planification du modèle objet IS de celle des équipements GTB.

L’administration comprend l’authentification, les utilisateurs, les profils et les droits par module. Le serveur Axum prend en charge HTTPS/TLS.

[Planification](docs/schedulers/STATESCHEDULERS.md) · [Jours fériés](docs/schedulers/HOLIDAYS.md) · [Droits et authentification](docs/internals/rights-and-auth.md)

## Ingénierie assistée par IA

Le module optionnel `assistant` accompagne la conception dans l’éditeur IS et le Designer. Il peut proposer des modifications du modèle ou des graphiques en tenant compte du contexte du projet. Les propositions sont présentées à l’utilisateur, qui choisit de les appliquer ou de les rejeter.

Le module prend en charge Ollama en local ou ChatGPT via la connexion à un compte, ainsi que la recherche documentaire intégrée (RAG).

[Référence IA IS](docs/language/AI_REFERENCE.md) · [Référence IA Designer](docs/designer/AI_REFERENCE.md)

## Architecture technique

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/technical-fr-dark.svg">
  <img alt="Architecture technique InstantService: Interface Web — HTML · SVG · CSS · JavaScript; Échanges Web — REST · WebSocket; Serveur et runtime — Rust · Tokio · Axum; Langage IS — Logos · LALRPOP · AST — Interpréteur dédié; Historian — QuestDB — Séries temporelles; Persistance — SQLite — Registre d’alertes" src="docs/screenshots/technical-fr-light.svg">
</picture>
</p>

[Vue d’ensemble de l’architecture](docs/architecture/overview.md) · [Impact du hot reload](docs/internals/hot-reload-impact.md)

## Démarrer

**Première connexion**. Identifiant `admin`, mot de passe initial `admin`. Le serveur demande de changer le mot de passe à la première connexion.

### Prérequis et compilation

Installer Rust stable via rustup, Cargo et les bibliothèques de développement OpenSSL adaptées à la plateforme. Sous Windows, installer également les outils C++ Visual Studio (MSVC). Sous macOS, installer les outils Apple (`xcode-select --install`) et, par exemple, `brew install openssl@3 pkg-config`.

La compilation nécessite également le correctif OPC UA référencé dans `Cargo.toml` (`vendor/opcua-0.12.0`). Ce chemin doit être disponible dans l’arborescence utilisée pour compiler.

### Lancer le projet de test

Sur un clone neuf, copiez le contenu de [examples/demo/](examples/demo/) dans le dossier local `project/`. Depuis la racine du dépôt, utilisez la commande adaptée à votre terminal.

```powershell
Copy-Item -LiteralPath 'examples/demo' -Destination 'project' -Recurse
```

```bash
cp -R examples/demo project
```

Si `project/` existe déjà, sauvegardez-le et déplacez-le avant la copie. Le projet reprend les exemples IS et les plannings d’origine. Il inclut la vue `main` avec les faceplates, les synoptiques de CTA et de sous-station de chauffage, et 856 compteurs de test organisés par bâtiment, niveau et usage. Les historiques QuestDB sont à alimenter séparément.

Lancez le serveur depuis la racine du dépôt. Au premier démarrage, il génère automatiquement un certificat HTTPS autosigné si le certificat configuré est absent. Le serveur annonce la création dans la console et dans le journal. Le navigateur peut afficher un avertissement de confiance.

```bash
cargo run
```

Ouvrez `https://127.0.0.1:3030`. [Droits et authentification](docs/internals/rights-and-auth.md)

Sous Windows, le script `build-windows.ps1` fournit les chemins OpenSSL par défaut si les variables d’environnement sont absentes. Sous macOS, si nécessaire, définir `OPENSSL_DIR` avec `export OPENSSL_DIR="$(brew --prefix openssl@3)"`.

### Configuration

Le serveur utilise par défaut `127.0.0.1:3030` dans la configuration fournie. Les chemins TLS de la section `security` permettent de fournir votre propre certificat HTTPS et sa clé. QuestDB est nécessaire aux historiques et aux calculs qui en dépendent.

- [Configuration serveur](config/server_config.json) : adresse, port, TLS, modules et langue.
- [Configuration Historian](config/historian_config.json) : connexion QuestDB.
- [Configuration IA](config/ai_config.json) : assistant optionnel.

L’interface est disponible en français et en anglais. La section `ui` permet de définir la langue par défaut et d’autoriser le choix de l’utilisateur.

[Guide de configuration](docs/server/CONFIGURATION.md)

## Documentation

| Sujet | Références |
| --- | --- |
| Architecture | [Vue d’ensemble](docs/architecture/overview.md), [WebSocket](docs/architecture/WEBSOCKET.md) |
| Langage | [Syntaxe](docs/language/SYNTAX.md), [Templates](docs/language/TEMPLATES.md), [Types](docs/language/TYPES.md) |
| Supervision | [Designer](docs/designer/EDITEUR_AVANCE.md), [Expressions](docs/designer/EXPRESSIONS.md) |
| Énergie | [Guides Energy](docs/energy/README.md), [Composant de courbes](docs/internals/historian-trend-component.md) |
| Intégration | [Modbus](docs/integrations/MODBUS.md), [OPC UA](docs/integrations/OPCUA.md), BACnet |
| Exploitation | [Configuration](docs/server/CONFIGURATION.md), [Authentification](docs/internals/rights-and-auth.md) |

## Genèse du projet

Les origines d’InstantService remontent à 2012, avec une première implémentation en C++, utilisant Flex et Bison pour l’analyse du langage et MQTT pour les échanges de données.

Dès cette première génération, le projet reposait sur un modèle objet industriel intégrant des templates, des instances, des attributs et des méthodes. Le Designer graphique utilisait Qt et QGraphicsView, tandis que les synoptiques étaient déjà accessibles depuis un navigateur en HTML et SVG.

Ces concepts ont traversé plusieurs itérations. En 2024, j’ai initié la génération actuelle autour de Rust et des technologies Web, en m’appuyant sur ces expérimentations et quinze années d’expérience professionnelle en GTB et supervision.

Développé indépendamment, InstantService s’inscrit dans une démarche d’ouverture, d’interopérabilité et de réutilisation. Sa publication sous licence Apache 2.0 vise à partager cette démarche d’ingénierie et à favoriser les échanges techniques.

## État du projet et contributions

InstantService est en développement actif. Les API et les composants peuvent évoluer. Des tests automatisés couvrent notamment le langage, le runtime, les calculs énergétiques, les alertes et les interfaces Web.

La validation des performances, de la résilience et de l’adéquation aux exigences de sécurité reste nécessaire pour chaque déploiement industriel. Le projet ne revendique pas de certification industrielle.

Les retours d’expérience, les cas d’usage, les signalements de problèmes et les contributions sont les bienvenus.

Consulter la [feuille de route](ROADMAP.md#français) pour les prochaines étapes du projet.

## Licence

InstantService est distribué sous licence [Apache License 2.0](LICENSE).
