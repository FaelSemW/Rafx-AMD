# Starts the game with rafx.exe from this folder's bin, in its window, and waits for it to end.
# Started by series-x.cmd (the game sees an Xbox Series X) and series-s.cmd (which passes -SeriesS);
# both hand on -Intro, which keeps the game's intro video.
#
# The game's folder is read from %LOCALAPPDATA%\RafxVictory\game-dir.txt (configure.cmd writes it),
# the frame-rate cap, the stream budget and the AMD options from options.ini in this package's
# folder, at each launch. The shader cache, the game's saves and settings, and the logs live in
# %LOCALAPPDATA%\RafxVictory too (logs\play.log is written anew at each launch).
param([switch]$Intro, [switch]$SeriesS)
$ErrorActionPreference = 'Stop'
$bin = $PSScriptRoot
$here = Split-Path -Parent $bin
$base = Join-Path $env:LOCALAPPDATA 'RafxVictory'

$gameFile = Join-Path $base 'game-dir.txt'
if (-not (Test-Path $gameFile)) { throw "no game-dir.txt: run configure.cmd first" }
$gameDir = (Get-Content $gameFile -TotalCount 1).Trim()
$title = Join-Path $gameDir 'game_scarlett_master.exe'
if (-not (Test-Path $title)) { throw "no game at ${title}: run configure.cmd again" }

# options.ini: `key = value` lines, `;` starts a comment. A key left out keeps the value below.
$ini = Join-Path $here 'options.ini'
$opt = @{ frame_rate = '60'; stream_budget = 'default'; amd_antilag = '0'; amd_guard = '0' }
if (Test-Path $ini) {
    foreach ($line in Get-Content $ini) {
        $t = ($line -replace '[;#].*$', '').Trim()
        if (-not $t) { continue }
        $k, $v = $t -split '=', 2 | ForEach-Object { $_.Trim().ToLowerInvariant() }
        # A key this version does not know is skipped, not fatal.
        if ($null -eq $v -or -not $opt.ContainsKey($k)) { Write-Warning "${ini}: skipped, not an option of this version: $line"; continue }
        $opt[$k] = $v
    }
}
if ($opt['frame_rate'] -notin '30', '40', '60') {
    throw "${ini}: frame_rate is 30, 40 or 60, not $($opt['frame_rate'])"
}
if ($opt['stream_budget'] -notmatch '^(default|[1-9][0-9]{0,6})$') {
    throw "${ini}: stream_budget is default or a number of MB (as 2000), not $($opt['stream_budget'])"
}
foreach ($k in 'amd_antilag', 'amd_guard') {
    if ($opt[$k] -notin '0', '1') { throw "${ini}: $k is 0 or 1, not $($opt[$k])" }
}

# Which card: the AMD options only apply to a Radeon.
$gpu = (Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Name) -join ', '
$isAmd = $gpu -match 'AMD|Radeon'

# Only these switches: none taken over from the shell this is started in.
Get-ChildItem env:RAFX_* | ForEach-Object { Remove-Item "env:$($_.Name)" }
$env:RAFX_CACHE_DIR = Join-Path $base 'cache'
$env:RAFX_DATA_DIR = Join-Path $base 'data'
$env:RAFX_FRAME_RATE = $opt['frame_rate']
$env:RAFX_DLSS_PATH = Join-Path $bin 'dlss'
$env:RAFX_FSR_PATH = Join-Path $bin 'fsr'
$env:RAFX_DS_TRIGGERS = '1'
$env:RAFX_PROMPTS = 'auto'
$env:RAFX_TRAINER = '1'
# Device-removed breadcrumbs in the log (the faulting command and address).
$env:RAFX_D3D12_DRED = '1'
if ($isAmd -and $opt['amd_antilag'] -eq '1') { $env:RAFX_ANTILAG2 = '1' }
if ($isAmd -and $opt['amd_guard'] -eq '1') { $env:RAFX_COMPILER_GUARD = '1' }
# Optional: uncomment to enable MFGUnlocker (DLSS FG on RTX 30-series) or HDR10 output:
# $env:RAFX_MFG_UNLOCKER = '1'
# $env:RAFX_HDR = '1'

$logs = Join-Path $base 'logs'
New-Item -ItemType Directory -Force $env:RAFX_CACHE_DIR, $env:RAFX_DATA_DIR, $logs | Out-Null
$log = Join-Path $logs 'play.log'
Set-Location $here
$args_ = @('run', "`"$title`"", '--execute')
if ($SeriesS) { $args_ += @('--console', 'series-s') }
if ($opt['stream_budget'] -ne 'default') { $args_ += @('--stream-budget', $opt['stream_budget']) }
$args_ += '--'
if (-not $Intro) { $args_ += '-skipToIIS' }

$buildFile = Join-Path $here 'BUILD.txt'
if (Test-Path -LiteralPath $buildFile) { Write-Host (Get-Content -LiteralPath $buildFile -TotalCount 1) }
Write-Host "game: $title, as an Xbox Series $(if ($SeriesS) { 'S' } else { 'X' })"
Write-Host "card: $gpu$(if ($isAmd) { ' (AMD)' } else { '' })"
Write-Host "options.ini: $($opt['frame_rate']) frames a second, stream budget $($opt['stream_budget'])"
Write-Host "log:  $log"
$p = Start-Process -FilePath (Join-Path $bin 'rafx.exe') -ArgumentList $args_ -NoNewWindow -PassThru `
    -RedirectStandardOutput $log -RedirectStandardError "$log.err"
$null = $p.Handle
$p.WaitForExit()
Get-Content "$log.err" | Add-Content $log
Remove-Item -LiteralPath "$log.err"
Write-Host "exit $($p.ExitCode)"
exit $p.ExitCode
