#!/bin/bash
# Génère (ou régénère) le certificat auto-signé du serveur WEB (REST/HTTPS), distinct
# de celui du serveur OPC UA : extensions X.509 d'un serveur TLS classique (extendedKeyUsage
# = serverAuth seul, SAN = hostname/IP/localhost, pas d'ApplicationUri ni de clientAuth).
# Stocké dans le même dossier pki/ que le certificat OPC UA, sous des noms de fichiers
# distincts pour ne jamais les confondre.
#
# Utilisation :
#   ./generate-web-cert.sh
#   ADDITIONAL_SAN="DNS:monserveur.local,IP:10.0.0.5" ./generate-web-cert.sh
#   DAYS=730 COMMON_NAME="InstantService Web Server" ./generate-web-cert.sh
#
# Les anciens fichiers (s'ils existent) sont sauvegardés en .bak avant remplacement.

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

COMMON_NAME="${COMMON_NAME:-InstantService Web Server}"
ORGANIZATION="${ORGANIZATION:-InstantService Web Server}"
ORG_UNIT="${ORG_UNIT:-InstantService Web Server}"
COUNTRY="${COUNTRY:-FR}"
STATE="${STATE:-Paris}"
ADDITIONAL_SAN="${ADDITIONAL_SAN:-}"          # ex: "DNS:monserveur.local,IP:10.0.0.5"
DAYS="${DAYS:-365}"

# Par défaut : pki/ à côté du script (dépôt source), ou ../pki si le script est exécuté
# depuis un dossier bin/ (cas du package installer où pki/ est un dossier frère de bin/)
if [ -d "$SCRIPT_DIR/pki" ]; then
    DEFAULT_PKI_DIR="$SCRIPT_DIR/pki"
elif [ -d "$(dirname "$SCRIPT_DIR")/pki" ]; then
    DEFAULT_PKI_DIR="$(dirname "$SCRIPT_DIR")/pki"
else
    DEFAULT_PKI_DIR="$SCRIPT_DIR/pki"
fi
PKI_DIR="${PKI_DIR:-$DEFAULT_PKI_DIR}"

OWN_DIR="$PKI_DIR/own"
PRIVATE_DIR="$PKI_DIR/private"
CERT_PATH="$OWN_DIR/web_cert.pem"
KEY_PATH="$PRIVATE_DIR/web_key.pem"

mkdir -p "$OWN_DIR" "$PRIVATE_DIR"

# Détection automatique du hostname et d'une IP locale pour le Subject Alternative Name
HOSTNAME_LOWER="$(hostname | tr '[:upper:]' '[:lower:]')"
SAN_ENTRIES="DNS:localhost,IP:127.0.0.1,DNS:$HOSTNAME_LOWER"

if command -v hostname >/dev/null 2>&1 && hostname -I >/dev/null 2>&1; then
    for ip in $(hostname -I 2>/dev/null); do
        SAN_ENTRIES="$SAN_ENTRIES,IP:$ip"
    done
fi

if [ -n "$ADDITIONAL_SAN" ]; then
    SAN_ENTRIES="$SAN_ENTRIES,$ADDITIONAL_SAN"
fi

echo "Subject Alternative Name:"
echo "$SAN_ENTRIES" | tr ',' '\n' | sed 's/^/  /'

# Construire la section [alt_names] au format attendu par OpenSSL (DNS.1=, IP.1=, ...)
DNS_COUNT=0; IP_COUNT=0
ALT_NAMES=""
IFS=',' read -ra ENTRIES <<< "$SAN_ENTRIES"
for entry in "${ENTRIES[@]}"; do
    type="${entry%%:*}"
    value="${entry#*:}"
    case "$type" in
        DNS) DNS_COUNT=$((DNS_COUNT+1)); ALT_NAMES="$ALT_NAMES\nDNS.$DNS_COUNT = $value" ;;
        IP)  IP_COUNT=$((IP_COUNT+1));   ALT_NAMES="$ALT_NAMES\nIP.$IP_COUNT = $value" ;;
    esac
done

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

CONFIG_FILE="$TMP_DIR/web_cert.cnf"
TMP_KEY_PEM="$TMP_DIR/web_key_new.pem"
TMP_CERT_PEM="$TMP_DIR/web_cert_new.pem"

cat > "$CONFIG_FILE" <<EOF
[req]
distinguished_name = dn
x509_extensions = v3_req
prompt = no

[dn]
CN = $COMMON_NAME
O = $ORGANIZATION
OU = $ORG_UNIT
C = $COUNTRY
ST = $STATE

[v3_req]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature,keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = @alt_names

[alt_names]$(echo -e "$ALT_NAMES")
EOF

openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$TMP_KEY_PEM"
openssl req -new -x509 -key "$TMP_KEY_PEM" -out "$TMP_CERT_PEM" -days "$DAYS" -config "$CONFIG_FILE" -extensions v3_req -sha256

# Sauvegarder les anciens fichiers s'ils existent
[ -f "$CERT_PATH" ] && cp "$CERT_PATH" "$CERT_PATH.bak"
[ -f "$KEY_PATH" ] && cp "$KEY_PATH" "$KEY_PATH.bak"

cp "$TMP_CERT_PEM" "$CERT_PATH"
cp "$TMP_KEY_PEM" "$KEY_PATH"

echo ""
echo "✓ Certificat web régénéré :"
echo "  Certificat : $CERT_PATH"
echo "  Clé privée : $KEY_PATH"
echo "  (anciens fichiers sauvegardés en .bak s'ils existaient)"
echo ""
openssl x509 -in "$CERT_PATH" -noout -text | grep -E "Subject:|Not Before|Not After|Basic Constraints|CA:|Extended Key Usage|Alternative Name"
