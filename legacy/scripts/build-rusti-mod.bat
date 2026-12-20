@echo off
setlocal
title Build Rusti Mod
set "PATH=F:\Tools\node;F:\Tools\git\cmd;%PATH%"
set "NODE_OPTIONS=--openssl-legacy-provider"
set "npm_config_cache=F:\Tools\npm-cache"
set "pnpm_config_store_dir=F:\Tools\pnpm-store"
set "pnpm_config_cache_dir=F:\Tools\pnpm-cache"
set "pnpm_config_block_exotic_subdeps=false"
set "pnpm_config_node_linker=hoisted"
set "pnpm_config_verify_deps_before_run=false"
set "TEMP=F:\Tools\tmp"
set "TMP=F:\Tools\tmp"

cd /d "F:\Rusti-mod\penguinmod-gui"
echo [Rusti] Compilando Rusti Mod en F:\Rusti-mod\penguinmod-gui\build ...
echo.
"F:\Tools\node\node.exe" "node_modules\webpack\bin\webpack.js" --colors --bail
if errorlevel 1 (
    echo.
    echo [Rusti] Error al compilar.
    pause
    exit /b 1
)
echo.
echo [Rusti] Compilacion terminada! Ya puedes usar start-rusti-desktop.bat
pause

