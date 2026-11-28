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

## Installer et démarrer

1. Utilisez une copie propre du dépôt pour produire une archive de distribution. Vérifiez le contenu de `package/`, notamment les fichiers de configuration. Sur les deux plateformes, seul `data/ai/tokenizer.json` est copié depuis `data/`.
2. Sur la machine cible, extrayez le dossier et adaptez `config/server_config.json`. Le serveur exige un certificat et une clé HTTPS. Placez-les dans `pki/` aux chemins définis dans `security` ou générez-les avec le script `generate-web-cert` fourni dans `bin/`.
3. Depuis la racine du package extrait, lancez `.\bin\instant-service.exe` sous Windows ou `./bin/instant-service` sous Linux ou macOS. Le serveur lit automatiquement sa configuration. Avec la configuration fournie, ouvrez `https://127.0.0.1:3030`.

Pour installer le service Windows, lancez `.\bin\install-service.ps1` avec les droits administrateur. Voir le [guide de configuration](docs/server/CONFIGURATION.md).
