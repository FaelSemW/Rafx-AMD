@echo off
setlocal
set "HERE=%~dp0"
if exist "%HERE%rafx.exe" (
  start "" "%HERE%rafx.exe" launcher %*
  exit /b 0
)
if exist "%HERE%target\release\rafx.exe" (
  start "" "%HERE%target\release\rafx.exe" launcher %*
  exit /b 0
)
echo rafx.exe nao encontrado; rode cargo build --release --locked -p rafx.
pause
