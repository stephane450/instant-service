#!/usr/bin/env pwsh
# Script de packaging automatique pour instant-service
# Cree un package redistribuable avec tous les fichiers necessaires

param(
    [string]$OutputDir = "package",
    [switch]$SkipBuild
)

Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Packaging instant-service" -ForegroundColor Cyan
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""

# Definir les chemins
$RootDir = $PSScriptRoot
$PackageDir = Join-Path $RootDir $OutputDir
$BinDir = Join-Path $PackageDir "bin"
$ConfigDir = Join-Path $PackageDir "config"
$WebDir = Join-Path $PackageDir "web"
$LibDir = Join-Path $PackageDir "lib"
$DataDir = Join-Path $PackageDir "data"
$PkiDir = Join-Path $PackageDir "pki"
$DocsDir = Join-Path $PackageDir "docs"

# Sauvegarder de cote les fichiers de branding personnalise avant de nettoyer, afin de
# les restaurer apres la mise a jour du package (ils ne doivent pas etre ecrases par le defaut).
$BrandingFiles = @("common\branding.json", "schedulers\branding.json")
$BrandingBackupDir = Join-Path ([System.IO.Path]::GetTempPath()) "instantservice-branding-backup"
if (Test-Path $BrandingBackupDir) {
    Remove-Item -Recurse -Force $BrandingBackupDir
}
New-Item -ItemType Directory -Force -Path $BrandingBackupDir | Out-Null
foreach ($relativeFile in $BrandingFiles) {
    $existingBranding = Join-Path $WebDir $relativeFile
    if (Test-Path $existingBranding) {
        $backupPath = Join-Path $BrandingBackupDir ($relativeFile -replace '\\', '_')
        Copy-Item $existingBranding -Destination $backupPath -Force
        Write-Host "    Branding existant sauvegarde de cote ($relativeFile)" -ForegroundColor Gray
    }
}

# Nettoyer le repertoire de sortie s'il existe
if (Test-Path $PackageDir) {
    Write-Host "[1/8] Nettoyage de l'ancien package..." -ForegroundColor Yellow
    Remove-Item -Recurse -Force $PackageDir
} else {
    Write-Host "[1/8] Preparation du nouveau package..." -ForegroundColor Green
}

# Creer la structure de repertoires
Write-Host "[2/8] Creation de la structure de repertoires..." -ForegroundColor Green
New-Item -ItemType Directory -Force -Path $PackageDir | Out-Null
New-Item -ItemType Directory -Force -Path $BinDir | Out-Null
New-Item -ItemType Directory -Force -Path $ConfigDir | Out-Null
New-Item -ItemType Directory -Force -Path $WebDir | Out-Null
New-Item -ItemType Directory -Force -Path $DataDir | Out-Null
New-Item -ItemType Directory -Force -Path $PkiDir | Out-Null
New-Item -ItemType Directory -Force -Path $DocsDir | Out-Null

# Creer les sous-repertoires PKI
New-Item -ItemType Directory -Force -Path (Join-Path $PkiDir "own") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PkiDir "private") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PkiDir "rejected") | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $PkiDir "trusted") | Out-Null

# Compiler le projet en mode release
if (-not $SkipBuild) {
    Write-Host "[3/8] Compilation en mode release..." -ForegroundColor Green
    Push-Location $RootDir
    & "$RootDir\build-windows.ps1" --release
    if ($LASTEXITCODE -ne 0) {
        Write-Host "Erreur lors de la compilation!" -ForegroundColor Red
        exit 1
    }
    Pop-Location
} else {
    Write-Host "[3/8] Compilation ignoree (SkipBuild active)" -ForegroundColor Yellow
}

# Copier le binaire
Write-Host "[4/8] Copie du binaire..." -ForegroundColor Green
$BinaryName = "instant-service.exe"
$SourceBinary = Join-Path $RootDir "target\release\$BinaryName"
if (Test-Path $SourceBinary) {
    Copy-Item $SourceBinary -Destination $BinDir
    Write-Host "    V $BinaryName copie" -ForegroundColor Gray
} else {
    Write-Host "    ! Binaire non trouve: $SourceBinary" -ForegroundColor Yellow
}

# Copier les scripts de service Windows dans bin/
Write-Host "    Copie des scripts de service..." -ForegroundColor Gray
$ServiceScripts = @(
    "install-service.ps1",
    "uninstall-service.ps1",
    "install-service.bat",
    "uninstall-service.bat",
    "generate-opcua-cert.ps1",
    "generate-opcua-cert.sh",
    "generate-web-cert.ps1",
    "generate-web-cert.sh"
)
foreach ($script in $ServiceScripts) {
    $sourcePath = Join-Path $RootDir $script
    if (Test-Path $sourcePath) {
        Copy-Item $sourcePath -Destination $BinDir
        Write-Host "    V $script copie" -ForegroundColor Gray
    }
}

# Copier les dependances DLL runtime (OpenSSL) a cote du binaire
Write-Host "[5/8] Copie des dependances DLL (OpenSSL)..." -ForegroundColor Green
$OpenSslRootDir = if ($env:OPENSSL_DIR) { $env:OPENSSL_DIR } else { "C:\Program Files\OpenSSL-Win64" }
$OpenSslBinDir = Join-Path $OpenSslRootDir "bin"
if (Test-Path $OpenSslBinDir) {
    $OpenSslDlls = Get-ChildItem -Path $OpenSslBinDir -Filter "lib*-x64.dll" | Where-Object { $_.Name -match '^lib(ssl|crypto)-' }
    if ($OpenSslDlls.Count -gt 0) {
        foreach ($dll in $OpenSslDlls) {
            Copy-Item $dll.FullName -Destination $BinDir -Force
            Write-Host "    V $($dll.Name) copie" -ForegroundColor Gray
        }
        foreach ($notice in @("LICENSE", "LICENSE.txt", "NOTICE", "NOTICE.txt", "acknowledgements.txt")) {
            $noticePath = Join-Path $OpenSslRootDir $notice
            if (Test-Path -LiteralPath $noticePath -PathType Leaf) {
                Copy-Item -LiteralPath $noticePath -Destination (Join-Path $DocsDir "OpenSSL-$notice")
            }
        }
    } else {
        Write-Host "    ! Aucune DLL OpenSSL (libssl-*.dll / libcrypto-*.dll) trouvee dans $OpenSslBinDir" -ForegroundColor Yellow
    }
} else {
    Write-Host "    ! Dossier OpenSSL non trouve: $OpenSslBinDir" -ForegroundColor Yellow
}

# Copier vcruntime140.dll (Visual C++ Redistributable) a cote du binaire
$VcRuntimeDlls = @("vcruntime140.dll", "vcruntime140_1.dll")
$VcRuntimeSearchDirs = @(
    $(if ($env:VCRUNTIME_DIR) { $env:VCRUNTIME_DIR }),
    "C:\Windows\System32"
) | Where-Object { $_ }

foreach ($dllName in $VcRuntimeDlls) {
    $found = $false
    foreach ($searchDir in $VcRuntimeSearchDirs) {
        $dllPath = Join-Path $searchDir $dllName
        if (Test-Path $dllPath) {
            Copy-Item $dllPath -Destination $BinDir -Force
            Write-Host "    V $dllName copie (depuis $searchDir)" -ForegroundColor Gray
            $found = $true
            break
        }
    }
    if (-not $found) {
        Write-Host "    ! $dllName non trouve (recherche dans: $($VcRuntimeSearchDirs -join ', '))" -ForegroundColor Yellow
    }
}

# Copier les fichiers de configuration depuis config/
Write-Host "[6/8] Copie des fichiers de configuration..." -ForegroundColor Green
$SourceConfigDir = Join-Path $RootDir "config"
if (Test-Path $SourceConfigDir) {
    $ConfigFiles = @(
        "ai_config.json",
        "server_config.json",
        "opcua_server_config.json"
    ) | ForEach-Object {
        Join-Path $SourceConfigDir $_
    }

    foreach ($file in $ConfigFiles) {
        if (Test-Path $file) {
            Copy-Item $file -Destination $ConfigDir
            Write-Host "    V $(Split-Path $file -Leaf) copie" -ForegroundColor Gray
        } else {
            Write-Host "    ! Fichier non trouve: $file" -ForegroundColor Yellow
        }
    }
} else {
    Write-Host "    ! Dossier config/ non trouve" -ForegroundColor Yellow
}

# Copier le dossier web
Write-Host "[7/8] Copie du dossier web..." -ForegroundColor Green
$SourceWebDir = Join-Path $RootDir "web"
if (Test-Path $SourceWebDir) {
    Copy-Item -Path "$SourceWebDir\*" -Destination $WebDir -Recurse -Force
    Write-Host "    V Dossier web copie" -ForegroundColor Gray
} else {
    Write-Host "    ! Dossier web non trouve" -ForegroundColor Yellow
}

# Restaurer les brandings personnalises sauvegardes de cote (conserve le rebranding entre deux mises a jour)
$SourceLibDir = Join-Path $RootDir "lib"
if (Test-Path $SourceLibDir) {
    New-Item -ItemType Directory -Force -Path $LibDir | Out-Null
    Copy-Item -Path "$SourceLibDir\*" -Destination $LibDir -Recurse -Force
    Write-Host "    V Bibliotheque partagee copiee dans lib/" -ForegroundColor Gray
}

foreach ($relativeFile in $BrandingFiles) {
    $backupPath = Join-Path $BrandingBackupDir ($relativeFile -replace '\\', '_')
    if (Test-Path $backupPath) {
        $restoreDestination = Join-Path $WebDir $relativeFile
        New-Item -ItemType Directory -Force -Path (Split-Path $restoreDestination -Parent) | Out-Null
        Copy-Item $backupPath -Destination $restoreDestination -Force
        Write-Host "    V Branding personnalise restaure ($relativeFile)" -ForegroundColor Gray
    }
}
Remove-Item -Recurse -Force $BrandingBackupDir -ErrorAction SilentlyContinue

# Copier uniquement la ressource de tokenisation distribuee avec l'application.
$tokenizerPath = Join-Path $RootDir "data\ai\tokenizer.json"
if (Test-Path -LiteralPath $tokenizerPath -PathType Leaf) {
    $packageAiDir = Join-Path $DataDir "ai"
    New-Item -ItemType Directory -Force -Path $packageAiDir | Out-Null
    Copy-Item -LiteralPath $tokenizerPath -Destination $packageAiDir -ErrorAction Stop
    Write-Host "    V Tokenizer copie dans data/ai/" -ForegroundColor Gray
} else {
    Write-Host "    ! Tokenizer non trouve: $tokenizerPath" -ForegroundColor Yellow
}

# Copier le projet de test distribue.
$DemoDir = Join-Path $RootDir "examples/demo"
if (-not (Test-Path -LiteralPath (Join-Path $DemoDir "context.is") -PathType Leaf)) {
    throw "Projet de test introuvable : examples/demo/context.is"
}
Copy-Item -LiteralPath $DemoDir -Destination (Join-Path $PackageDir "project") -Recurse -ErrorAction Stop

# Copier la documentation
Write-Host "[8/8] Copie de la documentation..." -ForegroundColor Green
$SourceDocsDir = Join-Path $RootDir "docs"
if (Test-Path $SourceDocsDir) {
    Copy-Item -Path "$SourceDocsDir\*" -Destination $DocsDir -Recurse -Force -ErrorAction Stop
    Write-Host "    V Dossier docs copie" -ForegroundColor Gray
} else {
    Write-Host "    ! Dossier docs/ non trouve" -ForegroundColor Yellow
}

if (-not (Test-Path -LiteralPath (Join-Path $DocsDir "energy\README.md") -PathType Leaf)) {
    throw "Documentation Energy absente du package : docs/energy/README.md"
}

foreach ($file in @("LICENSE", "NOTICE")) {
    $sourcePath = Join-Path $RootDir $file
    if (Test-Path $sourcePath) {
        Copy-Item $sourcePath -Destination $DocsDir
    }
}

# Creer un fichier README pour l'installeur
$ReadmeContent = @"
instant-service - Package redistribuable
=========================================

Ce package contient tous les fichiers necessaires pour deployer instant-service.

Structure du package
--------------------
  bin/      -> Executables
  config/   -> Fichiers de configuration JSON
  web/      -> Interface web complete
  data/     -> Donnees de l'application
  pki/      -> Certificats et cles pour OPC UA
  docs/     -> Documentation complete
  project/  -> Projet de test pret a charger

Installation
------------
1. Copiez le contenu de ce dossier vers le repertoire de destination
2. Modifiez les fichiers de configuration dans config/ selon vos besoins
3. Generez le certificat HTTPS local si necessaire avec le script bin/generate-web-cert.ps1.
4. Lancez l'application depuis la racine du package.
5. A la premiere connexion, utilisez admin / admin, puis changez le mot de passe.

Windows:
  .\bin\instant-service.exe

Linux / macOS:
  ./bin/instant-service

Configuration
-------------
Les fichiers de configuration principaux se trouvent dans config/:
  * server_config.json - Configuration generale du serveur
  * ai_config.json - Configuration du module assistant IA
  * opcua_server_config.json - Configuration du serveur OPC UA
Les connexions et mappings terrain sont configures dans l'interface Acquisition
et enregistres dans project/config/acquisition_connections.json et acquisition_mappings.json.

Documentation
-------------
Consultez le dossier docs/ pour la documentation complete :
  * architecture/overview.md - Vue d'ensemble du runtime
  * language/SYNTAX.md - Syntaxe du langage
  * language/TYPES.md - Système de types
  * schedulers/STATESCHEDULERS.md - Planification par états
  * integrations/OPCUA.md - Intégration OPC UA
  * energy/README.md - Guides du module Energy et administration des dashboards

Licence
-------
Voir le fichier LICENSE dans le dossier docs/

"@

$timestamp = Get-Date -Format "yyyy-MM-dd HH:mm:ss"
$ReadmeContent += "Package genere le $timestamp"

Set-Content -Path (Join-Path $PackageDir "README.txt") -Value $ReadmeContent -Encoding UTF8

# Resume
Write-Host ""
Write-Host "========================================" -ForegroundColor Cyan
Write-Host "  Package cree avec succes !" -ForegroundColor Green
Write-Host "========================================" -ForegroundColor Cyan
Write-Host ""
Write-Host "Emplacement: $PackageDir" -ForegroundColor White
Write-Host ""
Write-Host "Contenu du package:" -ForegroundColor White
Write-Host "  * Binaires + DLL OpenSSL + vcruntime140 dans bin/" -ForegroundColor Gray
Write-Host "  * Configuration dans config/" -ForegroundColor Gray
Write-Host "  * Interface web dans web/" -ForegroundColor Gray
Write-Host "  * Documentation dans docs/" -ForegroundColor Gray
Write-Host "  * Structure PKI dans pki/" -ForegroundColor Gray
Write-Host ""

# Afficher la taille du package
$PackageSize = (Get-ChildItem -Path $PackageDir -Recurse | Measure-Object -Property Length -Sum).Sum / 1MB
$SizeRounded = [math]::Round($PackageSize, 2)
Write-Host "Taille totale: $SizeRounded MB" -ForegroundColor Cyan
Write-Host ""
