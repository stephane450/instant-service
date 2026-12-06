# Packaging d’instant-service

## Construire le package

Depuis la racine du dépôt, lancez la commande adaptée à la plateforme cible.

```powershell
.\build-package.ps1
```

Sous Windows, la compilation utilise Rust et OpenSSL Win64 Dev. Pour réutiliser un binaire déjà compilé dans `target/release/`, ajoutez `-SkipBuild`. Pour choisir un autre dossier de sortie, ajoutez `-OutputDir mon-package`.

```bash
bash build-package.sh
```

Sous Linux ou macOS, `bash build-package.sh mon-package true` choisit un dossier de sortie et réutilise le binaire de `target/release/`.

Le dossier de sortie, `package/` par défaut, est recréé à chaque exécution. Le script conserve les fichiers de personnalisation de `web/common/` et `web/schedulers/` et copie les guides Markdown et l’aide web.

Le package contient le projet de test de `examples/demo/` dans `project/`. Le serveur le charge automatiquement depuis la racine du package. Les données de travail locales, les comptes et les clés TLS restent dans les dossiers ignorés du dépôt.

## Préparer une release GitHub

Exécutez le script de packaging depuis une copie propre du commit de la release, puis archivez le contenu du dossier `package/`. Pour le ZIP Windows x64, lancez les commandes suivantes depuis la racine du dépôt.

```powershell
tar.exe -a -cf instant-service-windows-x64.zip -C package .
Get-FileHash -Algorithm SHA256 instant-service-windows-x64.zip
```

Vérifiez que le ZIP contient `project/context.is` et le binaire dans `bin/`. Joignez le ZIP à la release GitHub et indiquez son SHA-256 dans les notes de version.

## Installer et démarrer

1. Utilisez une copie propre du dépôt pour produire une archive de distribution. Vérifiez le contenu de `package/`, notamment les fichiers de configuration. Sur les deux plateformes, seul `data/ai/tokenizer.json` est copié depuis `data/`.
2. Sur la machine cible, extrayez le dossier et adaptez `config/server_config.json`. Pour utiliser votre propre certificat HTTPS, placez-le avec sa clé dans `pki/`, aux chemins définis dans `security`.
3. Depuis la racine du package extrait, lancez `.\bin\instant-service.exe` sous Windows ou `./bin/instant-service` sous Linux ou macOS. Le serveur lit automatiquement sa configuration et génère un certificat HTTPS autosigné si celui-ci est absent. Avec la configuration fournie, ouvrez `https://127.0.0.1:3030`. Le navigateur peut afficher un avertissement de confiance pour le certificat autosigné.

Pour installer le service Windows, lancez `.\bin\install-service.ps1` avec les droits administrateur. Voir le [guide de configuration](docs/server/CONFIGURATION.md).
