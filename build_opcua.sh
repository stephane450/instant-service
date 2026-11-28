#!/bin/bash
# Script pour compiler et démarrer avec OPC UA

echo "=== Compilation avec OPC UA ==="
cargo build 2>&1 | tee build.log

if [ $? -eq 0 ]; then
    echo ""
    echo "✓ Compilation réussie"
    echo ""
    echo "Pour démarrer :"
    echo "  cargo run"
else
    echo ""
    echo "✗ Erreurs de compilation - voir build.log"
    echo ""
    echo "Erreurs principales :"
    grep "error" build.log | head -10
fi
