@echo off
setlocal
cd /d "%~dp0"
set "PROJECT=%~1"
if "%PROJECT%"=="" set "PROJECT=examples\demo_2d"

set "PATH=%USERPROFILE%\.cargo\bin;F:\Tools\rust-dlltool;%PATH%"

if exist "F:\Rusti-target\debug\rusti-editor.exe" (
    "F:\Rusti-target\debug\rusti-editor.exe" "%PROJECT%"
) else (
    cargo run -p rusti-editor -- "%PROJECT%"
)
if errorlevel 1 (
    echo.
    echo [Rusti] El editor salio con codigo de error %errorlevel%.
    pause
)
