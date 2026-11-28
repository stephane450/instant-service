#!/bin/bash
# Génère (ou régénère) le certificat auto-signé du serveur OPC UA avec les extensions
# X.509 requises par les clients stricts (UAExpert, ...), notamment "Basic Constraints".
#
# Contexte : la crate Rust `opcua` (create_sample_keypair) génère un certificat sans
# l'extension Basic Constraints, ce qui provoque l'erreur "BadCertificateBasicConstraintsMissing"
# dans UAExpert. Ce script génère un certificat équivalent mais complet, à la place.
#
# Utilisation :
#   ./generate-opcua-cert.sh
#   ADDITIONAL_SAN="DNS:monserveur.local,IP:10.0.0.5" ./generate-opcua-cert.sh
#   DAYS=730 APPLICATION_URI="urn:MonEntreprise:InstantService" ./generate-opcua-cert.sh
#
# Les anciens fichiers (s'ils existent) sont sauvegardés en .bak avant remplacement.

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

COMMON_NAME="${COMMON_NAME:-InstantService OPC UA Server}"
ORGANIZATION="${ORGANIZATION:-InstantService OPC UA Server}"
ORG_UNIT="${ORG_UNIT:-InstantService OPC UA Server}"
COUNTRY="${COUNTRY:-FR}"
STATE="${STATE:-Paris}"
APPLICATION_URI="${APPLICATION_URI:-urn:InstantService}"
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
CERT_PATH="$OWN_DIR/cert.der"
KEY_PATH="$PRIVATE_DIR/private.pem"

mkdir -p "$OWN_DIR" "$PRIVATE_DIR"

# Détection automatique du hostname et d'une IP locale pour le Subject Alternative Name
HOSTNAME_LOWER="$(hostname | tr '[:upper:]' '[:lower:]')"
SAN_ENTRIES="URI:$APPLICATION_URI,DNS:$HOSTNAME_LOWER"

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

# Construire la section [alt_names] au format attendu par OpenSSL (URI.1=, DNS.1=, IP.1=, ...)
URI_COUNT=0; DNS_COUNT=0; IP_COUNT=0
ALT_NAMES=""
IFS=',' read -ra ENTRIES <<< "$SAN_ENTRIES"
for entry in "${ENTRIES[@]}"; do
    type="${entry%%:*}"
    value="${entry#*:}"
    case "$type" in
        URI) URI_COUNT=$((URI_COUNT+1)); ALT_NAMES="$ALT_NAMES\nURI.$URI_COUNT = $value" ;;
        DNS) DNS_COUNT=$((DNS_COUNT+1)); ALT_NAMES="$ALT_NAMES\nDNS.$DNS_COUNT = $value" ;;
        IP)  IP_COUNT=$((IP_COUNT+1));   ALT_NAMES="$ALT_NAMES\nIP.$IP_COUNT = $value" ;;
    esac
done

TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

CONFIG_FILE="$TMP_DIR/opcua_cert.cnf"
TMP_KEY_PEM="$TMP_DIR/private_new.pem"
TMP_CERT_PEM="$TMP_DIR/cert_new.pem"
TMP_CERT_DER="$TMP_DIR/cert_new.der"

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
keyUsage = critical,digitalSignature,nonRepudiation,keyEncipherment,dataEncipherment
extendedKeyUsage = ${EXTENDED_KEY_USAGE:-serverAuth,clientAuth}
subjectAltName = @alt_names

[alt_names]$(echo -e "$ALT_NAMES")
EOF

openssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$TMP_KEY_PEM"
openssl req -new -x509 -key "$TMP_KEY_PEM" -out "$TMP_CERT_PEM" -days "$DAYS" -config "$CONFIG_FILE" -extensions v3_req -sha256
openssl x509 -in "$TMP_CERT_PEM" -outform der -out "$TMP_CERT_DER"

# Sauvegarder les anciens fichiers s'ils existent
[ -f "$CERT_PATH" ] && cp "$CERT_PATH" "$CERT_PATH.bak"
[ -f "$KEY_PATH" ] && cp "$KEY_PATH" "$KEY_PATH.bak"

cp "$TMP_CERT_DER" "$CERT_PATH"
cp "$TMP_KEY_PEM" "$KEY_PATH"

echo ""
echo "✓ Certificat régénéré :"
echo "  Certificat : $CERT_PATH"
echo "  Clé privée : $KEY_PATH"
echo "  (anciens fichiers sauvegardés en .bak s'ils existaient)"
echo ""
openssl x509 -in "$CERT_PATH" -inform der -noout -text | grep -E "Subject:|Not Before|Not After|Basic Constraints|CA:|Alternative Name"
