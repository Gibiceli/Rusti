@echo off
setlocal
title Rusti Desktop (Nativo Rust)
set "TEMP=F:\Tools\tmp"
set "TMP=F:\Tools\tmp"

set "EXE_RELEASE=F:\Rusti-target\release\rusti-desktop.exe"
set "EXE_DEBUG=F:\Rusti-target\debug\rusti-desktop.exe"
set "RUSTI_EXE="

if exist "%EXE_RELEASE%" (
    set "RUSTI_EXE=%EXE_RELEASE%"
) else if exist "%EXE_DEBUG%" (
    set "RUSTI_EXE=%EXE_DEBUG%"
)

if "%RUSTI_EXE%"=="" (
    echo [Rusti] No se encontro rusti-desktop.exe.
    echo Compilalo con: cargo build -p rusti-desktop -p rusti-player
    pause
    exit /b 1
)

echo [Rusti] Abriendo Rusti Desktop (100%% Rust + WebView2, sin Electron)...
start "" "%RUSTI_EXE%" %*
