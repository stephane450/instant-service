@echo off
REM Script batch pour desinstaller le service Windows
REM Lance uninstall-service.ps1 avec les droits administrateur

echo ========================================
echo  Desinstallation du service instant-service
echo ========================================
echo.

REM Vérifier les droits admin
net session >nul 2>&1
if %errorLevel% neq 0 (
    echo ERREUR : Droits administrateur requis
    echo.
    echo Clic droit sur ce fichier -^> "Executer en tant qu'administrateur"
    echo.
    pause
    exit /b 1
)

REM Lancer le script PowerShell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0uninstall-service.ps1" %*

REM Pause deja geree par le script PS1
