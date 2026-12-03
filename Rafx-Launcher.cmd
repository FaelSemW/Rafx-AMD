@echo off
setlocal
set "HERE=%~dp0"
if exist "%HERE%rafx-launcher.exe" (
  start "" "%HERE%rafx-launcher.exe" %*
  exit /b 0
)
if exist "%HERE%target\release\rafx-launcher.exe" (
  start "" "%HERE%target\release\rafx-launcher.exe" %*
  exit /b 0
)
echo Rafx Launcher nao encontrado; abra cargo build --release --locked -p rafx-launcher -p rafx.
pause
