# Script de désinstallation du service Windows instant-service
# Nécessite les droits administrateur

param(
    [string]$ServiceName = "InstantService"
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
Write-Host "  Désinstallation du service Windows instant-service" -ForegroundColor Cyan
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Cyan
Write-Host ""

# Vérifier si le service existe
$service = Get-Service -Name $ServiceName -ErrorAction SilentlyContinue
if (-not $service) {
    Write-Host "Le service '$ServiceName' n'existe pas" -ForegroundColor Yellow
    pause
    exit 0
}

Write-Host "Service trouvé :" -ForegroundColor Cyan
Write-Host "  Nom         : $ServiceName" -ForegroundColor White
Write-Host "  Nom affiché : $($service.DisplayName)" -ForegroundColor White
Write-Host "  Statut      : $($service.Status)" -ForegroundColor White
Write-Host ""

# Demander confirmation
$confirmation = Read-Host "Êtes-vous sûr de vouloir désinstaller ce service ? (O/N)"
if ($confirmation -ne 'O' -and $confirmation -ne 'o') {
    Write-Host "Désinstallation annulée" -ForegroundColor Red
    pause
    exit 0
}
Write-Host ""

# Arrêter le service s'il est en cours d'exécution
if ($service.Status -eq 'Running') {
    Write-Host "Arrêt du service..." -ForegroundColor Cyan
    try {
        Stop-Service -Name $ServiceName -Force
        Start-Sleep -Seconds 2
        Write-Host "Service arrêté" -ForegroundColor Green
    } catch {
        Write-Host "Erreur lors de l'arrêt : $_" -ForegroundColor Red
        $force = Read-Host "Forcer la suppression quand même ? (O/N)"
        if ($force -ne 'O' -and $force -ne 'o') {
            pause
            exit 1
        }
    }
    Write-Host ""
}

# Supprimer le service
Write-Host "Suppression du service..." -ForegroundColor Cyan
sc.exe delete $ServiceName | Out-Null

if ($LASTEXITCODE -eq 0) {
    Write-Host "Service supprimé avec succès" -ForegroundColor Green
} else {
    Write-Host "ERREUR lors de la suppression du service" -ForegroundColor Red
    pause
    exit 1
}

Write-Host ""
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host "  Désinstallation terminée" -ForegroundColor Green
Write-Host "═══════════════════════════════════════════════════════" -ForegroundColor Green
Write-Host ""
Write-Host "Les fichiers de l'application n'ont pas été supprimés" -ForegroundColor Cyan
Write-Host ""
pause
