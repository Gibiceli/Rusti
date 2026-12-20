@echo off
setlocal
title PenguinMod Desktop
set "ELECTRON_RUN_AS_NODE="
set "PATH=F:\Tools\node;F:\Tools\git\cmd;%PATH%"
set "npm_config_cache=F:\Tools\npm-cache"
set "ELECTRON_CACHE=F:\Tools\electron-cache"
set "TEMP=F:\Tools\tmp"
set "TMP=F:\Tools\tmp"

cd /d "F:\Tools\pm-desktop"
if not exist "node_modules\electron\dist\electron.exe" (
    echo [PenguinMod] Falta instalar Electron en F:\Tools\pm-desktop.
    pause
    exit /b 1
)

echo [PenguinMod] Abriendo modo escritorio...
"node_modules\electron\dist\electron.exe" . %*
if errorlevel 1 (
    echo.
    echo [PenguinMod] La app salio con codigo de error %errorlevel%.
    pause
)

