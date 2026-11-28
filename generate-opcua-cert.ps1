# Génère (ou régénère) le certificat auto-signé du serveur OPC UA avec les extensions
# X.509 requises par les clients stricts (UAExpert, ...), notamment "Basic Constraints".
#
# Contexte : la crate Rust `opcua` (create_sample_keypair) génère un certificat sans
# l'extension Basic Constraints, ce qui provoque l'erreur "BadCertificateBasicConstraintsMissing"
# dans UAExpert. Ce script génère un certificat équivalent mais complet, à la place.
#
# Utilisation :
#   .\generate-opcua-cert.ps1
#   .\generate-opcua-cert.ps1 -AdditionalSan "DNS:monserveur.local","IP:10.0.0.5"
#   .\generate-opcua-cert.ps1 -Days 730 -ApplicationUri "urn:MonEntreprise:InstantService"
#
# Les anciens fichiers (s'ils existent) sont sauvegardés en .bak avant remplacement.

param(
    [string]$CommonName     = "InstantService OPC UA Server",
    [string]$Organization   = "InstantService OPC UA Server",
    [string]$OrgUnit        = "InstantService OPC UA Server",
    [string]$Country        = "FR",
    [string]$State          = "Paris",
    [ValidateSet("serverAuth,clientAuth", "clientAuth")][string]$ExtendedKeyUsage = "serverAuth,clientAuth",
    [string]$ApplicationUri = "urn:InstantService",
    # Entrées SAN additionnelles, au format "DNS:xxx" ou "IP:xxx" (en plus du hostname/IP locaux détectés automatiquement)
    [string[]]$AdditionalSan = @(),
    [int]$Days              = 365,
    # Par défaut : pki/ à côté du script (dépôt source), ou ../pki si le script est
    # exécuté depuis un dossier bin/ (cas du package installer où pki/ est un dossier frère de bin/)
    [string]$PkiDir         = $(
        if (Test-Path (Join-Path $PSScriptRoot "pki")) {
            Join-Path $PSScriptRoot "pki"
        } elseif (Test-Path (Join-Path (Split-Path $PSScriptRoot -Parent) "pki")) {
            Join-Path (Split-Path $PSScriptRoot -Parent) "pki"
        } else {
            Join-Path $PSScriptRoot "pki"
        }
    ),
    [string]$OpenSslPath    = "C:\Program Files\OpenSSL-Win64\bin\openssl.exe"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $OpenSslPath)) {
    # Se rabattre sur openssl du PATH si le chemin par défaut n'existe pas
    $cmd = Get-Command openssl -ErrorAction SilentlyContinue
    if ($null -eq $cmd) {
        throw "OpenSSL introuvable ($OpenSslPath). Installez OpenSSL ou passez -OpenSslPath."
    }
    $OpenSslPath = $cmd.Source
}

$ownDir     = Join-Path $PkiDir "own"
$privateDir = Join-Path $PkiDir "private"
$certPath   = Join-Path $ownDir "cert.der"
$keyPath    = Join-Path $privateDir "private.pem"

New-Item -ItemType Directory -Force -Path $ownDir, $privateDir | Out-Null

# Détection automatique du hostname et des IP locales pour le Subject Alternative Name
$autoSan = New-Object System.Collections.Generic.List[string]
$autoSan.Add("DNS:$($env:COMPUTERNAME.ToLower())")
Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
    Where-Object { $_.IPAddress -notlike "169.254.*" -and $_.IPAddress -ne "127.0.0.1" } |
    ForEach-Object { $autoSan.Add("IP:$($_.IPAddress)") }

$sanEntries = @("URI:$ApplicationUri") + $autoSan + $AdditionalSan
$sanEntries = $sanEntries | Select-Object -Unique

Write-Host "Subject Alternative Name:"
$sanEntries | ForEach-Object { Write-Host "  $_" }

# Construire la section [alt_names] au format attendu par OpenSSL (URI.1=, DNS.1=, IP.1=, ...)
$uriCount = 0; $dnsCount = 0; $ipCount = 0
$altNamesLines = foreach ($entry in $sanEntries) {
    $parts = $entry -split ":", 2
    switch ($parts[0]) {
        "URI" { $uriCount++; "URI.$uriCount = $($parts[1])" }
        "DNS" { $dnsCount++; "DNS.$dnsCount = $($parts[1])" }
        "IP"  { $ipCount++;  "IP.$ipCount = $($parts[1])" }
    }
}

$opensslConfig = @"
[req]
distinguished_name = dn
x509_extensions = v3_req
prompt = no

[dn]
CN = $CommonName
O = $Organization
OU = $OrgUnit
C = $Country
ST = $State

[v3_req]
basicConstraints = critical,CA:FALSE
keyUsage = critical,digitalSignature,nonRepudiation,keyEncipherment,dataEncipherment
extendedKeyUsage = $ExtendedKeyUsage
subjectAltName = @alt_names

[alt_names]
$($altNamesLines -join "`n")
"@

$tmpDir = Join-Path $PkiDir "tmp_gen"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
$configFile  = Join-Path $tmpDir "opcua_cert.cnf"
$tmpKeyPem   = Join-Path $tmpDir "private_new.pem"
$tmpCertPem  = Join-Path $tmpDir "cert_new.pem"
$tmpCertDer  = Join-Path $tmpDir "cert_new.der"

try {
    [System.IO.File]::WriteAllText($configFile, $opensslConfig, (New-Object System.Text.UTF8Encoding($false)))

    & $OpenSslPath genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out $tmpKeyPem
    if ($LASTEXITCODE -ne 0) { throw "Échec de la génération de la clé privée" }

    & $OpenSslPath req -new -x509 -key $tmpKeyPem -out $tmpCertPem -days $Days -config $configFile -extensions v3_req -sha256
    if ($LASTEXITCODE -ne 0) { throw "Échec de la génération du certificat" }

    & $OpenSslPath x509 -in $tmpCertPem -outform der -out $tmpCertDer
    if ($LASTEXITCODE -ne 0) { throw "Échec de la conversion du certificat en DER" }

    # Sauvegarder les anciens fichiers s'ils existent
    if (Test-Path $certPath) { Copy-Item $certPath "$certPath.bak" -Force }
    if (Test-Path $keyPath)  { Copy-Item $keyPath  "$keyPath.bak"  -Force }

    Copy-Item $tmpCertDer $certPath -Force
    Copy-Item $tmpKeyPem  $keyPath  -Force

    Write-Host ""
    Write-Host "✓ Certificat régénéré :"
    Write-Host "  Certificat : $certPath"
    Write-Host "  Clé privée : $keyPath"
    Write-Host "  (anciens fichiers sauvegardés en .bak s'ils existaient)"
    Write-Host ""
    & $OpenSslPath x509 -in $certPath -inform der -noout -text | Select-String -Pattern "Subject:|Not Before|Not After|Basic Constraints|CA:|Alternative Name"
}
finally {
    Remove-Item $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}
