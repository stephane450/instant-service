@echo off
REM Script batch pour installer le service Windows
REM Lance install-service.ps1 avec les droits administrateur

echo ========================================
echo  Installation du service instant-service
echo ========================================
echo.

REM VVerifier les droits admin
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
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0install-service.ps1" %*

REM Pause deja geree par le script PS1
