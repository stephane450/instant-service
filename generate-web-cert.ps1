# Génère (ou régénère) le certificat auto-signé du serveur WEB (REST/HTTPS), distinct
# de celui du serveur OPC UA : extensions X.509 d'un serveur TLS classique (extendedKeyUsage
# = serverAuth seul, SAN = hostname/IP/localhost, pas d'ApplicationUri ni de clientAuth).
# Stocké dans le même dossier pki/ que le certificat OPC UA, sous des noms de fichiers
# distincts pour ne jamais les confondre.
#
# Utilisation :
#   .\generate-web-cert.ps1
#   .\generate-web-cert.ps1 -AdditionalSan "DNS:monserveur.local","IP:10.0.0.5"
#   .\generate-web-cert.ps1 -Days 730 -CommonName "InstantService Web Server"
#   .\generate-web-cert.ps1 -NoPause
#
# Les anciens fichiers (s'ils existent) sont sauvegardés en .bak avant remplacement.

param(
    [string]$CommonName     = "InstantService Web Server",
    [string]$Organization   = "InstantService Web Server",
    [string]$OrgUnit        = "InstantService Web Server",
    [string]$Country        = "FR",
    [string]$State          = "Paris",
    # Entrées SAN additionnelles, au format "DNS:xxx" ou "IP:xxx" (en plus de
    # localhost/127.0.0.1/hostname/IP locaux détectés automatiquement)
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
    [string]$OpenSslPath    = "C:\Program Files\OpenSSL-Win64\bin\openssl.exe",
    [switch]$NoPause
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
$certPath   = Join-Path $ownDir "web_cert.pem"
$keyPath    = Join-Path $privateDir "web_key.pem"

New-Item -ItemType Directory -Force -Path $ownDir, $privateDir | Out-Null

# Détection automatique du hostname et des IP locales pour le Subject Alternative Name
$autoSan = New-Object System.Collections.Generic.List[string]
$autoSan.Add("DNS:localhost")
$autoSan.Add("IP:127.0.0.1")
$autoSan.Add("DNS:$($env:COMPUTERNAME.ToLower())")
Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
    Where-Object { $_.IPAddress -notlike "169.254.*" -and $_.IPAddress -ne "127.0.0.1" } |
    ForEach-Object { $autoSan.Add("IP:$($_.IPAddress)") }

$sanEntries = $autoSan + $AdditionalSan
$sanEntries = $sanEntries | Select-Object -Unique

Write-Host "Subject Alternative Name:"
$sanEntries | ForEach-Object { Write-Host "  $_" }

# Construire la section [alt_names] au format attendu par OpenSSL (DNS.1=, IP.1=, ...)
$dnsCount = 0; $ipCount = 0
$altNamesLines = foreach ($entry in $sanEntries) {
    $parts = $entry -split ":", 2
    switch ($parts[0]) {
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
keyUsage = critical,digitalSignature,keyEncipherment
extendedKeyUsage = serverAuth
subjectAltName = @alt_names

[alt_names]
$($altNamesLines -join "`n")
"@

$tmpDir = Join-Path $PkiDir "tmp_gen"
New-Item -ItemType Directory -Force -Path $tmpDir | Out-Null
$configFile  = Join-Path $tmpDir "web_cert.cnf"
$tmpKeyPem   = Join-Path $tmpDir "web_key_new.pem"
$tmpCertPem  = Join-Path $tmpDir "web_cert_new.pem"

try {
    [System.IO.File]::WriteAllText($configFile, $opensslConfig, (New-Object System.Text.UTF8Encoding($false)))

    & $OpenSslPath genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out $tmpKeyPem
    if ($LASTEXITCODE -ne 0) { throw "Échec de la génération de la clé privée" }

    & $OpenSslPath req -new -x509 -key $tmpKeyPem -out $tmpCertPem -days $Days -config $configFile -extensions v3_req -sha256
    if ($LASTEXITCODE -ne 0) { throw "Échec de la génération du certificat" }

    # Sauvegarder les anciens fichiers s'ils existent
    if (Test-Path $certPath) { Copy-Item $certPath "$certPath.bak" -Force }
    if (Test-Path $keyPath)  { Copy-Item $keyPath  "$keyPath.bak"  -Force }

    Copy-Item $tmpCertPem $certPath -Force
    Copy-Item $tmpKeyPem  $keyPath  -Force

    Write-Host ""
    Write-Host "✓ Certificat web régénéré :"
    Write-Host "  Certificat : $certPath"
    Write-Host "  Clé privée : $keyPath"
    Write-Host "  (anciens fichiers sauvegardés en .bak s'ils existaient)"
    Write-Host ""
    & $OpenSslPath x509 -in $certPath -noout -text | Select-String -Pattern "Subject:|Not Before|Not After|Basic Constraints|CA:|Extended Key Usage|Alternative Name"
}
finally {
    Remove-Item $tmpDir -Recurse -Force -ErrorAction SilentlyContinue
}

if (-not $NoPause) {
    Read-Host "Appuyez sur Entrée pour fermer"
}
