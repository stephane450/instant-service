#!/usr/bin/env pwsh
# Script de compilation Windows avec OpenSSL (ShiningLight Win64 Dev)
# Usage : .\build-windows.ps1 [arguments cargo supplémentaires]
# Ex    : .\build-windows.ps1 --release

if (-not $env:OPENSSL_DIR) {
    $env:OPENSSL_DIR = "C:\Program Files\OpenSSL-Win64"
}
if (-not $env:OPENSSL_LIB_DIR) {
    $env:OPENSSL_LIB_DIR = Join-Path $env:OPENSSL_DIR "lib\VC\x64\MD"
}
if (-not $env:OPENSSL_INCLUDE_DIR) {
    $env:OPENSSL_INCLUDE_DIR = Join-Path $env:OPENSSL_DIR "include"
}

Push-Location $PSScriptRoot
try {
    cargo build @args
    $buildExitCode = $LASTEXITCODE
} finally {
    Pop-Location
}
exit $buildExitCode
