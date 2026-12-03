@echo off
setlocal EnableExtensions DisableDelayedExpansion
if not "%~1"=="" if /i not "%~1"=="pareto-residency" (
  echo Usage: Play-Rafx.cmd pareto-residency 1>&2
  exit /b 2
)
if not defined RAFX_GAME_DIR set "RAFX_GAME_DIR=%~dp0..\NVIDIA.Xbox.v1.0.2.1"
if not exist "%RAFX_GAME_DIR%\game_scarlett_master.exe" (
  echo Set RAFX_GAME_DIR to your own dump folder containing game_scarlett_master.exe. 1>&2
  exit /b 2
)
set "runner=%~dp0rafx-3d-rtx-pareto-residency.exe"
if not exist "%runner%" set "runner=%~dp0target\release\rafx.exe"
if not exist "%runner%" (
  echo Extract the Windows release or run cargo build --release --locked -p rafx. 1>&2
  exit /b 2
)
if not defined RAFX_AMBIENT_AIR set "RAFX_AMBIENT_AIR=1.5"
if not defined RAFX_CACHE_DIR if defined RAFX_HOME set "RAFX_CACHE_DIR=%RAFX_HOME%\cache-pareto"
if not defined RAFX_CACHE_DIR set "RAFX_CACHE_DIR=%LOCALAPPDATA%\Rafx\cache-pareto"
if not defined RAFX_TEXTURE_NO_WAIT set "RAFX_TEXTURE_NO_WAIT=1"
if not defined RAFX_RELAY set "RAFX_RELAY=2"
if not defined RAFX_WIDE_BACK set "RAFX_WIDE_BACK=1"
if not defined RAFX_CARD_REHASH_RUNS set "RAFX_CARD_REHASH_RUNS=1"
if not defined RAFX_JOIN_COPIES set "RAFX_JOIN_COPIES=1"
if not defined RAFX_INDIRECT_WINDOW set "RAFX_INDIRECT_WINDOW=1"
if not defined RAFX_RELAY_COPY set "RAFX_RELAY_COPY=1"
if not defined RAFX_CARD_STEPS set "RAFX_CARD_STEPS=2"
if not defined RAFX_INDIRECT_BATCH set "RAFX_INDIRECT_BATCH=2"
if not defined RAFX_MAP_THREADS set "RAFX_MAP_THREADS=1"
if not defined RAFX_CARD_AWAKE set "RAFX_CARD_AWAKE=0"
if not defined RAFX_SHOW_AFTER set "RAFX_SHOW_AFTER=1"
if not defined RAFX_AMBIENT set "RAFX_AMBIENT=0.8"
if not defined RAFX_THIN set "RAFX_THIN=1"
if not defined RAFX_JOIN_PARTS set "RAFX_JOIN_PARTS=8"
if not defined RAFX_UPLOAD_AHEAD set "RAFX_UPLOAD_AHEAD=1"
if not defined RAFX_LEVELS_ON_DEMAND set "RAFX_LEVELS_ON_DEMAND=1"
if not defined RAFX_CARD_BUFFERS_MIN_KB set "RAFX_CARD_BUFFERS_MIN_KB=64"
if not defined RAFX_LOG if not defined RUST_LOG set "RAFX_LOG=warn"
"%runner%" run "%RAFX_GAME_DIR%\game_scarlett_master.exe" --console series-s --execute
exit /b %errorlevel%
