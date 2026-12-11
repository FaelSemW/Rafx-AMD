@echo off
setlocal
title Rafx - Optional: exclude the pipeline cache from Windows Defender (Run as Administrator)
set "RAFX_ROOT=%~dp0"
if "%RAFX_ROOT:~-1%"=="\" set "RAFX_ROOT=%RAFX_ROOT:~0,-1%"
set "PIPELINES=%LOCALAPPDATA%\RafxVictory\cache\pipelines"
if not "%RAFX_PIPELINE_CACHE_DIR%"=="" set "PIPELINES=%RAFX_PIPELINE_CACHE_DIR%"

net session >nul 2>&1
if errorlevel 1 (
    echo ====================================================================
    echo  ERROR: Please right-click this file and choose:
    echo         "Run as administrator"
    echo ====================================================================
    echo.
    pause
    exit /b 1
)

echo ====================================================================
echo  OPTIONAL: Windows Defender exclusion for the compiled pipeline cache
echo ====================================================================
echo.
echo  The first start writes many small files to:
echo    %PIPELINES%
echo  Defender's real-time protection scans each one. Excluding only this
echo  folder saves a few percent of the first compilation's time.
echo.
echo    [1] Add the exclusion
echo    [2] Remove the exclusion
echo    [3] Cancel
echo.
choice /c 123 /n /m "Press 1, 2 or 3: "
if errorlevel 3 exit /b 0
if errorlevel 2 (
    powershell -NoProfile -Command "Remove-MpPreference -ExclusionPath '%PIPELINES%'"
    echo Removed.
) else (
    powershell -NoProfile -Command "Add-MpPreference -ExclusionPath '%PIPELINES%'"
    echo Added.
)
echo.
pause
