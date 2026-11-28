#!/usr/bin/env bash
# Certificat du module acquisition OPC UA. Meme generateur que le serveur,
# avec une identite et une PKI distinctes. Voir la documentation pour la confiance.
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
if [ -d "$SCRIPT_DIR/pki" ]; then
    DEFAULT_SERVER_PKI="$SCRIPT_DIR/pki"
elif [ -d "$(dirname "$SCRIPT_DIR")/pki" ]; then
    DEFAULT_SERVER_PKI="$(dirname "$SCRIPT_DIR")/pki"
else
    DEFAULT_SERVER_PKI="$SCRIPT_DIR/pki"
fi
export COMMON_NAME="${COMMON_NAME:-InstantService acquisition}"
export ORGANIZATION="${ORGANIZATION:-InstantService}"
export ORG_UNIT="${ORG_UNIT:-Acquisition}"
export APPLICATION_URI="${APPLICATION_URI:-urn:instantservice:acquisition:opcua}"
export PKI_DIR="${PKI_DIR:-$DEFAULT_SERVER_PKI/acquisition-opcua}"
export ADDITIONAL_SAN="${ADDITIONAL_SAN:-DNS:localhost,IP:127.0.0.1}"
export EXTENDED_KEY_USAGE="clientAuth"
exec bash "$SCRIPT_DIR/generate-opcua-cert.sh"
