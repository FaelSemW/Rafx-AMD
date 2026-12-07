@echo off
setlocal
title GTA VI - RafxBeta Series S (Keyboard + Mouse)
set "RAFXBETA_ROOT=%~dp0"
if "%RAFXBETA_ROOT:~-1%"=="\" set "RAFXBETA_ROOT=%RAFXBETA_ROOT:~0,-1%"

if not exist "%RAFXBETA_ROOT%\game-dir.txt" (
    echo ERROR: game-dir.txt not found!
    echo Please run 1-Select-Game-Folder.bat first to choose your GTA VI folder.
    pause
    exit /b 1
)

set /p "RAFXBETA_GAME_DIR="<"%RAFXBETA_ROOT%\game-dir.txt"
set "RAFXBETA_GAME_DIR=%RAFXBETA_GAME_DIR:"=%"
if "%RAFXBETA_GAME_DIR:~-1%"=="\" set "RAFXBETA_GAME_DIR=%RAFXBETA_GAME_DIR:~0,-1%"
set "RAFXBETA_GAME_EXE=%RAFXBETA_GAME_DIR%\game_scarlett_master.exe"

if not exist "%RAFXBETA_GAME_EXE%" (
    echo ERROR: game_scarlett_master.exe not found at:
    echo   %RAFXBETA_GAME_EXE%
    echo Please re-run 1-Select-Game-Folder.bat and pick the correct folder.
    pause
    exit /b 1
)

if not exist "%RAFXBETA_ROOT%\cache" mkdir "%RAFXBETA_ROOT%\cache"
if not exist "%RAFXBETA_ROOT%\data" mkdir "%RAFXBETA_ROOT%\data"
if not exist "%RAFXBETA_ROOT%\logs" mkdir "%RAFXBETA_ROOT%\logs"
if not exist "%RAFXBETA_ROOT%\mods" mkdir "%RAFXBETA_ROOT%\mods"

set "RAFXBETA_CACHE_DIR=%RAFXBETA_ROOT%\cache"
set "RAFXBETA_DATA_DIR=%RAFXBETA_ROOT%\data"
set "RAFXBETA_DLSS_PATH=%RAFXBETA_ROOT%\bin\dlss"
set "RAFXBETA_FSR_PATH=%RAFXBETA_ROOT%\bin\fsr"
set "RAFXBETA_SHADER_REPLACE=%RAFXBETA_ROOT%\bin\shader-replace"
set "RAFXBETA_CONTROLS=mnk"
set "RAFXBETA_CONTROLS_INI=%RAFXBETA_ROOT%\controls.ini"
set "RAFXBETA_PROMPTS=keys"
set "RAFXBETA_MOUSE_CAMERA=direct"
set "RAFXBETA_KEYBOARD_DRIVING=1"
set "RAFXBETA_VEHICLE_AUTO_CENTER=0"
set "RAFXBETA_DISPLAY_MODE=borderless"
set "RAFXBETA_PRELOAD_THREADS=high"

echo Starting GTA VI - RafxBeta (Series S, Keyboard + Mouse)...
echo Game:     %RAFXBETA_GAME_DIR%
echo Mode:     Keyboard + Mouse (PC key prompts, direct 1:1 mouse, keyboard driving)
echo Data:     %RAFXBETA_DATA_DIR%
echo Cache:    %RAFXBETA_CACHE_DIR%
echo In-game:  F10 = Settings, F9 = Overlay, F7 = 1st-Person, Alt+Enter = Fullscreen
echo.

pushd "%RAFXBETA_ROOT%"
powershell.exe -NoProfile -ExecutionPolicy Bypass -Command "$log = Join-Path (Join-Path $env:RAFXBETA_ROOT 'logs') ('rafxbeta-seriess-kbm-{0:yyyyMMdd-HHmmss}.log' -f (Get-Date)); Write-Host ('Log: ' + $log); & (Join-Path $env:RAFXBETA_ROOT 'bin\rafxbeta.exe') run $env:RAFXBETA_GAME_EXE --console series-s --execute 2>&1 | Tee-Object -FilePath $log; exit $LASTEXITCODE"
set "RC=%ERRORLEVEL%"
popd
if not "%RC%"=="0" pause
exit /b %RC%