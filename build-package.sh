#!/bin/bash
# Script de packaging automatique pour instant-service
# Crée un package redistribuable avec tous les fichiers nécessaires

set -e

# Couleurs pour l'affichage
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
GRAY='\033[0;90m'
NC='\033[0m' # No Color

# Paramètres
OUTPUT_DIR="${1:-package}"
SKIP_BUILD="${2:-false}"

echo -e "${CYAN}========================================${NC}"
echo -e "${CYAN}  Packaging instant-service${NC}"
echo -e "${CYAN}========================================${NC}"
echo ""

# Définir les chemins
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKAGE_DIR="$ROOT_DIR/$OUTPUT_DIR"
BIN_DIR="$PACKAGE_DIR/bin"
CONFIG_DIR="$PACKAGE_DIR/config"
WEB_DIR="$PACKAGE_DIR/web"
DATA_DIR="$PACKAGE_DIR/data"
PKI_DIR="$PACKAGE_DIR/pki"
DOCS_DIR="$PACKAGE_DIR/docs"

# Sauvegarder de côté les fichiers de branding personnalisé avant de nettoyer,
# afin de les restaurer après la mise à jour du package (ne doivent pas être écrasés par le défaut).
BRANDING_FILES=("common/branding.json" "schedulers/branding.json")
BRANDING_BACKUP_DIR="$(mktemp -d -t instantservice-branding-backup.XXXXXX)"
for relative_file in "${BRANDING_FILES[@]}"; do
    existing_branding="$WEB_DIR/$relative_file"
    if [ -f "$existing_branding" ]; then
        backup_path="$BRANDING_BACKUP_DIR/$(echo "$relative_file" | tr '/' '_')"
        cp "$existing_branding" "$backup_path"
        echo -e "${GRAY}    Branding existant sauvegardé de côté ($relative_file)${NC}"
    fi
done

# Nettoyer le répertoire de sortie s'il existe
if [ -d "$PACKAGE_DIR" ]; then
    echo -e "${YELLOW}[1/7] Nettoyage de l'ancien package...${NC}"
    rm -rf "$PACKAGE_DIR"
else
    echo -e "${GREEN}[1/7] Préparation du nouveau package...${NC}"
fi

# Créer la structure de répertoires
echo -e "${GREEN}[2/7] Création de la structure de répertoires...${NC}"
mkdir -p "$BIN_DIR"
mkdir -p "$CONFIG_DIR"
mkdir -p "$WEB_DIR"
mkdir -p "$DATA_DIR"
mkdir -p "$PKI_DIR"
mkdir -p "$DOCS_DIR"

# Créer les sous-répertoires PKI
mkdir -p "$PKI_DIR/own"
mkdir -p "$PKI_DIR/private"
mkdir -p "$PKI_DIR/rejected"
mkdir -p "$PKI_DIR/trusted"

# Compiler le projet en mode release
if [ "$SKIP_BUILD" != "true" ]; then
    echo -e "${GREEN}[3/7] Compilation en mode release...${NC}"
    cd "$ROOT_DIR"
    cargo build --release
else
    echo -e "${YELLOW}[3/7] Compilation ignorée (SKIP_BUILD activé)${NC}"
fi

# Copier le binaire
echo -e "${GREEN}[4/7] Copie du binaire...${NC}"
BINARY_NAME="instant-service"
SOURCE_BINARY="$ROOT_DIR/target/release/$BINARY_NAME"

if [ -f "$SOURCE_BINARY" ]; then
    cp "$SOURCE_BINARY" "$BIN_DIR/"
    chmod +x "$BIN_DIR/$BINARY_NAME"
    echo -e "${GRAY}    ✓ $BINARY_NAME copié${NC}"
else
    echo -e "${YELLOW}    ⚠ Binaire non trouvé: $SOURCE_BINARY${NC}"
fi

# Copier les scripts de generation de certificat (OPC UA + serveur web) dans bin/
SCRIPTS=(
    "generate-opcua-cert.ps1"
    "generate-opcua-cert.sh"
    "generate-web-cert.ps1"
    "generate-web-cert.sh"
)
for script in "${SCRIPTS[@]}"; do
    source_path="$ROOT_DIR/$script"
    if [ -f "$source_path" ]; then
        cp "$source_path" "$BIN_DIR/"
        [ "${script##*.}" = "sh" ] && chmod +x "$BIN_DIR/$script"
        echo -e "${GRAY}    ✓ $script copié${NC}"
    fi
done

# Copier les fichiers de configuration
echo -e "${GREEN}[5/7] Copie des fichiers de configuration...${NC}"
CONFIG_FILES=(
    "ai_config.json"
    "server_config.json"
    "opcua_server_config.json"
)

for file in "${CONFIG_FILES[@]}"; do
    source_path="$ROOT_DIR/config/$file"
    if [ -f "$source_path" ]; then
        cp "$source_path" "$CONFIG_DIR/"
        echo -e "${GRAY}    ✓ $file copié${NC}"
    else
        echo -e "${YELLOW}    ⚠ Fichier non trouvé: $source_path${NC}"
    fi
done

# Copier le dossier web
echo -e "${GREEN}[6/7] Copie du dossier web...${NC}"
SOURCE_WEB_DIR="$ROOT_DIR/web"
if [ -d "$SOURCE_WEB_DIR" ]; then
    cp -r "$SOURCE_WEB_DIR"/* "$WEB_DIR/"
    echo -e "${GRAY}    ✓ Dossier web copié${NC}"
else
    echo -e "${YELLOW}    ⚠ Dossier web non trouvé${NC}"
fi

# Restaurer les brandings personnalisés sauvegardés de côté (conserve le rebranding entre deux mises à jour)
SOURCE_LIB_DIR="$ROOT_DIR/lib"
if [ -d "$SOURCE_LIB_DIR" ]; then
    mkdir -p "$PACKAGE_DIR/lib"
    cp -r "$SOURCE_LIB_DIR/." "$PACKAGE_DIR/lib/"
fi

for relative_file in "${BRANDING_FILES[@]}"; do
    backup_path="$BRANDING_BACKUP_DIR/$(echo "$relative_file" | tr '/' '_')"
    if [ -f "$backup_path" ]; then
        mkdir -p "$WEB_DIR/$(dirname "$relative_file")"
        cp "$backup_path" "$WEB_DIR/$relative_file"
        echo -e "${GRAY}    ✓ Branding personnalisé restauré ($relative_file)${NC}"
    fi
done
rm -rf "$BRANDING_BACKUP_DIR"

# Copier uniquement la ressource de tokenisation distribuee avec l'application.
TOKENIZER_PATH="$ROOT_DIR/data/ai/tokenizer.json"
if [ -f "$TOKENIZER_PATH" ]; then
    mkdir -p "$DATA_DIR/ai"
    cp "$TOKENIZER_PATH" "$DATA_DIR/ai/"
    echo -e "${GRAY}    ✓ Tokenizer copié dans data/ai/${NC}"
else
    echo -e "${YELLOW}    ? Tokenizer non trouvé : $TOKENIZER_PATH${NC}"
fi

# Copier le projet de test distribue.
DEMO_DIR="$ROOT_DIR/examples/demo"
if [ ! -f "$DEMO_DIR/context.is" ]; then
    echo "Projet de test introuvable : examples/demo/context.is" >&2
    exit 1
fi
cp -R "$DEMO_DIR" "$PACKAGE_DIR/project"

# Copier la documentation
echo -e "${GREEN}[7/7] Copie de la documentation...${NC}"
SOURCE_DOCS_DIR="$ROOT_DIR/docs"
if [ -d "$SOURCE_DOCS_DIR" ]; then
    cp -r "$SOURCE_DOCS_DIR"/* "$DOCS_DIR/"
    echo -e "${GRAY}    ✓ Dossier docs copié${NC}"
else
    echo -e "${YELLOW}    ⚠ Dossier docs/ non trouvé${NC}"
fi

if [ ! -f "$DOCS_DIR/energy/README.md" ]; then
    echo "Documentation Energy absente du package : docs/energy/README.md" >&2
    exit 1
fi

for file in LICENSE NOTICE; do
    source_path="$ROOT_DIR/$file"
    if [ -f "$source_path" ]; then
        cp "$source_path" "$DOCS_DIR/"
    fi
done

# Créer un fichier README pour l'installeur
cat > "$PACKAGE_DIR/README.txt" << 'EOF'
# instant-service - Package redistribuable

Ce package contient tous les fichiers nécessaires pour déployer instant-service.

## Structure du package

- **bin/** : Exécutables
- **config/** : Fichiers de configuration JSON
- **web/** : Interface web complète
- **data/** : Données de l'application
- **pki/** : Certificats et clés pour OPC UA (own, private, trusted, rejected)
- **docs/** : Documentation complète
- **project/** : Projet de test prêt à charger

## Installation

1. Copiez le contenu de ce dossier vers le répertoire de destination
2. Modifiez les fichiers de configuration dans **config/** selon vos besoins
3. Générez le certificat HTTPS local si nécessaire avec le script bash bin/generate-web-cert.sh.
4. Lancez l'application depuis la racine du package.
5. Sur une installation neuve, connectez-vous avec admin / admin, puis changez le mot de passe.

### Windows
```powershell
.\bin\instant-service.exe
```

### Linux / macOS
```bash
./bin/instant-service
```

## Configuration

Les fichiers de configuration principaux se trouvent dans le dossier **config/** :

- **server_config.json** : Configuration générale du serveur
- **opcua_server_config.json** : Configuration du serveur OPC UA
Les connexions et mappings terrain sont configurés dans l'interface Acquisition
et enregistrés dans **project/config/acquisition_connections.json** et **acquisition_mappings.json**.

## Documentation

Consultez le dossier **docs/** pour la documentation complète :
- architecture/overview.md : Vue d'ensemble du runtime
- language/SYNTAX.md : Syntaxe du langage
- language/TYPES.md : Système de types
- language/TEMPLATES.md : Templates et héritage
- schedulers/STATESCHEDULERS.md : Planification par états
- integrations/OPCUA.md : Intégration OPC UA
- energy/README.md : Guides du module Energy et administration des dashboards
- Et plus encore...

## Licence

Voir le fichier LICENSE dans le dossier docs/

---
EOF

echo "Package généré le $(date '+%Y-%m-%d %H:%M:%S')" >> "$PACKAGE_DIR/README.txt"

# Résumé
echo ""
echo -e "${CYAN}========================================${NC}"
echo -e "${GREEN}  Package créé avec succès !${NC}"
echo -e "${CYAN}========================================${NC}"
echo ""
echo -e "Emplacement: ${PACKAGE_DIR}"
echo ""
echo -e "Contenu du package:"
echo -e "${GRAY}  - Binaires dans bin/${NC}"
echo -e "${GRAY}  - Configuration dans config/${NC}"
echo -e "${GRAY}  - Interface web dans web/${NC}"
echo -e "${GRAY}  - Documentation dans docs/${NC}"
echo -e "${GRAY}  - Structure PKI dans pki/${NC}"
echo ""

# Afficher la taille du package
PACKAGE_SIZE=$(du -sh "$PACKAGE_DIR" | cut -f1)
echo -e "${CYAN}Taille totale: $PACKAGE_SIZE${NC}"
echo ""
