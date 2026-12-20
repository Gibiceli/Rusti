@echo off
setlocal
title PenguinMod Web Dev Server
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

cd /d "F:\PenguinMod-vanilla\penguinmod.github.io"
echo [PenguinMod] Iniciando servidor local en http://localhost:3000 ...
echo [PenguinMod] Cuando termine de compilar, abre http://localhost:3000 en tu navegador.
echo.
"F:\Tools\node\node.exe" "node_modules\webpack-dev-server\bin\webpack-dev-server.js" --host 0.0.0.0 --port 3000 --disable-host-check
pause
