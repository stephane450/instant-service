# Script d'installation du service Windows instant-service
# Nécessite les droits administrateur
# À placer dans le dossier contenant bin/ et config/

param(
    [string]$ServiceName = "InstantService",
    [string]$DisplayName = "Instant Service",
    [string]$Description = "Serveur de services industriels avec IA et OPC UA"
)

# Vérifier les droits administrateur
$isAdmin = ([Security.Principal.WindowsPrincipal] [Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $isAdmin) {
    Write-Host "ERREUR : Ce script nécessite les droits administrateur" -ForegroundColor Red
    Write-Host "Relancez PowerShell en tant qu'administrateur" -ForegroundColor Yellow
    pause
    exit 1
}

Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host "  Installation du service Windows instant-service" -ForegroundColor Cyan
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ""

# Chemins (le script est dans bin/, on remonte d'un niveau)
$ScriptDir = if ($PSScriptRoot) { $PSScriptRoot } else { (Get-Location).Path }
$CurrentDir = Split-Path -Parent $ScriptDir
$BinDir = Join-Path $CurrentDir "bin"
$ExePath = Join-Path $BinDir "instant-service.exe"
$ConfigPath = Join-Path $CurrentDir "config\server_config.json"

# Convertir en chemins absolus complets (important pour les services Windows)
$ExePath = (Resolve-Path $ExePath -ErrorAction SilentlyContinue).Path
$ConfigPath = (Resolve-Path $ConfigPath -ErrorAction SilentlyContinue).Path

# Vérifier que l'exécutable existe
if (-not $ExePath -or -not (Test-Path $ExePath)) {
    Write-Host "ERREUR : Exécutable introuvable" -ForegroundColor Red
    Write-Host "Chemin attendu : $BinDir\instant-service.exe" -ForegroundColor Yellow
    Write-Host ""
    Write-Host "Structure attendue :" -ForegroundColor Yellow
    Write-Host "  installer/" -ForegroundColor Yellow
    Write-Host "    ├── bin/" -ForegroundColor Yellow
    Write-Host "    │   ├── instant-service.exe" -ForegroundColor Yellow
    Write-Host "    │   └── install-service.ps1  ← ce script" -ForegroundColor Yellow
    Write-Host "    └── config/" -ForegroundColor Yellow
    Write-Host "        └── server_config.json" -ForegroundColor Yellow
    pause
    exit 1
}

# Vérifier que la config existe
if (-not $ConfigPath -or -not (Test-Path $ConfigPath)) {
    Write-Host "ERREUR : Configuration introuvable" -ForegroundColor Red
    Write-Host "Chemin attendu : $CurrentDir\config\server_config.json" -ForegroundColor Yellow
    Write-Host ""
    Write-Host "Structure attendue :" -ForegroundColor Yellow
    Write-Host "  installer/" -ForegroundColor Yellow
    Write-Host "    ├── bin/" -ForegroundColor Yellow
    Write-Host "    │   ├── instant-service.exe" -ForegroundColor Yellow
    Write-Host "    │   └── install-service.ps1  ← ce script" -ForegroundColor Yellow
    Write-Host "    └── config/" -ForegroundColor Yellow
    Write-Host "        └── server_config.json" -ForegroundColor Yellow
    pause
    exit 1
}

Write-Host "Répertoire : $CurrentDir" -ForegroundColor White
Write-Host "Exécutable : $ExePath" -ForegroundColor White
Write-Host "Config     : $ConfigPath" -ForegroundColor White
Write-Host ""

# Vérifier si le service existe déjà
$existingService = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if ($existingService) {
    Write-Host "Le service '$ServiceName' existe déjà" -ForegroundColor Yellow
    $response = Read-Host "Voulez-vous le remplacer ? (O/N)"
    if ($response -ne 'O' -and $response -ne 'o') {
        Write-Host "Installation annulée" -ForegroundColor Red
        pause
        exit 0
    }

    # Arrêter et supprimer l'ancien service
    Write-Host "Suppression de l'ancien service..." -ForegroundColor Yellow
    if ($existingService.Status -eq 'Running') {
        Stop-Service -Name $ServiceName -Force
        Start-Sleep -Seconds 2
    }
    sc.exe delete $ServiceName | Out-Null
    Start-Sleep -Seconds 1
    Write-Host ""
}

# Créer le service
Write-Host "Création du service..." -ForegroundColor Cyan

# Utiliser le chemin absolu complet pour éviter que le service cherche dans System32
# --service : bascule l'exécutable en mode Service Control Manager (voir service_windows.rs)
# Note : on ne passe PAS $ConfigPath en argument positionnel : main.rs interprète ce
# premier argument comme le fichier projet IS à exécuter (voir startup::load_project_context),
# pas comme un chemin de configuration JSON. Le passer faisait planter le service en tentant
# de parser server_config.json comme un script IS. server_config.json est de toute façon
# chargé séparément (ServerConfig::load_or_create) une fois le serveur web démarré.
$binPath = "`"$ExePath`" --service"
sc.exe create $ServiceName binPath= $binPath start= auto DisplayName= "$DisplayName" | Out-Null

if ($LASTEXITCODE -ne 0) {
    Write-Host "ERREUR lors de la création du service" -ForegroundColor Red
    pause
    exit 1
}

# Configurer la description et le redémarrage automatique
sc.exe description $ServiceName "$Description" | Out-Null
sc.exe failure $ServiceName reset= 86400 actions= restart/60000/restart/60000/restart/60000 | Out-Null

# Note : le SCM Windows ne positionne pas le répertoire de travail sur celui de l'exe
# (il démarre avec cwd = System32), et la clé de registre "WorkingDirectory" n'a aucun
# effet pour un service générique OWN_PROCESS. L'exécutable ancre donc lui-même son
# répertoire de travail sur son propre emplacement au tout début de main() (voir main.rs).

Write-Host "Service créé avec succès" -ForegroundColor Green
Write-Host ""

# Proposer de démarrer le service
$start = Read-Host "Voulez-vous démarrer le service maintenant ? (O/N)"
if ($start -eq 'O' -or $start -eq 'o') {
    Write-Host "Démarrage du service..." -ForegroundColor Cyan
    Start-Service -Name $ServiceName
    Start-Sleep -Seconds 2

    $service = Get-Service -Name $ServiceName
    if ($service.Status -eq 'Running') {
        Write-Host "Service démarré" -ForegroundColor Green
    } else {
        Write-Host "Statut : $($service.Status)" -ForegroundColor Yellow
    }
}

Write-Host ""
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host "  Installation terminée" -ForegroundColor Green
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host ""
Write-Host "Commandes utiles :" -ForegroundColor Cyan
Write-Host "  Get-Service $ServiceName       # Statut" -ForegroundColor White
Write-Host "  Start-Service $ServiceName     # Démarrer" -ForegroundColor White
Write-Host "  Stop-Service $ServiceName      # Arrêter" -ForegroundColor White
Write-Host "  Restart-Service $ServiceName   # Redémarrer" -ForegroundColor White
Write-Host ""
Write-Host "Pour désinstaller : .\uninstall-service.ps1" -ForegroundColor Yellow
Write-Host ""
pause
