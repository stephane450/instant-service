# Certificat du module acquisition OPC UA (polling et assistance).
# Exemple : .\generate-opcua-client-cert.ps1
[CmdletBinding()]
param(
    [string]$CommonName = "InstantService acquisition",
    [string]$ApplicationUri = "urn:instantservice:acquisition:opcua",
    [string[]]$AdditionalSan = @("DNS:localhost", "IP:127.0.0.1"),
    [ValidateRange(1, 36500)][int]$Days = 365,
    [string]$ServerPkiDir = "",
    [string]$PkiDir = "",
    [string]$OpenSslPath = "C:\Program Files\OpenSSL-Win64\bin\openssl.exe"
)
$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($ServerPkiDir)) {
    $ServerPkiDir = Join-Path $PSScriptRoot "pki"
    $parentPki = Join-Path (Split-Path $PSScriptRoot -Parent) "pki"
    if (-not (Test-Path $ServerPkiDir) -and (Test-Path $parentPki)) {
        $ServerPkiDir = $parentPki
    }
}
if ([string]::IsNullOrWhiteSpace($PkiDir)) {
    $PkiDir = Join-Path $ServerPkiDir "acquisition-opcua"
}
if ([IO.Path]::GetFullPath($PkiDir).TrimEnd('\', '/') -eq
    [IO.Path]::GetFullPath($ServerPkiDir).TrimEnd('\', '/')) {
    throw "Les PKI client et serveur doivent etre distinctes."
}

# Reutilise la generation RSA/SHA256 et la sauvegarde des anciens fichiers.
& (Join-Path $PSScriptRoot "generate-opcua-cert.ps1") `
    -CommonName $CommonName -Organization "InstantService" -OrgUnit "Acquisition" `
    -ExtendedKeyUsage "clientAuth" -ApplicationUri $ApplicationUri -AdditionalSan $AdditionalSan -Days $Days `
    -PkiDir $PkiDir -OpenSslPath $OpenSslPath

Write-Host "PKI client : $PkiDir"
Write-Host "Redemarrez le service apres modification des certificats."