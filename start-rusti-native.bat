@echo off
setlocal
title Rusti Native Editor
set "PATH=%USERPROFILE%\.cargo\bin;F:\Tools\rust-dlltool;%PATH%"
set "TEMP=F:\Tools\tmp"
set "TMP=F:\Tools\tmp"

set "EXE_RELEASE=F:\Rusti-target\release\rusti-editor.exe"
set "EXE_DEBUG=F:\Rusti-target\debug\rusti-editor.exe"
set "PROJECT=%~1"
if "%PROJECT%"=="" set "PROJECT=examples\demo_rusti_folder"

cd /d "C:\Users\Usuario\Rusti"

if exist "%EXE_RELEASE%" (
    start "" "%EXE_RELEASE%" --project "%PROJECT%"
    exit /b 0
)
if exist "%EXE_DEBUG%" (
    start "" "%EXE_DEBUG%" --project "%PROJECT%"
    exit /b 0
)

echo [Rusti] Compilando rusti-editor por primera vez...
cargo build -p rusti-editor
if errorlevel 1 (
    pause
    exit /b 1
)
start "" "%EXE_DEBUG%" --project "%PROJECT%"

