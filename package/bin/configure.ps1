# Names the game's folder (the one holding game_scarlett_master.exe) in
# %LOCALAPPDATA%\RafxVictory\game-dir.txt, and in the launcher's settings.
# Started by configure.cmd.
#
#   configure.cmd                 asks for the folder
#   configure.cmd -GameDir D:\Games\Game
param([string]$GameDir)
$ErrorActionPreference = 'Stop'

$base = Join-Path $env:LOCALAPPDATA 'RafxVictory'
New-Item -ItemType Directory -Force $base | Out-Null

if (-not $GameDir) { $GameDir = Read-Host 'Folder of the game (the one with game_scarlett_master.exe)' }
$GameDir = $GameDir.Trim().Trim('"')
$title = Join-Path $GameDir 'game_scarlett_master.exe'
if (-not (Test-Path $title)) {
    throw "no game_scarlett_master.exe in $GameDir"
}
$GameDir = (Resolve-Path $GameDir).Path

$file = Join-Path $base 'game-dir.txt'
$GameDir | Set-Content -Encoding utf8 $file
Write-Host "game folder: $GameDir"

# The launcher reads its own settings file: keep it in step.
$json = Join-Path $base 'launcher.json'
if (Test-Path $json) {
    try {
        $s = Get-Content $json -Raw | ConvertFrom-Json
        $s | Add-Member -NotePropertyName game_exe -NotePropertyValue $title -Force
        $s | ConvertTo-Json -Depth 4 | Set-Content -Encoding utf8 $json
        Write-Host "launcher settings updated"
    } catch {
        Write-Warning "could not update launcher.json: $_"
    }
}

Write-Host 'now start series-x.cmd or series-s.cmd, or open the Rafx launcher'
